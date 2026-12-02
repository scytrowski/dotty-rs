use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2510);

fn source(
    ty: &str,
    literal: &str,
    mutable: bool,
    explicit: bool,
    field_receiver: bool,
    expression: Option<&str>,
) -> String {
    let (constructor, field, params, receiver) = if field_receiver {
        (
            "(target: Target)",
            "private val inner: Target = target;",
            "",
            "inner",
        )
    } else {
        ("", "", "target: Target", "target")
    };
    let operand = expression.unwrap_or(if explicit { "this.seed" } else { "seed" });
    let kind = if mutable { "var" } else { "val" };
    format!(
        "package example;class Target {{def accept(x: {ty}): {ty} = x}};class Reader{constructor} {{{field}private {kind} seed: {ty} = {literal};def call({params}): {ty} = {receiver}.accept({operand})}}"
    )
}

#[test]
fn private_primitive_fields_are_sibling_call_operands() {
    for (ty, literal) in [
        ("Int", "32768"),
        ("Boolean", "true"),
        ("Long", "4294967297L"),
        ("Float", "-0.0f"),
        ("Double", "-0.0d"),
    ] {
        for mutable in [false, true] {
            for explicit in [false, true] {
                for field_receiver in [false, true] {
                    let mut expressions = vec![None];
                    if ty == "Int" {
                        expressions
                            .extend([Some("seed + 3"), Some("(this.seed + 3) * (seed - 2)")]);
                    }
                    for expression in expressions {
                        let source =
                            source(ty, literal, mutable, explicit, field_receiver, expression);
                        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                            &source,
                            "FieldArguments.scala",
                            SOURCE_ID,
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
}

#[test]
fn field_argument_matrix_preserves_exact_mixed_categories_and_results() {
    let types = [
        ("Int", "7"),
        ("Boolean", "true"),
        ("Long", "4294967297L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
        ("Unit", "()"),
    ];
    let mut cases = 0;
    for (left, first) in &types[..5] {
        for (right, second) in &types[..5] {
            for (result, literal) in types {
                for injected in [false, true] {
                    let (ctor, alias, params, receiver) = if injected {
                        (
                            "(target: Target)",
                            "private val inner: Target = target;",
                            "noise: Long,wide: Double",
                            "inner",
                        )
                    } else {
                        ("", "", "target: Target", "target")
                    };
                    // Put primitive fields on both sides of the alias to exercise
                    // constructor source order independently of field category.
                    let text = format!(
                        "package example;class Target {{def accept(a: {left},b: {right}): {result} = {literal}}};class Reader{ctor} {{private val first: {left} = {first};{alias}private var second: {right} = {second};def call({params}): {result} = {receiver}.accept(first,this.second)}}"
                    );
                    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                        &text,
                        "Matrix.scala",
                        SOURCE_ID,
                    )
                    .unwrap();
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 300);
}

#[test]
fn field_argument_bytes_names_loads_widths_and_bounds_are_audited() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_jvm_tasty_contract::*;
    for (ty, literal, width) in [
        ("Int", "7", 1),
        ("Boolean", "true", 1),
        ("Long", "4294967297L", 2),
        ("Float", "-0.0f", 1),
        ("Double", "4.9e-324", 2),
    ] {
        for injected in [false, true] {
            let (ctor, alias, params, receiver, start) = if injected {
                (
                    "(target: Target)",
                    "private val inner: Target = target;",
                    "",
                    "inner",
                    4,
                )
            } else {
                ("", "", "target: Target", "target", 1)
            };
            let source = format!(
                "package example;class Target {{def accept(a: {ty},b: {ty}): {ty} = b}};class Reader{ctor} {{{alias}private val seed: {ty} = {literal};private var other: {ty} = {literal};def call({params}): {ty} = {receiver}.accept(seed,this.other)}}"
            );
            let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                &source,
                "Bytes.scala",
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
            let [Attribute::Code(code)] = method.attributes.as_slice() else {
                panic!()
            };
            assert_eq!(code.max_stack, 1 + 2 * width);
            assert_eq!(code.max_locals, if injected { 1 } else { 2 });
            assert!(code.exception_table.is_empty());
            assert_eq!(
                [
                    code.code[start],
                    code.code[start + 1],
                    code.code[start + 4],
                    code.code[start + 5]
                ],
                [0x2a, 0xb4, 0x2a, 0xb4]
            );
            let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
            let invoke = start + 8;
            let field = &code.code[start + 2..start + 4];
            let other = &code.code[start + 6..start + 8];
            let target = &code.code[invoke + 1..invoke + 3];
            assert_ne!(field, other);
            with_paired_jvm_tasty_batch_plan(&source, "Bytes.scala", SOURCE_ID, |batch| {
                let plans: Vec<_> = batch.classes.iter().map(|p| p.tasty_plan).collect();
                let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
                let before = batch.jvm_unit.store.checkpoint();
                for mutation in 0..10 {
                    let mut bad = artifacts.clone();
                    let b = &mut bad.classfiles[1].classfile_bytes;
                    match mutation {
                        0 => b[offset + start] = 0x2b,
                        1 => b[offset + start + 1] = 0xb2,
                        2 => b[offset + start + 2..offset + start + 4].copy_from_slice(other),
                        3 => b[offset + start + 6..offset + start + 8].copy_from_slice(field),
                        4 => b[offset + start + 2..offset + start + 4].copy_from_slice(target),
                        5 => b[offset + start + 2..offset + start + 4].fill(0),
                        6 => b[offset - 7] += 1,
                        7 => b[offset - 5] += 1,
                        8 => b[offset + invoke] = 0xb7,
                        9 => b[offset + start + 4] = 0x03,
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
                        "{ty}/{injected}/{mutation}"
                    );
                    assert_eq!(before, batch.jvm_unit.store.checkpoint());
                }
                validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
            })
            .unwrap();
        }
    }
}

#[test]
fn field_argument_identity_bindings_and_limits_fail_read_only() {
    use dotty::core::{
        SymbolId, TreeId,
        ast::{AstArena, TreeKind, Typed, Untyped},
    };
    use dotty_tasty_pickler::{
        ClassStatePicklePlan, LimitKind, PickleError, PickleLimits, ProjectionLimits,
        SourceTypedBindings,
    };
    struct Missing<'a> {
        base: &'a dyn SourceTypedBindings,
        removed: TreeId<Untyped>,
    }
    impl SourceTypedBindings for Missing<'_> {
        fn typed_at(&self, source: SourceId, tree: TreeId<Untyped>) -> Option<TreeId<Typed>> {
            if tree == self.removed {
                None
            } else {
                self.base.typed_at(source, tree)
            }
        }
        fn planned_class_symbols(&self) -> &[SymbolId] {
            self.base.planned_class_symbols()
        }
        fn planned_method_symbols(&self) -> &[SymbolId] {
            self.base.planned_method_symbols()
        }
    }
    let source = "package example;class Target {private val seed: Int = 3;def read(): Int = seed;def accept(a: Int,b: Int): Int = b};class Reader {private var seed: Int = 7;def call(target: Target): Int = target.accept(this.seed,seed)}";
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(source,"Identity.scala",SOURCE_ID,|batch| {
        let checked=batch.classes[1].tasty_plan;
        let raw=checked.plan();
        let before=raw.store.checkpoint();
        let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();
        let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};
        let TreeKind::Select(select)=&raw.typed_ast.get(call.args[0]).kind else {panic!()};
        for tree in [call.args[0],call.args[1],select.qualifier] {
            let removed=raw.source_ast.iter().find_map(|(id,_)|(raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(tree)).then_some(id)).unwrap();
            let missing=Missing{base:raw.typed_bindings,removed};
            let candidate=ClassStatePicklePlan{typed_bindings:&missing,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
            assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual:None,..}) if tree==removed));
        }
        for mutation in 0..4 {
            let mut typed=AstArena::new();for (_,node) in raw.typed_ast.iter(){typed.alloc(node.clone());}
            match mutation {
                0=>typed.get_mut(select.qualifier).ty=raw.definitions.int,
                1=>{
                    let foreign=batch.jvm_unit.classes[0].methods[0].body.unwrap();
                    typed.get_mut(call.args[0]).ty=raw.typed_ast.get(foreign).ty;
                },
                2=>{
                    let TreeKind::Apply(c)=&mut typed.get_mut(root).kind else {panic!()};c.args[1]=call.args[0];
                },
                3=>{
                    let TreeKind::Select(s)=&mut typed.get_mut(call.args[0]).kind else {panic!()};
                    let TreeKind::Select(target)=&raw.typed_ast.get(call.function).kind else {panic!()};s.name=target.name;
                },
                _=>unreachable!(),
            }
            let candidate=ClassStatePicklePlan{typed_ast:&typed,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
            let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
            match mutation {
                0=>assert!(matches!(error,PickleError::Reference{reason:dotty_tasty_pickler::ReferenceError::Owner,..})),
                1=>assert!(matches!(error,PickleError::Reference{reason:dotty_tasty_pickler::ReferenceError::NotRegistered,..})),
                2=>assert!(matches!(error,PickleError::Unsupported{..}), "{error:?}"),
                3=>assert!(matches!(error,PickleError::SourceShape{..})),
                _=>unreachable!(),
            }
            assert_eq!(before,raw.store.checkpoint());
        }
        assert_eq!(checked.pickle_with_limits(PickleLimits{projection:ProjectionLimits{max_expression_depth:0,..Default::default()},..Default::default()}).unwrap_err(),PickleError::LimitExceeded{kind:LimitKind::ExpressionDepth,limit:0});
        assert_eq!(before,raw.store.checkpoint());
        checked.pickle().unwrap();
    }).unwrap();
}

#[test]
fn field_arguments_preserve_shadowing_determinism_and_unsupported_boundaries() {
    let source = "package example;class Target {def accept(a: Int,b: Int): Int = b};class Reader {private val seed: Int = 7;def call(seed: Int,target: Target): Int = target.accept(seed,this.seed)}";
    let a =
        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(source, "Stable.scala", SOURCE_ID)
            .unwrap();
    let b =
        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(source, "Stable.scala", SOURCE_ID)
            .unwrap();
    assert_eq!(a, b);
    for expression in [
        "(seed)",
        "(seed: Int)",
        "{val local: Int = seed;local}",
        "this.seed & 3",
        "target.accept(seed)",
    ] {
        let text = self::source("Int", "7", true, false, false, Some(expression));
        assert!(
            dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                &text,
                "Bounds.scala",
                SOURCE_ID
            )
            .is_err(),
            "{expression}"
        );
    }
    let conditional = self::source(
        "Int",
        "7",
        true,
        false,
        false,
        Some("if (seed > 0) seed else 0"),
    );
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        &conditional,
        "Conditional.scala",
        SOURCE_ID,
    )
    .unwrap();
    let renamed = source
        .replace("Target", "Provider")
        .replace("Reader", "Client")
        .replace("seed", "state")
        .replace("accept", "forwarded");
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(&renamed, "Renamed.scala", SOURCE_ID)
        .unwrap();
}

#[test]
fn injected_receiver_constructor_rejects_changed_primitive_initialization() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_jvm_tasty_contract::*;
    let source = source("Long", "4294967297L", true, false, true, None);
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        &source,
        "Constructor.scala",
        SOURCE_ID,
    )
    .unwrap();
    let artifacts = super::binary_sibling_calls::owned_artifacts(&output);
    let bytes = &artifacts.classfiles[1].classfile_bytes;
    let file = ClassFile::decode(&mut Reader::new(bytes)).unwrap();
    let constructor = file
        .methods
        .iter()
        .find(|m| file.constant_pool.utf8(m.name_index) == Ok("<init>"))
        .unwrap();
    let [Attribute::Code(code)] = constructor.attributes.as_slice() else {
        panic!()
    };
    assert_eq!(code.max_stack, 3);
    assert_eq!(code.max_locals, 2);
    assert_eq!(&code.code[4..7], &[0x2a, 0x2b, 0xb5]);
    assert_eq!(&code.code[9..11], &[0x2a, 0x14]);
    let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
        &source,
        "Constructor.scala",
        SOURCE_ID,
        |batch| {
            let plans: Vec<_> = batch.classes.iter().map(|p| p.tasty_plan).collect();
            let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
            let before = batch.jvm_unit.store.checkpoint();
            for mutation in 0..8 {
                let mut bad = artifacts.clone();
                let b = &mut bad.classfiles[1].classfile_bytes;
                match mutation {
                    0 => b[offset + 5] = 0x2a,
                    1 => b[offset + 6] = 0xb3,
                    2 => b[offset + 7..offset + 9].copy_from_slice(&code.code[14..16]),
                    3 => b[offset + 10] = 0x13,
                    4 => b[offset + 9] = 0x2b,
                    5 => b[offset + 16] = 0x00,
                    6 => b[offset - 7] += 1,
                    7 => b[offset - 5] += 1,
                    _ => unreachable!(),
                }
                assert!(
                    matches!(
                        validate_jvm_tasty_batch_artifacts(&proof, bad),
                        Err(JvmTastyContractError::BatchArtifact {
                            class_index: 1,
                            phase: "reference-field initializer",
                            ..
                        })
                    ),
                    "{mutation}"
                );
                assert_eq!(before, batch.jvm_unit.store.checkpoint());
            }
            validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
        },
    )
    .unwrap();
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        include_str!("../fixtures/jvm_tasty_field_arguments/FieldArguments.scala"),
        "FieldArguments.scala",
        SOURCE_ID,
    )
    .unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dotty-field-call-arguments-{label}-{}",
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
fn field_arguments_state_bits_order_and_exception_precedence_execute_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    let directory = write_fixture("java");
    let compile = std::process::Command::new("javac")
        .args(["--release", "21", "-cp"])
        .arg(&directory)
        .arg("-d")
        .arg(&directory)
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_field_arguments/JavaConsumer.java"
        ))
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "{}",
        String::from_utf8_lossy(&compile.stderr)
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
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "OK 495 checks");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn field_arguments_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_field_arguments/run.py"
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
    assert!(
        stdout
            .contains("Original Rust primitive field argument calls accepted by pinned Scala 3.9")
    );
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
