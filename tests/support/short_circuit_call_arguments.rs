use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2515);
const EXPRESSIONS: [(&str, &str); 16] = [
    ("Int", "(x != 0) && ((100 / x) > seed)"),
    ("Int", "(x == 0) || ((100 / x) > this.seed)"),
    ("Int", "((x != 0) && ((100 / x) > seed)) || (x == seed)"),
    ("Int", "((x == 0) || ((100 / x) > seed)) && (x <= seed)"),
    ("Int", "((x != 0) && ((100 / x) > seed)) ^ (x == seed)"),
    ("Int", "!((x == 0) || ((100 / x) > seed))"),
    ("Int", "((x == 0) || ((100 / x) > seed)) == (x < seed)"),
    ("Int", "((x + 1) > seed) && (x < this.seed)"),
    ("Boolean", "a && flag"),
    ("Boolean", "a || flag"),
    ("Boolean", "!a && this.flag"),
    ("Boolean", "(a && flag) || (!a && !this.flag)"),
    ("Boolean", "(a || flag) && (!a || !this.flag)"),
    ("Boolean", "(a && flag) ^ (a || this.flag)"),
    ("Boolean", "!(a && !this.flag)"),
    ("Boolean", "(a || flag) == (a && this.flag)"),
];
const EXCEPTIONS: [&str; 8] = [
    "(x != 0) && ((100 / x) > seed)",
    "(x == 0) || ((100 / x) > seed)",
    "(x == 0) && ((100 / x) > seed)",
    "(x != 0) || ((100 / x) > seed)",
    "false && ((1 / this.zero) > 0)",
    "true || ((1 / this.zero) > 0)",
    "true && ((1 / this.zero) > 0)",
    "false || ((1 / this.zero) > 0)",
];

fn source(ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::comparison_call_arguments::source(ty, expression, injected, style).replace(
        "private var seed: Int = 7;",
        "private var seed: Int = 7;private val zero: Int = 0;",
    )
}

#[test]
fn short_circuit_argument_minimal_regression_consumes_left_before_rhs() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        &source("Boolean", "a && flag", false, 0),
        "ShortCircuitArguments.scala",
        SOURCE_ID,
    )
    .unwrap();
    let file = ClassFile::decode(&mut Reader::new(output.classes()[1].classfile_bytes())).unwrap();
    let method = file
        .methods
        .iter()
        .find(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
        .unwrap();
    assert_eq!(
        file.constant_pool.utf8(method.descriptor_index),
        Ok("(ZLexample/Target;)Z")
    );
    let [Attribute::Code(code)] = method.attributes.as_slice() else {
        panic!()
    };
    assert_eq!(code.max_stack, 2);
    assert_eq!(code.max_locals, 3);
    assert_eq!(&code.code[2..5], &[0x99, 0, 14]);
    assert_eq!(&code.code[9..17], &[0x99, 0, 7, 0x04, 0xa7, 0, 4, 0x03]);
}

#[test]
fn short_circuit_argument_research_and_trap_forms_emit_paired_output() {
    for (ty, expr) in EXPRESSIONS
        .into_iter()
        .chain(EXCEPTIONS.map(|e| ("Int", e)))
    {
        for injected in [false, true] {
            for style in 0..6 {
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &source(ty, expr, injected, style),
                    "ShortCircuitArguments.scala",
                    SOURCE_ID,
                )
                .unwrap_or_else(|e| panic!("{expr}/{injected}/{style}: {e:?}"));
            }
        }
    }
}
