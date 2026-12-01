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

#[test]
fn int_argument_research_forms_emit_paired_artifacts() {
    for op in ["+", "-", "*", "/", "%"] {
        for expression in [format!("x {op} 3"), format!("(x {op} 3) {op} (x {op} 2)")] {
            for style in 0..6 {
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &source(&expression, style),
                    "IntArguments.scala",
                    SOURCE_ID,
                )
                .unwrap();
            }
        }
    }
}

#[test]
fn nested_argument_stack_bounds_and_encoded_operands_are_exact() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_jvm_tasty_contract::*;
    for style in 0..6 {
        let source = source("(x + 3) * (x - 2)", style);
        let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &source,
            "IntArguments.scala",
            SOURCE_ID,
        )
        .unwrap();
        let artifacts = super::binary_sibling_calls::owned_artifacts(&output);
        let bytes = &artifacts.classfiles[1].classfile_bytes;
        let file = ClassFile::decode(&mut Reader::new(bytes)).unwrap();
        let method = file
            .methods
            .iter()
            .find(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
            .unwrap();
        assert_eq!(
            file.constant_pool.utf8(method.descriptor_index).unwrap(),
            if style == 0 {
                "(I)I"
            } else {
                "(ILexample/Target;)I"
            }
        );
        let [Attribute::Code(code)] = method.attributes.as_slice() else {
            panic!()
        };
        assert_eq!(code.max_stack, [4, 4, 4, 5, 5, 6][style]);
        assert_eq!(code.max_locals, if style == 0 { 2 } else { 3 });
        let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
        let invoke = code.code.len() - 4;
        assert_eq!(code.code[invoke], 0xb6);
        let start = if style == 0 {
            4
        } else if style == 3 {
            2
        } else if style == 5 {
            4
        } else {
            1
        };
        assert_eq!(
            &code.code[start..start + 7],
            &[0x1b, 0x06, 0x60, 0x1b, 0x05, 0x64, 0x68]
        );
        with_paired_jvm_tasty_batch_plan(&source, "IntArguments.scala", SOURCE_ID, |batch| {
            let plans: Vec<_> = batch.classes.iter().map(|p| p.tasty_plan).collect();
            let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
            let before = batch.jvm_unit.store.checkpoint();
            for mutation in 0..10 {
                let mut bad = artifacts.clone();
                let b = &mut bad.classfiles[1].classfile_bytes;
                match mutation {
                    0 => b[offset + start] = 0x03,
                    1 => b[offset + start + 1] = 0x07,
                    2 => b[offset + start + 2] = 0x64,
                    3 => b[offset + start + 6] = 0x60,
                    4 => b[offset - 7] += 1,
                    5 => b[offset - 5] += 1,
                    6 => b[offset + invoke] = 0xb7,
                    7 => b[offset + invoke + 1..offset + invoke + 3].fill(0),
                    8 => b[offset + invoke + 3] = 0xad,
                    9 => b[offset] = if style == 0 { 0x2b } else { 0x2a },
                    _ => unreachable!(),
                }
                assert!(
                    matches!(
                        validate_jvm_tasty_batch_artifacts(&proof, bad),
                        Err(JvmTastyContractError::BatchArtifact {
                            class_index: 1,
                            phase: "cross-class invocation",
                            ..
                        })
                    ),
                    "{style}/{mutation}"
                );
                assert_eq!(before, batch.jvm_unit.store.checkpoint());
            }
            validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
        })
        .unwrap();
    }
}
