use super::*;

fn index(provider: &str, expression: &str) -> (crate::IncompleteCallIndex, String) {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let provider = named(7, provider, &mut store, &mut packages);
    let sources = NamedClassSources::new([&provider], &store).unwrap();
    prepare_bodies(&sources, &mut store, defs, &packages);
    let text = format!("class Use {{ def run(o: Ops): Int = {expression}");
    let parsed = crate::parse_source(SourceId::from_index(2), &text, Default::default())
        .unwrap()
        .bind(&mut store.names);
    assert!(!parsed.diagnostics.is_empty());
    let index =
        crate::IncompleteCallIndex::build(&sources, [("Use.scala", parsed)], store, defs, packages);
    (index, text)
}

#[test]
fn first_list_candidates_keep_all_clauses_kinds_and_empty_lists() {
    let provider = "class Ops { def add(a: Int)(b: Int, c: Int)(using d: Int): Int = a + b + c + d; def empty()()(x: Int): Int = x; def context(using n: Int): Int = n }";
    for (expression, sizes, kinds, active) in [
        (
            "o.add(",
            vec![1, 2, 1],
            vec![
                crate::core::MethodKind::Plain,
                crate::core::MethodKind::Plain,
                crate::core::MethodKind::Contextual,
            ],
            Some(0),
        ),
        (
            "o.empty(",
            vec![0, 0, 1],
            vec![crate::core::MethodKind::Plain; 3],
            None,
        ),
        (
            "o.context(using ",
            vec![1],
            vec![crate::core::MethodKind::Contextual],
            Some(0),
        ),
    ] {
        let (index, text) = index(provider, expression);
        let help = index
            .at(SourceId::from_index(2), text.len() as u32)
            .unwrap();
        let [candidate] = help.candidates.as_slice() else {
            panic!()
        };
        assert_eq!(
            (candidate.active_clause, candidate.active_parameter),
            (0, active)
        );
        assert_eq!(
            candidate
                .clauses
                .iter()
                .map(|c| c.parameters.len())
                .collect::<Vec<_>>(),
            sizes
        );
        assert_eq!(
            candidate.clauses.iter().map(|c| c.kind).collect::<Vec<_>>(),
            kinds
        );
        assert!(std::ptr::eq(
            candidate.parameters,
            &*candidate.clauses[0].parameters
        ));
    }
}

#[test]
fn empty_clauses_with_an_operand_and_wrong_clause_kinds_have_no_candidate() {
    let provider = "class Ops { def empty()(): Int = 0; def context(using n: Int): Int = n; def plain(n: Int): Int = n }";
    for expression in ["o.empty(1", "o.context(", "o.plain(using "] {
        let (index, text) = index(provider, expression);
        assert!(
            index
                .at(SourceId::from_index(2), text.len() as u32)
                .is_none(),
            "{expression}"
        );
    }
}

#[test]
fn later_lists_and_preceding_or_nested_completed_calls_are_queryable() {
    let provider = "class Ops { def add(a: Int)(b: Int, c: Int)(using d: Int): Int = a + b + c + d; def empty()()(x: Int): Int = x; def value(n: Int): Int = n }";
    for (expression, expected_clause, expected_parameter) in [
        ("o.add(1)(", 1, Some(0)),
        ("o.add(1)(2, ", 1, Some(1)),
        ("o.add(1)(2,3)(using ", 2, Some(0)),
        ("o.empty()(", 1, None),
        ("o.empty()()(", 2, Some(0)),
    ] {
        let (index, text) = index(provider, expression);
        let help = index
            .at(SourceId::from_index(2), text.len() as u32)
            .unwrap();
        let [candidate] = help.candidates.as_slice() else {
            panic!()
        };
        assert_eq!(
            (candidate.active_clause, candidate.active_parameter),
            (expected_clause, expected_parameter),
            "{expression}"
        );
        let first = text.find(expression).unwrap() + expression.find('(').unwrap() + 1;
        let earlier = index.at(SourceId::from_index(2), first as u32).unwrap();
        assert_eq!(earlier.candidates[0].active_clause, 0);
        assert!(std::ptr::eq(
            candidate.signature,
            earlier.candidates[0].signature
        ));
    }
    let (index, text) = index(provider, "o.add(o.value(7))(2, ");
    let inner = text.find("value(7)").unwrap() as u32 + 6;
    let candidate = &index.at(SourceId::from_index(2), inner).unwrap().candidates[0];
    assert_eq!(
        (
            &*candidate.name,
            candidate.active_clause,
            candidate.active_parameter
        ),
        ("value", 0, Some(0))
    );
}

#[test]
fn a_bad_or_ambiguous_previous_list_does_not_produce_a_later_signature() {
    let provider = "class Ops { def add(a: Int)(b: Int): Int = a + b; def choose(a: Int)(b: Int): Int = b; def choose(a: Int)(b: Boolean): Int = a }";
    for expression in [
        "o.add(false)(",
        "o.choose(1)(",
        "o.add(1)(b = ",
        "o.add(1)(using ",
    ] {
        let (index, text) = index(provider, expression);
        assert!(
            index
                .at(SourceId::from_index(2), text.len() as u32)
                .is_none(),
            "{expression}"
        );
    }
}
