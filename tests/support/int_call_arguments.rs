use dotty::core::SourceId;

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
fn int_argument_research_forms_have_validated_tasty_plans() {
    for op in ["+", "-", "*", "/", "%"] {
        for expression in [format!("x {op} 3"), format!("(x {op} 3) {op} (x {op} 2)")] {
            for style in 0..6 {
                dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
                    &source(&expression, style),
                    "IntArguments.scala",
                    SOURCE_ID,
                    |batch| {
                        for class in batch.classes {
                            class.tasty_plan.pickle().unwrap();
                        }
                    },
                )
                .unwrap();
            }
        }
    }
}
