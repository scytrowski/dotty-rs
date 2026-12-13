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

// FNV-1a is only a compact byte-regression fingerprint, not an integrity proof.
// These constants were measured from main at 95f7f50ef8 before this feature.
fn baseline_fingerprint(output: &dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts) -> u64 {
    output
        .classes()
        .iter()
        .flat_map(|p| p.classfile_bytes().iter().chain(p.tasty_bytes()))
        .fold(0xcbf29ce484222325, |h, b| {
            (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
        })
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
            assert!(result.is_ok(), "{ty}, style {style}: {result:?}");
            if ty == "Int" {
                assert_eq!(
                    baseline_fingerprint(&result.unwrap()),
                    [
                        0xe2f0d3e9b16baaab,
                        0xe2f0d3e9b16baaab,
                        0xff0aa93f3f436452,
                        0xff0aa93f3f436452,
                        0x9f381a67aebaa028,
                        0x4ddfaede87d866a2,
                        0x8a1716f309cfadc0,
                    ][style]
                );
            }
        }
    }
    let setter = emit_paired_jvm_tasty_batch(
        include_str!("../fixtures/jvm_tasty_constructor_injection/CounterOwner.scala"),
        "CounterOwner.scala",
        SOURCE_ID,
    )
    .unwrap();
    assert_eq!(baseline_fingerprint(&setter), 0x0669e0e06ca9a332);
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
            let other_method = (1..=u16::MAX).find(|i| {
                matches!(file.constant_pool.get(dotty_classfile::constant_pool::ConstantPoolIndex(*i)),
                    Some(dotty_classfile::constant_pool::ConstantPoolEntry::Methodref {name_and_type_index, ..})
                    if file.constant_pool.name_and_type(*name_and_type_index).unwrap().0 == "<init>")
            }).unwrap().to_be_bytes();
            with_paired_jvm_tasty_batch_plan(&source, "Results.scala", SOURCE_ID, |batch| {
                let plans: Vec<_> = batch.classes.iter().map(|c| c.tasty_plan).collect();
                let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
                let before = batch.jvm_unit.store.checkpoint();
                validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
                for mutation in 0..9 {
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
                        7 => bytes[offset + invoke + 1..offset + invoke + 3]
                            .copy_from_slice(&other_method),
                        8 if style != 0 => {
                            bytes[offset + 2..offset + 4].copy_from_slice(&other_method)
                        }
                        8 => bytes[offset + invoke + 3] = if opcode == 0xb1 { 0xb0 } else { 0xb1 },
                        _ => unreachable!(),
                    }
                    let error = validate_jvm_tasty_batch_artifacts(&proof, bad)
                        .expect_err(&format!("{ty}/{style}/{mutation}"));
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

#[test]
fn noarg_result_extensions_keep_nested_calls_and_new_receiver_forms_rejected() {
    for (ty, literal) in RESULTS {
        let base = source(ty, literal, 0);
        // Whole-call primitive/Unit ascriptions now retain their original TYPED
        // nodes through the ascribed-result contract; other positions stay bounded.
        emit_paired_jvm_tasty_batch(
            &base.replace("= target.get()", &format!("= (target.get(): {ty})")),
            "Results.scala",
            SOURCE_ID,
        )
        .unwrap();
        for changed in [
            base.replace("read(target: Target)", "read(target: Target, unused: Int)"),
            base.replace("read(target: Target)", "read(unused: Long, target: Target)"),
            base.replace("= target.get()", "= return target.get()"),
            base.replace("= target.get()", "= {target.get()}"),
            base.replace(
                "= target.get()",
                "= if true then target.get() else target.get()",
            ),
            source(ty, literal, 2).replace("= inner.get()", "= this.inner.get()"),
        ] {
            assert!(
                emit_paired_jvm_tasty_batch(&changed, "Results.scala", SOURCE_ID).is_err(),
                "{changed}"
            );
        }
        if ty != "Unit" {
            let discarded = base.replace(
                &format!("read(target: Target): {ty}"),
                "read(target: Target): Unit",
            );
            assert!(emit_paired_jvm_tasty_batch(&discarded, "Results.scala", SOURCE_ID).is_err());
        }
    }
}

#[test]
fn noarg_results_preserve_determinism_order_identity_and_read_only_limits() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_tasty_pickler::{
        LimitKind, PickleError, PickleLimits, ProjectionLimits, ValidationLimits,
    };
    for (ty, literal) in RESULTS {
        let original = source(ty, literal, 3);
        let a = emit_paired_jvm_tasty_batch(&original, "Results.scala", SOURCE_ID).unwrap();
        let b = emit_paired_jvm_tasty_batch(&original, "Results.scala", SOURCE_ID).unwrap();
        for (a, b) in a.classes().iter().zip(b.classes()) {
            assert_eq!(a.classfile_bytes(), b.classfile_bytes());
            assert_eq!(a.tasty_bytes(), b.tasty_bytes());
        }
        let (target, reader) = original.split_once(";class Reader").unwrap();
        let renamed = format!(
            "package example;class Reader{reader};{}",
            target.strip_prefix("package example;").unwrap()
        )
        .replace("Target", "Provider")
        .replace("Reader", "Client")
        .replace("get", "fetch");
        let reordered = emit_paired_jvm_tasty_batch(&renamed, "Renamed.scala", SOURCE_ID).unwrap();
        assert_eq!(
            reordered.classes()[0].classfile_path(),
            "example/Client.class"
        );
        with_paired_jvm_tasty_batch_plan(&original, "Results.scala", SOURCE_ID, |batch| {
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
            assert_eq!(raw.store.checkpoint(), before);
            checked.pickle().unwrap();
        })
        .unwrap();
    }
}

fn write_noarg_fixture(label: &str) -> std::path::PathBuf {
    let output = emit_paired_jvm_tasty_batch(
        include_str!("../fixtures/jvm_tasty_noarg_results/CrossClassResults.scala"),
        "CrossClassResults.scala",
        SOURCE_ID,
    )
    .unwrap();
    assert_eq!(output.classes().len(), 11);
    let directory = std::env::temp_dir().join(format!(
        "dotty-noarg-results-{label}-{}",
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
fn noarg_results_execute_effects_once_preserve_values_aliasing_and_nulls_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    let directory = write_noarg_fixture("java");
    let compiled = std::process::Command::new("javac")
        .args(["--release", "21", "-cp"])
        .arg(&directory)
        .arg("-d")
        .arg(&directory)
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_noarg_results/JavaConsumer.java"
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
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "OK 428 checks");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn noarg_results_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_noarg_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_noarg_results/run.py"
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
    assert!(stdout.contains("Original Rust noarg results accepted by pinned Scala 3.9"));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn noarg_forged_result_and_receiver_identity_fail_without_mutating_session() {
    use dotty::core::ast::{AstArena, TreeKind};
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_tasty_pickler::{ClassStatePicklePlan, PickleError};
    for (ty, literal) in RESULTS {
        with_paired_jvm_tasty_batch_plan(
            &source(ty, literal, 0),
            "Results.scala",
            SOURCE_ID,
            |batch| {
                let raw = batch.classes[1].tasty_plan.plan();
                let before = raw.store.checkpoint();
                let root = batch.jvm_unit.classes[1].methods[0].body.unwrap();
                for mutation in 0..2 {
                    let mut typed = AstArena::new();
                    for (_, tree) in raw.typed_ast.iter() {
                        typed.alloc(tree.clone());
                    }
                    if mutation == 0 {
                        typed.get_mut(root).ty = if ty == "Int" {
                            raw.definitions.boolean
                        } else {
                            raw.definitions.int
                        };
                    } else {
                        let TreeKind::Apply(call) = &typed.get(root).kind else {
                            panic!()
                        };
                        let TreeKind::Select(select) = typed.get(call.function).kind else {
                            panic!()
                        };
                        // A canonical primitive type cannot impersonate the exact
                        // reference formal's TermRef and owner evidence.
                        typed.get_mut(select.qualifier).ty = raw.definitions.int;
                    }
                    let candidate = ClassStatePicklePlan {
                        typed_ast: &typed,
                        source: raw.source.clone(),
                        constructor: raw.constructor.clone(),
                        ..*raw
                    };
                    let error = candidate
                        .validate()
                        .and_then(|p| p.validate_method_bodies())
                        .unwrap_err();
                    assert!(
                        matches!(
                            error,
                            PickleError::BodyType { .. }
                                | PickleError::Unsupported { .. }
                                | PickleError::Reference { .. }
                        ),
                        "{ty}/{mutation}: {error:?}"
                    );
                    assert_eq!(raw.store.checkpoint(), before);
                }
                batch.classes[1].tasty_plan.pickle().unwrap();
            },
        )
        .unwrap();
    }
}
