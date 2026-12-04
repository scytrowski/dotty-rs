use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2537);
const SIMPLE: &str = "x match {case (true | false) | true if flag => this.seed;case true | true if other => value;case false => this.seed;case _ => value}";

fn source(ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", "x: Boolean")
}
fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "BooleanAlternativeArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn boolean_alternatives_preserve_nested_structure_order_and_guards() {
    use dotty_tasty::tasty::{ALTERNATIVE_TAG, CASEDEF_TAG, RawTree, TastyFile, TermValue};
    // Keep the exact four historical negative expressions as positive controls.
    emit(&super::multi_int_match_call_arguments::source(
        "Int",
        "flag match {case true | false if other => this.seed;case _ => value}",
        false,
        0,
    ));
    for expression in [
        "flag match {case true | false if other => x;case _ => this.seed}",
        "flag match {case true | false => x}",
    ] {
        emit(&super::if_call_arguments::source(
            "Int", expression, false, 0,
        ));
    }
    emit(&source(
        "Int",
        "x match {case true | false if flag => this.seed;case _ => value}",
        false,
        0,
    ));
    let text = source("Int", SIMPLE, false, 0);
    emit(
        &text
            .replace(&format!("target.accept(({SIMPLE}))"), SIMPLE)
            .replace(",target: Target", ""),
    );
    let output = emit(&text);
    let file = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    let index = file.ast_address_index().unwrap();
    assert_eq!(index.iter().filter(|n| n.tag == ALTERNATIVE_TAG).count(), 3);
    let cases: Vec<_> = index
        .iter()
        .filter(|n| n.tag == CASEDEF_TAG)
        .map(|n| n.decode_case_def().unwrap())
        .collect();
    assert_eq!(
        cases.iter().map(|c| c.guard.is_some()).collect::<Vec<_>>(),
        [true, true, false, false]
    );
    let RawTree::LengthNode(root) = &cases[0].pattern else {
        panic!()
    };
    let root = root.decode_alternative().unwrap();
    assert_eq!(root.alternatives.len(), 2);
    let RawTree::LengthNode(inner) = &root.alternatives[0] else {
        panic!()
    };
    let inner = inner.decode_alternative().unwrap();
    assert_eq!(inner.alternatives.len(), 2);
    let values: Vec<_> = inner
        .alternatives
        .iter()
        .chain([&root.alternatives[1]])
        .map(|p| {
            let RawTree::Leaf(p) = p else { panic!() };
            let TermValue::Boolean(value) = p.value else {
                panic!()
            };
            value
        })
        .collect();
    assert_eq!(values, [true, false, true]);
}
