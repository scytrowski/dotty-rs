use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_class;

#[test]
fn numeric_field_declarations_emit_complete_paired_artifacts() {
    for (ty, value) in [
        ("Long", "9000000000L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
    ] {
        emit_paired_jvm_tasty_class(
            &format!("package example;class NumericFields {{private var value: {ty} = {value}}}"),
            "NumericFields.scala",
            SourceId::from_index(2488),
        )
        .unwrap();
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
