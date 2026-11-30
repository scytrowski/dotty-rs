use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::{PairedArtifactError, emit_paired_jvm_tasty_class};
use dotty::jvm_tasty_plan::PairedPlanError;
use dotty_tasty_pickler::PickleError;

const SOURCE_ID: SourceId = SourceId::from_index(2495);

#[test]
fn unary_primitive_constructor_gap_is_explicit() {
    for ty in ["Boolean", "Long", "Float", "Double"] {
        for kind in ["val", "var"] {
            let source = format!(
                "package example;class Input(seed: {ty}) {{private {kind} current: {ty} = seed;def get(): {ty} = current}}"
            );
            assert!(matches!(
                emit_paired_jvm_tasty_class(&source, "Input.scala", SOURCE_ID),
                Err(PairedArtifactError::Plan(PairedPlanError::Tasty(
                    PickleError::UnsupportedTypeReference { .. }
                )))
            ));
        }
    }
}
