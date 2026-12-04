use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2545);
const SIMPLE: &str = "if ({flag && other}) x else this.seed";

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "BooleanBlockWrappers.scala",
        SOURCE_ID,
    )
    .unwrap_or_else(|error| panic!("{error:?}\n{text}"))
}

#[test]
fn boolean_block_wrappers_work_in_call_conditions() {
    emit(&super::if_call_arguments::source("Int", SIMPLE, false, 0));
}
