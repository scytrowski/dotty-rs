use super::if_call_arguments::{TYPES, source};
use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2521);
const SIMPLE: &str = "flag match {case true if other => x;case _ => this.seed}";

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "GuardedArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn guarded_match_argument_preserves_the_original_case_guard_in_tasty() {
    use dotty_tasty::tasty::{CASEDEF_TAG, TastyFile};
    let output = emit(&source("Int", SIMPLE, false, 0));
    let file = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    let cases: Vec<_> = file
        .ast_address_index()
        .unwrap()
        .iter()
        .filter(|node| node.tag == CASEDEF_TAG)
        .map(|node| node.decode_case_def().unwrap().guard.is_some())
        .collect();
    assert_eq!(cases, [true, false]);
    assert_eq!(TYPES.len(), 5);
}
