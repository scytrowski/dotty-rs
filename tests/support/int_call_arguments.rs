use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch;

const SOURCE_ID: SourceId = SourceId::from_index(2504);

fn source(expression: &str, style: usize) -> String {
    let (constructor, field, params, receiver) = if style == 0 {
        (
            "(target: Target)",
            "private val inner: Target = target;",
            "x: Int",
            "inner",
        )
    } else {
        ("", "", "x: Int,target: Target", "target")
    };
    let (formals, args, result) = match style {
        0 | 1 => ("x: Int", expression.to_owned(), "x"),
        2 => ("left: Int,right: Int", format!("{expression},x"), "right"),
        3 => ("left: Int,right: Int", format!("x,{expression}"), "right"),
        4 => (
            "left: Int,right: Int",
            format!("{expression},{expression}"),
            "right",
        ),
        5 => (
            "left: Long,right: Int",
            format!("4294967297L,{expression}"),
            "right",
        ),
        _ => unreachable!(),
    };
    format!(
        "package example;class Target {{def accept({formals}): Int = {result}}};class Reader{constructor} {{{field}def call({params}): Int = {receiver}.accept({args})}}"
    )
}

#[test]
fn int_argument_research_gap_is_explicit_on_main() {
    for op in ["+", "-", "*", "/", "%"] {
        for expression in [format!("x {op} 3"), format!("(x {op} 3) {op} (x {op} 2)")] {
            for style in 0..6 {
                let error = emit_paired_jvm_tasty_batch(
                    &source(&expression, style),
                    "IntArguments.scala",
                    SOURCE_ID,
                )
                .unwrap_err();
                assert!(format!("{error:?}").contains("Unsupported { feature: BodyExpression"));
            }
        }
    }
}
