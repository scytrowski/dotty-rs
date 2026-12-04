//! Retained diagnostic type data through the sole dotty dependency.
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

const MODEL: &str = "package model\nclass Ops { def one(value: 1): 1 = 1; def pick(a: 1, b: Int): Int = 1; def pick(a: 2, b: Boolean): Int = 1 }";
const CALLER: &str = "package model\nclass Use { val badField: 1 = 2; def badArg(o: Ops): Int = { /* 😀 */ o.one(2) }; def badResult(): true = false; def badOverload(o: Ops): Int = o.pick(3,0); def good(o: Ops): Int = o.one(1) }";

fn literal(ty: &dotty::core::SourceType) -> &dotty::SourceLiteral {
    let dotty::SourceTypeKind::Literal(value) = &ty.kind else {
        panic!("{ty:?}")
    };
    value
}

#[test]
fn actual_and_expected_values_outlive_rollback_source_trees_and_error_objects() {
    use dotty::SourceLiteral as L;
    for reverse in [false, true] {
        let (index, _, errors, preparation, _) = analyze(MODEL, CALLER, reverse);
        assert!(preparation.is_empty());
        assert_eq!(errors.len(), 4, "{errors:?}");
        let mut owned = Vec::new();
        let mut candidates_seen = 0;
        for diagnostic in &errors {
            let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
                panic!()
            };
            assert_eq!(report.source(), Some(USE));
            if let Some(types) = report.mismatched_types() {
                assert!(std::ptr::eq(types, report.compared_types().unwrap()));
                // The core and facade expose the identical Rust type.
                let actual: &dotty::SourceType = types.actual.as_ref().unwrap();
                let expected = types.expected.as_ref().unwrap();
                let values = (literal(actual).clone(), literal(expected).clone());
                assert!(matches!(
                    values,
                    (L::Int(2), L::Int(1)) | (L::Boolean(false), L::Boolean(true))
                ));
                let span = report.location().unwrap().span().range();
                assert_eq!(
                    &CALLER[span.start() as usize..span.end() as usize],
                    if values.0 == L::Int(2) { "2" } else { "false" }
                );
                assert!(matches!(
                    report.error(),
                    dotty::typer::TyperError::ApplicationArgumentTypeMismatch { .. }
                        | dotty::typer::TyperError::ExpectedExpressionTypeMismatch { .. }
                ));
                let missing_tree = dotty::SourceDiagnostic::from_typer(report.error(), |_| None);
                assert_eq!(missing_tree.location, None);
                owned.push(types.clone());
            } else {
                let dotty::typer::TyperError::OverloadApplicationNoApplicable {
                    candidates, ..
                } = report.error()
                else {
                    panic!()
                };
                assert_eq!(candidates.len(), 2);
                for ((_, reason), expected) in candidates.iter().zip([1, 2]) {
                    let types = reason.mismatched_types().unwrap();
                    assert!(std::ptr::eq(types, reason.compared_types().unwrap()));
                    assert_eq!(literal(types.actual.as_ref().unwrap()), &L::Int(3));
                    assert_eq!(literal(types.expected.as_ref().unwrap()), &L::Int(expected));
                    owned.push(types.clone());
                    candidates_seen += 1;
                }
            }
        }
        assert_eq!(candidates_seen, 2);
        assert!(
            index
                .call_at(USE, CALLER.find("one(2)").unwrap() as u32)
                .is_none()
        );
        assert!(
            index
                .call_at(USE, CALLER.find("one(1)").unwrap() as u32)
                .is_some()
        );
        drop(errors);
        assert_eq!(owned.len(), 5);
        assert_eq!(literal(owned[0].actual.as_ref().unwrap()), &L::Int(2));
        let repaired = CALLER
            .replace("badField: 1 = 2", "badField: 1 = 1")
            .replace("o.one(2)", "o.one(1)")
            .replace("true = false", "true = true")
            .replace("o.pick(3,0)", "o.pick(1,0)");
        let (_, _, errors, _, _) = analyze(MODEL, &repaired, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(literal(owned[0].actual.as_ref().unwrap()), &L::Int(2));
    }
}

#[test]
fn unsupported_or_over_budget_evidence_remains_typed_and_does_not_erase_the_other_side() {
    use dotty::core::{Constant, Type};
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let literal = store.types.alloc(Type::Constant(Constant::Int(1)));
    let array = store.types.alloc(Type::JavaArray { element: defs.int });
    let wide = store.types.alloc(Type::Applied {
        tycon: defs.object_type,
        args: vec![literal; 255],
    });
    let before = store.checkpoint();
    let partial = dotty::TypeComparisonTypes::capture(&store, array, literal);
    let limited = dotty::TypeComparisonTypes::capture(&store, wide, literal);
    assert_eq!(store.checkpoint(), before);
    drop(store);
    assert_eq!(
        partial.actual,
        Err(dotty::SourceTypeError::Unsupported(array))
    );
    assert_eq!(
        limited.actual,
        Err(dotty::SourceTypeError::LimitExceeded(literal))
    );
    assert_eq!(
        self::literal(partial.expected.as_ref().unwrap()),
        &dotty::SourceLiteral::Int(1)
    );
    assert_eq!(
        self::literal(limited.expected.as_ref().unwrap()),
        &dotty::SourceLiteral::Int(1)
    );
}

#[test]
fn applied_type_evidence_keeps_the_canonical_constructor_and_each_literal_argument() {
    let model = "package model\nclass Box[T]; class Ops { def need(value: Box[1]): Int = 1 }";
    let caller = "package model\nclass Use { def run(o: Ops, b: Box[2]): Int = o.need(b) }";
    for reverse in [false, true] {
        let (index, _, errors, _, _) = analyze(model, caller, reverse);
        let [diagnostic] = errors.as_slice() else {
            panic!("{errors:?}")
        };
        let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
            panic!()
        };
        let types = report.mismatched_types().unwrap();
        let canonical = index
            .symbol_at(OPS, model.find("Box[").unwrap() as u32)
            .unwrap()
            .symbol;
        for (view, value) in [(&types.actual, 2), (&types.expected, 1)] {
            let dotty::SourceTypeKind::Applied {
                constructor,
                arguments,
            } = &view.as_ref().unwrap().kind
            else {
                panic!()
            };
            assert_eq!(constructor.as_named().unwrap().symbol, canonical);
            assert_eq!(literal(&arguments[0]), &dotty::SourceLiteral::Int(value));
        }
    }
}

#[derive(Clone, Copy)]
enum ComparedLeaf {
    Named(&'static str),
    Int(i32),
}

fn assert_leaf(view: &Result<dotty::SourceType, dotty::SourceTypeError>, expected: ComparedLeaf) {
    let view = view.as_ref().unwrap();
    match expected {
        ComparedLeaf::Named(name) => assert_eq!(view.as_named().unwrap().name.as_ref(), name),
        ComparedLeaf::Int(value) => assert_eq!(literal(view), &dotty::SourceLiteral::Int(value)),
    }
}

#[test]
fn specialized_errors_keep_owned_types_exact_sites_and_independent_calls_through_repair() {
    use ComparedLeaf::{Int, Named};
    let model = "package model\nclass Ops { def value(): Int = 7 }";
    for (body, result, repair, code, actual, expected) in [
        (
            "if «1» then 1 else 0",
            "Int",
            "if flag then 1 else 0",
            "typer.if_condition_type_mismatch",
            Named("Int"),
            Named("Boolean"),
        ),
        (
            "while «1» do ()",
            "Unit",
            "while false do ()",
            "typer.while_condition_type_mismatch",
            Named("Int"),
            Named("Boolean"),
        ),
        (
            "return «false»",
            "Int",
            "return 7",
            "typer.return_expression_type_mismatch",
            Named("Boolean"),
            Named("Int"),
        ),
        (
            "«return»",
            "Int",
            "return 7",
            "typer.return_expression_type_mismatch",
            Named("Unit"),
            Named("Int"),
        ),
        (
            "return «2»",
            "1",
            "return 1",
            "typer.return_expression_type_mismatch",
            Int(2),
            Int(1),
        ),
        (
            "{ val n: 1 = «2»; 7 }",
            "Int",
            "{ val n: 1 = 1; 7 }",
            "typer.local_value_type_mismatch",
            Int(2),
            Int(1),
        ),
        (
            "{ var n: Int = «false»; 7 }",
            "Int",
            "{ var n: Int = 1; 7 }",
            "typer.local_value_type_mismatch",
            Named("Boolean"),
            Named("Int"),
        ),
        (
            "{ var n: 1 = 1; n = «2»; 7 }",
            "Int",
            "{ var n: 1 = 1; n = 1; 7 }",
            "typer.expected_expression_type_mismatch",
            Int(2),
            Int(1),
        ),
    ] {
        let caller = |body: &str| {
            format!(
                "package model\nclass Use {{ def bad(o: Ops, flag: Boolean): {result} = {{ /* 😀 */ {body} }}; def good(o: Ops): Int = o.value() }}"
            )
        };
        let marked = caller(body);
        let (before, tail) = marked.split_once('«').unwrap();
        let (selected, after) = tail.split_once('»').unwrap();
        let text = format!("{before}{selected}{after}");
        for reverse in [false, true] {
            let (index, _, errors, preparation, _) = analyze(model, &text, reverse);
            assert!(preparation.is_empty());
            let [diagnostic] = errors.as_slice() else {
                panic!("{errors:?}")
            };
            assert_eq!(diagnostic.phase, dotty::SemanticPhase::ClassBody);
            let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
                panic!()
            };
            assert_eq!(report.code(), Some(code));
            assert_eq!(report.source(), Some(USE));
            assert_eq!(
                report.class(),
                Some(
                    index
                        .symbol_at(USE, text.find("Use").unwrap() as u32)
                        .unwrap()
                        .symbol
                )
            );
            assert_eq!(
                report.member(),
                Some(
                    index
                        .symbol_at(USE, text.find("bad(").unwrap() as u32)
                        .unwrap()
                        .symbol
                )
            );
            let location = report.location().unwrap();
            assert_eq!(location.source(), USE);
            let span = location.span().range();
            assert_eq!(
                (span.start() as usize, span.end() as usize),
                (before.len(), before.len() + selected.len())
            );
            let owned = report.mismatched_types().unwrap().clone();
            assert_leaf(&owned.actual, actual);
            assert_leaf(&owned.expected, expected);
            let unlocated = dotty::SourceDiagnostic::from_typer(report.error(), |_| None);
            assert_eq!(unlocated.code, Some(code));
            assert_eq!(unlocated.location, None);
            assert!(
                index
                    .call_at(USE, text.find("o.value()").unwrap() as u32 + 2)
                    .is_some()
            );
            if let Some(local) = text.find("n:") {
                assert!(
                    index.symbol_at(USE, local as u32).is_none(),
                    "failed body publishes no checked local"
                );
            }
            drop(errors);
            assert_leaf(&owned.actual, actual);
            assert_leaf(&owned.expected, expected);
            let repaired = caller(repair);
            let (fixed, _, errors, preparation, _) = analyze(model, &repaired, reverse);
            assert!(
                preparation.is_empty() && errors.is_empty(),
                "{preparation:?}, {errors:?}"
            );
            assert!(
                fixed
                    .call_at(USE, repaired.find("o.value()").unwrap() as u32 + 2)
                    .is_some()
            );
            assert_leaf(&owned.actual, actual);
            assert_leaf(&owned.expected, expected);
        }
    }
}

#[test]
fn local_applied_comparison_keeps_canonical_provider_identity_and_survives_annotation_repair() {
    let model = "package model\nclass Box[T]; class Ops { def value(): Int = 7 }";
    let caller = "package model\nclass Use { def bad(b: Box[2]): Int = { val n: Box[1] = b; 7 }; def good(o: Ops): Int = o.value() }";
    for reverse in [false, true] {
        let (index, _, errors, preparation, _) = analyze(model, caller, reverse);
        assert!(preparation.is_empty());
        let [diagnostic] = errors.as_slice() else {
            panic!("{errors:?}")
        };
        let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
            panic!()
        };
        assert_eq!(report.code(), Some("typer.local_value_type_mismatch"));
        let owned = report.mismatched_types().unwrap().clone();
        let canonical = index
            .symbol_at(OPS, model.find("Box[").unwrap() as u32)
            .unwrap()
            .symbol;
        drop(errors);
        for (view, value) in [(&owned.actual, 2), (&owned.expected, 1)] {
            let dotty::SourceTypeKind::Applied {
                constructor,
                arguments,
            } = &view.as_ref().unwrap().kind
            else {
                panic!()
            };
            assert_eq!(constructor.as_named().unwrap().symbol, canonical);
            assert_eq!(arguments.len(), 1);
            assert_eq!(literal(&arguments[0]), &dotty::SourceLiteral::Int(value));
        }
        let repaired = caller.replace("b: Box[2]", "b: Box[1]");
        let (_, _, errors, preparation, _) = analyze(model, &repaired, reverse);
        assert!(
            preparation.is_empty() && errors.is_empty(),
            "{preparation:?}, {errors:?}"
        );
        let dotty::SourceTypeKind::Applied { arguments, .. } = &owned.actual.unwrap().kind else {
            panic!()
        };
        assert_eq!(literal(&arguments[0]), &dotty::SourceLiteral::Int(2));
    }
}

fn relation_cause(error: &dotty::typer::TyperError) -> &dotty::typer::TypeRelationError {
    use dotty::typer::TyperError as E;
    match error {
        E::ApplicationArgumentConformanceUnsupported { error, .. }
        | E::ExpectedExpressionConformanceUnsupported { error, .. }
        | E::IfConditionConformanceUnsupported { error, .. }
        | E::WhileConditionConformanceUnsupported { error, .. }
        | E::ReturnExpressionConformanceUnsupported { error, .. }
        | E::LocalValueConformanceUnsupported { error, .. } => error,
        _ => panic!("{error:?}"),
    }
}

#[test]
fn indecisive_comparisons_keep_canonical_bindings_and_change_to_mismatch_or_success_after_edit() {
    let model = "package model\nclass Ops { def only(value: Int): Int = value; def choose(left: Int, right: Boolean): Int = left; def later(flag: Boolean)(value: Int): Int = value; def value(): Int = 7 }";
    for (body, result, code, wrong, repair) in [
        (
            "«value»",
            "Int",
            "typer.expected_expression_conformance_unsupported",
            "Boolean",
            "Int",
        ),
        (
            "o.only(«value»)",
            "Int",
            "typer.application_argument_conformance_unsupported",
            "Boolean",
            "Int",
        ),
        (
            "o.choose(right = true, left = «value»)",
            "Int",
            "typer.application_argument_conformance_unsupported",
            "Boolean",
            "Int",
        ),
        (
            "o.later(true)(«value»)",
            "Int",
            "typer.application_argument_conformance_unsupported",
            "Boolean",
            "Int",
        ),
        (
            "if «value» then 1 else 0",
            "Int",
            "typer.if_condition_conformance_unsupported",
            "Int",
            "Boolean",
        ),
        (
            "while «value» do ()",
            "Unit",
            "typer.while_condition_conformance_unsupported",
            "Int",
            "Boolean",
        ),
        (
            "return «value»",
            "Int",
            "typer.return_expression_conformance_unsupported",
            "Boolean",
            "Int",
        ),
        (
            "«return»",
            "T",
            "typer.return_expression_conformance_unsupported",
            "Int",
            "Unit",
        ),
        (
            "{ val n: Int = «value»; 7 }",
            "Int",
            "typer.local_value_conformance_unsupported",
            "Boolean",
            "Int",
        ),
        (
            "{ var n: Int = «value»; 7 }",
            "Int",
            "typer.local_value_conformance_unsupported",
            "Boolean",
            "Int",
        ),
    ] {
        let source = |body: &str, parameter: &str, result: &str| {
            format!(
                "package model\nclass Use {{ def bad[T](o: Ops, value: {parameter}): {result} = /* 😀 */ {body}; def good(o: Ops): Int = o.value() }}"
            )
        };
        let marked = source(body, "T", result);
        let (before, tail) = marked.split_once('«').unwrap();
        let (selected, after) = tail.split_once('»').unwrap();
        let text = format!("{before}{selected}{after}");
        let body = body.replace(['«', '»'], "");
        for reverse in [false, true] {
            let (index, _, errors, preparation, _) = analyze(model, &text, reverse);
            assert!(preparation.is_empty());
            let [diagnostic] = errors.as_slice() else {
                panic!("{errors:?}")
            };
            let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
                panic!()
            };
            assert_eq!(report.code(), Some(code));
            assert_eq!(report.source(), Some(USE));
            assert_eq!(diagnostic.phase, dotty::SemanticPhase::ClassBody);
            assert_eq!(
                report.class(),
                Some(
                    index
                        .symbol_at(USE, text.find("Use").unwrap() as u32)
                        .unwrap()
                        .symbol
                )
            );
            assert_eq!(
                report.member(),
                Some(
                    index
                        .symbol_at(USE, text.find("bad[").unwrap() as u32)
                        .unwrap()
                        .symbol
                )
            );
            assert!(report.mismatched_types().is_none());
            let cause = relation_cause(report.error());
            let owned: dotty::TypeComparisonTypes = report.compared_types().unwrap().clone();
            let legacy: &dotty::TypeMismatchTypes = &owned;
            assert!(std::ptr::eq(legacy, &owned));
            let subject = if result == "T" {
                &owned.expected
            } else {
                &owned.actual
            };
            let (_, info) = index
                .symbol_info_at(USE, text.find("bad[").unwrap() as u32)
                .unwrap();
            let dotty::SourceSymbolSignature::Method {
                type_parameters, ..
            } = &info.signature
            else {
                panic!()
            };
            assert_eq!(type_parameters.len(), 1);
            match &subject.as_ref().unwrap().kind {
                dotty::SourceTypeKind::TypeParameter { symbol, name } => {
                    let dotty::typer::TypeRelationError::NonClassLikeSymbol {
                        symbol: observed,
                        kind: dotty::core::SymbolKind::TypeParameter,
                    } = cause
                    else {
                        panic!("{cause:?}")
                    };
                    assert_eq!(symbol, observed);
                    assert_eq!(name.as_ref(), "T");
                }
                dotty::SourceTypeKind::Parameter {
                    binder,
                    index,
                    name,
                } => {
                    assert_eq!(*binder, type_parameters[0].binder);
                    assert_eq!(*index, 0);
                    assert_eq!(name.as_ref(), "T");
                }
                _ => panic!("{subject:?}"),
            }
            let span = report.location().unwrap().span().range();
            assert_eq!(
                (span.start() as usize, span.end() as usize),
                (before.len(), before.len() + selected.len())
            );
            let unlocated = dotty::SourceDiagnostic::from_typer(report.error(), |_| None);
            assert_eq!(unlocated.code, Some(code));
            assert_eq!(unlocated.location, None);
            assert!(
                index
                    .call_at(USE, text.find("o.value()").unwrap() as u32 + 2)
                    .is_some()
            );
            if let Some(local) = text.find("n:") {
                assert!(index.symbol_at(USE, local as u32).is_none());
            }
            if body.contains("choose(") {
                assert!(matches!(
                    report.error(),
                    dotty::typer::TyperError::ApplicationArgumentConformanceUnsupported {
                        argument_index: 1,
                        argument_tree: Some(_),
                        ..
                    }
                ));
            }
            drop(errors);
            assert!(owned.actual.is_ok() && owned.expected.is_ok());
            let changed = if result == "T" {
                source(&body, "T", wrong)
            } else {
                source(&body, wrong, result)
            };
            let (_, _, mismatches, preparation, _) = analyze(model, &changed, reverse);
            assert!(preparation.is_empty());
            let [diagnostic] = mismatches.as_slice() else {
                panic!("{mismatches:?}")
            };
            let dotty::SemanticIssue::Typing(mismatch) = &diagnostic.issue else {
                panic!()
            };
            assert_eq!(
                mismatch.code(),
                Some(
                    code.replace("_conformance_unsupported", "_type_mismatch")
                        .as_str()
                )
            );
            assert!(mismatch.mismatched_types().is_some());
            assert!(std::ptr::eq(
                mismatch.mismatched_types().unwrap(),
                mismatch.compared_types().unwrap()
            ));
            let repaired = if result == "T" {
                source(&body, "T", repair)
            } else {
                source(&body, repair, result)
            };
            let (_, _, fixed, preparation, _) = analyze(model, &repaired, reverse);
            assert!(
                preparation.is_empty() && fixed.is_empty(),
                "{preparation:?}, {fixed:?}"
            );
            assert!(owned.actual.is_ok() && owned.expected.is_ok());
        }
    }
}
