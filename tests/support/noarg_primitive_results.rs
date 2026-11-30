use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch;

const SOURCE_ID: SourceId = SourceId::from_index(2500);
const RESULTS: [(&str, &str); 6] = [
    ("Int", "7"),
    ("Boolean", "true"),
    ("Long", "9000000000L"),
    ("Float", "-0.0f"),
    ("Double", "4.9e-324"),
    ("Unit", "()"),
];

fn source(ty: &str, literal: &str, style: usize) -> String {
    let (constructor, field, parameters, receiver) = match style {
        0 | 1 => ("", "", "target: Target", "target"),
        2 | 3 => (
            "(target: Target)",
            "private val inner: Target = target;",
            "",
            "inner",
        ),
        4 => (
            "(target: Target)",
            "private val inner: Target = target;",
            "unused: Int",
            "inner",
        ),
        5 => (
            "(target: Target)",
            "private val inner: Target = target;",
            "unused: Long",
            "inner",
        ),
        6 => (
            "(target: Target)",
            "private val inner: Target = target;",
            "i: Int, b: Boolean, l: Long, f: Float, d: Double",
            "inner",
        ),
        _ => unreachable!(),
    };
    let body = if [1, 3].contains(&style) {
        format!("({receiver}.get())")
    } else {
        format!("{receiver}.get()")
    };
    format!(
        "package example;class Target {{def get(): {ty} = {literal}}};class Reader{constructor} {{{field}def read({parameters}): {ty} = {body}}}"
    )
}

#[test]
fn noarg_result_matrix_characterizes_the_existing_paired_boundary() {
    for (ty, literal) in RESULTS {
        for style in 0..7 {
            let result = emit_paired_jvm_tasty_batch(
                &source(ty, literal, style),
                "Results.scala",
                SOURCE_ID,
            );
            assert_eq!(
                result.is_ok(),
                ty == "Int",
                "{ty}, style {style}: {result:?}"
            );
        }
    }
}
