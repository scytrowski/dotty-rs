use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2512);
const EXPRESSIONS: [&str; 10] = [
    "!a",
    "!(!a)",
    "a & flag",
    "a | this.flag",
    "a ^ flag",
    "!(a & this.flag)",
    "(!a | flag) ^ (a & !this.flag)",
    "a & true",
    "false | a",
    "!this.flag",
];

fn source(expression: &str, injected: bool, style: usize) -> String {
    let (constructor, alias, receiver, params) = if injected {
        (
            "(target: Target)",
            "private val inner: Target = target;",
            "inner",
            "noiseLong: Long,noiseDouble: Double,a: Boolean",
        )
    } else {
        ("", "", "target", "a: Boolean,target: Target")
    };
    let (signature, arguments, result) = match style {
        0 => ("b: Boolean", expression.to_owned(), "b"),
        1 => ("l: Boolean,r: Boolean", format!("{expression},true"), "l"),
        2 => ("l: Boolean,r: Boolean", format!("false,{expression}"), "r"),
        3 => (
            "l: Boolean,r: Boolean",
            format!("{expression},{expression}"),
            "r",
        ),
        4 => (
            "l: Long,r: Boolean",
            format!("4294967297L,{expression}"),
            "r",
        ),
        5 => ("l: Boolean,r: Double", format!("{expression},-0.0d"), "l"),
        _ => unreachable!(),
    };
    format!(
        "package example;class Target {{def accept({signature}): Boolean = {result}}};class Reader{constructor} {{{alias}private var flag: Boolean = true;def call({params}): Boolean = {receiver}.accept({arguments})}}"
    )
}

#[test]
fn boolean_argument_research_forms_emit_paired_output() {
    for expression in EXPRESSIONS {
        for injected in [false, true] {
            for style in 0..6 {
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &source(expression, injected, style),
                    "BooleanArguments.scala",
                    SOURCE_ID,
                )
                .unwrap();
            }
        }
    }
}

#[test]
fn boolean_argument_matrix_preserves_mixed_types_results_and_both_positions() {
    let types = [
        ("Int", "7"),
        ("Boolean", "true"),
        ("Long", "4294967297L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
        ("Unit", "()"),
    ];
    let mut cases = 0;
    for expression in [
        "!a",
        "a & flag",
        "a | this.flag",
        "(!a | flag) ^ (a & !this.flag)",
    ] {
        for (result, literal) in types {
            for (other, _) in &types[..5] {
                for position in 0..2 {
                    for injected in [false, true] {
                        let (ctor, alias, recv, params) = if injected {
                            (
                                "(target: Target)",
                                "private val inner: Target = target;",
                                "inner",
                                format!("noise: Long,wide: Double,a: Boolean,other: {other}"),
                            )
                        } else {
                            (
                                "",
                                "",
                                "target",
                                format!("a: Boolean,other: {other},target: Target"),
                            )
                        };
                        let (signature, args) = if position == 0 {
                            (
                                format!("left: Boolean,right: {other}"),
                                format!("{expression},other"),
                            )
                        } else {
                            (
                                format!("left: {other},right: Boolean"),
                                format!("other,{expression}"),
                            )
                        };
                        let source = format!(
                            "package example;class Target {{def accept({signature}): {result} = {literal}}};class Reader{ctor} {{{alias}private var flag: Boolean = true;def call({params}): {result} = {recv}.accept({args})}}"
                        );
                        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                            &source,
                            "Matrix.scala",
                            SOURCE_ID,
                        )
                        .unwrap();
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 480);
    for injected in [false, true] {
        for reverse in [false, true] {
            let (ctor, alias, recv, params) = if injected {
                (
                    "(target: Target)",
                    "private val inner: Target = target;",
                    "inner",
                    "x: Int,a: Boolean",
                )
            } else {
                ("", "", "target", "x: Int,a: Boolean,target: Target")
            };
            let (sig, args, result) = if reverse {
                ("left: Boolean,right: Int", "!a,x + 3", "right")
            } else {
                ("left: Int,right: Boolean", "x + 3,!a", "left")
            };
            let text = format!(
                "package example;class Target {{def accept({sig}): Int = {result}}};class Reader{ctor} {{{alias}def call({params}): Int = {recv}.accept({args})}}"
            );
            dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                &text,
                "Mixed.scala",
                SOURCE_ID,
            )
            .unwrap();
        }
    }
}

#[test]
fn boolean_argument_opcodes_formals_fieldrefs_negation_and_bounds_are_exact() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_jvm_tasty_contract::*;
    for injected in [false, true] {
        for style in 0..6 {
            let source = source("!(a & this.flag)", injected, style);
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
            assert_eq!(code.max_stack, [3, 3, 4, 4, 5, 4][style]);
            assert_eq!(code.max_locals, if injected { 6 } else { 3 });
            assert!(code.exception_table.is_empty());
            let start = (if injected { 4 } else { 1 })
                + match style {
                    2 => 1,
                    4 => 3,
                    _ => 0,
                };
            let load = if injected { vec![0x15, 5] } else { vec![0x1b] };
            let field = start + load.len();
            assert_eq!(&code.code[start..field], load.as_slice());
            assert_eq!(&code.code[field..field + 2], &[0x2a, 0xb4]);
            assert_eq!(&code.code[field + 4..field + 7], &[0x7e, 0x04, 0x82]);
            let invoke = code.code.len() - 4;
            let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
            dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
                &source,
                "Bytes.scala",
                SOURCE_ID,
                |batch| {
                    let plans: Vec<_> = batch.classes.iter().map(|p| p.tasty_plan).collect();
                    let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
                    let before = batch.jvm_unit.store.checkpoint();
                    for mutation in 0..11 {
                        let mut bad = artifacts.clone();
                        let b = &mut bad.classfiles[1].classfile_bytes;
                        match mutation {
                            0 => b[offset + start] = 0x03,
                            1 => b[offset + field] = 0x2b,
                            2 => b[offset + field + 2..offset + field + 4].fill(0),
                            3 => b[offset + field + 4] = 0x80,
                            4 => b[offset + field + 5] = 0x03,
                            5 => b[offset + field + 6] = 0x7e,
                            6 => b[offset - 7] += 1,
                            7 => b[offset - 5] += 1,
                            8 => b[offset + invoke] = 0xb7,
                            9 => b[offset + invoke + 1..offset + invoke + 3].fill(0),
                            10 => b[offset + invoke + 3] = 0xad,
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
                            "{injected}/{style}/{mutation}"
                        );
                        assert_eq!(before, batch.jvm_unit.store.checkpoint());
                    }
                    validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
                },
            )
            .unwrap();
        }
    }
}

#[test]
fn boolean_argument_identity_bindings_repeated_nodes_and_limits_fail_read_only() {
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
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(&source("!a",false,3),"Identity.scala",SOURCE_ID,|batch| {
        let checked=batch.classes[1].tasty_plan;let raw=checked.plan();
        let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();
        let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};
        let argument=call.args[0];let TreeKind::Select(not)=&raw.typed_ast.get(argument).kind else {panic!()};
        let before=raw.store.checkpoint();
        for tree in [argument,not.qualifier] {
            let removed=raw.source_ast.iter().find_map(|(id,_)|(raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(tree)).then_some(id)).unwrap();
            let missing=Missing{base:raw.typed_bindings,removed};
            let candidate=ClassStatePicklePlan{typed_bindings:&missing,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
            assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual:None,..}) if tree==removed));
        }
        for mutation in 0..4 {
            let mut typed=AstArena::new();for (_,node) in raw.typed_ast.iter(){typed.alloc(node.clone());}
            match mutation {
                0=>typed.get_mut(argument).ty=raw.definitions.boolean,
                1=>typed.get_mut(argument).ty=raw.typed_ast.get(call.function).ty,
                2=>{let TreeKind::Apply(c)=&mut typed.get_mut(root).kind else {panic!()};c.args[1]=argument;},
                3=>{let TreeKind::Select(s)=&mut typed.get_mut(argument).kind else {panic!()};let TreeKind::Ident(a)=&raw.typed_ast.get(not.qualifier).kind else {panic!()};s.name=a.name;},
                _=>unreachable!(),
            }
            let candidate=ClassStatePicklePlan{typed_ast:&typed,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
            let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
            match mutation {
                0=>assert!(matches!(error,PickleError::BodyType{tree,..} if tree==argument)),
                1|3=>assert!(matches!(error,PickleError::Reference{reason:dotty_tasty_pickler::ReferenceError::NotRegistered,..}),"{error:?}"),
                2=>assert!(matches!(error,PickleError::RepeatedExpression{tree} if tree==argument)),
                _=>unreachable!(),
            }
            assert_eq!(before,raw.store.checkpoint());
        }
        assert_eq!(checked.pickle_with_limits(PickleLimits{projection:ProjectionLimits{max_expression_depth:0,..Default::default()},..Default::default()}).unwrap_err(),PickleError::LimitExceeded{kind:LimitKind::ExpressionDepth,limit:0});
        assert_eq!(before,raw.store.checkpoint());checked.pickle().unwrap();
    }).unwrap();
}

#[test]
fn boolean_arguments_preserve_scope_determinism_and_operator_boundaries() {
    for expression in ["(a)", "(this.flag)"] {
        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &source(expression, false, 0),
            "Bounds.scala",
            SOURCE_ID,
        )
        .unwrap();
    }
    for expression in [
        "{val local: Boolean = a;!local}",
        "target.accept(a)",
        "a.&(flag)",
    ] {
        assert!(
            dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                &source(expression, false, 0),
                "Bounds.scala",
                SOURCE_ID
            )
            .is_err(),
            "{expression}"
        );
    }
    for expression in [
        "a & (flag: Boolean)",
        "(!a)",
        "(!(!a))",
        "!(a)",
        "!(this.flag)",
        "(a & flag)",
        "((!a | flag) ^ (a & !this.flag))",
        "!true",
        "false ^ true",
        "if (a) flag else false",
        "a && flag",
        "a || flag",
        "a == flag",
        "a != flag",
        "a ^ (7 > 3)",
    ] {
        let source = source(expression, false, 0);
        let a = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &source,
            "Stable.scala",
            SOURCE_ID,
        )
        .unwrap();
        let b = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &source,
            "Stable.scala",
            SOURCE_ID,
        )
        .unwrap();
        assert_eq!(a, b);
        let (target, reader) = source.split_once(";class Reader").unwrap();
        let renamed = format!(
            "package example;class Reader{reader};{}",
            target.strip_prefix("package example;").unwrap()
        )
        .replace("Target", "Provider")
        .replace("Reader", "Client")
        .replace("flag", "state")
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
}

#[test]
fn binary_boolean_argument_result_operator_and_operand_identities_are_canonical() {
    use dotty::core::ast::{AstArena, TreeKind};
    use dotty_tasty_pickler::{ClassStatePicklePlan, PickleError};
    for op in ["&", "|", "^"] {
        dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(&source(&format!("a {op} a"),false,0),"Identity.scala",SOURCE_ID,|batch| {
            let raw=batch.classes[1].tasty_plan.plan();let before=raw.store.checkpoint();
            let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();
            let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};let argument=call.args[0];
            let TreeKind::Apply(operator)=&raw.typed_ast.get(argument).kind else {panic!()};
            let TreeKind::Select(selected)=&raw.typed_ast.get(operator.function).kind else {panic!()};
            for mutation in 0..4 {
                let mut typed=AstArena::new();for (_,node) in raw.typed_ast.iter(){typed.alloc(node.clone());}
                match mutation {
                    0=>typed.get_mut(argument).ty=raw.definitions.int,
                    1=>typed.get_mut(operator.function).ty=raw.typed_ast.get(call.function).ty,
                    2=>{let TreeKind::Apply(a)=&mut typed.get_mut(argument).kind else {panic!()};a.args[0]=selected.qualifier;},
                    3=>{let TreeKind::Select(s)=&mut typed.get_mut(operator.function).kind else {panic!()};let TreeKind::Ident(a)=&raw.typed_ast.get(selected.qualifier).kind else {panic!()};s.name=a.name;},
                    _=>unreachable!(),
                }
                let candidate=ClassStatePicklePlan{typed_ast:&typed,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
                match mutation {
                    0=>assert!(matches!(error,PickleError::BodyType{tree,..} if tree==argument)),
                    1=>assert!(matches!(error,PickleError::Reference{reason:dotty_tasty_pickler::ReferenceError::NotRegistered,..})),
                    2=>assert!(matches!(error,PickleError::RepeatedExpression{tree} if tree==selected.qualifier)),
                    3=>assert!(matches!(error,PickleError::SourceShape{..})),
                    _=>unreachable!(),
                }
                assert_eq!(before,raw.store.checkpoint());
            }
        }).unwrap();
    }
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        include_str!("../fixtures/jvm_tasty_boolean_arguments/BooleanArguments.scala"),
        "BooleanArguments.scala",
        SOURCE_ID,
    )
    .unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dotty-boolean-call-arguments-{label}-{}",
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
fn boolean_argument_truth_tables_order_state_and_null_receivers_execute_on_jdk21() {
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
            "/tests/fixtures/jvm_tasty_boolean_arguments/JavaConsumer.java"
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
        "OK 1463 checks"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn boolean_arguments_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_boolean_arguments/run.py"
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
            .contains("Original Rust Boolean operator argument calls accepted by pinned Scala 3.9")
    );
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
