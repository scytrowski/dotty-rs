use super::if_call_arguments::{TYPES, source};
use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2517);

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "AscribedArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

fn expressions(ty: &str) -> Vec<String> {
    let literal = match ty {
        "Int" => "-2147483648",
        "Boolean" => "false",
        "Long" => "-9223372036854775808L",
        "Float" => "-0.0f",
        "Double" => "-0.0d",
        _ => unreachable!(),
    };
    let mut values = vec![
        format!("(x:{ty})"),
        format!("((x:{ty}):{ty})"),
        format!("(this.seed:{ty})"),
        format!("({literal}:{ty})"),
        format!("((if ((flag:Boolean)) x else seed):{ty})"),
        format!("if (flag) (x:{ty}) else (seed:{ty})"),
    ];
    let extra: &[&str] = match ty {
        "Int" => &[
            "((x:Int)+(seed:Int):Int)",
            "((x:Int)/((if (flag) 2 else -1):Int):Int)",
            "if ((x>0:Boolean)) (x:Int) else (seed:Int)",
        ],
        "Boolean" => &[
            "(!(x:Boolean):Boolean)",
            "((x:Boolean)&&(seed:Boolean):Boolean)",
            "((x:Boolean)==(seed:Boolean):Boolean)",
        ],
        _ => &[],
    };
    values.extend(extra.iter().map(|s| (*s).to_owned()));
    values
}

#[test]
fn ascribed_arguments_preserve_exact_signatures_instructions_and_typed_nodes() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_tasty::tasty::{TYPED_TAG, TastyFile};
    for (ty, descriptor, width) in TYPES {
        for injected in [false, true] {
            for style in 0..6 {
                let result = emit(&source(ty, &format!("((x:{ty}):{ty})"), injected, style));
                let plain = emit(&source(ty, "x", injected, style).replace("(x)", "x"));
                let decode = |bytes| ClassFile::decode(&mut Reader::new(bytes)).unwrap();
                let annotated = decode(result.classes()[1].classfile_bytes());
                let erased = decode(plain.classes()[1].classfile_bytes());
                let method = |file: &ClassFile<'_>| {
                    file.methods
                        .iter()
                        .position(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
                        .unwrap()
                };
                let a = &annotated.methods[method(&annotated)];
                let b = &erased.methods[method(&erased)];
                assert_eq!(
                    annotated.constant_pool.utf8(a.descriptor_index).unwrap(),
                    if injected {
                        format!("(JD{descriptor}){descriptor}")
                    } else {
                        format!("({descriptor}Lexample/Target;){descriptor}")
                    }
                );
                let ([Attribute::Code(a)], [Attribute::Code(b)]) =
                    (a.attributes.as_slice(), b.attributes.as_slice())
                else {
                    panic!()
                };
                assert_eq!(a, b);
                assert_eq!(a.max_locals, if injected { 5 + width } else { 2 + width });
                let tasty =
                    TastyFile::parse_and_validate_scala_3_9(result.classes()[1].tasty_bytes())
                        .unwrap();
                assert_eq!(
                    tasty
                        .ast_address_index()
                        .unwrap()
                        .iter()
                        .filter(|n| n.tag == TYPED_TAG)
                        .count(),
                    if style == 3 { 4 } else { 2 }
                );
            }
        }
    }
}

#[test]
fn ascribed_argument_research_forms_compose_with_current_operand_trees() {
    for (ty, _, _) in TYPES {
        for expr in expressions(ty) {
            for injected in [false, true] {
                for style in 0..6 {
                    emit(&source(ty, &expr, injected, style));
                }
            }
        }
    }
}
