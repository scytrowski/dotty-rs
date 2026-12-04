use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2543);
const SIMPLE: &str = "{if (flag) x else this.seed}";

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "EmptyBlockArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn empty_block_arguments_work_in_standalone_and_call_argument_positions() {
    let text = super::if_call_arguments::source("Int", SIMPLE, false, 0);
    emit(
        &text
            .replace(&format!("target.accept(({SIMPLE}))"), SIMPLE)
            .replace(",target: Target", ""),
    );
    emit(&text);
}
