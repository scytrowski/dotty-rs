//! Typed signature data consumed through the facade's single public dependency.
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
use dotty::{
    CheckedClassBodies, ClassHeaderBindings, ClassHeaderPhase, MemberSignaturePhase,
    NamedClassSources, ResolvedMemberIndex, SourceSymbolSignature, SourceTypeKind, parse_source,
};

fn analyze(files: &[(SourceId, &str, &str)]) -> ResolvedMemberIndex {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let mut units = Vec::new();
    for &(source, filename, text) in files {
        let parsed = parse_source(source, text, Default::default())
            .unwrap()
            .bind(&mut store.names);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        units.push(
            parsed
                .name(filename, &mut store, &mut packages)
                .unwrap()
                .into_classes(&store)
                .unwrap(),
        );
    }
    let sources = NamedClassSources::new(&units, &store).unwrap();
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut phase = ClassHeaderPhase::prepare(
        &sources,
        &mut store,
        defs,
        &packages,
        &mut arena,
        &mut bindings,
    );
    phase.complete_all();
    let headers = phase.finish();
    assert!(headers.failures.is_empty(), "{:?}", headers.failures);
    assert!(headers.blockages.is_empty());
    let selection = sources
        .member_signatures(headers.ready.iter().copied(), &store)
        .unwrap();
    let mut phase = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    phase.complete_all(NoResolver);
    let (signatures, work) = phase.finish_with_body_work();
    assert!(signatures.failures.is_empty(), "{:?}", signatures.failures);
    assert!(signatures.blockages.is_empty());
    let mut bodies = CheckedClassBodies::default();
    for class in headers.ready {
        let (body, report) = work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
        assert!(report.errors.is_empty(), "{:?}", report.errors);
        bodies.record(body).unwrap();
    }
    ResolvedMemberIndex::build_with_headers(&sources, &bodies, &bindings, &arena, &store)
}

#[test]
fn structural_signatures_and_selected_overloads_outlive_analysis_in_either_order() {
    let provider = (
        SourceId::from_index(7),
        "Ops.scala",
        "class Box[T]; class Ops(seed: Box[Int]) { def pick(x: Int): Box[Int] = seed; def pick(x: Boolean): Int = 0; def first[T](x: T): T = x; def second[T <: Int](x: T): T = x }",
    );
    let caller = (
        SourceId::from_index(2),
        "Use.scala",
        "class Use { def run(o: Ops): Box[Int] = o.pick(1); def other(o: Ops): Int = o.pick(false) }",
    );
    for reverse in [false, true] {
        let files = if reverse {
            [caller, provider]
        } else {
            [provider, caller]
        };
        let index = analyze(&files);
        let offset = caller.2.find("pick(1)").unwrap() as u32;
        let (selected, signature) = index.symbol_info_at(caller.0, offset).unwrap();
        let other = index
            .symbol_at(caller.0, caller.2.find("pick(false)").unwrap() as u32)
            .unwrap();
        assert_ne!(selected.symbol, other.symbol);
        let SourceSymbolSignature::Method {
            clauses, result, ..
        } = &signature.signature
        else {
            panic!()
        };
        let parameters = &clauses[0].parameters;
        assert_eq!(&*parameters[0].ty.as_named().unwrap().name, "Int");
        let SourceTypeKind::Applied {
            constructor,
            arguments,
        } = &result.kind
        else {
            panic!()
        };
        let box_class = index
            .symbol_at(provider.0, provider.2.find("Box[T]").unwrap() as u32)
            .unwrap();
        assert_eq!(constructor.as_named().unwrap().symbol, box_class.symbol);
        assert_eq!(&*arguments[0].as_named().unwrap().name, "Int");
        let help = index.call_signature_at(caller.0, offset + 5).unwrap();
        assert_eq!(help.call.method, selected.symbol);
        assert!(std::ptr::eq(help.result, result));
        let mut binders = Vec::new();
        for (name, upper) in [("first", "Any"), ("second", "Int")] {
            let (_, info) = index
                .symbol_info_at(provider.0, provider.2.find(name).unwrap() as u32)
                .unwrap();
            let SourceSymbolSignature::Method {
                ty,
                type_parameters,
                clauses,
                result,
            } = &info.signature
            else {
                panic!()
            };
            let parameters = &clauses[0].parameters;
            let [parameter] = &**type_parameters else {
                panic!()
            };
            assert_eq!(
                (&*parameter.name, parameter.binder, parameter.index),
                ("T", *ty, 0)
            );
            assert_eq!(&*parameter.high.as_named().unwrap().name, upper);
            for t in [&parameters[0].ty, result] {
                assert!(
                    matches!(t.kind, SourceTypeKind::Parameter { binder, index: 0, .. } if binder == *ty)
                );
            }
            binders.push(*ty);
        }
        assert_ne!(binders[0], binders[1]);
    }
}

#[test]
fn nested_applications_keep_same_spelled_classes_in_distinct_packages() {
    let alpha = (
        SourceId::from_index(4),
        "Alpha.scala",
        "package alpha; class Box[T]",
    );
    let beta = (
        SourceId::from_index(8),
        "Beta.scala",
        "package beta; class Box[T]",
    );
    let caller = (
        SourceId::from_index(1),
        "Use.scala",
        "package alpha; class Use { def keep(x: Box[Box[Int]]): Box[Box[Int]] = x }",
    );
    for reverse in [false, true] {
        let files = if reverse {
            [caller, beta, alpha]
        } else {
            [alpha, beta, caller]
        };
        let index = analyze(&files);
        let class = |file: (SourceId, &str, &str)| {
            index
                .symbol_at(file.0, file.2.find("Box[T]").unwrap() as u32)
                .unwrap()
                .symbol
        };
        assert_ne!(class(alpha), class(beta));
        let (_, info) = index
            .symbol_info_at(caller.0, caller.2.find("keep").unwrap() as u32)
            .unwrap();
        let SourceSymbolSignature::Method { result, .. } = &info.signature else {
            panic!()
        };
        let SourceTypeKind::Applied {
            constructor,
            arguments,
        } = &result.kind
        else {
            panic!()
        };
        assert_eq!(constructor.as_named().unwrap().symbol, class(alpha));
        let SourceTypeKind::Applied {
            constructor,
            arguments,
        } = &arguments[0].kind
        else {
            panic!()
        };
        assert_eq!(constructor.as_named().unwrap().symbol, class(alpha));
        assert_eq!(&*arguments[0].as_named().unwrap().name, "Int");
    }
}
