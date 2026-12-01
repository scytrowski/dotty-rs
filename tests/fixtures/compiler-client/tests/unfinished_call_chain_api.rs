//! The facade is the sole dependency for provisional and checked call queries.
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
use dotty::{
    CheckedClassBodies, ClassHeaderBindings, ClassHeaderPhase, IncompleteCallIndex,
    MemberSignaturePhase, NamedClassSources, ResolvedMemberIndex, SemanticDiagnostic, parse_source,
};

const OPS: SourceId = SourceId::from_index(7);
const USE: SourceId = SourceId::from_index(2);
const METHODS: &str = "class Ops { def add(a: Int)(b: Int, c: Int)(using d: Int): Int = a + b + c + d; def add(a: Boolean)(b: Int, c: Int)(using d: Int): Int = b + c + d; def empty()()(x: Int): Int = x; def value(n: Int): Int = n; def keep[T](a: T)(b: T)(using c: Int): T = a; def pick(a: Int, b: Boolean, n: Int, tail: Boolean)(last: Int): Int = last; def pick(a: Int, b: Boolean, flag: Boolean, tail: Int)(last: Int): Int = last }";

fn analyze(
    expression: &str,
    reverse: bool,
) -> (
    ResolvedMemberIndex,
    IncompleteCallIndex,
    Vec<SemanticDiagnostic>,
    String,
) {
    let caller = format!("class Use {{ def run(o: Ops): Any = {expression}\n}}");
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let mut units = Vec::new();
    let mut unfinished = Vec::new();
    let mut files = [(OPS, "Ops.scala", METHODS), (USE, "Use.scala", &caller)];
    if reverse {
        files.reverse();
    }
    for (source, filename, text) in files {
        let parsed = parse_source(source, text, Default::default())
            .unwrap()
            .bind(&mut store.names);
        if parsed.diagnostics.is_empty() {
            units.push(
                parsed
                    .name(filename, &mut store, &mut packages)
                    .unwrap()
                    .into_classes(&store)
                    .unwrap(),
            );
        } else {
            assert_eq!(source, USE);
            assert!(
                parsed
                    .diagnostics
                    .iter()
                    .any(|d| matches!(d, dotty::SyntaxDiagnostic::Parser(p) if matches!(p.issue(), dotty::parser::ParseIssue::Expression(dotty::parser::ExpressionIssue::MissingArgument { .. }))))
            );
            unfinished.push((filename, parsed));
        }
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
    assert!(headers.failures.is_empty() && headers.blockages.is_empty());
    let selection = sources
        .member_signatures(headers.ready.iter().copied(), &store)
        .unwrap();
    let mut phase = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    phase.complete_all(NoResolver);
    let (signatures, work) = phase.finish_with_body_work();
    assert!(signatures.failures.is_empty() && signatures.blockages.is_empty());
    let mut bodies = CheckedClassBodies::default();
    let mut diagnostics = Vec::new();
    for class in headers.ready {
        let (body, report) = work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
        diagnostics.extend(report.into_semantic_diagnostics(&sources));
        bodies.record(body).unwrap();
    }
    let checked =
        ResolvedMemberIndex::build_with_headers(&sources, &bodies, &bindings, &arena, &store);
    let pending = IncompleteCallIndex::build(&sources, unfinished, store, defs, packages);
    (checked, pending, diagnostics, caller)
}

#[test]
fn a_completed_prefix_selects_all_later_lists_without_committing_the_missing_call() {
    for reverse in [false, true] {
        for (expression, clause, parameter, first_type) in [
            ("o.add(1)(", 1, Some(0), "Int"),
            ("o.add(true)(2, ", 1, Some(1), "Boolean"),
            ("o.add(1)(2,3)(using ", 2, Some(0), "Int"),
        ] {
            let (checked, pending, diagnostics, text) = analyze(expression, reverse);
            assert!(diagnostics.is_empty());
            let cursor = (text.find(expression).unwrap() + expression.len()) as u32;
            assert!(checked.call_signature_at(USE, cursor).is_none());
            assert!(
                checked
                    .symbol_at(USE, text.find("add").unwrap() as u32)
                    .is_none()
            );
            let help = pending.at(USE, cursor).unwrap();
            let [candidate] = help.candidates.as_slice() else {
                panic!()
            };
            assert_eq!(
                (candidate.active_clause, candidate.active_parameter),
                (clause, parameter)
            );
            assert_eq!(candidate.target.source, OPS);
            assert_eq!(
                &*candidate.clauses[0].parameters[0]
                    .ty
                    .as_named()
                    .unwrap()
                    .name,
                first_type
            );
            assert_eq!(
                candidate
                    .clauses
                    .iter()
                    .map(|c| c.parameters.len())
                    .collect::<Vec<_>>(),
                [1, 2, 1]
            );
            let first = text.find(expression).unwrap() + expression.find('(').unwrap() + 1;
            let earlier = pending.at(USE, first as u32).unwrap();
            assert!(std::ptr::eq(
                candidate.signature,
                earlier.candidates[0].signature
            ));
            assert_eq!(earlier.candidates[0].active_clause, 0);
        }
        let (_, pending, _, text) = analyze("o.add(o.value(7))(2, ", reverse);
        let inner = pending.at(USE, text.find("7)").unwrap() as u32).unwrap();
        assert_eq!(
            (
                &*inner.candidates[0].name,
                inner.candidates[0].active_parameter
            ),
            ("value", Some(0))
        );
        for (expression, expected) in [("o.empty()(", None), ("o.empty()()(", Some(0))] {
            let (_, pending, _, text) = analyze(expression, reverse);
            let cursor = text.find('\n').unwrap() as u32;
            assert_eq!(
                pending.at(USE, cursor).unwrap().candidates[0].active_parameter,
                expected
            );
        }
        for (expression, third) in [
            ("o.pick(1,true,2,false)(", "n"),
            ("o.pick(1,true,false,2)(", "flag"),
        ] {
            let (_, pending, _, text) = analyze(expression, reverse);
            let help = pending.at(USE, text.find('\n').unwrap() as u32).unwrap();
            assert_eq!(help.candidates.len(), 1);
            assert_eq!(help.candidates[0].active_clause, 1);
            assert_eq!(help.candidates[0].clauses[0].parameters.len(), 4);
            assert_eq!(&*help.candidates[0].clauses[0].parameters[2].name, third);
        }
    }
}

#[test]
fn closing_a_generic_call_preserves_the_predicted_signature_in_a_fresh_revision() {
    use dotty::core::TypeArgumentOrigin::{Explicit, Inferred};
    for reverse in [false, true] {
        for (prefix, closed, origin, argument) in [
            (
                "o.keep[Int](",
                "o.keep[Int](7)(8)(using 4)",
                Explicit,
                "Int",
            ),
            ("o.keep(7)(", "o.keep(7)(8)(using 4)", Inferred, "Int"),
            (
                "o.keep(true)(",
                "o.keep(true)(false)(using 4)",
                Inferred,
                "Boolean",
            ),
        ] {
            let (_, pending, _, text) = analyze(prefix, reverse);
            let predicted = pending.at(USE, text.find('\n').unwrap() as u32).unwrap();
            let predicted = &predicted.candidates[0];
            assert_eq!(predicted.type_argument_origin, Some(origin));
            assert_eq!(
                &*predicted.type_arguments[0].as_named().unwrap().name,
                argument
            );
            let (checked, pending, diagnostics, text) = analyze(closed, reverse);
            assert!(diagnostics.is_empty(), "{diagnostics:?}");
            let cursor = text.find("using 4").unwrap() as u32 + 6;
            assert!(pending.at(USE, cursor).is_none());
            let actual = checked.call_signature_at(USE, cursor).unwrap();
            assert_eq!(actual.call.target, predicted.target);
            assert_eq!(actual.active_clause, 2);
            assert_eq!(actual.active_parameter, Some(0));
            let concrete = actual.instantiation.unwrap();
            assert_eq!(concrete.origin, origin);
            // Session IDs cannot be compared across these fresh analyses.
            assert_eq!(actual.clauses.len(), predicted.clauses.len());
            for (a, b) in actual.clauses.iter().zip(&predicted.clauses) {
                assert_eq!(a.kind, b.kind);
                assert_eq!(a.parameters.len(), b.parameters.len());
                for (a, b) in a.parameters.iter().zip(&b.parameters) {
                    assert_eq!(a.name, b.name);
                    assert_eq!(a.ty.as_named().unwrap().name, b.ty.as_named().unwrap().name);
                }
            }
            assert_eq!(
                actual.result.as_named().unwrap().name,
                predicted.result.as_named().unwrap().name
            );
        }
    }
}

#[test]
fn incorrect_completed_operands_suppress_the_next_clause_in_both_source_orders() {
    for reverse in [false, true] {
        for expression in [
            "o.add(1,2)(",
            "o.add(1)(false,3)(using ",
            "o.keep[Int](false)(",
            "o.keep(",
        ] {
            let (checked, pending, _, text) = analyze(expression, reverse);
            let cursor = text.find('\n').unwrap() as u32;
            assert!(pending.at(USE, cursor).is_none(), "{expression}");
            assert!(checked.call_signature_at(USE, cursor).is_none());
        }
    }
}
