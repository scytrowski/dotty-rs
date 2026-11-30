use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch;

const SOURCE_ID: SourceId = SourceId::from_index(2500);
const RESULTS: [(&str, &str); 6] = [
    ("Int", "7"),
    ("Boolean", "true"),
    ("Long", "9000000000L"),
    ("Float", "-0.0f"),
    ("Double", "4.9e-324"),
    ("Unit", "()"),
];

fn source(ty: &str, literal: &str, style: usize) -> String {
    let (constructor, field, parameters, receiver) = match style {
        0 | 1 => ("", "", "target: Target", "target"),
        2 | 3 => (
            "(target: Target)",
            "private val inner: Target = target;",
            "",
            "inner",
        ),
        4 => (
            "(target: Target)",
            "private val inner: Target = target;",
            "unused: Int",
            "inner",
        ),
        5 => (
            "(target: Target)",
            "private val inner: Target = target;",
            "unused: Long",
            "inner",
        ),
        6 => (
            "(target: Target)",
            "private val inner: Target = target;",
            "i: Int, b: Boolean, l: Long, f: Float, d: Double",
            "inner",
        ),
        _ => unreachable!(),
    };
    let body = if [1, 3].contains(&style) {
        format!("({receiver}.get())")
    } else {
        format!("{receiver}.get()")
    };
    format!(
        "package example;class Target {{def get(): {ty} = {literal}}};class Reader{constructor} {{{field}def read({parameters}): {ty} = {body}}}"
    )
}

#[test]
fn noarg_result_matrix_emits_all_six_results_in_seven_existing_forms() {
    for (ty, literal) in RESULTS {
        for style in 0..7 {
            let result = emit_paired_jvm_tasty_batch(
                &source(ty, literal, style),
                "Results.scala",
                SOURCE_ID,
            );
            assert_eq!(result.is_ok(), true, "{ty}, style {style}: {result:?}");
        }
    }
}

#[test]
fn noarg_tasty_selections_preserve_exact_result_and_owner() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_tasty::tasty::*;
    for (ty, literal) in RESULTS {
        for style in 0..7 {
            with_paired_jvm_tasty_batch_plan(
                &source(ty, literal, style),
                "Results.scala",
                SOURCE_ID,
                |batch| {
                    let validated = batch.classes[1].tasty_plan.plan().validate().unwrap();
                    let output = validated.pickle().unwrap();
                    let file = TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
                    let index = file.ast_address_index().unwrap();
                    let signed: Vec<_> = index
                        .iter()
                        .filter(|n| n.tag == SELECTIN_TAG)
                        .filter_map(|n| {
                            file.names()
                                .render_signed_name(n.decode_select_in().unwrap().name)
                                .unwrap()
                        })
                        .collect();
                    assert!(
                        signed.contains(&RenderedSignedName::Signed {
                            original: "get".into(),
                            signature: RenderedNameSignature {
                                result: format!("scala.{ty}"),
                                parameters: vec![],
                            }
                        }),
                        "{ty}: {signed:?}"
                    );
                },
            )
            .unwrap();
        }
    }
}

#[test]
fn noarg_bytecode_authenticates_return_bounds_receiver_and_method_reference() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_classfile::{attribute::Attribute, class_file::ClassFile, reader::Reader};
    use dotty_jvm_tasty_contract::*;
    for ((ty, literal), (descriptor, opcode, stack)) in RESULTS.into_iter().zip([
        ("I", 0xac, 1),
        ("Z", 0xac, 1),
        ("J", 0xad, 2),
        ("F", 0xae, 1),
        ("D", 0xaf, 2),
        ("V", 0xb1, 1),
    ]) {
        for style in [0, 2, 5, 6] {
            let source = source(ty, literal, style);
            let output = emit_paired_jvm_tasty_batch(&source, "Results.scala", SOURCE_ID).unwrap();
            let artifacts = JvmTastyBatchArtifacts {
                classfiles: output
                    .classes()
                    .iter()
                    .map(|pair| JvmTastyClassFileArtifact {
                        classfile_path: pair.classfile_path().into(),
                        classfile_bytes: pair.classfile_bytes().into(),
                    })
                    .collect(),
                sidecars: output
                    .classes()
                    .iter()
                    .map(|pair| JvmTastySidecarArtifact {
                        tasty_path: pair.tasty_path().into(),
                        tasty_bytes: pair.tasty_bytes().into(),
                    })
                    .collect(),
            };
            let bytes = &artifacts.classfiles[1].classfile_bytes;
            let file = ClassFile::decode(&mut Reader::new(bytes)).unwrap();
            let method = file
                .methods
                .iter()
                .find(|m| file.constant_pool.utf8(m.name_index) == Ok("read"))
                .unwrap();
            let params = match style {
                0 => "Lexample/Target;",
                2 => "",
                5 => "J",
                6 => "IZJFD",
                _ => unreachable!(),
            };
            assert_eq!(
                file.constant_pool.utf8(method.descriptor_index).unwrap(),
                format!("({params}){descriptor}")
            );
            let [Attribute::Code(code)] = method.attributes.as_slice() else {
                panic!()
            };
            assert_eq!(code.max_stack, stack);
            assert_eq!(
                code.max_locals,
                match style {
                    0 => 2,
                    2 => 1,
                    5 => 3,
                    6 => 8,
                    _ => unreachable!(),
                }
            );
            let invoke = if style == 0 { 1 } else { 4 };
            assert_eq!(code.code.len(), invoke + 4);
            assert_eq!(code.code[0], if style == 0 { 0x2b } else { 0x2a });
            assert_eq!(code.code[invoke], 0xb6);
            assert_eq!(*code.code.last().unwrap(), opcode);
            let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
            with_paired_jvm_tasty_batch_plan(&source, "Results.scala", SOURCE_ID, |batch| {
                let plans: Vec<_> = batch.classes.iter().map(|c| c.tasty_plan).collect();
                let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
                let before = batch.jvm_unit.store.checkpoint();
                validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
                for mutation in 0..7 {
                    let mut bad = artifacts.clone();
                    let bytes = &mut bad.classfiles[1].classfile_bytes;
                    match mutation {
                        0 => bytes[offset + invoke + 3] = if opcode == 0xac { 0xad } else { 0xac },
                        1 => bytes[offset - 7] += 1,
                        2 => bytes[offset - 5] += 1,
                        3 => bytes[offset] = 0x2c,
                        4 => bytes[offset + invoke] = 0xb7,
                        5 => {
                            bytes[offset + invoke + 1] = 0;
                            bytes[offset + invoke + 2] = 0;
                        }
                        6 if style != 0 => {
                            bytes[offset + 2] = 0;
                            bytes[offset + 3] = 0;
                        }
                        6 => bytes[offset - 7] = 0,
                        _ => unreachable!(),
                    }
                    let error = validate_jvm_tasty_batch_artifacts(&proof, bad).unwrap_err();
                    assert!(
                        matches!(
                            error,
                            JvmTastyContractError::BatchArtifact { class_index: 1, .. }
                        ),
                        "{ty}/{style}/{mutation}: {error:?}"
                    );
                    assert_eq!(batch.jvm_unit.store.checkpoint(), before);
                }
                validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
            })
            .unwrap();
        }
    }
}
