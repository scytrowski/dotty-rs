//! Completed generic calls through the facade as the only dependency.
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
use dotty::{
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
                dotty::SourceTypeKind::TypeParameter { .. }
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
                    dotty::core::TypeArgumentOrigin::Explicit
                } else {
                    dotty::core::TypeArgumentOrigin::Inferred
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
            .zip([dotty::ValueAccessKind::Read, dotty::ValueAccessKind::Write])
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

#[test]
fn inherited_receiver_view_crosses_three_files_in_both_orders() {
    let base = (
        SourceId::from_index(7),
        "Base.scala",
        "class Base[T] { def keep(x: T): T = x }",
    );
    let child = (
        SourceId::from_index(3),
        "Child.scala",
        "class Mid[A] extends Base[A]; class Leaf extends Mid[Int]",
    );
    let caller = (
        SourceId::from_index(2),
        "Use.scala",
        "class Use { def run(b: Leaf): Int = b.keep(7) }",
    );
    for files in [[base, child, caller], [caller, child, base]] {
        let (index, diagnostics) = analyze(&files);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let at = caller.2.find("keep(7)").unwrap() as u32;
        let view = index.member_type_at(caller.0, at).unwrap();
        let declaration = index
            .symbol_at(base.0, base.2.find("keep").unwrap() as u32)
            .unwrap();
        assert_eq!(view.member, declaration.symbol);
        let help = index.call_signature_at(caller.0, at + 5).unwrap();
        assert_eq!(&*help.parameters[0].ty.as_named().unwrap().name, "Int");
        assert_eq!(&*help.result.as_named().unwrap().name, "Int");
        assert_eq!(
            index.definition_at(caller.0, at).unwrap().1,
            declaration.target
        );
        assert_eq!(index.references_to(view.member), &[view.origin]);
    }
}

#[test]
fn receiver_argument_error_keeps_its_adt_and_span_and_edits_replace_use_types() {
    use dotty::typer::TyperError;
    let provider = (
        SourceId::from_index(7),
        "Box.scala",
        "class Box[T] { def keep(x: T): T = x }",
    );
    let text = "class Use { def good(b: Box[Int]): Int = b.keep(7); def truth(b: Box[Boolean]): Boolean = b.keep(true); def bad(b: Box[Int]): Int = b.keep(false) }";
    for reverse in [false, true] {
        let caller = (SourceId::from_index(2), "Use.scala", text);
        let (old, diagnostics) = analyze(&if reverse {
            [caller, provider]
        } else {
            [provider, caller]
        });
        let [diagnostic] = &*diagnostics else {
            panic!("{diagnostics:?}")
        };
        let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
            panic!()
        };
        let number = old
            .member_type_at(caller.0, text.find("keep(7)").unwrap() as u32)
            .unwrap();
        let truth = old
            .member_type_at(caller.0, text.find("keep(true)").unwrap() as u32)
            .unwrap();
        let result = |view: &dotty::ResolvedMemberType| match &view.info.signature {
            SourceSymbolSignature::Method { result, .. } => result.ty,
            _ => panic!(),
        };
        assert!(
            matches!(report.error(),TyperError::ApplicationArgumentTypeMismatch {argument_index:0,expected,actual,..} if (*expected,*actual)==(result(number),result(truth)))
        );
        let range = diagnostic.location().unwrap();
        assert_eq!(range.source(), caller.0);
        let range = range.span().range();
        assert_eq!(&text[range.start() as usize..range.end() as usize], "false");
        let bad = text.rfind("keep(false)").unwrap() as u32;
        assert!(old.member_type_at(caller.0, bad).is_none());
        assert!(old.call_signature_at(caller.0, bad + 5).is_none());
        let repaired = text.replace(
            "def bad(b: Box[Int]): Int = b.keep(false)",
            "def bad(b: Box[Boolean]): Boolean = b.keep(false)",
        );
        let caller = (caller.0, caller.1, repaired.as_str());
        let (new, diagnostics) = analyze(&if reverse {
            [caller, provider]
        } else {
            [provider, caller]
        });
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let repaired_at = repaired.rfind("keep(false)").unwrap() as u32;
        let help = new.call_signature_at(caller.0, repaired_at + 5).unwrap();
        assert_eq!(&*help.result.as_named().unwrap().name, "Boolean");
        // Both retained revisions remain independently readable; IDs are never
        // compared across their sessions.
        assert_eq!(
            &*old
                .call_signature_at(caller.0, text.find("keep(7)").unwrap() as u32 + 5)
                .unwrap()
                .result
                .as_named()
                .unwrap()
                .name,
            "Int"
        );
    }
}

#[test]
fn owner_substitution_preserves_overloads_named_arguments_and_contextual_clauses() {
    let provider = (
        SourceId::from_index(7),
        "Box.scala",
        "class Box[T] { def pick(x: T): T = x; def pick(x: Boolean): Int = 0; def pair(left: T, right: Int): T = left; def combine[U](left: T, right: U)(using n: Int): T = left }",
    );
    let caller = (
        SourceId::from_index(2),
        "Use.scala",
        "class Use { def number(b: Box[Int]): Int = b.pick(7); def truth(b: Box[Int]): Int = b.pick(true); def labelled(b: Box[Int]): Int = b.pair(right = 1, left = 7); def contextual(b: Box[Int]): Int = b.combine(7,true)(using 1) }",
    );
    for files in [[provider, caller], [caller, provider]] {
        let (index, diagnostics) = analyze(&files);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let number = caller.2.find("pick(7)").unwrap() as u32;
        let truth = caller.2.find("pick(true)").unwrap() as u32;
        assert_ne!(
            index.symbol_at(caller.0, number).unwrap().symbol,
            index.symbol_at(caller.0, truth).unwrap().symbol
        );
        for (at, parameter) in [(number, "Int"), (truth, "Boolean")] {
            let help = index.call_signature_at(caller.0, at + 5).unwrap();
            assert_eq!(&*help.parameters[0].ty.as_named().unwrap().name, parameter);
            assert_eq!(&*help.result.as_named().unwrap().name, "Int");
        }
        let at = caller.2.find("combine").unwrap() as u32;
        let view = index.call_instantiation_at(caller.0, at).unwrap();
        assert_eq!(&*view.type_arguments[0].as_named().unwrap().name, "Boolean");
        assert_eq!(view.clauses[1].kind, dotty::core::MethodKind::Contextual);
        let pair = caller.2.find("pair(").unwrap() as u32;
        let args = index.call_arguments_at(caller.0, pair).unwrap();
        assert_eq!(
            args.written
                .iter()
                .map(|arg| arg.ordinal)
                .collect::<Vec<_>>(),
            [1, 0]
        );
        let help = index
            .call_signature_at(caller.0, caller.2.find("left = 7").unwrap() as u32)
            .unwrap();
        assert_eq!(help.active_parameter, Some(0));
        assert_eq!(&*help.parameters[0].ty.as_named().unwrap().name, "Int");
    }
}
