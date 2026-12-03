use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2532);

fn source(selector: &str, ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", &format!("x: {selector}"))
}

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "TypedMatchFallbacks.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn typed_match_fallbacks_keep_pattern_type_and_single_selector_evaluation() {
    let expression = "x match {case 0L if flag => this.seed;case _:Long => value}";
    let text = source("Long", "Int", expression, false, 0);
    emit(
        &text
            .replace(&format!("target.accept(({expression}))"), expression)
            .replace(",target: Target", ""),
    );
    let output = emit(&text);
    use dotty_tasty::tasty::{CASEDEF_TAG, IDENT_TAG, IDENTTPT_TAG, RawTree, TYPED_TAG, TastyFile};
    let file = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    let index = file.ast_address_index().unwrap();
    let cases: Vec<_> = index
        .iter()
        .filter(|n| n.tag == CASEDEF_TAG)
        .map(|n| n.decode_case_def().unwrap())
        .collect();
    let RawTree::LengthNode(pattern) = &cases[1].pattern else {
        panic!()
    };
    assert_eq!(pattern.tag, TYPED_TAG);
    let typed = pattern.decode_typed().unwrap();
    let RawTree::NatAst { tag, value, .. } = typed.expression else {
        panic!()
    };
    assert_eq!(tag, IDENT_TAG);
    assert_eq!(file.render_name(value).unwrap(), "_");
    let RawTree::NatAst { tag, value, .. } = typed.type_tree else {
        panic!()
    };
    assert_eq!(tag, IDENTTPT_TAG);
    assert_eq!(file.render_name(value).unwrap(), "Long");
}
