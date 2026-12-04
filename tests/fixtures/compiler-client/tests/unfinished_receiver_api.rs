//! The facade is the sole dependency for provisional and checked call queries.
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
use dotty::{
    CheckedClassBodies, ClassHeaderBindings, ClassHeaderPhase, IncompleteCallIndex,
    MemberSignaturePhase, NamedClassSources, ResolvedMemberIndex, SemanticDiagnostic, parse_source,
};

const OPS: SourceId = SourceId::from_index(7);
const USE: SourceId = SourceId::from_index(2);
const PROVIDER: &str = "class Box[T] { def keep(x: T, y: Int): T = x; def choose[U](x: T, y: U)(z: Int)(using n: Int): T = x; def bounded[U <: T](x: U, y: T): T = y; def pick(a: T, b: Int, n: Int, tail: Boolean): T = a; def pick(a: T, b: Int, flag: Boolean, tail: Int): T = a; def shadow[T](x: T, y: Int): T = x }; class Leaf extends Box[Int]";
const GOOD: &str = "def good(b: Box[Int]): Int = b.keep(7,1)";

type Analysis = (
    ResolvedMemberIndex,
    IncompleteCallIndex,
    Vec<SemanticDiagnostic>,
    Vec<dotty::PreparationDiagnostic>,
    String,
);
fn analyze(expression: &str, receiver: &str, reverse: bool) -> Analysis {
    analyze_controlled(
        expression,
        receiver,
        reverse,
        &dotty::CancellationToken::new(),
        std::sync::Arc::new(dotty::CancellationToken::new()),
    )
    .unwrap()
}
fn analyze_controlled(
    expression: &str,
    receiver: &str,
    reverse: bool,
    checked_control: &dyn dotty::AnalysisControl,
    pending_control: std::sync::Arc<dyn dotty::AnalysisControl>,
) -> Result<Analysis, dotty::AnalysisCancelled> {
    let caller = format!("class Use {{ {GOOD}; def run(b: {receiver}): Any = {expression}\n}}");
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let mut files = [
        (OPS, "Box.scala", PROVIDER),
        (USE, "Use.scala", caller.as_str()),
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
    assert!(signatures.failures.is_empty() && signatures.blockages.is_empty());
    let mut bodies = CheckedClassBodies::default();
    let mut diagnostics = Vec::new();
    for class in headers.ready {
        let (body, report) = work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
        diagnostics.extend(report.into_semantic_diagnostics(&sources));
        bodies.record(body).unwrap();
    }
    let checked = ResolvedMemberIndex::build_with_headers_controlled(
        &sources,
        &bodies,
        &bindings,
        &arena,
        &store,
        checked_control,
    )?;
    let pending = IncompleteCallIndex::from_named_sources_controlled(
        &sources,
        store,
        defs,
        packages,
        pending_control,
    )?;
    Ok((checked, pending, diagnostics, preparation, caller))
}
fn cursor(text: &str, expression: &str) -> u32 {
    (text.rfind(expression).unwrap() + expression.len()) as u32
}
fn named(ty: &dotty::SourceType) -> &str {
    &ty.as_named().unwrap().name
}
fn missing_argument(preparation: &[dotty::PreparationDiagnostic]) {
    assert!(preparation.iter().any(|d|matches!(d,dotty::PreparationDiagnostic::Syntax(dotty::SyntaxDiagnostic::Parser(p)) if matches!(p.issue(),dotty::parser::ParseIssue::Expression(dotty::parser::ExpressionIssue::MissingArgument {..})))));
}

#[test]
fn a_provisional_receiver_keeps_canonical_declarations_and_agrees_with_a_closed_revision() {
    for reverse in [false, true] {
        for (receiver, argument, result) in [
            ("Box[Int]", "7", "Int"),
            ("Box[Boolean]", "true", "Boolean"),
            ("Leaf", "7", "Int"),
        ] {
            let expression = format!("b.keep({argument},");
            let (checked, pending, diagnostics, preparation, text) =
                analyze(&expression, receiver, reverse);
            assert!(diagnostics.is_empty());
            missing_argument(&preparation);
            let at = cursor(&text, &expression);
            let help = pending.at(USE, at).unwrap();
            let [candidate] = &*help.candidates else {
                panic!()
            };
            assert_eq!(candidate.active_parameter, Some(1));
            assert_eq!(named(&candidate.parameters[0].ty), result);
            assert_eq!(named(&candidate.result), result);
            assert_eq!(candidate.ty, candidate.receiver_ty);
            assert_ne!(candidate.receiver_ty, candidate.declaration_ty);
            let (site, declaration) = checked
                .symbol_info_at(OPS, PROVIDER.find("keep").unwrap() as u32)
                .unwrap();
            assert_eq!(
                candidate.method, site.symbol,
                "both indices share the same named revision"
            );
            assert_eq!(candidate.target, site.target);
            let dotty::SourceSymbolSignature::Method {
                ty,
                result: original,
                ..
            } = &declaration.signature
            else {
                panic!()
            };
            assert_eq!(candidate.declaration_ty, *ty);
            assert!(matches!(
                original.kind,
                dotty::SourceTypeKind::TypeParameter { .. }
            ));
            let use_at = text.rfind("keep(").unwrap() as u32;
            assert!(checked.symbol_at(USE, use_at).is_none());
            assert!(checked.call_signature_at(USE, at).is_none());
            assert_eq!(
                named(
                    checked
                        .call_signature_at(USE, text.find("keep(7,1)").unwrap() as u32 + 5)
                        .unwrap()
                        .result
                ),
                "Int"
            );
            let complete = format!("{expression}1)");
            let (new, _, diagnostics, preparation, new_text) =
                analyze(&complete, receiver, reverse);
            assert!(diagnostics.is_empty() && preparation.is_empty());
            let closed = new
                .call_signature_at(USE, new_text.rfind("keep(").unwrap() as u32 + 5)
                .unwrap();
            assert_eq!(named(closed.result), named(&candidate.result));
            assert_eq!(
                closed
                    .parameters
                    .iter()
                    .map(|p| named(&p.ty))
                    .collect::<Vec<_>>(),
                candidate
                    .parameters
                    .iter()
                    .map(|p| named(&p.ty))
                    .collect::<Vec<_>>()
            );
            assert_eq!(closed.call.target, candidate.target);
        }
    }
}

#[test]
fn overloads_and_method_instantiations_remain_typed_after_the_session_is_released() {
    for reverse in [false, true] {
        let expression = "b.pick(7,1,true,";
        let (_, pending, diagnostics, _, text) = analyze(expression, "Box[Int]", reverse);
        assert!(diagnostics.is_empty());
        let help = pending.at(USE, cursor(&text, expression)).unwrap();
        let candidate = &help.candidates[0];
        assert_eq!(help.candidates.len(), 1);
        assert_eq!(
            candidate.target.name.start(),
            PROVIDER.rfind("pick").unwrap() as u32
        );
        assert_eq!(candidate.active_parameter, Some(3));
        assert_eq!(named(&candidate.parameters[0].ty), "Int");
        let before = text.rfind("true,").unwrap() as u32;
        assert_eq!(pending.at(USE, before).unwrap().candidates.len(), 2);
        for (expression, clause, argument, origin) in [
            (
                "b.choose[Boolean](",
                0,
                "Boolean",
                dotty::core::TypeArgumentOrigin::Explicit,
            ),
            (
                "b.choose(7,true)(",
                1,
                "Boolean",
                dotty::core::TypeArgumentOrigin::Inferred,
            ),
            (
                "b.choose[Boolean](7,true)(1)(using ",
                2,
                "Boolean",
                dotty::core::TypeArgumentOrigin::Explicit,
            ),
        ] {
            let (_, pending, diagnostics, _, text) = analyze(expression, "Box[Int]", reverse);
            assert!(diagnostics.is_empty());
            let help = pending.at(USE, cursor(&text, expression)).unwrap();
            let candidate = &help.candidates[0];
            assert_eq!(candidate.active_clause, clause);
            assert_eq!(candidate.type_argument_origin, Some(origin));
            assert_eq!(named(&candidate.type_arguments[0]), argument);
            assert_eq!(named(&candidate.clauses[0].parameters[0].ty), "Int");
            assert_eq!(named(&candidate.clauses[0].parameters[1].ty), argument);
            assert_eq!(named(&candidate.result), "Int");
            assert_ne!(candidate.receiver_ty, candidate.declaration_ty);
            assert_ne!(candidate.ty, candidate.receiver_ty);
            if clause > 0 {
                let earlier = text.rfind(expression).unwrap() + expression.find('(').unwrap() + 1;
                assert!(std::ptr::eq(
                    candidate.signature,
                    pending.at(USE, earlier as u32).unwrap().candidates[0].signature
                ));
            }
        }
    }
}

#[test]
fn invalid_or_unknown_prefixes_do_not_publish_a_provisional_or_checked_call() {
    for reverse in [false, true] {
        for expression in [
            "b.keep(false,",
            "b.choose(",
            "b.choose(7,true)(false)(using ",
            "b.bounded[Boolean](",
        ] {
            let (checked, pending, diagnostics, preparation, text) =
                analyze(expression, "Box[Int]", reverse);
            assert!(diagnostics.is_empty());
            missing_argument(&preparation);
            assert!(
                pending.at(USE, cursor(&text, expression)).is_none(),
                "{expression}"
            );
            let method = text.rfind("b.").unwrap() as u32 + 2;
            assert!(checked.symbol_at(USE, method).is_none());
            assert_eq!(
                named(
                    checked
                        .call_signature_at(USE, text.find("keep(7,1)").unwrap() as u32 + 5)
                        .unwrap()
                        .result
                ),
                "Int"
            );
        }
    }
}

#[test]
fn closing_an_invalid_call_preserves_the_original_typed_error_and_exact_location() {
    for reverse in [false, true] {
        for (expression, repair, token) in [
            ("b.keep(false,1)", "b.keep(7,1)", "false"),
            (
                "b.bounded[Boolean](false,7)",
                "b.bounded[Int](7,7)",
                "Boolean",
            ),
        ] {
            let (checked, _, diagnostics, preparation, text) =
                analyze(expression, "Box[Int]", reverse);
            assert!(preparation.is_empty());
            let [diagnostic] = &*diagnostics else {
                panic!("{diagnostics:?}")
            };
            let dotty::SemanticIssue::Typing(report) = &diagnostic.issue else {
                panic!()
            };
            let int = checked
                .call_signature_at(USE, text.find("keep(7,1)").unwrap() as u32 + 5)
                .unwrap()
                .result
                .ty;
            match report.error() {
                dotty::typer::TyperError::ApplicationArgumentTypeMismatch {
                    argument_index: 0,
                    expected,
                    ..
                } => assert_eq!(*expected, int),
                dotty::typer::TyperError::ExplicitTypeArgumentBoundViolation {
                    parameter_index: 0,
                    bound,
                    side: dotty::typer::TypeArgumentBoundSide::Upper,
                    ..
                } => assert_eq!(*bound, int),
                error => panic!("{error:?}"),
            }
            let span = diagnostic.location().unwrap();
            assert_eq!(span.source(), USE);
            let range = span.span().range();
            assert_eq!(&text[range.start() as usize..range.end() as usize], token);
            let (_, _, diagnostics, preparation, _) = analyze(repair, "Box[Int]", reverse);
            assert!(diagnostics.is_empty() && preparation.is_empty());
        }
    }
}

struct Budget {
    calls: std::sync::atomic::AtomicUsize,
    allowed: usize,
}
impl Budget {
    fn new(allowed: usize) -> Self {
        Self {
            calls: std::sync::atomic::AtomicUsize::new(0),
            allowed,
        }
    }
    fn calls(&self) -> usize {
        self.calls.load(std::sync::atomic::Ordering::Relaxed)
    }
}
impl dotty::AnalysisControl for Budget {
    fn check(&self) -> Result<(), dotty::AnalysisCancelled> {
        if self
            .calls
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            < self.allowed
        {
            Ok(())
        } else {
            Err(dotty::AnalysisCancelled)
        }
    }
}

#[test]
fn cancelled_index_builds_retry_with_owned_signatures_and_surviving_checked_views() {
    use std::sync::Arc;
    for reverse in [false, true] {
        let checked = Budget::new(usize::MAX);
        let pending = Arc::new(Budget::new(usize::MAX));
        let (previous, previous_help, errors, _, text) = analyze_controlled(
            "b.pick(7,1,",
            "Box[Int]",
            reverse,
            &checked,
            pending.clone(),
        )
        .unwrap();
        assert!(errors.is_empty());
        let at = cursor(&text, "b.pick(7,1,");
        let view = previous_help.at(USE, at).unwrap();
        assert_eq!(view.candidates.len(), 2);
        assert!(
            view.candidates
                .iter()
                .all(|c| c.parameters.len() == 4 && named(&c.result) == "Int")
        );
        let good = text.find("keep(7,1)").unwrap() as u32;
        let previous_symbol = previous.symbol_at(USE, good).unwrap();
        for checked_phase in [true, false] {
            let count = if checked_phase {
                checked.calls()
            } else {
                pending.calls()
            };
            assert!(count > 5);
            for allowed in [0, count / 2, count - 1] {
                let left = Budget::new(if checked_phase { allowed } else { usize::MAX });
                let right = Arc::new(Budget::new(if checked_phase {
                    usize::MAX
                } else {
                    allowed
                }));
                assert!(matches!(
                    analyze_controlled("b.pick(7,1,", "Box[Int]", reverse, &left, right),
                    Err(dotty::AnalysisCancelled)
                ));
                assert_eq!(previous.symbol_at(USE, good).unwrap(), previous_symbol);
                assert_eq!(previous_help.at(USE, at).unwrap().candidates.len(), 2);
            }
        }
        // New revision: the third operand selects the Boolean-third overload,
        // while a receiver edit changes its concrete result type.
        let (next, help, errors, _, text) =
            analyze("b.pick(true,1,false,", "Box[Boolean]", reverse);
        assert!(errors.is_empty());
        let candidates = help.at(USE, cursor(&text, "b.pick(true,1,false,")).unwrap();
        let [candidate] = candidates.candidates.as_slice() else {
            panic!()
        };
        assert_eq!(candidate.active_parameter, Some(3));
        assert_eq!(named(&candidate.result), "Boolean");
        assert_eq!(named(&candidate.parameters[2].ty), "Boolean");
        assert_eq!(named(&candidate.parameters[3].ty), "Int");
        assert_eq!(candidate.target.source, OPS);
        assert!(
            next.symbol_at(USE, text.rfind("pick").unwrap() as u32)
                .is_none()
        );
        assert_eq!(previous.symbol_at(USE, good).unwrap(), previous_symbol);
        assert_eq!(
            named(&previous_help.at(USE, at).unwrap().candidates[0].result),
            "Int"
        );
    }
}
