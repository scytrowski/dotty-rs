use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_class;

const SOURCE_ID: SourceId = SourceId::from_index(2495);

#[test]
fn unary_primitive_constructor_parameters_initialize_private_fields() {
    for ty in ["Boolean", "Long", "Float", "Double"] {
        for kind in ["val", "var"] {
            let source = format!(
                "package example;class Input(seed: {ty}) {{private {kind} current: {ty} = seed;def get(): {ty} = current}}"
            );
            emit_paired_jvm_tasty_class(&source, "Input.scala", SOURCE_ID).unwrap();
        }
    }
}
