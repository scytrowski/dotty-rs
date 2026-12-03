use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2534);

fn source(selector: &str, ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", &format!("x: {selector}"))
}

fn simple(selector: &str) -> String {
    format!(
        "x match {{case _:{selector} if flag => this.seed;case _:{selector} if other => value;case _:{selector} => this.seed}}"
    )
}

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "GuardedTypedMatches.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn guarded_typed_match_arguments_preserve_patterns_guards_and_order() {
    let expression = simple("Long");
    let text = source("Long", "Int", &expression, false, 0);
    emit(
        &text
            .replace(&format!("target.accept(({expression}))"), &expression)
            .replace(",target: Target", ""),
    );
    emit(&text);
}
