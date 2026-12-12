use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2515);
const EXPRESSIONS: [(&str, &str); 16] = [
    ("Int", "(x != 0) && ((100 / x) > seed)"),
    ("Int", "(x == 0) || ((100 / x) > this.seed)"),
    ("Int", "((x != 0) && ((100 / x) > seed)) || (x == seed)"),
    ("Int", "((x == 0) || ((100 / x) > seed)) && (x <= seed)"),
    ("Int", "((x != 0) && ((100 / x) > seed)) ^ (x == seed)"),
    ("Int", "!((x == 0) || ((100 / x) > seed))"),
    ("Int", "((x == 0) || ((100 / x) > seed)) == (x < seed)"),
    ("Int", "((x + 1) > seed) && (x < this.seed)"),
    ("Boolean", "a && flag"),
    ("Boolean", "a || flag"),
    ("Boolean", "!a && this.flag"),
    ("Boolean", "(a && flag) || (!a && !this.flag)"),
    ("Boolean", "(a || flag) && (!a || !this.flag)"),
    ("Boolean", "(a && flag) ^ (a || this.flag)"),
    ("Boolean", "!(a && !this.flag)"),
    ("Boolean", "(a || flag) == (a && this.flag)"),
];
const EXCEPTIONS: [&str; 8] = [
    "(x != 0) && ((100 / x) > seed)",
    "(x == 0) || ((100 / x) > seed)",
    "(x == 0) && ((100 / x) > seed)",
    "(x != 0) || ((100 / x) > seed)",
    "false && ((1 / this.zero) > 0)",
    "true || ((1 / this.zero) > 0)",
    "true && ((1 / this.zero) > 0)",
    "false || ((1 / this.zero) > 0)",
];

fn source(ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::comparison_call_arguments::source(ty, expression, injected, style).replace(
        "private var seed: Int = 7;",
        "private var seed: Int = 7;private val zero: Int = 0;",
    )
}

#[test]
fn short_circuit_argument_minimal_regression_consumes_left_before_rhs() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        &source("Boolean", "a && flag", false, 0),
        "ShortCircuitArguments.scala",
        SOURCE_ID,
    )
    .unwrap();
    let file = ClassFile::decode(&mut Reader::new(output.classes()[1].classfile_bytes())).unwrap();
    let method = file
        .methods
        .iter()
        .find(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
        .unwrap();
    assert_eq!(
        file.constant_pool.utf8(method.descriptor_index),
        Ok("(ZLexample/Target;)Z")
    );
    let [Attribute::Code(code)] = method.attributes.as_slice() else {
        panic!()
    };
    assert_eq!(code.max_stack, 2);
    assert_eq!(code.max_locals, 3);
    assert_eq!(&code.code[2..5], &[0x99, 0, 14]);
    assert_eq!(&code.code[9..17], &[0x99, 0, 7, 0x04, 0xa7, 0, 4, 0x03]);
}

#[test]
fn short_circuit_argument_research_and_trap_forms_emit_paired_output() {
    for (ty, expr) in EXPRESSIONS
        .into_iter()
        .chain(EXCEPTIONS.map(|e| ("Int", e)))
    {
        for injected in [false, true] {
            for style in 0..6 {
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &source(ty, expr, injected, style),
                    "ShortCircuitArguments.scala",
                    SOURCE_ID,
                )
                .unwrap_or_else(|e| panic!("{expr}/{injected}/{style}: {e:?}"));
            }
        }
    }
}

#[test]
fn short_circuit_argument_branches_dead_rhs_frames_and_stack_peaks_are_exact() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_jvm_tasty_contract::*;
    for (expr, opcode, normal, skip) in [
        ("a && flag", 0x99, 0x04, 0x03),
        ("a || flag", 0x9a, 0x03, 0x04),
        ("false && flag", 0x99, 0x04, 0x03),
        ("true || flag", 0x9a, 0x03, 0x04),
    ] {
        for injected in [false, true] {
            for style in 0..6 {
                let text = source("Boolean", expr, injected, style);
                let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &text,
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
                assert_eq!(code.max_stack, [2, 3, 3, 3, 4, 4][style]);
                assert_eq!(code.max_locals, if injected { 6 } else { 3 });
                assert!(code.exception_table.is_empty());
                let start = (if injected { 4 } else { 1 })
                    + match style {
                        2 => 1,
                        4 => 3,
                        _ => 0,
                    };
                let load = if expr.starts_with("false") {
                    vec![0x03]
                } else if expr.starts_with("true") {
                    vec![0x04]
                } else if injected {
                    vec![0x15, 5]
                } else {
                    vec![0x1b]
                };
                let left = start + load.len();
                let field = left + 3;
                let right = field + 4;
                assert_eq!(&code.code[start..left], load.as_slice());
                assert_eq!(&code.code[left..field], &[opcode, 0, 14]);
                assert_eq!(&code.code[field..field + 2], &[0x2a, 0xb4]);
                assert_eq!(
                    &code.code[right..right + 8],
                    &[opcode, 0, 7, normal, 0xa7, 0, 4, skip]
                );
                let invoke = code.code.len() - 4;
                let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
                let [Attribute::Other(frames)] = code.attributes.as_slice() else {
                    panic!()
                };
                assert_eq!(
                    file.constant_pool.utf8(frames.name_index),
                    Ok("StackMapTable")
                );
                assert_eq!(
                    u16::from_be_bytes(frames.bytes[..2].try_into().unwrap()),
                    if style == 3 { 4 } else { 2 }
                );
                let frame_offset = frames.bytes.as_ptr() as usize - bytes.as_ptr() as usize;
                dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(&text,"Bytes.scala",SOURCE_ID,|batch| {
                    let plans:Vec<_>=batch.classes.iter().map(|p|p.tasty_plan).collect();let proof=validate_jvm_tasty_batch(batch.jvm_unit,&plans).unwrap();
                    let before=batch.jvm_unit.store.checkpoint();
                    for mutation in 0..22 {
                        let mut bad=artifacts.clone();let b=&mut bad.classfiles[1].classfile_bytes;
                        match mutation {
                            0=>b[offset+start]=0x00,
                            1=>b[offset+field+2..offset+field+4].fill(0),
                            2=>b[offset+left]=opcode^1,
                            3=>b[offset+left+2]=13,
                            4=>b[offset+left+2]=3,
                            5=>b[offset+left+1..offset+left+3].fill(0xff),
                            6=>b[offset+right]=opcode^1,
                            7=>b[offset+right+2]=6,
                            8=>b[offset+right+1..offset+right+3].fill(0xff),
                            9=>b[offset+right+3]=skip,
                            10=>b[offset+right+4]=0xa8,
                            11=>b[offset+right+6]=3,
                            12=>b[offset+right+7]=normal,
                            13=>b[offset-7]+=1,
                            14=>b[offset-5]+=1,
                            15=>b[offset+invoke]=0xb7,
                            16=>b[offset+invoke+1..offset+invoke+3].fill(0),
                            17=>b[offset+invoke+3]=0xad,
                            18=>b[frame_offset+1]=0,
                            19=>b[frame_offset+4]^=1,
                            20=>b[frame_offset+frames.bytes.len()-1]^=1,
                            21=>b[offset+field]=0x2b,
                            _=>unreachable!(),
                        }
                        let expected_phase=if (18..=20).contains(&mutation) {"StackMapTable"}else{"cross-class invocation"};
                        assert!(matches!(validate_jvm_tasty_batch_artifacts(&proof,bad),Err(JvmTastyContractError::BatchArtifact{class_index:1,phase,..}) if phase==expected_phase),"{expr}/{injected}/{style}/{mutation}");
                        assert_eq!(before,batch.jvm_unit.store.checkpoint());
                    }
                    validate_jvm_tasty_batch_artifacts(&proof,artifacts.clone()).unwrap();
                }).unwrap();
            }
        }
    }
}

#[test]
fn short_circuit_arguments_cover_mixed_results_neighbors_and_formal_positions() {
    let types = [
        ("Int", "7"),
        ("Boolean", "true"),
        ("Long", "4294967297L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
        ("Unit", "()"),
    ];
    let mut cases = 0;
    for (ty, expr) in [
        ("Int", "(x != 0) && ((100 / x) > seed)"),
        ("Int", "(x == 0) || ((100 / x) > seed)"),
        ("Boolean", "a && flag"),
        ("Boolean", "!(a || this.flag)"),
    ] {
        for (result, literal) in types {
            for (other, _) in &types[..5] {
                for position in 0..2 {
                    for injected in [false, true] {
                        let formal = if ty == "Int" { "x" } else { "a" };
                        let (ctor, alias, recv, params) = if injected {
                            (
                                "(target: Target)",
                                "private val inner: Target = target;",
                                "inner",
                                format!("noise: Long,wide: Double,{formal}: {ty},other: {other}"),
                            )
                        } else {
                            (
                                "",
                                "",
                                "target",
                                format!("{formal}: {ty},other: {other},target: Target"),
                            )
                        };
                        let (sig, args) = if position == 0 {
                            (
                                format!("left: Boolean,right: {other}"),
                                format!("{expr},other"),
                            )
                        } else {
                            (
                                format!("left: {other},right: Boolean"),
                                format!("other,{expr}"),
                            )
                        };
                        let source = format!(
                            "package example;class Target {{def accept({sig}): {result} = {literal}}};class Reader{ctor} {{{alias}private var seed: Int = 7;private var flag: Boolean = true;def call({params}): {result} = {recv}.accept({args})}}"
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
    for params in [
        "x:Int,y:Int,target:Target",
        "x:Int,target:Target,y:Int",
        "target:Target,x:Int,y:Int",
    ] {
        let source = format!(
            "package example;class Target{{def accept(a:Boolean,b:Boolean):Boolean=a ^ b}};class Reader{{def call({params}):Boolean=target.accept(x != 0 && 100 / x > y,x == 0 || x < y)}}"
        );
        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &source,
            "Positions.scala",
            SOURCE_ID,
        )
        .unwrap();
    }
}

#[test]
fn short_circuit_arguments_keep_bounded_scope_and_deterministic_identity() {
    for expr in [
        "((x != 0) && (100 / x > seed))",
        "!((x == 0) || (100 / x > this.seed))",
        "false && (1 / zero > 0)",
        "if (x < seed) true else false",
        "(x < seed) && (x != seed)",
        "(x < seed) || (x == seed)",
        "true || (1 / zero > 0)",
        "!((x < seed) == (x >= seed))",
    ] {
        let text = source("Int", expr, false, 0);
        let a = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &text,
            "Stable.scala",
            SOURCE_ID,
        )
        .unwrap();
        let b = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &text,
            "Stable.scala",
            SOURCE_ID,
        )
        .unwrap();
        assert_eq!(a, b);
        let (target, reader) = text.split_once(";class Reader").unwrap();
        let reordered = format!(
            "package example;class Reader{reader};{}",
            target.strip_prefix("package example;").unwrap()
        )
        .replace("Target", "Provider")
        .replace("Reader", "Client")
        .replace("seed", "state")
        .replace("accept", "forwarded");
        let renamed = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &reordered,
            "Renamed.scala",
            SOURCE_ID,
        )
        .unwrap();
        assert_eq!(
            renamed.classes()[0].classfile_path(),
            "example/Client.class"
        );
    }
    for (ty, expr) in [
        ("Int", "(x: Int) < seed"),
        ("Boolean", "(a && flag): Boolean"),
        ("Boolean", "a || (flag: Boolean)"),
    ] {
        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &source(ty, expr, false, 0),
            "Ascribed.scala",
            SOURCE_ID,
        )
        .unwrap();
    }
    for expr in ["(a)", "(this.flag)"] {
        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &source("Boolean", expr, false, 0),
            "Bounds.scala",
            SOURCE_ID,
        )
        .unwrap();
    }
    for (ty, expr) in [
        ("Int", "{val local:Int=x;local < seed}"),
        ("Int", "x.<(seed)"),
        ("Int", "target.accept(x < seed) == true"),
        ("Boolean", "a && {val local: Boolean = flag;local}"),
        ("Boolean", "a && target.accept(flag)"),
        ("Boolean", "a.&&(flag)"),
        ("Int", "x != 0 && {val local: Int = 100 / x;local > seed}"),
    ] {
        assert!(
            dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                &source(ty, expr, false, 0),
                "Bounds.scala",
                SOURCE_ID
            )
            .is_err(),
            "{expr}"
        );
    }
}

#[test]
fn short_circuit_argument_bindings_operator_identity_and_repeated_leaves_are_checked_read_only() {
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
    for (ty, expr) in [("Boolean", "a && a"), ("Boolean", "a || a")] {
        dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
        &source(ty, expr, false, 1),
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
                    1 => typed.get_mut(argument).ty = raw.definitions.int,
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
}

#[test]
fn short_circuit_arguments_keep_boolean_operator_and_callee_tasty_signatures() {
    use dotty_tasty::tasty::{
        RenderedNameSignature, RenderedParamSig, RenderedSignedName, SELECTIN_TAG, TastyFile,
    };
    for (ty, expr) in [("Boolean", "a && flag"), ("Boolean", "a || flag")] {
        let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &source(ty, expr, false, 0),
            "Signatures.scala",
            SOURCE_ID,
        )
        .unwrap();
        let file =
            TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
        let selected: Vec<_> = file
            .ast_address_index()
            .unwrap()
            .iter()
            .filter(|n| n.tag == SELECTIN_TAG)
            .filter_map(|n| {
                file.names()
                    .render_signed_name(n.decode_select_in().unwrap().name)
                    .unwrap()
            })
            .collect();
        let op = expr.split_whitespace().nth(1).unwrap();
        for (name, operand) in [
            (op, format!("scala.{ty}")),
            ("accept", "scala.Boolean".to_owned()),
        ] {
            assert!(
                selected.contains(&RenderedSignedName::Signed {
                    original: name.into(),
                    signature: RenderedNameSignature {
                        result: "scala.Boolean".into(),
                        parameters: vec![RenderedParamSig::TermParameter(operand)]
                    }
                }),
                "{expr}: {selected:?}"
            );
        }
    }
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        include_str!("../fixtures/jvm_tasty_short_circuit_arguments/ShortCircuitArguments.scala"),
        "ShortCircuitArguments.scala",
        SOURCE_ID,
    )
    .unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dotty-short-circuit-call-arguments-{label}-{}",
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
fn short_circuit_argument_truth_tables_order_state_and_null_receivers_execute_on_jdk21() {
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
            "/tests/fixtures/jvm_tasty_short_circuit_arguments/JavaConsumer.java"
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
        "OK 16265 checks"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn short_circuit_arguments_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_short_circuit_arguments/run.py"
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
        stdout.contains("Original Rust short-circuit argument calls accepted by pinned Scala 3.9")
    );
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
