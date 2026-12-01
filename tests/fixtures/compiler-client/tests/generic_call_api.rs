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
fn compiler_reads_concrete_calls_and_original_declarations_after_arena_release_in_both_orders() {
    let provider = (
        SourceId::from_index(7),
        "Ops.scala",
        "class Ops { def id[T](x: T): T = x; def keep[T](a: T)(b: Int, c: Int)(using d: Int): T = a; def choose[T <: Int](x: T): T = x; def choose(x: Boolean): Int = 0 }",
    );
    let caller = (
        SourceId::from_index(2),
        "Use.scala",
        "class Use { def a(o: Ops): Int = o.id(42); def b(o: Ops): Boolean = o.id(true); def c(o: Ops): Int = o.id[Int](7); def d(o: Ops): Int = o.keep[Int](8)(2,3)(using 4); def e(o: Ops): Int = o.choose(9); def f(o: Ops): Int = o.choose(true) }",
    );
    for files in [[provider, caller], [caller, provider]] {
        let (index, diagnostics) = analyze(&files);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let mut methods = Vec::new();
        for (token, expected, origin) in [
            ("id(42)", "Int", dotty::core::TypeArgumentOrigin::Inferred),
            (
                "id(true)",
                "Boolean",
                dotty::core::TypeArgumentOrigin::Inferred,
            ),
            (
                "id[Int](7)",
                "Int",
                dotty::core::TypeArgumentOrigin::Explicit,
            ),
        ] {
            let offset = caller.2.find(token).unwrap() as u32;
            let view = index.call_instantiation_at(caller.0, offset).unwrap();
            methods.push(view.call.method);
            assert_eq!(view.origin, origin);
            assert_eq!(&*view.type_arguments[0].as_named().unwrap().name, expected);
            assert_eq!(
                &*view.clauses[0].parameters[0].ty.as_named().unwrap().name,
                expected
            );
            assert_eq!(&*view.result.as_named().unwrap().name, expected);
            let (_, declaration) = index.symbol_info_at(caller.0, offset).unwrap();
            let SourceSymbolSignature::Method { ty, result, .. } = &declaration.signature else {
                panic!()
            };
            assert_eq!(view.binder, *ty);
            assert!(
                matches!(result.kind,dotty::SourceTypeKind::Parameter {binder,index:0,..} if binder==view.binder)
            );
            let help = index
                .call_signature_at(caller.0, offset + token.find('(').unwrap() as u32 + 1)
                .unwrap();
            assert_eq!(help.instantiation, Some(view));
            let args = index.call_arguments_at(caller.0, offset).unwrap();
            assert_eq!(args.written[0].parameter.method, view.call.method);
            assert_eq!(args.written[0].parameter.target.source, provider.0);
        }
        assert_eq!(methods, [methods[0]; 3]);
        for (token, clause, ordinal) in [("8)", 0, 0), ("2,", 1, 0), ("3)", 1, 1), ("4)", 2, 0)] {
            let cursor = caller.2.find(token).unwrap() as u32;
            let help = index.call_signature_at(caller.0, cursor).unwrap();
            assert_eq!(
                (help.active_clause, help.active_parameter),
                (clause, Some(ordinal))
            );
            assert_eq!(
                &*help.parameters[ordinal].ty.as_named().unwrap().name,
                "Int"
            );
            assert_eq!(&*help.result.as_named().unwrap().name, "Int");
        }
        let generic = index
            .call_signature_at(caller.0, caller.2.find("9)").unwrap() as u32)
            .unwrap();
        let ordinary = index
            .call_signature_at(caller.0, caller.2.find("choose(true").unwrap() as u32 + 7)
            .unwrap();
        assert_ne!(generic.call.method, ordinary.call.method);
        assert!(generic.instantiation.is_some());
        assert!(ordinary.instantiation.is_none());
    }
}

#[test]
fn inferred_type_arguments_keep_the_structure_and_identity_of_nested_types() {
    let provider = (
        SourceId::from_index(7),
        "Ops.scala",
        "class Box[T]; class Ops { def id[T](x: T): T = x }",
    );
    let caller = (
        SourceId::from_index(2),
        "Use.scala",
        "class Use { def run(o: Ops, b: Box[Box[Int]]): Box[Box[Int]] = o.id(b) }",
    );
    let (index, diagnostics) = analyze(&[caller, provider]);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let view = index
        .call_instantiation_at(caller.0, caller.2.find("id(b)").unwrap() as u32)
        .unwrap();
    assert_eq!(view.type_arguments[0], view.result);
    let dotty::SourceTypeKind::Applied {
        constructor,
        arguments,
    } = &view.result.kind
    else {
        panic!()
    };
    assert_eq!(&*constructor.as_named().unwrap().name, "Box");
    let box_class = index
        .symbol_at(provider.0, provider.2.find("Box[T]").unwrap() as u32)
        .unwrap();
    assert_eq!(constructor.as_named().unwrap().symbol, box_class.symbol);
    let dotty::SourceTypeKind::Applied { arguments, .. } = &arguments[0].kind else {
        panic!()
    };
    assert_eq!(&*arguments[0].as_named().unwrap().name, "Int");
}

#[test]
fn generic_failures_keep_their_adt_and_span_preserve_a_sibling_and_clear_after_edits() {
    use dotty::typer::{TypeArgumentBoundSide, TyperError};
    let provider = (
        SourceId::from_index(7),
        "Ops.scala",
        "class Ops { def id[T](x: T): T = x; def only[T <: Int](x: T): T = x; def ambiguous[T](x: T): T = x; def ambiguous(x: Boolean): Int = 0 }",
    );
    for (expression, repair, site) in [
        ("o.id[Int](false)", "o.id[Int](42)", "false"),
        ("o.only[Boolean](false)", "o.only[Int](42)", "Boolean"),
        ("o.ambiguous(true)", "o.ambiguous(42)", "o.ambiguous(true)"),
    ] {
        for reverse in [false, true] {
            let text = format!(
                "class Use {{ def good(o: Ops): Int = o.id(7); def truth(o: Ops): Boolean = o.id(true); def bad(o: Ops): Int = {expression} }}"
            );
            let caller = (SourceId::from_index(2), "Use.scala", text.as_str());
            let files = if reverse {
                [caller, provider]
            } else {
                [provider, caller]
            };
            let (index, diagnostics) = analyze(&files);
            let [diagnostic] = &*diagnostics else {
                panic!("{diagnostics:?}")
            };
            let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
                panic!()
            };
            assert_eq!(diagnostic.phase, dotty::SemanticPhase::ClassBody);
            let int = index
                .call_instantiation_at(caller.0, text.find("id(7)").unwrap() as u32)
                .unwrap()
                .result
                .ty;
            let boolean = index
                .call_instantiation_at(caller.0, text.find("id(true)").unwrap() as u32)
                .unwrap()
                .result
                .ty;
            match report.error() {
                TyperError::ApplicationArgumentTypeMismatch {
                    argument_index,
                    actual,
                    expected,
                    ..
                } => assert_eq!((*argument_index, *actual, *expected), (0, boolean, int)),
                TyperError::ExplicitTypeArgumentBoundViolation {
                    parameter_index,
                    argument,
                    bound,
                    side,
                    ..
                } => assert_eq!(
                    (*parameter_index, *argument, *bound, *side),
                    (0, boolean, int, TypeArgumentBoundSide::Upper)
                ),
                TyperError::AmbiguousOverloadApplication { candidates, .. } => {
                    let ids = ["ambiguous[T]", "ambiguous(x"].map(|token| {
                        index
                            .symbol_at(provider.0, provider.2.find(token).unwrap() as u32)
                            .unwrap()
                            .symbol
                    });
                    assert_eq!(&**candidates, &ids);
                }
                error => panic!("unexpected {error:?}"),
            }
            let location = diagnostic.location().unwrap();
            assert_eq!(location.source(), caller.0);
            let span = location.span().range();
            assert_eq!(&text[span.start() as usize..span.end() as usize], site);
            let bad = text.find(expression).unwrap() as u32 + 2;
            assert!(index.call_instantiation_at(caller.0, bad).is_none());
            assert!(index.call_at(caller.0, bad).is_none());
            assert!(
                index
                    .call_signature_at(caller.0, bad + expression.find('(').unwrap() as u32)
                    .is_none()
            );
            let repaired = text.replace(expression, repair);
            let caller = (caller.0, caller.1, repaired.as_str());
            let files = if reverse {
                [caller, provider]
            } else {
                [provider, caller]
            };
            let (index, diagnostics) = analyze(&files);
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
            assert_eq!(
                &*index
                    .call_instantiation_at(caller.0, bad)
                    .unwrap()
                    .result
                    .as_named()
                    .unwrap()
                    .name,
                "Int"
            );
        }
    }
}
