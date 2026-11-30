use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_class;

#[test]
fn primitive_val_declarations_emit_complete_paired_artifacts() {
    for (ty, value) in [
        ("Int", "42"),
        ("Boolean", "true"),
        ("Long", "9000000000L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
    ] {
        emit_paired_jvm_tasty_class(
            &format!("package example;class PrimitiveVals {{private val value: {ty} = {value}}}"),
            "PrimitiveVals.scala",
            SourceId::from_index(2490),
        )
        .unwrap();
        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &format!("package example;class PrimitiveVals {{private val value: {ty} = {value};def get(): {ty} = this.value}};class Control {{def ready(): Int = 0}}"),
            "PrimitiveVals.scala",
            SourceId::from_index(2490),
        ).unwrap();
    }
}
