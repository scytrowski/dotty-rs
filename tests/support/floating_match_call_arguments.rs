use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2530);

fn source(selector: &str, ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", &format!("x: {selector}"))
}

fn simple(suffix: &str) -> String {
    format!(
        "x match {{case 0.0{suffix} | -0.0{suffix} if flag => this.seed;case -0.0{suffix} | 1.0{suffix} if other => value;case 1.5{suffix} => this.seed;case _ => value}}"
    )
}

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "FloatingMatchArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn floating_match_arguments_preserve_literal_bits_alternatives_and_guards() {
    for (selector, suffix) in [("Float", "f"), ("Double", "d")] {
        let expression = simple(suffix);
        let text = source(selector, "Int", &expression, false, 0);
        // The identical standalone expression is already accepted by both outputs.
        emit(
            &text
                .replace(&format!("target.accept(({expression}))"), &expression)
                .replace(",target: Target", ""),
        );
        emit(&text);
    }
}
