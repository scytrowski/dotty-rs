//! Ordered method clauses consumed through the facade as the only dependency.
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
use dotty::{
    CheckedClassBodies, ClassHeaderBindings, ClassHeaderPhase, MemberSignaturePhase,
    NamedClassSources, ResolvedMemberIndex, SemanticDiagnostic, SemanticIssue,
    SourceSymbolSignature, parse_source,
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
fn clause_snapshots_keep_selected_overloads_and_parameter_owners_in_both_file_orders() {
    let provider = (
        SourceId::from_index(7),
        "Ops.scala",
        "class Ops { def add(a: Int)(b: Int, c: Int)(using d: Int): Int = a + b + c + d; def add(a: Boolean)(b: Int, c: Int)(using d: Int): Int = b + c + d }",
    );
    let caller = (
        SourceId::from_index(2),
        "Use.scala",
        "class Use { def run(o: Ops): Int = o.add(1)(2, 3)(using 4); def other(o: Ops): Int = o.add(true)(6, 7)(using 8) }",
    );
    for files in [[provider, caller], [caller, provider]] {
        // Both arenas and the semantic store have been dropped by analyze.
        let (index, diagnostics) = analyze(&files);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        let mut selected = Vec::new();
        for (first, arguments, first_type) in [
            ("add(1)", ["1)", "2,", "3)", "4)"], "Int"),
            ("add(true)", ["true)", "6,", "7)", "8)"], "Boolean"),
        ] {
            let offset = caller.2.find(first).unwrap() as u32;
            let (site, info) = index.symbol_info_at(caller.0, offset).unwrap();
            selected.push(site.symbol);
            let SourceSymbolSignature::Method {
                clauses, result, ..
            } = &info.signature
            else {
                panic!()
            };
            assert_eq!(
                clauses
                    .iter()
                    .map(|c| c.parameters.len())
                    .collect::<Vec<_>>(),
                [1, 2, 1]
            );
            assert_eq!(clauses[2].kind, dotty::core::MethodKind::Contextual);
            assert_eq!(
                &*clauses[0].parameters[0].ty.as_named().unwrap().name,
                first_type
            );
            assert_eq!(&*result.as_named().unwrap().name, "Int");
            for (token, (clause, ordinal, flat)) in
                arguments
                    .into_iter()
                    .zip([(0, 0, 0), (1, 0, 1), (1, 1, 2), (2, 0, 3)])
            {
                let cursor = caller.2.find(token).unwrap() as u32;
                let args = index.call_clause_arguments_at(caller.0, cursor).unwrap();
                assert_eq!((args.call.method, args.clause), (site.symbol, clause));
                let arg = &args.written[ordinal];
                assert_eq!(
                    (arg.ordinal, arg.parameter.clause, arg.parameter.ordinal),
                    (ordinal, clause, ordinal)
                );
                assert_eq!(arg.parameter.method, site.symbol);
                assert_eq!(arg.parameter.target.source, provider.0);
                let signature = index.call_signature_at(caller.0, cursor).unwrap();
                assert_eq!(
                    (signature.active_clause, signature.active_parameter),
                    (clause, Some(ordinal))
                );
                assert!(std::ptr::eq(signature.clauses, &**clauses));
                assert_eq!(
                    signature.clauses[..clause]
                        .iter()
                        .map(|c| c.parameters.len())
                        .sum::<usize>()
                        + ordinal,
                    flat
                );
                let parameter = index
                    .parameter_at(provider.0, arg.parameter.target.name.start())
                    .unwrap();
                assert_eq!(parameter, arg.parameter);
            }
        }
        assert_ne!(selected[0], selected[1]);
        let first = index
            .call_arguments_at(caller.0, caller.2.find("add(1)").unwrap() as u32)
            .unwrap();
        assert_eq!((first.clause, first.written.len()), (0, 1));
    }
}

#[test]
fn a_later_clause_error_keeps_a_typed_error_and_the_successful_sibling_then_clears_after_edit() {
    let source = SourceId::from_index(3);
    let text = "class C { def add(a: Int)(b: Int): Int = a + b; def good(): Int = add(1)(2); def bad(): Int = add(1)(false) }";
    let (index, diagnostics) = analyze(&[(source, "C.scala", text)]);
    let [diagnostic] = &*diagnostics else {
        panic!("{diagnostics:?}")
    };
    let SemanticIssue::Typing(report) = &diagnostic.issue else {
        panic!()
    };
    assert!(
        matches!(report.error(), dotty::typer::TyperError::ApplicationArgumentTypeMismatch { argument_index: 0, expected, actual, .. } if expected != actual)
    );
    let location = diagnostic.location().unwrap();
    assert_eq!(location.source(), source);
    let span = location.span().range();
    assert_eq!(&text[span.start() as usize..span.end() as usize], "false");
    let bad = text.find("false").unwrap() as u32;
    assert!(index.call_clause_arguments_at(source, bad).is_none());
    assert!(index.call_signature_at(source, bad).is_none());
    let good = text.find("(2)").unwrap() as u32 + 1;
    assert_eq!(
        index.call_signature_at(source, good).unwrap().active_clause,
        1
    );
    let repaired = text.replace("false", "2");
    let (index, diagnostics) = analyze(&[(source, "C.scala", &repaired)]);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    assert_eq!(
        index.call_signature_at(source, bad).unwrap().active_clause,
        1
    );
}

#[test]
fn unsupported_later_named_arguments_and_defaults_remain_typed_rejections() {
    for (text, named) in [
        (
            "class C { def add(a: Int)(b: Int): Int = a + b; def run(): Int = add(1)(b = 2) }",
            true,
        ),
        (
            "class C { def add(a: Int)(b: Int = 2): Int = a + b }",
            false,
        ),
    ] {
        let (index, diagnostics) = analyze(&[(SourceId::from_index(0), "C.scala", text)]);
        let [diagnostic] = &*diagnostics else {
            panic!("{diagnostics:?}")
        };
        let SemanticIssue::Typing(report) = &diagnostic.issue else {
            panic!()
        };
        if named {
            assert!(matches!(
                report.error(),
                dotty::typer::TyperError::UnsupportedExpression {
                    expression_kind: "named arguments outside a direct strict ordinary method",
                    ..
                }
            ));
            assert!(
                index
                    .call_clause_arguments_at(
                        SourceId::from_index(0),
                        text.find("b = 2").unwrap() as u32
                    )
                    .is_none()
            );
        } else {
            assert!(matches!(
                report.error(),
                dotty::typer::TyperError::LocalBlockDeclarationDeferred {
                    kind: "method definition containing unsupported default parameter arguments",
                    ..
                }
            ));
        }
    }
}
