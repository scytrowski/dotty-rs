use super::if_call_arguments::{TYPES, source};
use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2520);
const SIMPLE: &str = "flag match {case true => x;case false => this.seed}";

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(text, "MatchArguments.scala", SOURCE_ID)
        .unwrap()
}

#[test]
fn boolean_match_argument_retains_match_inside_tasty_apply() {
    use dotty_tasty::tasty::{APPLY_TAG, MATCH_TAG, TastyFile};
    let output = emit(&source("Int", SIMPLE, false, 0));
    let file = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    let index = file.ast_address_index().unwrap();
    assert!(index.iter().any(|node| {
        node.tag == APPLY_TAG
            && index
                .children_of(node.offset as u32)
                .any(|child| child.tag == MATCH_TAG)
    }));
    assert_eq!(output.classes().len(), 2);
    assert_eq!(TYPES.len(), 5);
}
