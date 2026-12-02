//! The facade is the sole dependency for provisional and checked call queries.
use dotty::core::TypeArgumentOrigin;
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

const PROVIDER: &str = "class Item; class Ops[R] { def choose[T](value: R, result: T, flag: Boolean, last: Int): T = result; def choose[T](value: R, result: T, flag: Int, last: Int): T = result; def choose(value: R): R = value }";

#[test]
fn facade_explicit_overloads_share_canonical_targets_instantiation_and_type_references() {
    let caller = "class Use { def yes(o: Ops[Int], i: Item): Item = o.choose[Item](7, i, true, 2); def no(o: Ops[Int], i: Item): Item = o.choose[Item](7, i, 3, 2) }";
    for reverse in [false, true] {
        let (index, _, errors, preparation, _) = analyze(PROVIDER, caller, reverse);
        assert!(preparation.is_empty());
        assert!(errors.is_empty(), "{errors:?}");
        let expected = PROVIDER
            .match_indices("choose")
            .take(2)
            .map(|(i, _)| index.symbol_at(OPS, i as u32).unwrap().symbol)
            .collect::<Vec<_>>();
        for (ordinal, (at, _)) in caller.match_indices("choose[Item]").enumerate() {
            let at = at as u32;
            let view = index.call_instantiation_at(USE, at).unwrap();
            assert_eq!(view.call.method, expected[ordinal]);
            assert_eq!(view.call.target.source, OPS);
            assert_eq!(view.origin, TypeArgumentOrigin::Explicit);
            assert_eq!(
                view.type_arguments[0].as_named().unwrap().name.as_ref(),
                "Item"
            );
            assert_eq!(
                view.clauses[0].parameters[0]
                    .ty
                    .as_named()
                    .unwrap()
                    .name
                    .as_ref(),
                "Int"
            );
            assert_eq!(view.result.as_named().unwrap().name.as_ref(), "Item");
            let info = index.member_type_at(USE, at).unwrap();
            let dotty::SourceSymbolSignature::Method { ty, .. } = &info.info.signature else {
                panic!()
            };
            assert_eq!(*ty, view.binder);
            let reference = index.type_reference_at(USE, at + 7).unwrap();
            assert!(
                matches!(reference.role,dotty::TypeReferenceRole::MethodTypeArgument {method,ordinal:0} if method==view.call.method)
            );
            assert_eq!(reference.target.unwrap().source, OPS);
            assert_eq!(index.references_to(view.call.method), &[view.call.origin]);
            let cursor = caller[at as usize..].find(", i, ").unwrap() + at as usize + 5;
            let help = index.call_signature_at(USE, cursor as u32).unwrap();
            assert_eq!(help.active_parameter, Some(2));
            assert_eq!(help.ty, view.callable);
        }
        let item = index
            .symbol_at(OPS, PROVIDER.find("Item").unwrap() as u32)
            .unwrap()
            .symbol;
        assert_eq!(index.references_to(item).len(), 6);
    }
}

#[test]
fn facade_failed_explicit_overload_keeps_typed_reasons_and_successful_sibling_sites() {
    let caller = "class Use { def good(o: Ops[Int], i: Item): Item = o.choose[Item](7, i, true, 2); def bad(o: Ops[Int], i: Item): Item = o.choose[Item](7, i, i, 2) }";
    for reverse in [false, true] {
        let (index, _, errors, preparation, _) = analyze(PROVIDER, caller, reverse);
        assert!(preparation.is_empty());
        let [error] = errors.as_slice() else {
            panic!("{errors:?}")
        };
        assert_eq!(error.source(), Some(USE));
        let range = error.location().unwrap().span().range();
        assert_eq!(
            &caller[range.start() as usize..range.end() as usize],
            "o.choose[Item](7, i, i, 2)"
        );
        let dotty::SemanticIssue::Typing(report) = &error.issue else {
            panic!()
        };
        assert_eq!(report.code(), Some("typer.no_applicable_overload"));
        let candidates = report.overload_candidates().collect::<Vec<_>>();
        assert_eq!(candidates.len(), 3);
        assert!(
            candidates
                .iter()
                .all(|c| c.target.unwrap().method.source == OPS)
        );
        assert!(candidates.iter().any(|c| matches!(
            c.reason,
            Some(dotty::typer::OverloadRejection::NotPolymorphic)
        )));
        assert_eq!(
            candidates
                .iter()
                .filter(|c| matches!(
                    c.reason,
                    Some(dotty::typer::OverloadRejection::ArgumentNonConformance {
                        argument_index: 2,
                        parameter_index: 2,
                        ..
                    })
                ))
                .count(),
            2
        );
        for candidate in &candidates {
            if matches!(
                candidate.reason,
                Some(dotty::typer::OverloadRejection::ArgumentNonConformance { .. })
            ) {
                let parameter = candidate.target.unwrap().parameter.unwrap();
                assert_eq!(parameter.method, candidate.method);
                assert_eq!(parameter.ordinal, 2);
                assert_eq!(parameter.target.source, OPS);
                let range = parameter.target.name;
                assert_eq!(
                    &PROVIDER[range.start() as usize..range.end() as usize],
                    "flag"
                );
            }
        }
        let good = caller.find("choose[Item]").unwrap() as u32;
        let bad = caller.rfind("choose[Item]").unwrap() as u32;
        assert!(index.call_instantiation_at(USE, good).is_some());
        assert!(index.call_instantiation_at(USE, bad).is_none());
        assert!(index.type_reference_at(USE, good + 7).is_some());
        assert!(index.type_reference_at(USE, bad + 7).is_none());
    }
}

#[test]
fn explicit_overload_failures_keep_typed_counts_bounds_arguments_and_ambiguity() {
    let bounded = "class Ops { def pick[T <: Int](x: T, y: Boolean): T = x; def pick[T <: Int](x: T, y: Int): T = x }";
    let tied = "class Ops { def pick[T](x: T, y: Int): T = x; def pick[T](x: Int, y: T): T = y }";
    for reverse in [false, true] {
        for (provider, expression, kind) in [
            (bounded, "o.pick[Boolean](true,true)", 0),
            (bounded, "o.pick[Int,Boolean](missing,true)", 1),
            (bounded, "o.pick[Int](7,())", 2),
            (tied, "o.pick[Int](7,1)", 3),
        ] {
            let text = format!("class Use {{ def run(o: Ops): Any = {expression} }}");
            let (index, _, errors, preparation, _) = analyze(provider, &text, reverse);
            assert!(preparation.is_empty());
            let [diagnostic] = errors.as_slice() else {
                panic!("{errors:?}")
            };
            let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
                panic!()
            };
            let span = report.location().unwrap();
            assert_eq!(span.source(), USE);
            let range = span.span().range();
            assert_eq!(
                &text[range.start() as usize..range.end() as usize],
                expression
            );
            if kind == 3 {
                assert!(
                    matches!(report.error(),dotty::typer::TyperError::AmbiguousOverloadApplication {candidates,..} if candidates.len()==2)
                );
            } else {
                let dotty::typer::TyperError::OverloadApplicationNoApplicable {
                    candidates, ..
                } = report.error()
                else {
                    panic!("{:?}", report.error())
                };
                assert_eq!(candidates.len(), 2);
                for (_, reason) in candidates {
                    match kind {
                        0 => assert!(matches!(
                            reason,
                            dotty::typer::OverloadRejection::TypeArgumentBoundViolation {
                                parameter_index: 0,
                                side: dotty::typer::TypeArgumentBoundSide::Upper
                            }
                        )),
                        1 => assert_eq!(
                            reason,
                            &dotty::typer::OverloadRejection::TypeArgumentArityMismatch {
                                expected: 1,
                                actual: 2
                            }
                        ),
                        2 => assert!(matches!(
                            reason,
                            dotty::typer::OverloadRejection::ArgumentNonConformance {
                                argument_index: 1,
                                parameter_index: 1,
                                ..
                            }
                        )),
                        _ => unreachable!(),
                    }
                }
            }
            let at = text.find("pick[").unwrap() as u32;
            assert!(index.call_instantiation_at(USE, at).is_none());
            assert!(index.type_reference_at(USE, at + 5).is_none());
        }
    }
}

#[test]
fn explicit_overload_snapshots_refresh_through_completion_error_and_repair() {
    let provider = "class Ops[R] { def choose[T](value: R, result: T, flag: Boolean, last: Int): T = result; def choose[T](value: R, result: T, flag: Int, last: Int): T = result }";
    for reverse in [false, true] {
        let open = "class Use { def good(): Int = 40; def run(o: Ops[Int]): Boolean = o.choose[Boolean](7,true,\n}";
        let (checked, pending, errors, preparation, _) = analyze(provider, open, reverse);
        assert!(errors.is_empty());
        assert!(!preparation.is_empty());
        let at = open.find("choose[").unwrap();
        let help = pending
            .at(USE, (at + "choose[Boolean](7,true,".len()) as u32)
            .unwrap();
        assert_eq!(help.candidates.len(), 2);
        assert!(checked.call_instantiation_at(USE, at as u32).is_none());
        for tail in ["false,2)", "3,2)"] {
            let closed = open.replace(",\n}", &format!(",{tail}\n}}"));
            let (index, _, errors, preparation, _) = analyze(provider, &closed, reverse);
            assert!(errors.is_empty() && preparation.is_empty());
            let view = index.call_instantiation_at(USE, at as u32).unwrap();
            assert_eq!(view.origin, dotty::core::TypeArgumentOrigin::Explicit);
            assert_eq!(
                view.clauses[0].parameters[2]
                    .ty
                    .as_named()
                    .unwrap()
                    .name
                    .as_ref(),
                if tail.starts_with("false") {
                    "Boolean"
                } else {
                    "Int"
                }
            );
        }
        let bad = open.replace(",\n}", ",(),2)\n}");
        let (index, _, errors, _, _) = analyze(provider, &bad, reverse);
        assert_eq!(errors.len(), 1);
        assert!(index.call_instantiation_at(USE, at as u32).is_none());
        assert!(
            index
                .symbol_info_at(USE, bad.find("good").unwrap() as u32)
                .is_some()
        );
        assert_eq!(help.candidates.len(), 2); // Original owned provisional snapshot remains valid.
    }
}

#[test]
fn a_rejected_monomorphic_child_method_does_not_hide_the_generic_base() {
    let provider = "class Base { def pick[T](x: T): T = x }; class Child extends Base { def pick(x: Int): Int = x }";
    let caller = "class Use { def run(c: Child): Int = c.pick[Int](7) }";
    for reverse in [false, true] {
        let (index, _, errors, preparation, _) = analyze(provider, caller, reverse);
        assert!(errors.is_empty() && preparation.is_empty(), "{errors:?}");
        let call = index
            .call_instantiation_at(USE, caller.find("pick").unwrap() as u32)
            .unwrap();
        let target = index
            .symbol_at(OPS, provider.find("pick").unwrap() as u32)
            .unwrap();
        assert_eq!(call.call.method, target.symbol);
    }
}

#[test]
fn a_generic_override_has_one_canonical_checked_target_and_no_duplicate_provisional_row() {
    let provider = "class Base { def pick[T](x: T, y: Int): T = x }; class Child extends Base { override def pick[T](x: T, y: Int): T = x; def pick[T](x: T, y: Boolean): T = x }";
    for reverse in [false, true] {
        let caller = "class Use { def run(c: Child): Int = c.pick[Int](7,1) }";
        let (index, _, errors, preparation, _) = analyze(provider, caller, reverse);
        assert!(errors.is_empty() && preparation.is_empty(), "{errors:?}");
        let at = caller.find("pick").unwrap();
        let call = index.call_instantiation_at(USE, at as u32).unwrap();
        assert_eq!(
            call.call.target.name.start(),
            provider.match_indices("pick").nth(1).unwrap().0 as u32
        );
        let open = caller.replace("(7,1) }", "(7,\n}");
        let (_, pending, errors, preparation, _) = analyze(provider, &open, reverse);
        assert!(errors.is_empty() && !preparation.is_empty());
        let help = pending.at(USE, (at + "pick[Int](7,".len()) as u32).unwrap();
        assert_eq!(help.candidates.len(), 2);
        assert!(
            help.candidates
                .iter()
                .all(|c| c.target.name.start() > provider.find("class Child").unwrap() as u32)
        );
    }
}
