use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch;

const SOURCE_ID: SourceId = SourceId::from_index(2502);
const TYPES: [(&str, &str, &str); 6] = [
    ("Int", "7", "I"),
    ("Boolean", "true", "Z"),
    ("Long", "9000000000L", "J"),
    ("Float", "-0.0f", "F"),
    ("Double", "4.9e-324", "D"),
    ("Unit", "()", "V"),
];

fn source(left: &str, right: &str, output: &str, literal: &str, style: usize) -> String {
    let (constructor, field, params, receiver) = match style {
        0 => (
            "",
            "",
            format!("target: Target,left: {left},right: {right}"),
            "target",
        ),
        1 => (
            "",
            "",
            format!("left: {left},target: Target,right: {right}"),
            "target",
        ),
        2 => (
            "",
            "",
            format!("left: {left},right: {right},target: Target"),
            "target",
        ),
        3 | 4 => (
            "(target: Target)",
            "private val inner: Target = target;",
            format!("left: {left},right: {right}"),
            "inner",
        ),
        5 => (
            "(target: Target)",
            "private val inner: Target = target;",
            format!(
                "noiseLong: Long,left: {left},noiseDouble: Double,right: {right},noiseInt: Int"
            ),
            "inner",
        ),
        _ => unreachable!(),
    };
    let call = format!("{receiver}.accept(left,right)");
    let body = if style == 4 {
        format!("({call})")
    } else {
        call
    };
    let target_body = if right == output { "right" } else { literal };
    format!(
        "package example;class Target {{def accept(left: {left},right: {right}): {output} = {target_body}}};class Reader{constructor} {{{field}def call({params}): {output} = {body}}}"
    )
}

#[test]
fn binary_sibling_public_paired_output_accepts_six_receiver_forms() {
    assert_eq!(TYPES.len(), 6);
    for style in 0..6 {
        assert!(
            emit_paired_jvm_tasty_batch(
                &source("Int", "Long", "Long", "0L", style),
                "Binary.scala",
                SOURCE_ID
            )
            .is_ok()
        );
    }
}

#[test]
fn existing_unary_artifact_fingerprints_are_frozen_before_binary_support() {
    for style in 0..6 {
        let output = emit_paired_jvm_tasty_batch(
            &super::unary_sibling_calls::source("Long", "Double", "4.9e-324", style),
            "Unary.scala",
            SourceId::from_index(2501),
        )
        .unwrap();
        let hash = output
            .classes()
            .iter()
            .flat_map(|p| p.classfile_bytes().iter().chain(p.tasty_bytes()))
            .fold(0xcbf29ce484222325u64, |h, b| {
                (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
            });
        assert_eq!(
            hash,
            [
                0xb731fdb13b56fc2d,
                0xb731fdb13b56fc2d,
                0x65b39b132e1ede3b,
                0x1888fccd34bc9b71,
                0x1888fccd34bc9b71,
                0x4aab2ad695f800d9
            ][style]
        );
    }
}

#[test]
fn binary_sibling_tasty_has_two_ordered_parameters_in_all_900_source_forms() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_tasty::tasty::*;
    for (left, _, _) in &TYPES[..5] {
        for (right, _, _) in &TYPES[..5] {
            for (output, literal, _) in TYPES {
                for style in 0..6 {
                    with_paired_jvm_tasty_batch_plan(
                        &source(left, right, output, literal, style),
                        "Binary.scala",
                        SOURCE_ID,
                        |batch| {
                            let pickled = batch.classes[1].tasty_plan.pickle().unwrap();
                            let file =
                                TastyFile::parse_and_validate_scala_3_9(pickled.bytes()).unwrap();
                            let names: Vec<_> = file
                                .ast_address_index()
                                .unwrap()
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
                                    parameters: vec![
                                        RenderedParamSig::TermParameter(format!("scala.{left}")),
                                        RenderedParamSig::TermParameter(format!("scala.{right}"))
                                    ],
                                }
                            }));
                        },
                    )
                    .unwrap_or_else(|e| panic!("{left}/{right}/{output}/{style}: {e:?}"));
                }
            }
        }
    }
}

fn owned_artifacts(
    output: &dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts,
) -> dotty_jvm_tasty_contract::JvmTastyBatchArtifacts {
    use dotty_jvm_tasty_contract::*;
    JvmTastyBatchArtifacts {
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
    }
}

fn load(descriptor: &str, slot: u8) -> Vec<u8> {
    let (opcode, compact) = match descriptor {
        "I" | "Z" => (0x15, 0x1a),
        "J" => (0x16, 0x1e),
        "F" => (0x17, 0x22),
        "D" => (0x18, 0x26),
        "A" => (0x19, 0x2a),
        _ => unreachable!(),
    };
    if slot <= 3 {
        vec![compact + slot]
    } else {
        vec![opcode, slot]
    }
}

#[test]
fn binary_sibling_encoded_matrix_authenticates_order_slots_targets_and_bounds() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_classfile::{
        attribute::Attribute,
        class_file::ClassFile,
        constant_pool::{ConstantPoolEntry, ConstantPoolIndex},
        reader::Reader,
    };
    use dotty_jvm_tasty_contract::*;
    for (left, _, ld) in &TYPES[..5] {
        for (right, _, rd) in &TYPES[..5] {
            let lw = if ["J", "D"].contains(ld) { 2 } else { 1 };
            let rw = if ["J", "D"].contains(rd) { 2 } else { 1 };
            for (output, literal, result) in TYPES {
                for style in 0..6 {
                    let source = source(left, right, output, literal, style);
                    let output =
                        emit_paired_jvm_tasty_batch(&source, "Binary.scala", SOURCE_ID).unwrap();
                    let artifacts = owned_artifacts(&output);
                    let bytes = &artifacts.classfiles[1].classfile_bytes;
                    let file = ClassFile::decode(&mut Reader::new(bytes)).unwrap();
                    let method = file
                        .methods
                        .iter()
                        .find(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
                        .unwrap();
                    let (params, receiver, ls, rs, locals) = match style {
                        0 => (
                            format!("Lexample/Target;{ld}{rd}"),
                            1,
                            2,
                            2 + lw,
                            2 + lw + rw,
                        ),
                        1 => (
                            format!("{ld}Lexample/Target;{rd}"),
                            1 + lw,
                            1,
                            2 + lw,
                            2 + lw + rw,
                        ),
                        2 => (
                            format!("{ld}{rd}Lexample/Target;"),
                            1 + lw + rw,
                            1,
                            1 + lw,
                            2 + lw + rw,
                        ),
                        3 | 4 => (format!("{ld}{rd}"), 0, 1, 1 + lw, 1 + lw + rw),
                        5 => (format!("J{ld}D{rd}I"), 0, 3, 5 + lw, 6 + lw + rw),
                        _ => unreachable!(),
                    };
                    assert_eq!(
                        file.constant_pool.utf8(method.descriptor_index).unwrap(),
                        format!("({params}){result}")
                    );
                    let [Attribute::Code(code)] = method.attributes.as_slice() else {
                        panic!()
                    };
                    assert_eq!(code.max_stack, 1 + u16::from(lw + rw));
                    assert_eq!(code.max_locals, u16::from(locals));
                    assert!(code.exception_table.is_empty());
                    let mut expected = load("A", receiver);
                    if style >= 3 {
                        assert_eq!(code.code[1], 0xb4);
                        let field =
                            ConstantPoolIndex(u16::from_be_bytes([code.code[2], code.code[3]]));
                        let Some(ConstantPoolEntry::Fieldref {
                            class_index,
                            name_and_type_index,
                        }) = file.constant_pool.get(field)
                        else {
                            panic!()
                        };
                        assert_eq!(
                            file.constant_pool.class_name(*class_index).unwrap(),
                            "example/Reader"
                        );
                        assert_eq!(
                            file.constant_pool
                                .name_and_type(*name_and_type_index)
                                .unwrap(),
                            ("inner", "Lexample/Target;")
                        );
                        expected.extend_from_slice(&code.code[1..4]);
                    }
                    let first = expected.len();
                    expected.extend(load(ld, ls));
                    let second = expected.len();
                    expected.extend(load(rd, rs));
                    let invoke = expected.len();
                    assert_eq!(code.code[invoke], 0xb6);
                    let target = ConstantPoolIndex(u16::from_be_bytes([
                        code.code[invoke + 1],
                        code.code[invoke + 2],
                    ]));
                    let Some(ConstantPoolEntry::Methodref {
                        class_index,
                        name_and_type_index,
                    }) = file.constant_pool.get(target)
                    else {
                        panic!()
                    };
                    assert_eq!(
                        file.constant_pool.class_name(*class_index).unwrap(),
                        "example/Target"
                    );
                    assert_eq!(
                        file.constant_pool
                            .name_and_type(*name_and_type_index)
                            .unwrap(),
                        ("accept", format!("({ld}{rd}){result}").as_str())
                    );
                    expected.extend_from_slice(&code.code[invoke..invoke + 3]);
                    let ret = match result {
                        "I" | "Z" => 0xac,
                        "J" => 0xad,
                        "F" => 0xae,
                        "D" => 0xaf,
                        "V" => 0xb1,
                        _ => unreachable!(),
                    };
                    expected.push(ret);
                    assert_eq!(code.code, expected);
                    let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
                    let other=(1..=u16::MAX).find(|i|matches!(file.constant_pool.get(ConstantPoolIndex(*i)),Some(ConstantPoolEntry::Methodref{name_and_type_index,..}) if file.constant_pool.name_and_type(*name_and_type_index).unwrap().0=="<init>")).unwrap().to_be_bytes();
                    with_paired_jvm_tasty_batch_plan(&source, "Binary.scala", SOURCE_ID, |batch| {
                        let plans: Vec<_> = batch.classes.iter().map(|p| p.tasty_plan).collect();
                        let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
                        let before = batch.jvm_unit.store.checkpoint();
                        for mutation in 0..11 {
                            let mut bad = artifacts.clone();
                            let b = &mut bad.classfiles[1].classfile_bytes;
                            match mutation {
                                0 => b[offset] = if receiver == 0 { 0x2b } else { 0x2a },
                                1 => b[offset + first] = 0x2a,
                                2 => b[offset + second] = 0x2a,
                                3 => {
                                    let i = offset + first + usize::from(ls >= 4);
                                    b[i] = if ls >= 4 { 0 } else { load(ld, 0)[0] };
                                }
                                4 => {
                                    let i = offset + second + usize::from(rs >= 4);
                                    b[i] = if rs >= 4 { 0 } else { load(rd, 0)[0] };
                                }
                                5 => b[offset + invoke] = 0xb7,
                                6 => b[offset + invoke + 3] = if ret == 0xac { 0xad } else { 0xac },
                                7 => b[offset - 7] += 1,
                                8 => b[offset - 5] += 1,
                                9 => b[offset + invoke + 1..offset + invoke + 3]
                                    .copy_from_slice(&other),
                                10 if style >= 3 => {
                                    b[offset + 2..offset + 4].copy_from_slice(&other)
                                }
                                10 => b[offset - 7] = 0,
                                _ => unreachable!(),
                            }
                            let error =
                                validate_jvm_tasty_batch_artifacts(&proof, bad).unwrap_err();
                            assert!(
                                matches!(
                                    error,
                                    JvmTastyContractError::BatchArtifact {
                                        class_index: 1,
                                        phase: "cross-class invocation",
                                        ..
                                    }
                                ),
                                "{left}/{right}/{result}/{style}/{mutation}: {error:?}"
                            );
                            assert_eq!(before, batch.jvm_unit.store.checkpoint());
                        }
                        validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
                    })
                    .unwrap();
                }
            }
        }
    }
}
