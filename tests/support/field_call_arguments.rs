use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2510);

fn source(
    ty: &str,
    literal: &str,
    mutable: bool,
    explicit: bool,
    field_receiver: bool,
    expression: Option<&str>,
) -> String {
    let (constructor, field, params, receiver) = if field_receiver {
        (
            "(target: Target)",
            "private val inner: Target = target;",
            "",
            "inner",
        )
    } else {
        ("", "", "target: Target", "target")
    };
    let operand = expression.unwrap_or(if explicit { "this.seed" } else { "seed" });
    let kind = if mutable { "var" } else { "val" };
    format!(
        "package example;class Target {{def accept(x: {ty}): {ty} = x}};class Reader{constructor} {{{field}private {kind} seed: {ty} = {literal};def call({params}): {ty} = {receiver}.accept({operand})}}"
    )
}

#[test]
fn private_primitive_fields_are_sibling_call_operands() {
    for (ty, literal) in [
        ("Int", "32768"),
        ("Boolean", "true"),
        ("Long", "4294967297L"),
        ("Float", "-0.0f"),
        ("Double", "-0.0d"),
    ] {
        for mutable in [false, true] {
            for explicit in [false, true] {
                for field_receiver in [false, true] {
                    let mut expressions = vec![None];
                    if ty == "Int" {
                        expressions
                            .extend([Some("seed + 3"), Some("(this.seed + 3) * (seed - 2)")]);
                    }
                    for expression in expressions {
                        let source =
                            source(ty, literal, mutable, explicit, field_receiver, expression);
                        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                            &source,
                            "FieldArguments.scala",
                            SOURCE_ID,
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
}
