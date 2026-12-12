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

pub(super) fn source(left: &str, right: &str, output: &str, literal: &str, style: usize) -> String {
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

pub(super) fn owned_artifacts(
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

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = emit_paired_jvm_tasty_batch(
        include_str!("../fixtures/jvm_tasty_binary_sibling_calls/BinaryCalls.scala"),
        "BinaryCalls.scala",
        SOURCE_ID,
    )
    .unwrap();
    assert_eq!(output.classes().len(), 3);
    let directory = std::env::temp_dir().join(format!(
        "dotty-binary-sibling-{label}-{}",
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
fn binary_sibling_arguments_results_effects_aliases_and_nulls_execute_on_jdk21() {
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
            "/tests/fixtures/jvm_tasty_binary_sibling_calls/JavaConsumer.java"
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
        "OK 11032 checks"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn binary_sibling_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_binary_sibling_calls/run.py"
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
    assert!(stdout.contains("Original Rust binary sibling calls accepted by pinned Scala 3.9"));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn binary_sibling_swapped_and_repeated_occurrences_keep_exact_order() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_classfile::{attribute::Attribute, class_file::ClassFile, reader::Reader};
    use dotty_jvm_tasty_contract::*;
    for (ty, literal, descriptor) in &TYPES[..5] {
        let width = if ["J", "D"].contains(descriptor) {
            2
        } else {
            1
        };
        for style in [0, 1, 2, 3, 5] {
            for repeated in [false, true] {
                let mut source = source(ty, ty, ty, literal, style);
                source = source.replace(
                    "accept(left,right)",
                    if repeated {
                        "accept(left,left)"
                    } else {
                        "accept(right,left)"
                    },
                );
                // A reference caller needs only one primitive formal for repeated operands.
                if repeated && style == 0 {
                    source = source.replace(
                        &format!("target: Target,left: {ty},right: {ty}"),
                        &format!("target: Target,left: {ty}"),
                    );
                }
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
                let [Attribute::Code(code)] = method.attributes.as_slice() else {
                    panic!()
                };
                let left = match style {
                    0 => 2,
                    5 => 3,
                    _ => 1,
                };
                let right = match style {
                    0 | 1 => 2 + width,
                    5 => 5 + width,
                    _ => 1 + width,
                };
                let start = if style >= 3 {
                    4
                } else {
                    load(
                        "A",
                        match style {
                            0 => 1,
                            1 => 1 + width,
                            2 => 1 + 2 * width,
                            _ => unreachable!(),
                        },
                    )
                    .len()
                };
                let first = load(descriptor, if repeated { left } else { right });
                let second = load(descriptor, left);
                assert_eq!(
                    &code.code[start..start + first.len() + second.len()],
                    [first.clone(), second].concat()
                );
                with_paired_jvm_tasty_batch_plan(&source, "Binary.scala", SOURCE_ID, |batch| {
                    let plans: Vec<_> = batch.classes.iter().map(|p| p.tasty_plan).collect();
                    let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
                    let mut bad = artifacts.clone();
                    let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
                    // A valid primitive opcode loading a different caller slot is still wrong.
                    let at = offset + start + usize::from(first.len() == 2);
                    bad.classfiles[1].classfile_bytes[at] = if first.len() == 2 {
                        0
                    } else {
                        load(descriptor, 0)[0]
                    };
                    assert!(matches!(
                        validate_jvm_tasty_batch_artifacts(&proof, bad),
                        Err(JvmTastyContractError::BatchArtifact {
                            phase: "cross-class invocation",
                            ..
                        })
                    ));
                })
                .unwrap();
            }
        }
    }
}

#[test]
fn binary_sibling_argument_receiver_and_expression_boundaries_remain_explicit() {
    for (ty, literal, _) in &TYPES[..5] {
        let original = source(ty, ty, ty, literal, 3);
        let annotated = original.replace(
            "inner.accept(left,right)",
            &format!("inner.accept(left,(right: {ty}))"),
        );
        emit_paired_jvm_tasty_batch(&annotated, "Binary.scala", SOURCE_ID).unwrap();
        emit_paired_jvm_tasty_batch(
            &original.replace("inner.accept(left,right)", "inner.accept((left),right)"),
            "Binary.scala",
            SOURCE_ID,
        )
        .unwrap();
        emit_paired_jvm_tasty_batch(
            &original.replace("inner.accept(left,right)", "inner.accept(left,(right))"),
            "Binary.scala",
            SOURCE_ID,
        )
        .unwrap();
        for body in [
            "this.inner.accept(left,right)".into(),
            "{inner.accept(left,right)}".into(),
            "return inner.accept(left,right)".into(),
            "if true then inner.accept(left,right) else inner.accept(left,right)".into(),
            format!("{{val saved: {ty} = right;inner.accept(left,saved)}}"),
            "inner.accept(left)".into(),
            "inner.accept(left,right,left)".into(),
        ] {
            let changed = original.replace("inner.accept(left,right)", &body);
            assert!(
                emit_paired_jvm_tasty_batch(&changed, "Binary.scala", SOURCE_ID).is_err(),
                "{changed}"
            );
        }
        for changed in [
            original.replace("def accept(", "private def accept("),
            original.replace(
                &format!("call(left: {ty},right: {ty}): {ty}"),
                &format!("call(left: {ty},right: {ty}): Unit"),
            ),
            source(ty, ty, ty, literal, 0).replace(
                &format!("target: Target,left: {ty},right: {ty}"),
                &format!("target: Target,left: {ty},right: {ty},unused: Int"),
            ),
            original.replace(
                "class Target {",
                &format!(
                    "class Target {{def accept(extra: {}): {ty} = {literal};",
                    if *ty == "Int" { "Boolean" } else { "Int" }
                ),
            ),
        ] {
            assert!(
                emit_paired_jvm_tasty_batch(&changed, "Binary.scala", SOURCE_ID).is_err(),
                "{changed}"
            );
        }
    }
}

#[test]
fn binary_sibling_missing_edges_and_foreign_formals_fail_read_only() {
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
            with_paired_jvm_tasty_batch_plan(&source(input,input,input,literal,style),"Binary.scala",SOURCE_ID,|batch| {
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
                for removed in [rhs,source_call.function,source_select.qualifier,source_call.args[0],source_call.args[1]] {
                    let bindings=Missing {base:raw.typed_bindings,removed};
                    let candidate=ClassStatePicklePlan {typed_bindings:&bindings,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                    let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
                    assert!(matches!(error,PickleError::BodyBinding {tree,actual:None,..} if tree==removed) || matches!(error,PickleError::MissingBody {..}),"{input}/{style}: {error:?}");
                }
                for mutation in 0..4 {
                    let mut typed=AstArena::new();for (_,node) in raw.typed_ast.iter(){typed.alloc(node.clone());}
                    match mutation {
                        0=>typed.get_mut(call.args[0]).ty=raw.typed_ast.get(batch.jvm_unit.classes[0].methods[0].body.unwrap()).ty,
                        1=>typed.get_mut(select.qualifier).ty=raw.definitions.int,
                        2=>typed.get_mut(root).ty=if *input=="Int" {raw.definitions.boolean}else{raw.definitions.int},
                        3=>typed.get_mut(call.args[1]).ty=raw.typed_ast.get(batch.jvm_unit.classes[0].methods[0].body.unwrap()).ty,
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
fn binary_sibling_output_is_deterministic_order_independent_and_limited_read_only() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_tasty_pickler::{
        LimitKind, PickleError, PickleLimits, ProjectionLimits, ValidationLimits,
    };
    for (input, literal, _) in &TYPES[..5] {
        let source = source(input, input, input, literal, 5);
        let a = emit_paired_jvm_tasty_batch(&source, "Binary.scala", SOURCE_ID).unwrap();
        let b = emit_paired_jvm_tasty_batch(&source, "Binary.scala", SOURCE_ID).unwrap();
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
        with_paired_jvm_tasty_batch_plan(&source, "Binary.scala", SOURCE_ID, |batch| {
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
fn binary_sibling_cannot_reuse_one_typed_leaf_for_two_source_arguments() {
    use dotty::core::ast::{AstArena, TreeKind};
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_tasty_pickler::{ClassStatePicklePlan, PickleError};
    let source =
        source("Long", "Long", "Long", "0L", 0).replace("accept(left,right)", "accept(left,left)");
    with_paired_jvm_tasty_batch_plan(&source,"Binary.scala",SOURCE_ID,|batch| {
        let raw=batch.classes[1].tasty_plan.plan();
        let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();
        let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};
        assert_ne!(call.args[0],call.args[1]);
        let mut typed=AstArena::new();for (_,node) in raw.typed_ast.iter(){typed.alloc(node.clone());}
        let TreeKind::Apply(changed)=&mut typed.get_mut(root).kind else {panic!()};
        changed.args[1]=changed.args[0];
        let before=raw.store.checkpoint();
        let candidate=ClassStatePicklePlan{typed_ast:&typed,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
        assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::RepeatedExpression{tree}) if tree==call.args[0]));
        assert_eq!(before,raw.store.checkpoint());
        batch.classes[1].tasty_plan.pickle().unwrap();
    }).unwrap();
}
