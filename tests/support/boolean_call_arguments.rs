use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2512);
const EXPRESSIONS: [&str; 10] = [
    "!a",
    "!(!a)",
    "a & flag",
    "a | this.flag",
    "a ^ flag",
    "!(a & this.flag)",
    "(!a | flag) ^ (a & !this.flag)",
    "a & true",
    "false | a",
    "!this.flag",
];

fn source(expression: &str, injected: bool, style: usize) -> String {
    let (constructor, alias, receiver, params) = if injected {
        (
            "(target: Target)",
            "private val inner: Target = target;",
            "inner",
            "noiseLong: Long,noiseDouble: Double,a: Boolean",
        )
    } else {
        ("", "", "target", "a: Boolean,target: Target")
    };
    let (signature, arguments, result) = match style {
        0 => ("b: Boolean", expression.to_owned(), "b"),
        1 => ("l: Boolean,r: Boolean", format!("{expression},true"), "l"),
        2 => ("l: Boolean,r: Boolean", format!("false,{expression}"), "r"),
        3 => (
            "l: Boolean,r: Boolean",
            format!("{expression},{expression}"),
            "r",
        ),
        4 => (
            "l: Long,r: Boolean",
            format!("4294967297L,{expression}"),
            "r",
        ),
        5 => ("l: Boolean,r: Double", format!("{expression},-0.0d"), "l"),
        _ => unreachable!(),
    };
    format!(
        "package example;class Target {{def accept({signature}): Boolean = {result}}};class Reader{constructor} {{{alias}private var flag: Boolean = true;def call({params}): Boolean = {receiver}.accept({arguments})}}"
    )
}

#[test]
fn boolean_argument_research_forms_emit_paired_output() {
    for expression in EXPRESSIONS {
        for injected in [false, true] {
            for style in 0..6 {
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &source(expression, injected, style),
                    "BooleanArguments.scala",
                    SOURCE_ID,
                )
                .unwrap();
            }
        }
    }
}
