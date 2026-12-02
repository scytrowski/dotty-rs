use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2516);
const TYPES: [(&str, &str, u16); 5] = [
    ("Int", "I", 1),
    ("Boolean", "Z", 1),
    ("Long", "J", 2),
    ("Float", "F", 1),
    ("Double", "D", 2),
];
const EXPRESSIONS: [(&str, &str); 29] = [
    ("Int", "if (if (flag) other else !other) x else this.seed"),
    ("Int", "if (flag) x else this.seed"),
    ("Int", "if (flag && other) this.seed else x"),
    ("Int", "if (flag) (if (other) x else this.seed) else x"),
    ("Int", "if (flag) -2147483648 else 2147483647"),
    ("Int", "(if (flag) x else seed) + 1"),
    ("Int", "if (x != 0 && flag) 100 / x else this.seed"),
    (
        "Boolean",
        "if (if (flag) other else !other) x else this.seed",
    ),
    ("Boolean", "if (flag) x else this.seed"),
    ("Boolean", "if (flag && other) this.seed else x"),
    ("Boolean", "if (flag) (if (other) x else this.seed) else x"),
    ("Boolean", "if (flag) false else true"),
    ("Boolean", "(if (flag) x else this.seed) && other"),
    ("Boolean", "if (x || flag) !this.seed else (x ^ other)"),
    ("Long", "if (if (flag) other else !other) x else this.seed"),
    ("Long", "if (flag) x else this.seed"),
    ("Long", "if (flag && other) this.seed else x"),
    ("Long", "if (flag) (if (other) x else this.seed) else x"),
    (
        "Long",
        "if (flag) -9223372036854775808L else 9223372036854775807L",
    ),
    ("Float", "if (if (flag) other else !other) x else this.seed"),
    ("Float", "if (flag) x else this.seed"),
    ("Float", "if (flag && other) this.seed else x"),
    ("Float", "if (flag) (if (other) x else this.seed) else x"),
    ("Float", "if (flag) -0.0f else 1.4e-45f"),
    (
        "Double",
        "if (if (flag) other else !other) x else this.seed",
    ),
    ("Double", "if (flag) x else this.seed"),
    ("Double", "if (flag && other) this.seed else x"),
    ("Double", "if (flag) (if (other) x else this.seed) else x"),
    ("Double", "if (flag) -0.0d else 4.9e-324"),
];
const EXCEPTIONS: [&str; 8] = [
    "if (x == 0) 7 else 100 / x",
    "if (x != 0) 100 / x else 7",
    "if (x == 0) 100 / x else 7",
    "if (x != 0) 7 else 100 / x",
    "if (true) 7 else 1 / zero",
    "if (false) 1 / zero else 7",
    "if (1 / x > 0) 7 else 9",
    "if (x != 0 && 100 / x > 0) 7 else 9",
];

fn source(ty: &str, expression: &str, injected: bool, style: usize) -> String {
    let (ctor, alias, recv) = if injected {
        (
            "(target: Target)",
            "private val inner: Target = target;",
            "inner",
        )
    } else {
        ("", "", "target")
    };
    let initial = match ty {
        "Int" => "7",
        "Boolean" => "true",
        "Long" => "7L",
        "Float" => "1.25f",
        "Double" => "2.5d",
        _ => unreachable!(),
    };
    let params = if injected {
        format!("noise: Long,unused: Double,x: {ty}")
    } else {
        format!("x: {ty},target: Target")
    };
    let e = format!("({expression})");
    let (sig, args, result) = match style {
        0 => (format!("b: {ty}"), e, "b"),
        1 => (format!("l: {ty},r: {ty}"), format!("{e},this.seed"), "l"),
        2 => (format!("l: {ty},r: {ty}"), format!("this.seed,{e}"), "r"),
        3 => (format!("l: {ty},r: {ty}"), format!("{e},{e}"), "r"),
        4 => (format!("l: Long,r: {ty}"), format!("4294967297L,{e}"), "r"),
        5 => (format!("l: {ty},r: Double"), format!("{e},-0.0d"), "l"),
        _ => unreachable!(),
    };
    format!(
        "package example;class Target {{def accept({sig}): {ty} = {result}}};class Reader{ctor} {{{alias}private var flag: Boolean = true;private var other: Boolean = false;private var seed: {ty} = {initial};private val zero: Int = 0;def call({params}): {ty} = {recv}.accept({args})}}"
    )
}

#[test]
fn if_argument_minimal_regression_has_exact_primitive_signature_and_stack() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    for (ty, descriptor, width) in TYPES {
        let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &source(ty, "if (flag) x else this.seed", false, 0),
            "IfArguments.scala",
            SOURCE_ID,
        )
        .unwrap();
        let file =
            ClassFile::decode(&mut Reader::new(output.classes()[1].classfile_bytes())).unwrap();
        let method = file
            .methods
            .iter()
            .find(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
            .unwrap();
        assert_eq!(
            file.constant_pool.utf8(method.descriptor_index).unwrap(),
            format!("({descriptor}Lexample/Target;){descriptor}")
        );
        let [Attribute::Code(code)] = method.attributes.as_slice() else {
            panic!()
        };
        assert_eq!(code.max_stack, 1 + width);
        assert_eq!(code.max_locals, 2 + width);
        assert_eq!(&code.code[5..8], &[0x99, 0, 7]);
        assert_eq!(&code.code[9..12], &[0xa7, 0, 7]);
    }
}

#[test]
fn if_argument_research_and_trap_forms_emit_paired_output() {
    for (ty, expr) in EXPRESSIONS
        .into_iter()
        .chain(EXCEPTIONS.map(|e| ("Int", e)))
    {
        for injected in [false, true] {
            for style in 0..6 {
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &source(ty, expr, injected, style),
                    "IfArguments.scala",
                    SOURCE_ID,
                )
                .unwrap_or_else(|e| panic!("{ty}/{expr}/{injected}/{style}: {e:?}"));
            }
        }
    }
}
