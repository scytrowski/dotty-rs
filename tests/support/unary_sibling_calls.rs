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

pub(super) fn source(input: &str, output: &str, literal: &str, style: usize) -> String {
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

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = emit_paired_jvm_tasty_batch(
        include_str!("../fixtures/jvm_tasty_unary_sibling_calls/UnaryCalls.scala"),
        "UnaryCalls.scala",
        SOURCE_ID,
    )
    .unwrap();
    assert_eq!(output.classes().len(), 11);
    let directory = std::env::temp_dir().join(format!(
        "dotty-unary-sibling-{label}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(directory.join("example")).unwrap();
    for pair in output.classes() {
        std::fs::write(
            directory.join(pair.classfile_path()),
            pair.classfile_bytes(),
        )
        .unwrap();
        std::fs::write(directory.join(pair.tasty_path()), pair.tasty_bytes()).unwrap();
    }
    directory
}

#[test]
fn unary_sibling_arguments_results_effects_aliases_and_nulls_execute_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    let directory = write_fixture("java");
    let compiled = std::process::Command::new("javac")
        .args(["--release", "21", "-cp"])
        .arg(&directory)
        .arg("-d")
        .arg(&directory)
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_unary_sibling_calls/JavaConsumer.java"
        ))
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let run = std::process::Command::new("java")
        .args(["-Xverify:all", "-ea", "-cp"])
        .arg(&directory)
        .arg("JavaConsumer")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        "OK 1124 checks"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn unary_sibling_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_unary_sibling_calls/run.py"
        ))
        .arg(&directory)
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    let stdout = String::from_utf8(run.stdout).unwrap();
    assert!(stdout.contains("Original Rust unary sibling calls accepted by pinned Scala 3.9"));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn unary_sibling_missing_edges_and_foreign_formals_fail_read_only() {
    use dotty::core::{
        SymbolId, TreeId,
        ast::{AstArena, TreeKind, Typed, Untyped},
    };
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_tasty_pickler::{
        ClassMemberPicklePlan, ClassStatePicklePlan, PickleError, SourceTypedBindings,
    };
    struct Missing<'a> {
        base: &'a dyn SourceTypedBindings,
        removed: TreeId<Untyped>,
    }
    impl SourceTypedBindings for Missing<'_> {
        fn typed_at(&self, s: SourceId, t: TreeId<Untyped>) -> Option<TreeId<Typed>> {
            if t == self.removed {
                None
            } else {
                self.base.typed_at(s, t)
            }
        }
        fn planned_class_symbols(&self) -> &[SymbolId] {
            self.base.planned_class_symbols()
        }
        fn planned_method_symbols(&self) -> &[SymbolId] {
            self.base.planned_method_symbols()
        }
    }
    for (input, literal, _) in &TYPES[..5] {
        for style in [0, 2, 3] {
            with_paired_jvm_tasty_batch_plan(&source(input,input,literal,style),"Unary.scala",SOURCE_ID,|batch| {
                let raw=batch.classes[1].tasty_plan.plan();
                let method=&batch.jvm_unit.classes[1].methods[0];
                let root=method.body.unwrap();
                let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};
                let TreeKind::Select(select)=&raw.typed_ast.get(call.function).kind else {panic!()};
                let ClassMemberPicklePlan::Method {source_tree,..}=raw.members.iter().find(|m|matches!(m,ClassMemberPicklePlan::Method {..})).unwrap() else {panic!()};
                let TreeKind::DefDef(def)=&raw.source_ast.get(*source_tree).kind else {panic!()};
                let rhs=def.rhs.unwrap();
                let TreeKind::Apply(source_call)=&raw.source_ast.get(rhs).kind else {panic!()};
                let TreeKind::Select(source_select)=&raw.source_ast.get(source_call.function).kind else {panic!()};
                let before=raw.store.checkpoint();
                for removed in [rhs,source_call.function,source_select.qualifier,source_call.args[0]] {
                    let bindings=Missing {base:raw.typed_bindings,removed};
                    let candidate=ClassStatePicklePlan {typed_bindings:&bindings,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                    let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
                    assert!(matches!(error,PickleError::BodyBinding {tree,actual:None,..} if tree==removed) || matches!(error,PickleError::MissingBody {..}),"{input}/{style}: {error:?}");
                }
                for mutation in 0..3 {
                    let mut typed=AstArena::new();for (_,node) in raw.typed_ast.iter(){typed.alloc(node.clone());}
                    match mutation {
                        0=>typed.get_mut(call.args[0]).ty=raw.typed_ast.get(batch.jvm_unit.classes[0].methods[0].body.unwrap()).ty,
                        1=>typed.get_mut(select.qualifier).ty=raw.definitions.int,
                        2=>typed.get_mut(root).ty=if *input=="Int" {raw.definitions.boolean}else{raw.definitions.int},
                        _=>unreachable!(),
                    }
                    let candidate=ClassStatePicklePlan {typed_ast:&typed,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                    let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
                    assert!(matches!(error,PickleError::Reference {..}|PickleError::BodyType {..}|PickleError::Unsupported {..}),"{input}/{style}/{mutation}: {error:?}");
                }
                assert_eq!(raw.store.checkpoint(),before);
                batch.classes[1].tasty_plan.pickle().unwrap();
            }).unwrap();
        }
    }
}

#[test]
fn unary_sibling_output_is_deterministic_order_independent_and_limited_read_only() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_tasty_pickler::{
        LimitKind, PickleError, PickleLimits, ProjectionLimits, ValidationLimits,
    };
    for (input, literal, _) in &TYPES[..5] {
        let source = source(input, input, literal, 5);
        let a = emit_paired_jvm_tasty_batch(&source, "Unary.scala", SOURCE_ID).unwrap();
        let b = emit_paired_jvm_tasty_batch(&source, "Unary.scala", SOURCE_ID).unwrap();
        for (a, b) in a.classes().iter().zip(b.classes()) {
            assert_eq!(a.classfile_bytes(), b.classfile_bytes());
            assert_eq!(a.tasty_bytes(), b.tasty_bytes());
        }
        let (target, reader) = source.split_once(";class Reader").unwrap();
        let renamed = format!(
            "package example;class Reader{reader};{}",
            target.strip_prefix("package example;").unwrap()
        )
        .replace("Target", "Provider")
        .replace("Reader", "Client")
        .replace("accept", "forwarded");
        assert_eq!(
            emit_paired_jvm_tasty_batch(&renamed, "Renamed.scala", SOURCE_ID)
                .unwrap()
                .classes()[0]
                .classfile_path(),
            "example/Client.class"
        );
        with_paired_jvm_tasty_batch_plan(&source, "Unary.scala", SOURCE_ID, |batch| {
            let checked = batch.classes[1].tasty_plan;
            let raw = checked.plan();
            let before = raw.store.checkpoint();
            assert_eq!(
                raw.validate_with_limits(ValidationLimits {
                    max_items: 0,
                    ..Default::default()
                })
                .err()
                .unwrap(),
                PickleError::LimitExceeded {
                    kind: LimitKind::Items,
                    limit: 0
                }
            );
            assert!(
                checked
                    .pickle_with_limits(PickleLimits {
                        projection: ProjectionLimits {
                            max_items: 0,
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .is_err()
            );
            assert_eq!(before, raw.store.checkpoint());
            checked.pickle().unwrap();
        })
        .unwrap();
    }
}

#[test]
fn unary_sibling_calls_retain_argument_receiver_and_expression_boundaries() {
    for (input, literal, _) in &TYPES[..5] {
        let original = source(input, input, literal, 3);
        let annotated = original.replace(
            "inner.accept(value)",
            &format!("inner.accept((value: {input}))"),
        );
        emit_paired_jvm_tasty_batch(&annotated, "Unary.scala", SOURCE_ID).unwrap();
        emit_paired_jvm_tasty_batch(
            &original.replace("inner.accept(value)", "inner.accept((value))"),
            "Unary.scala",
            SOURCE_ID,
        )
        .unwrap();
        for body in [
            "this.inner.accept(value)".into(),
            "{inner.accept(value)}".into(),
            "return inner.accept(value)".into(),
            "if true then inner.accept(value) else inner.accept(value)".into(),
            format!("{{val saved: {input} = value;inner.accept(saved)}}"),
            "inner.accept(value,value)".into(),
            "inner.accept()".into(),
        ] {
            let changed = original.replace("inner.accept(value)", &body);
            assert!(
                emit_paired_jvm_tasty_batch(&changed, "Unary.scala", SOURCE_ID).is_err(),
                "{changed}"
            );
        }
        let discarded = original.replace(
            &format!("call(value: {input}): {input}"),
            &format!("call(value: {input}): Unit"),
        );
        assert!(emit_paired_jvm_tasty_batch(&discarded, "Unary.scala", SOURCE_ID).is_err());
        for changed in [
            source(input, input, literal, 0).replace(
                &format!("target: Target,value: {input}"),
                &format!("target: Target,value: {input},unused: Int"),
            ),
            original.replace("def accept(", "private def accept("),
            original.replace(
                "class Target {",
                &format!(
                    "class Target {{def accept(extra: {}): {input} = {literal};",
                    if *input == "Int" { "Boolean" } else { "Int" }
                ),
            ),
        ] {
            assert!(
                emit_paired_jvm_tasty_batch(&changed, "Unary.scala", SOURCE_ID).is_err(),
                "{changed}"
            );
        }
    }
}
