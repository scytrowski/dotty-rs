use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::{PairedArtifactError, emit_paired_jvm_tasty_class};
use dotty::jvm_tasty_plan::PairedPlanError;
use dotty_tasty_pickler::{PickleError, UnsupportedFeature};

#[test]
fn numeric_fields_currently_reject_at_tasty_field_validation() {
    for (ty, value) in [
        ("Long", "9000000000L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
    ] {
        let error=emit_paired_jvm_tasty_class(
            &format!("package example;class NumericFields {{private var value: {ty} = {value};def get(): {ty} = value}}"),
            "NumericFields.scala",SourceId::from_index(2488)).unwrap_err();
        assert!(
            matches!(
                error,
                PairedArtifactError::Plan(PairedPlanError::Tasty(PickleError::Unsupported {
                    feature: UnsupportedFeature::ClassField,
                    ..
                }))
            ),
            "{error:?}"
        );
    }
}

#[test]
fn numeric_field_reference_retains_declarations_and_complete_methods() {
    let oracle = include_str!("../fixtures/jvm_tasty_numeric_fields/oracle.txt");
    for name in ["whole", "fraction", "precise", "copied"] {
        assert!(
            oracle.contains(&format!("private[this] var {name}:")),
            "{name}"
        );
    }
    for name in ["explicitL", "setL", "chooseSet", "copy", "exceptional"] {
        assert!(oracle.contains(&format!("def {name}(")), "{name}");
    }
}
