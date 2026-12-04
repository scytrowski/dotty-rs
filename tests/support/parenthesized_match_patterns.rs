use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2541);
const SIMPLE: &str = "x match {case (0) => this.seed;case (_) => value}";

fn source(selector: &str, ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", &format!("x: {selector}"))
}

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "ParenthesizedMatchPatterns.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn parenthesized_patterns_work_in_standalone_and_call_argument_matches() {
    let text = source("Int", "Int", SIMPLE, false, 0);
    emit(
        &text
            .replace(&format!("target.accept(({SIMPLE}))"), SIMPLE)
            .replace(",target: Target", ""),
    );
    emit(&text);
    // Move the two historical negative cases verbatim into positive coverage.
    emit(&source(
        "Int",
        "Int",
        "x match {case (0) => this.seed;case _ => value}",
        false,
        0,
    ));
    for (selector, _, _) in super::if_call_arguments::TYPES {
        emit(&source(selector, "Int", "x match {case (_) => value}", false, 0));
    }
}
