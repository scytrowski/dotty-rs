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
    emit(&text);
}
