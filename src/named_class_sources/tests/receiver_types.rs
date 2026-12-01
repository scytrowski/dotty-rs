//! Completed generic calls through the facade as the only dependency.
use crate::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
use crate::{
    CheckedClassBodies, ClassHeaderBindings, ClassHeaderPhase, MemberSignaturePhase,
    NamedClassSources, ResolvedMemberIndex, SemanticDiagnostic, SourceSymbolSignature,
    parse_source,
};

fn analyze(files: &[(SourceId, &str, &str)]) -> (ResolvedMemberIndex, Vec<SemanticDiagnostic>) {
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
    let mut diagnostics = Vec::new();
    for class in headers.ready {
        let (body, report) = work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
        diagnostics.extend(report.into_semantic_diagnostics(&sources));
        bodies.record(body).unwrap();
    }
    (
        ResolvedMemberIndex::build_with_headers(&sources, &bodies, &bindings, &arena, &store),
        diagnostics,
    )
}

#[test]
fn member_use_views_preserve_owner_substitution_and_original_declarations() {
    let provider = (
        SourceId::from_index(7),
        "Box.scala",
        "class Box[T](var value: T) { def keep(x: T): T = x; def choose[U](x: T, y: U)(z: Int): T = x }",
    );
    let caller = (
        SourceId::from_index(2),
        "Use.scala",
        "class Use { def number(b: Box[Int]): Int = b.keep(7); def truth(b: Box[Boolean]): Boolean = b.keep(true); def explicit(b: Box[Int]): Int = b.choose[Boolean](7,true)(1); def inferred(b: Box[Int]): Int = b.choose(7,true)(1); def read(b: Box[Int]): Int = b.value; def write(b: Box[Int]): Unit = b.value = 8 }",
    );
    for files in [[provider, caller], [caller, provider]] {
        let (index, diagnostics) = analyze(&files);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let mut methods = Vec::new();
        for (token, expected) in [("keep(7)", "Int"), ("keep(true)", "Boolean")] {
            let at = caller.2.find(token).unwrap() as u32;
            let view = index.member_type_at(caller.0, at).unwrap();
            methods.push(view.member);
            let SourceSymbolSignature::Method {
                clauses, result, ..
            } = &view.info.signature
            else {
                panic!()
            };
            assert_eq!(
                &*clauses[0].parameters[0].ty.as_named().unwrap().name,
                expected
            );
            assert_eq!(&*result.as_named().unwrap().name, expected);
            let help = index.call_signature_at(caller.0, at + 5).unwrap();
            assert_eq!(help.result, result);
            assert_eq!(help.parameters, &*clauses[0].parameters);
            let (site, declaration) = index.symbol_info_at(caller.0, at).unwrap();
            assert_eq!(site.symbol, view.member);
            let SourceSymbolSignature::Method { ty, result, .. } = &declaration.signature else {
                panic!()
            };
            assert_eq!(view.declaration, *ty);
            assert!(matches!(
                result.kind,
                crate::SourceTypeKind::TypeParameter { .. }
            ));
            assert_eq!(
                index.definition_at(caller.0, at).map(|(_, target)| target),
                Some(site.target)
            );
        }
        assert_eq!(methods[0], methods[1]);
        for (token, explicit) in [("choose[Boolean]", true), ("choose(7,true)", false)] {
            let at = caller.2.find(token).unwrap() as u32;
            let view = index.member_type_at(caller.0, at).unwrap();
            let SourceSymbolSignature::Method {
                ty,
                type_parameters,
                clauses,
                ..
            } = &view.info.signature
            else {
                panic!()
            };
            assert_ne!(view.declaration, *ty);
            assert_eq!(type_parameters.len(), 1);
            assert_eq!(
                &*clauses[0].parameters[0].ty.as_named().unwrap().name,
                "Int"
            );
            let instance = index.call_instantiation_at(caller.0, at).unwrap();
            assert_eq!(instance.binder, *ty);
            assert_eq!(
                instance.origin,
                if explicit {
                    crate::core::TypeArgumentOrigin::Explicit
                } else {
                    crate::core::TypeArgumentOrigin::Inferred
                }
            );
            assert_eq!(
                &*instance.type_arguments[0].as_named().unwrap().name,
                "Boolean"
            );
            assert_eq!(&*instance.result.as_named().unwrap().name, "Int");
            assert_eq!(index.symbol_at(caller.0, at).unwrap().symbol, view.member);
        }
        let offsets: Vec<_> = caller
            .2
            .match_indices("value")
            .map(|(i, _)| i as u32)
            .collect();
        for (at, kind) in offsets
            .into_iter()
            .zip([crate::ValueAccessKind::Read, crate::ValueAccessKind::Write])
        {
            let view = index.member_type_at(caller.0, at).unwrap();
            assert!(
                matches!(&view.info.signature,SourceSymbolSignature::Value(t) if &*t.as_named().unwrap().name=="Int")
            );
            assert_eq!(index.value_access_at(caller.0, at), Some(kind));
        }
        assert!(
            index
                .member_type_at(provider.0, provider.2.find("keep").unwrap() as u32)
                .is_none()
        );
    }
}
