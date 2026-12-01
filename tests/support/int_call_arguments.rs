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
        for expression in [
            format!("x {op} 3"),
            format!("(x {op} 3) {op} (x {op} 2)"),
            format!("32768 {op} 3"),
        ] {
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
        for expression in [
            format!("x {op} 3"),
            format!("(x {op} 3) {op} (x {op} 2)"),
            format!("32768 {op} 3"),
        ] {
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

#[test]
fn int_argument_matrix_preserves_all_result_and_mixed_operand_categories() {
    let types = [
        ("Int", "7"),
        ("Boolean", "true"),
        ("Long", "4294967297L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
        ("Unit", "()"),
    ];
    let mut cases = 0;
    for op in ["+", "-", "*", "/", "%"] {
        for (result, literal) in types {
            for (other, _) in &types[..5] {
                for position in 0..2 {
                    for field in [false, true] {
                        let (constructor, state, receiver, params) = if field {
                            (
                                "(target: Target)",
                                "private val inner: Target = target;",
                                "inner",
                                format!(
                                    "noiseLong: Long,noiseDouble: Double,left: Int,other: {other}"
                                ),
                            )
                        } else {
                            (
                                "",
                                "",
                                "target",
                                format!("left: Int,target: Target,other: {other}"),
                            )
                        };
                        let (formals, args) = if position == 0 {
                            (format!("x: Int,y: {other}"), format!("left {op} 3,other"))
                        } else {
                            (format!("x: {other},y: Int"), format!("other,left {op} 3"))
                        };
                        let source = format!(
                            "package example;class Target {{def accept({formals}): {result} = {literal}}};class Reader{constructor} {{{state}def call({params}): {result} = {receiver}.accept({args})}}"
                        );
                        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                            &source,
                            "Matrix.scala",
                            SOURCE_ID,
                        )
                        .unwrap_or_else(|e| panic!("{source}: {e:?}"));
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 600);
}

#[test]
fn int_arguments_reject_adjacent_expression_forms_and_preserve_determinism() {
    for expression in [
        "x & 3",
        "(x: Int) + 3",
        "{val saved: Int = x;saved + 3}",
        "(if (x > 0) x else 0) + 3",
        "target.accept(x) + 3",
        "x.+(3)",
    ] {
        let source = source(expression, 1);
        assert!(
            dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                &source,
                "Bounds.scala",
                SOURCE_ID
            )
            .is_err(),
            "{source}"
        );
    }
    let source = source("(x + 3) * (x - 2)", 4);
    let a =
        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(&source, "Stable.scala", SOURCE_ID)
            .unwrap();
    let b =
        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(&source, "Stable.scala", SOURCE_ID)
            .unwrap();
    assert_eq!(a, b);
    let (target, reader) = source.split_once(";class Reader").unwrap();
    let renamed = format!(
        "package example;class Reader{reader};{}",
        target.strip_prefix("package example;").unwrap()
    )
    .replace("Target", "Provider")
    .replace("Reader", "Client")
    .replace("accept", "forwarded");
    let renamed = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        &renamed,
        "Renamed.scala",
        SOURCE_ID,
    )
    .unwrap();
    assert_eq!(
        renamed.classes()[0].classfile_path(),
        "example/Client.class"
    );
}

#[test]
fn int_argument_bindings_operator_identity_and_repeated_leaves_are_checked_read_only() {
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
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
        &source("x + x", 1),
        "Identity.scala",
        SOURCE_ID,
        |batch| {
            let checked = batch.classes[1].tasty_plan;
            let raw = checked.plan();
            let before = raw.store.checkpoint();
            let root = batch.jvm_unit.classes[1].methods[0].body.unwrap();
            let TreeKind::Apply(call) = &raw.typed_ast.get(root).kind else { panic!() };
            let argument = call.args[0];
            let TreeKind::Apply(operator) = &raw.typed_ast.get(argument).kind else { panic!() };
            let TreeKind::Select(select) = &raw.typed_ast.get(operator.function).kind else { panic!() };
            let source_argument = raw.source_ast.iter().find_map(|(id, _)| {
                (raw.typed_bindings.typed_at(SOURCE_ID, id) == Some(argument)).then_some(id)
            }).unwrap();
            let TreeKind::PhaseSpecific(dotty::core::ast::UntypedNode::InfixOp(infix)) =
                &raw.source_ast.get(source_argument).kind else { panic!() };
            for removed in [source_argument, infix.left, infix.right] {
                let missing = Missing { base: raw.typed_bindings, removed };
                let candidate = ClassStatePicklePlan {
                    typed_bindings: &missing, source: raw.source.clone(),
                    constructor: raw.constructor.clone(), ..*raw
                };
                assert!(matches!(
                    candidate.validate().and_then(|p| p.validate_method_bodies()),
                    Err(PickleError::BodyBinding { tree, actual: None, .. }) if tree == removed
                ));
            }
            for mutation in 0..5 {
                let mut typed = AstArena::new();
                for (_, node) in raw.typed_ast.iter() { typed.alloc(node.clone()); }
                match mutation {
                    0 => {
                        let TreeKind::Apply(op) = &mut typed.get_mut(argument).kind else { panic!() };
                        op.args[0] = select.qualifier;
                    }
                    1 => typed.get_mut(argument).ty = raw.definitions.boolean,
                    2 => {
                        let TreeKind::Select(s) = &mut typed.get_mut(operator.function).kind else { panic!() };
                        let TreeKind::Ident(i) = &raw.typed_ast.get(select.qualifier).kind else { panic!() };
                        s.name = i.name;
                    }
                    3 => {
                        let target_root = batch.jvm_unit.classes[0].methods[0].body.unwrap();
                        typed.get_mut(select.qualifier).ty = raw.typed_ast.get(target_root).ty;
                    }
                    4 => typed.get_mut(operator.function).ty = raw.typed_ast.get(call.function).ty,
                    _ => unreachable!(),
                }
                let candidate = ClassStatePicklePlan {
                    typed_ast: &typed, source: raw.source.clone(),
                    constructor: raw.constructor.clone(), ..*raw
                };
                let error = candidate.validate().and_then(|p| p.validate_method_bodies()).unwrap_err();
                match mutation {
                    0 => assert!(matches!(error, PickleError::RepeatedExpression { tree } if tree == select.qualifier)),
                    1 => assert!(matches!(error, PickleError::BodyType { tree, .. } if tree == argument)),
                    2 => assert!(matches!(error, PickleError::SourceShape { .. })),
                    3 => assert!(matches!(error, PickleError::Unsupported { .. })),
                    4 => assert!(matches!(error, PickleError::Reference { reason: dotty_tasty_pickler::ReferenceError::NotRegistered, .. })),
                    _ => unreachable!(),
                }
                assert_eq!(before, raw.store.checkpoint());
            }
            let error = checked.pickle_with_limits(PickleLimits {
                projection: ProjectionLimits { max_expression_depth: 0, ..Default::default() },
                ..Default::default()
            }).unwrap_err();
            assert_eq!(error, PickleError::LimitExceeded { kind: LimitKind::ExpressionDepth, limit: 0 });
            assert_eq!(before, raw.store.checkpoint());
            checked.pickle().unwrap();
        },
    ).unwrap();
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        include_str!("../fixtures/jvm_tasty_int_arguments/IntArguments.scala"),
        "IntArguments.scala",
        SOURCE_ID,
    )
    .unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dotty-int-call-arguments-{label}-{}",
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
fn int_arguments_overflow_order_effects_and_exception_precedence_execute_on_jdk21() {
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
            "/tests/fixtures/jvm_tasty_int_arguments/JavaConsumer.java"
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
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        "OK 2128 checks"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn int_arguments_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_int_arguments/run.py"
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
        stdout.contains("Original Rust Int arithmetic argument calls accepted by pinned Scala 3.9")
    );
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
