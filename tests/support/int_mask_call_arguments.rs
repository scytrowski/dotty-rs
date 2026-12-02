use dotty::core::SourceId;
const SOURCE_ID: SourceId = SourceId::from_index(2518);
const FORMS: [(&str, &str); 25] = [
    ("Int", "x & 255"),
    ("Int", "x & seed"),
    ("Int", "(x & -1) & seed"),
    ("Int", "x & 0"),
    ("Int", "(x + seed) & 255"),
    ("Int", "(x & 255) + seed"),
    ("Int", "((x:Int) & (seed:Int):Int)"),
    ("Int", "if (flag) (x & 255) else (seed & x)"),
    ("Int", "(if (flag) x else seed) & 255"),
    ("Int", "(100 / ((x & 7) + 1)) & seed"),
    ("Int", "x % ((seed & 7) + 1)"),
    ("Int", "(x & seed) & (x & 255)"),
    ("Boolean", "(x & 255) == 0"),
    ("Boolean", "(x & seed) != 0"),
    ("Boolean", "(x & 1) < seed"),
    ("Boolean", "flag && ((x & 255) > 0)"),
    ("Boolean", "flag || ((x & 255) == 0)"),
    ("Boolean", "((x & 255) > 0) & flag"),
    (
        "Boolean",
        "if (flag) ((x & 1) != 0) else ((x & 255) == seed)",
    ),
    ("Boolean", "(((x:Int) & seed) == 0:Boolean)"),
    (
        "Int",
        "if (((x:Int) & (255:Int)) == 0) value else 2147483647",
    ),
    ("Boolean", "if (((x:Int) & (255:Int)) == 0) value else true"),
    (
        "Long",
        "if (((x:Int) & (255:Int)) == 0) value else 9223372036854775807L",
    ),
    (
        "Float",
        "if (((x:Int) & (255:Int)) == 0) value else 1.4e-45f",
    ),
    (
        "Double",
        "if (((x:Int) & (255:Int)) == 0) value else 4.9e-324",
    ),
];
fn source(ty: &str, expr: &str, injected: bool, style: usize) -> String {
    let low = match ty {
        "Int" => "-2147483648",
        "Boolean" => "false",
        "Long" => "-9223372036854775808L",
        "Float" => "-0.0f",
        "Double" => "-0.0d",
        _ => unreachable!(),
    };
    let (ctor, alias, recv) = if injected {
        (
            "(target:Target)",
            "private val inner:Target=target;",
            "inner",
        )
    } else {
        ("", "", "target")
    };
    let params = if injected {
        "noise:Long,unused:Double,x:Int"
    } else {
        "x:Int,target:Target"
    };
    let simple = match ty {
        "Int" => "seed",
        "Boolean" => "flag",
        _ => low,
    };
    let e = format!("({expr})");
    let (sig, args, result) = match style {
        0 => (format!("b:{ty}"), e, "b"),
        1 => (format!("l:{ty},r:{ty}"), format!("{e},{simple}"), "l"),
        2 => (format!("l:{ty},r:{ty}"), format!("{simple},{e}"), "r"),
        3 => (format!("l:{ty},r:{ty}"), format!("{e},{e}"), "r"),
        4 => (format!("l:Long,r:{ty}"), format!("4294967297L,{e}"), "r"),
        5 => (format!("l:{ty},r:Double"), format!("{e},-0.0d"), "l"),
        _ => unreachable!(),
    };
    format!(
        "package example;class Target {{def accept({sig}): {ty} = {result}}};class Reader{ctor} {{{alias}private var flag:Boolean=true;private var seed:Int=7;private val zero:Int=0;private val value:{ty} = {low};def call({params}): {ty} = {recv}.accept({args})}}"
    )
}
fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(text, "MaskArguments.scala", SOURCE_ID)
        .unwrap()
}
#[test]
fn int_mask_argument_has_canonical_iand_and_exact_primitive_signature() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_tasty::tasty::{
        RenderedNameSignature, RenderedParamSig, RenderedSignedName, SELECTIN_TAG, TastyFile,
    };
    let output = emit(&source("Int", "x & 255", false, 0));
    let file = ClassFile::decode(&mut Reader::new(output.classes()[1].classfile_bytes())).unwrap();
    let method = file
        .methods
        .iter()
        .find(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
        .unwrap();
    assert_eq!(
        file.constant_pool.utf8(method.descriptor_index),
        Ok("(ILexample/Target;)I")
    );
    let [Attribute::Code(code)] = method.attributes.as_slice() else {
        panic!()
    };
    assert_eq!(&code.code[..6], &[0x2c, 0x1b, 0x11, 0, 0xff, 0x7e]);
    assert_eq!(code.max_stack, 3);
    assert_eq!(code.max_locals, 3);
    let tasty = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    let expected = RenderedSignedName::Signed {
        original: "&".into(),
        signature: RenderedNameSignature {
            result: "scala.Int".into(),
            parameters: vec![RenderedParamSig::TermParameter("scala.Int".into())],
        },
    };
    assert!(
        tasty
            .ast_address_index()
            .unwrap()
            .iter()
            .filter(|n| n.tag == SELECTIN_TAG)
            .any(|n| tasty
                .names()
                .render_signed_name(n.decode_select_in().unwrap().name)
                .unwrap()
                == Some(expected.clone()))
    );
}
#[test]
fn int_masks_compose_in_all_researched_argument_categories_and_layouts() {
    for (ty, expr) in FORMS {
        for injected in [false, true] {
            for style in 0..6 {
                emit(&source(ty, expr, injected, style));
            }
        }
    }
}
