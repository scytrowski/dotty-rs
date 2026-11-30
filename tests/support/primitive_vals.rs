use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_class;

#[test]
fn primitive_vals_currently_fail_in_single_class_member_planning() {
    for (ty, value) in [
        ("Int", "42"),
        ("Boolean", "true"),
        ("Long", "9000000000L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
    ] {
        assert!(matches!(
            emit_paired_jvm_tasty_class(
                &format!(
                    "package example;class PrimitiveVals {{private val value: {ty} = {value}}}"
                ),
                "PrimitiveVals.scala",
                SourceId::from_index(2490),
            ),
            Err(dotty::jvm_tasty_artifacts::PairedArtifactError::Plan(
                dotty::jvm_tasty_plan::PairedPlanError::UnsupportedSourceShape(
                    "unqualified private mutable class-body fields"
                )
            ))
        ));
    }
}
