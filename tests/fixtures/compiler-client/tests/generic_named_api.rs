//! The facade is the sole dependency for provisional and checked call queries.
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
use dotty::{
    CheckedClassBodies, ClassHeaderBindings, ClassHeaderPhase, IncompleteCallIndex,
    MemberSignaturePhase, NamedClassSources, ResolvedMemberIndex, SemanticDiagnostic, parse_source,
};

const OPS: SourceId = SourceId::from_index(7);
const USE: SourceId = SourceId::from_index(2);
type Analysis = (
    ResolvedMemberIndex,
    IncompleteCallIndex,
    Vec<SemanticDiagnostic>,
    Vec<dotty::PreparationDiagnostic>,
    String,
);
fn analyze(provider: &str, caller: &str, reverse: bool) -> Analysis {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let mut files = [
        (
            SourceId::from_index(11),
            "Decoy.scala",
            "package other\nclass Item",
        ),
        (OPS, "Model.scala", provider),
        (USE, "Use.scala", caller),
    ];
    if reverse {
        files.reverse();
    }
    let mut units = Vec::new();
    let mut preparation = Vec::new();
    for (source, filename, text) in files {
        let parsed = parse_source(source, text, Default::default())
            .unwrap()
            .bind(&mut store.names);
        let (file, diagnostics) = parsed
            .prepare_classes_recovering_calls(filename, &mut store, &mut packages)
            .into_parts();
        preparation.extend(diagnostics);
        units.push(file.unwrap());
    }
    let sources = NamedClassSources::new(&units, &store).unwrap();
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut headers = ClassHeaderPhase::prepare(
        &sources,
        &mut store,
        defs,
        &packages,
        &mut arena,
        &mut bindings,
    );
    headers.complete_all();
    let headers = headers.finish();
    assert!(headers.failures.is_empty() && headers.blockages.is_empty());
    let selection = sources
        .member_signatures(headers.ready.iter().copied(), &store)
        .unwrap();
    let mut signatures = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    signatures.complete_all(NoResolver);
    let (signatures, work) = signatures.finish_with_body_work();
    assert!(signatures.blockages.is_empty());
    let mut bodies = CheckedClassBodies::default();
    let mut diagnostics: Vec<_> = signatures
        .failures
        .into_iter()
        .map(|f| f.into_semantic_diagnostic(&sources))
        .collect();
    for class in headers.ready {
        let (body, report) = work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
        diagnostics.extend(report.into_semantic_diagnostics(&sources));
        bodies.record(body).unwrap();
    }
    let checked =
        ResolvedMemberIndex::build_with_headers(&sources, &bodies, &bindings, &arena, &store);
    let pending = IncompleteCallIndex::from_named_sources(&sources, store, defs, packages);
    (
        checked,
        pending,
        diagnostics,
        preparation,
        caller.to_owned(),
    )
}

#[test]
fn generic_named_calls_keep_canonical_slots_and_owned_types_for_both_file_orders() {
    let provider = "class Item; class Ops[R] { def pick[T](value: R, result: T, flag: Boolean, last: Int): T = result; def pick[T](value: R, result: T, count: Int, last: Int): T = result }";
    for reverse in [false, true] {
        for (suffix, origin) in [
            ("[Item]", dotty::core::TypeArgumentOrigin::Explicit),
            ("", dotty::core::TypeArgumentOrigin::Inferred),
        ] {
            let caller = format!(
                "class Use {{ def good(): Int = 40; def run(o: Ops[Int], result: Item): Item = o.pick{suffix}(last = 2, flag = true, result = result, value = 7) }}"
            );
            let (index, _, errors, preparation, _) = analyze(provider, &caller, reverse);
            assert!(errors.is_empty() && preparation.is_empty(), "{errors:?}");
            let at = caller.find("pick").unwrap() as u32;
            let view = index.call_instantiation_at(USE, at).unwrap();
            let declared = index
                .symbol_at(OPS, provider.find("pick").unwrap() as u32)
                .unwrap()
                .symbol;
            assert_eq!(view.call.method, declared);
            assert_eq!(view.origin, origin);
            assert_eq!(view.result.as_named().unwrap().name.as_ref(), "Item");
            assert_eq!(
                view.clauses[0].parameters[0]
                    .ty
                    .as_named()
                    .unwrap()
                    .name
                    .as_ref(),
                "Int"
            );
            let item = index
                .symbol_at(OPS, provider.find("Item").unwrap() as u32)
                .unwrap()
                .symbol;
            assert_eq!(view.type_arguments[0].as_named().unwrap().symbol, item);
            let arguments = index.call_arguments_at(USE, at).unwrap();
            assert_eq!(
                arguments
                    .written
                    .iter()
                    .map(|a| a.ordinal)
                    .collect::<Vec<_>>(),
                [3, 2, 1, 0]
            );
            for argument in &arguments.written {
                let label = argument.label.unwrap();
                let symbol = index.symbol_at(USE, label.start()).unwrap();
                assert_eq!(symbol.symbol, argument.parameter.parameter);
                assert_eq!(symbol.target.source, OPS);
                assert_eq!(argument.parameter.method, declared);
                let help = index.call_signature_at(USE, label.start()).unwrap();
                assert_eq!(help.active_parameter, Some(argument.ordinal));
                assert_eq!(help.ty, view.callable);
                assert_eq!(help.result, &view.result);
            }
            let label = caller.find("result = result").unwrap() as u32;
            let value = label + "result = ".len() as u32;
            assert_ne!(
                index.symbol_at(USE, label).unwrap().symbol,
                index.symbol_at(USE, value).unwrap().symbol
            );
            assert_eq!(index.symbol_at(USE, value).unwrap().target.source, USE);
        }
    }
}

#[test]
fn invalid_generic_named_calls_keep_typed_errors_exact_spans_and_successful_siblings() {
    use dotty::typer::TyperError;
    let provider = "class Ops { def id[T <: Int](value: T, last: Int): T = value; def pick[T](value: T, flag: Boolean, last: Int): T = value; def pick[T](value: T, count: Int, last: Int): T = value }";
    for reverse in [false, true] {
        for (expression, site, kind) in [
            ("o.id[Int](missing = 2, value = 7)", "missing", 0),
            ("o.id[Int](value = 2, value = 7)", "value", 1),
            ("o.id[Int](last = 2, value = false)", "false", 2),
            ("o.id(last = 2)", "o.id(last = 2)", 3),
            ("o.id[Boolean](last = 2, value = true)", "Boolean", 4),
            (
                "o.pick[Int](flag = (), last = 2, value = 7)",
                "o.pick[Int](flag = (), last = 2, value = 7)",
                5,
            ),
        ] {
            let caller = format!(
                "class Use {{ def good(o: Ops): Int = o.id[Int](last = 2, value = 7); def bad(o: Ops): Int = {expression} }}"
            );
            let (index, _, errors, preparation, _) = analyze(provider, &caller, reverse);
            assert!(preparation.is_empty());
            let [diagnostic] = errors.as_slice() else {
                panic!("{expression}: {errors:?}")
            };
            let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
                panic!()
            };
            match kind {
                0 => assert!(matches!(
                    report.error(),
                    TyperError::UnknownNamedArgument { .. }
                )),
                1 => assert!(matches!(
                    report.error(),
                    TyperError::DuplicateNamedArgument { .. }
                )),
                2 => assert!(matches!(
                    report.error(),
                    TyperError::ApplicationArgumentTypeMismatch {
                        argument_index: 1,
                        ..
                    }
                )),
                3 => assert!(matches!(
                    report.error(),
                    TyperError::ApplicationArityMismatch {
                        expected: 2,
                        actual: 1,
                        ..
                    }
                )),
                4 => assert!(matches!(
                    report.error(),
                    TyperError::ExplicitTypeArgumentBoundViolation {
                        parameter_index: 0,
                        ..
                    }
                )),
                5 => {
                    assert!(matches!(
                        report.error(),
                        TyperError::OverloadApplicationNoApplicable { .. }
                    ));
                    let candidates = report.overload_candidates().collect::<Vec<_>>();
                    assert_eq!(candidates.len(), 2);
                    assert!(candidates.iter().any(|c| matches!(
                        c.reason,
                        Some(dotty::typer::OverloadRejection::ArgumentNonConformance {
                            argument_index: 0,
                            parameter_index: 1,
                            ..
                        })
                    )));
                    assert!(candidates.iter().any(|c| matches!(
                        c.reason,
                        Some(dotty::typer::OverloadRejection::NamedArgument {
                            reason: dotty::typer::NamedArgumentRejection::Unknown(_),
                            ..
                        })
                    )));
                }
                _ => unreachable!(),
            }
            let range = diagnostic.location().unwrap().span().range();
            assert_eq!(
                &caller[range.start() as usize..range.end() as usize],
                site,
                "{expression}"
            );
            let good = caller.find("id[Int]").unwrap() as u32;
            let bad = caller.find(expression).unwrap() as u32 + 2;
            assert!(index.call_instantiation_at(USE, good).is_some());
            assert!(index.call_instantiation_at(USE, bad).is_none());
            assert!(index.call_arguments_at(USE, bad).is_none());
        }
    }
}

#[test]
fn unsupported_inference_reports_the_original_candidate_with_a_call_location() {
    let provider = "class Ops { def pick[T](x: Int, y: Int): Int = x; def pick[T](x: Int, y: Boolean): Int = x }";
    let caller = "class Use { def good(): Int = 40; def bad(o: Ops): Int = o.pick(y = 2, x = 1) }";
    for reverse in [false, true] {
        let (index, _, errors, preparation, _) = analyze(provider, caller, reverse);
        assert!(preparation.is_empty());
        let [diagnostic] = errors.as_slice() else {
            panic!("{errors:?}")
        };
        let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
            panic!()
        };
        let dotty::typer::TyperError::OverloadResolutionRequiresUnsupportedCandidate {
            candidate,
            ..
        } = report.error()
        else {
            panic!("{report:?}")
        };
        assert_eq!(
            *candidate,
            index
                .symbol_at(OPS, provider.find("pick").unwrap() as u32)
                .unwrap()
                .symbol
        );
        let span = diagnostic.location().unwrap().span().range();
        assert_eq!(
            &caller[span.start() as usize..span.end() as usize],
            "o.pick(y = 2, x = 1)"
        );
        assert!(
            index
                .call_instantiation_at(USE, caller.find("pick").unwrap() as u32)
                .is_none()
        );
        assert!(
            index
                .symbol_at(USE, caller.find("good").unwrap() as u32)
                .is_some()
        );
    }
}

#[test]
fn ambiguous_named_generic_calls_keep_both_original_candidates_and_no_call_view() {
    let provider =
        "class Ops { def pick[T](x: T, y: Int): T = x; def pick[T](x: Int, y: T): T = y }";
    for reverse in [false, true] {
        for suffix in ["[Int]", ""] {
            let expression = format!("o.pick{suffix}(y = 2, x = 1)");
            let caller = format!(
                "class Use {{ def good(): Int = 40; def bad(o: Ops): Int = {expression} }}"
            );
            let (index, _, errors, preparation, _) = analyze(provider, &caller, reverse);
            assert!(preparation.is_empty());
            let [diagnostic] = errors.as_slice() else {
                panic!("{errors:?}")
            };
            let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
                panic!()
            };
            let dotty::typer::TyperError::AmbiguousOverloadApplication { candidates, .. } =
                report.error()
            else {
                panic!("{report:?}")
            };
            let expected = provider
                .match_indices("def pick")
                .map(|(at, _)| index.symbol_at(OPS, (at + 4) as u32).unwrap().symbol)
                .collect::<Vec<_>>();
            assert_eq!(candidates, &expected);
            let span = diagnostic.location().unwrap().span().range();
            assert_eq!(
                &caller[span.start() as usize..span.end() as usize],
                expression
            );
            assert!(
                index
                    .call_instantiation_at(USE, caller.find("pick").unwrap() as u32)
                    .is_none()
            );
        }
    }
}
