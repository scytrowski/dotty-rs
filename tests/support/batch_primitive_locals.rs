use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::{emit_paired_jvm_tasty_batch, emit_paired_jvm_tasty_class};

const SOURCE_ID: SourceId = SourceId::from_index(2497);

#[test]
fn ordinary_primitive_locals_reproduce_the_public_batch_boundary() {
    for ty in ["Int", "Boolean", "Long", "Float", "Double"] {
        for body in [
            format!("{{val result: {ty} = x;result}}"),
            format!("{{val first: {ty} = x;var result: {ty} = first;result = x;result}}"),
        ] {
            let source = format!("package example;class Local {{def run(x: {ty}): {ty} = {body}}}");
            emit_paired_jvm_tasty_class(&source, "Local.scala", SOURCE_ID).unwrap();
            let error = emit_paired_jvm_tasty_batch(
                &format!("{source};class Control {{def ready(): Int = 0}}"),
                "Local.scala",
                SOURCE_ID,
            )
            .unwrap_err();
            assert!(format!("{error:?}").contains("BodyExpression"), "{error:?}");
        }
    }
}
