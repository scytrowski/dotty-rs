use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch;

const SOURCE_ID: SourceId = SourceId::from_index(2501);
const TYPES: [(&str, &str, &str); 6] = [
    ("Int", "7", "I"),
    ("Boolean", "true", "Z"),
    ("Long", "9000000000L", "J"),
    ("Float", "-0.0f", "F"),
    ("Double", "4.9e-324", "D"),
    ("Unit", "()", "V"),
];

fn source(input: &str, output: &str, literal: &str, style: usize) -> String {
    let (constructor, field, params, receiver) = match style {
        0 | 1 => (
            "".into(),
            "",
            format!("target: Target,value: {input}"),
            "target",
        ),
        2 => (
            "".into(),
            "",
            format!("value: {input},target: Target"),
            "target",
        ),
        3 | 4 => (
            "(target: Target)".into(),
            "private val inner: Target = target;",
            format!("value: {input}"),
            "inner",
        ),
        5 => (
            "(target: Target)".into(),
            "private val inner: Target = target;",
            format!("unusedLong: Long,unusedDouble: Double,value: {input},unusedInt: Int"),
            "inner",
        ),
        _ => unreachable!(),
    };
    let constructor: String = constructor;
    let body = if [1, 4].contains(&style) {
        format!("({receiver}.accept(value))")
    } else {
        format!("{receiver}.accept(value)")
    };
    let target_body = if input == output { "value" } else { literal };
    format!(
        "package example;class Target {{def accept(value: {input}): {output} = {target_body}}};class Reader{constructor} {{{field}def call({params}): {output} = {body}}}"
    )
}

#[test]
fn unary_sibling_matrix_emits_all_180_existing_source_forms() {
    for (input, _, _) in &TYPES[..5] {
        for (output, literal, _) in TYPES {
            for style in 0..6 {
                assert!(
                    emit_paired_jvm_tasty_batch(
                        &source(input, output, literal, style),
                        "Unary.scala",
                        SOURCE_ID
                    )
                    .is_ok()
                );
            }
        }
    }
}

#[test]
fn unary_sibling_tasty_records_one_exact_parameter_and_result() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_tasty::tasty::*;
    for (input, _, _) in &TYPES[..5] {
        for (output, literal, _) in TYPES {
            for style in 0..6 {
                let source = source(input, output, literal, style);
                with_paired_jvm_tasty_batch_plan(&source, "Unary.scala", SOURCE_ID, |batch| {
                    let pickled = batch.classes[1].tasty_plan.pickle().unwrap();
                    let file = TastyFile::parse_and_validate_scala_3_9(pickled.bytes()).unwrap();
                    let index = file.ast_address_index().unwrap();
                    let names: Vec<_> = index
                        .iter()
                        .filter(|n| n.tag == SELECTIN_TAG)
                        .filter_map(|n| {
                            file.render_signed_name(n.decode_select_in().unwrap().name)
                                .unwrap()
                        })
                        .collect();
                    assert!(names.contains(&RenderedSignedName::Signed {
                        original: "accept".into(),
                        signature: RenderedNameSignature {
                            result: format!("scala.{output}"),
                            parameters: vec![RenderedParamSig::TermParameter(format!(
                                "scala.{input}"
                            ))]
                        }
                    }));
                })
                .unwrap_or_else(|e| panic!("{input}/{output}/{style}: {e:?}"));
            }
        }
    }
}

#[test]
fn unary_sibling_encoded_calls_authenticate_slots_opcodes_refs_and_bounds() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_classfile::{
        attribute::Attribute,
        class_file::ClassFile,
        constant_pool::{ConstantPoolEntry, ConstantPoolIndex},
        reader::Reader,
    };
    use dotty_jvm_tasty_contract::*;
    for (input, _, input_descriptor) in &TYPES[..5] {
        let width = if ["Long", "Double"].contains(input) {
            2
        } else {
            1
        };
        let compact = match *input {
            "Int" | "Boolean" => 0x1a,
            "Long" => 0x1e,
            "Float" => 0x22,
            "Double" => 0x26,
            _ => unreachable!(),
        };
        for (output, literal, result_descriptor) in TYPES {
            for style in [0, 2, 3, 5] {
                let source = source(input, output, literal, style);
                let output =
                    emit_paired_jvm_tasty_batch(&source, "Unary.scala", SOURCE_ID).unwrap();
                let artifacts = JvmTastyBatchArtifacts {
                    classfiles: output
                        .classes()
                        .iter()
                        .map(|p| JvmTastyClassFileArtifact {
                            classfile_path: p.classfile_path().into(),
                            classfile_bytes: p.classfile_bytes().into(),
                        })
                        .collect(),
                    sidecars: output
                        .classes()
                        .iter()
                        .map(|p| JvmTastySidecarArtifact {
                            tasty_path: p.tasty_path().into(),
                            tasty_bytes: p.tasty_bytes().into(),
                        })
                        .collect(),
                };
                let bytes = &artifacts.classfiles[1].classfile_bytes;
                let file = ClassFile::decode(&mut Reader::new(bytes)).unwrap();
                let method = file
                    .methods
                    .iter()
                    .find(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
                    .unwrap();
                let params = match style {
                    0 => format!("Lexample/Target;{input_descriptor}"),
                    2 => format!("{input_descriptor}Lexample/Target;"),
                    3 => input_descriptor.to_string(),
                    5 => format!("JD{input_descriptor}I"),
                    _ => unreachable!(),
                };
                assert_eq!(
                    file.constant_pool.utf8(method.descriptor_index).unwrap(),
                    format!("({params}){result_descriptor}")
                );
                let [Attribute::Code(code)] = method.attributes.as_slice() else {
                    panic!()
                };
                assert_eq!(code.max_stack, 1 + width);
                assert_eq!(
                    code.max_locals,
                    if style == 5 {
                        6 + width
                    } else if style == 3 {
                        1 + width
                    } else {
                        2 + width
                    }
                );
                let argument = if style >= 3 { 4 } else { 1 };
                let slot = if style == 0 {
                    2
                } else if style == 5 {
                    5
                } else {
                    1
                };
                let invoke = argument + if slot < 4 { 1 } else { 2 };
                assert_eq!(
                    code.code[0],
                    if style >= 3 {
                        0x2a
                    } else if style == 2 {
                        0x2a + 1 + width as u8
                    } else {
                        0x2b
                    }
                );
                if slot < 4 {
                    assert_eq!(code.code[argument], compact + slot);
                } else {
                    assert_eq!(
                        &code.code[argument..argument + 2],
                        &[
                            match *input {
                                "Int" | "Boolean" => 0x15,
                                "Long" => 0x16,
                                "Float" => 0x17,
                                "Double" => 0x18,
                                _ => unreachable!(),
                            },
                            slot
                        ]
                    );
                }
                assert_eq!(code.code[invoke], 0xb6);
                assert_eq!(code.code.len(), invoke + 4);
                let return_opcode = match result_descriptor {
                    "I" | "Z" => 0xac,
                    "J" => 0xad,
                    "F" => 0xae,
                    "D" => 0xaf,
                    "V" => 0xb1,
                    _ => unreachable!(),
                };
                assert_eq!(code.code[invoke + 3], return_opcode);
                let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
                let other=(1..=u16::MAX).find(|i|matches!(file.constant_pool.get(ConstantPoolIndex(*i)),Some(ConstantPoolEntry::Methodref {name_and_type_index,..}) if file.constant_pool.name_and_type(*name_and_type_index).unwrap().0=="<init>")).unwrap().to_be_bytes();
                with_paired_jvm_tasty_batch_plan(&source, "Unary.scala", SOURCE_ID, |batch| {
                    let plans: Vec<_> = batch.classes.iter().map(|p| p.tasty_plan).collect();
                    let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
                    let before = batch.jvm_unit.store.checkpoint();
                    validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
                    for mutation in 0..9 {
                        let mut bad = artifacts.clone();
                        let bytes = &mut bad.classfiles[1].classfile_bytes;
                        match mutation {
                            0 => bytes[offset] = 0x2a,
                            1 => {
                                bytes[offset + argument] = if compact == 0x1e { 0x1b } else { 0x1f }
                            }
                            2 if slot >= 4 => bytes[offset + argument + 1] = 4,
                            2 => bytes[offset + argument] = compact,
                            3 => bytes[offset + invoke] = 0xb7,
                            4 => {
                                bytes[offset + invoke + 3] =
                                    if return_opcode == 0xac { 0xad } else { 0xac }
                            }
                            5 => bytes[offset - 7] += 1,
                            6 => bytes[offset - 5] += 1,
                            7 => bytes[offset + invoke + 1..offset + invoke + 3]
                                .copy_from_slice(&other),
                            8 if style >= 3 => {
                                bytes[offset + 2..offset + 4].copy_from_slice(&other)
                            }
                            8 => bytes[offset - 7] = 0,
                            _ => unreachable!(),
                        }
                        // Field receiver already starts with aload_0; use a different load.
                        if mutation == 0 && style >= 3 {
                            bytes[offset] = 0x2b;
                        }
                        let error = validate_jvm_tasty_batch_artifacts(&proof, bad)
                            .expect_err("forged unary call");
                        assert!(
                            matches!(
                                error,
                                JvmTastyContractError::BatchArtifact {
                                    class_index: 1,
                                    phase: "cross-class invocation",
                                    ..
                                }
                            ),
                            "{input}/{result_descriptor}/{style}/{mutation}: {error:?}"
                        );
                        assert_eq!(batch.jvm_unit.store.checkpoint(), before);
                    }
                    validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
                })
                .unwrap();
            }
        }
    }
}
