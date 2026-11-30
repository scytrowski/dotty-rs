use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::{
    PairedBatchArtifactError, emit_paired_jvm_tasty_batch, emit_paired_jvm_tasty_class,
};
use dotty::jvm_tasty_plan::PairedPlanError;

const SOURCE_ID: SourceId = SourceId::from_index(2498);
const TYPES: [(&str, &str); 5] = [
    ("Int", "7"),
    ("Boolean", "true"),
    ("Long", "9000000000L"),
    ("Float", "-0.0f"),
    ("Double", "4.9e-324"),
];

#[test]
fn primitive_binders_reproduce_the_public_batch_boundary() {
    for (ty, literal) in TYPES {
        for pattern in [
            "value".into(),
            format!("value: {ty}"),
            format!("value @ (_: {ty})"),
            format!("value @ {literal}"),
        ] {
            let fallback = if pattern.ends_with(literal) {
                ";case _ => x"
            } else {
                ""
            };
            let source = format!(
                "package example;class Matcher {{def run(x: {ty}): {ty} = x match {{case {pattern} => value{fallback}}}}}"
            );
            emit_paired_jvm_tasty_class(&source, "Patterns.scala", SOURCE_ID).unwrap();
            let error = emit_paired_jvm_tasty_batch(
                &format!("{source};class Control {{def ready(): Int = 0}}"),
                "Patterns.scala",
                SOURCE_ID,
            )
            .unwrap_err();
            assert!(
                matches!(error, PairedBatchArtifactError::Plan(PairedPlanError::BatchClass {class_index: 0, phase: "JVM/TASTy cross-contract validation", ref reason, ..}) if reason.contains("TastyPlan(Unsupported { feature: BodyExpression,")),
                "{error:?}"
            );
        }
    }
}

#[test]
fn primitive_wildcards_already_emit_without_binder_evidence() {
    for (ty, _) in TYPES {
        let source = format!(
            "package example;class Matcher {{def run(x: {ty}): {ty} = x match {{case _: {ty} => x}}}};class Control {{}}"
        );
        assert_eq!(
            emit_paired_jvm_tasty_batch(&source, "Patterns.scala", SOURCE_ID)
                .unwrap()
                .classes()
                .len(),
            2
        );
    }
}
