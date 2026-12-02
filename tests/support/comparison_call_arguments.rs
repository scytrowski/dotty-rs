use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2514);
const EXPRESSIONS: [(&str, &str); 15] = [
    ("Int", "x < seed"),
    ("Int", "x <= this.seed"),
    ("Int", "x > seed"),
    ("Int", "x >= seed"),
    ("Int", "x == seed"),
    ("Int", "x != seed"),
    ("Int", "(x + 1) > this.seed"),
    ("Int", "(x / 2) <= (this.seed % 3)"),
    ("Int", "!((x + 1) > this.seed)"),
    ("Int", "(x < seed) ^ (x == seed)"),
    ("Int", "(x < seed) == (x >= seed)"),
    ("Boolean", "a == flag"),
    ("Boolean", "a != flag"),
    ("Boolean", "(!a | flag) == (a & !this.flag)"),
    ("Boolean", "!(a != this.flag)"),
];

fn source(ty: &str, expression: &str, injected: bool, style: usize) -> String {
    let (constructor, alias, receiver) = if injected {
        (
            "(target: Target)",
            "private val inner: Target = target;",
            "inner",
        )
    } else {
        ("", "", "target")
    };
    let formal = if ty == "Int" { "x" } else { "a" };
    let params = if injected {
        format!("noiseLong: Long,noiseDouble: Double,{formal}: {ty}")
    } else {
        format!("{formal}: {ty},target: Target")
    };
    let (signature, args, result) = match style {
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
        "package example;class Target {{def accept({signature}): Boolean = {result}}};class Reader{constructor} {{{alias}private var flag: Boolean = true;private var seed: Int = 7;def call({params}): Boolean = {receiver}.accept({args})}}"
    )
}

#[test]
fn comparison_argument_minimal_regression_has_boolean_callee_signature() {
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        &source("Int", "x < seed", false, 0),
        "ComparisonArguments.scala",
        SOURCE_ID,
    )
    .unwrap();
    let file = dotty_classfile::class_file::ClassFile::decode(
        &mut dotty_classfile::reader::Reader::new(output.classes()[1].classfile_bytes()),
    )
    .unwrap();
    let method = file
        .methods
        .iter()
        .find(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
        .unwrap();
    assert_eq!(
        file.constant_pool.utf8(method.descriptor_index),
        Ok("(ILexample/Target;)Z")
    );
    let [dotty_classfile::attribute::Attribute::Code(code)] = method.attributes.as_slice() else {
        panic!()
    };
    assert_eq!(code.max_stack, 3);
    assert_eq!(code.max_locals, 3);
    assert_eq!(&code.code[6..14], &[0xa1, 0, 7, 0x03, 0xa7, 0, 4, 0x04]);
}

#[test]
fn comparison_argument_research_forms_emit_paired_output() {
    for (ty, expression) in EXPRESSIONS {
        for injected in [false, true] {
            for style in 0..6 {
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &source(ty, expression, injected, style),
                    "ComparisonArguments.scala",
                    SOURCE_ID,
                )
                .unwrap_or_else(|e| panic!("{expression}/{injected}/{style}: {e:?}"));
            }
        }
    }
}
