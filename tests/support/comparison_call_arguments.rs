use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2514);
const EXPRESSIONS: [(&str, &str); 15] = [
    ("Int", "x < seed"),
    ("Int", "x <= this.seed"),
    ("Int", "x > seed"),
    ("Int", "x >= seed"),
    ("Int", "x == seed"),
    ("Int", "x != seed"),
    ("Int", "(x + 1) > this.seed"),
    ("Int", "(x / 2) <= (this.seed % 3)"),
    ("Int", "!((x + 1) > this.seed)"),
    ("Int", "(x < seed) ^ (x == seed)"),
    ("Int", "(x < seed) == (x >= seed)"),
    ("Boolean", "a == flag"),
    ("Boolean", "a != flag"),
    ("Boolean", "(!a | flag) == (a & !this.flag)"),
    ("Boolean", "!(a != this.flag)"),
];

pub(super) fn source(ty: &str, expression: &str, injected: bool, style: usize) -> String {
    let (constructor, alias, receiver) = if injected {
        (
            "(target: Target)",
            "private val inner: Target = target;",
            "inner",
        )
    } else {
        ("", "", "target")
    };
    let formal = if ty == "Int" { "x" } else { "a" };
    let params = if injected {
        format!("noiseLong: Long,noiseDouble: Double,{formal}: {ty}")
    } else {
        format!("{formal}: {ty},target: Target")
    };
    let (signature, args, result) = match style {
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
        "package example;class Target {{def accept({signature}): Boolean = {result}}};class Reader{constructor} {{{alias}private var flag: Boolean = true;private var seed: Int = 7;def call({params}): Boolean = {receiver}.accept({args})}}"
    )
}

#[test]
fn comparison_argument_minimal_regression_has_boolean_callee_signature() {
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        &source("Int", "x < seed", false, 0),
        "ComparisonArguments.scala",
        SOURCE_ID,
    )
    .unwrap();
    let file = dotty_classfile::class_file::ClassFile::decode(
        &mut dotty_classfile::reader::Reader::new(output.classes()[1].classfile_bytes()),
    )
    .unwrap();
    let method = file
        .methods
        .iter()
        .find(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
        .unwrap();
    assert_eq!(
        file.constant_pool.utf8(method.descriptor_index),
        Ok("(ILexample/Target;)Z")
    );
    let [dotty_classfile::attribute::Attribute::Code(code)] = method.attributes.as_slice() else {
        panic!()
    };
    assert_eq!(code.max_stack, 3);
    assert_eq!(code.max_locals, 3);
    assert_eq!(&code.code[6..14], &[0xa1, 0, 7, 0x03, 0xa7, 0, 4, 0x04]);
}

#[test]
fn comparison_argument_research_forms_emit_paired_output() {
    for (ty, expression) in EXPRESSIONS {
        for injected in [false, true] {
            for style in 0..6 {
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &source(ty, expression, injected, style),
                    "ComparisonArguments.scala",
                    SOURCE_ID,
                )
                .unwrap_or_else(|e| panic!("{expression}/{injected}/{style}: {e:?}"));
            }
        }
    }
}

#[test]
fn comparison_argument_branches_frames_and_bounds_are_exact() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_jvm_tasty_contract::*;
    for (ty, expr, opcode) in [
        ("Int", "x == seed", 0x9f),
        ("Int", "x != seed", 0xa0),
        ("Int", "x < seed", 0xa1),
        ("Int", "x >= seed", 0xa2),
        ("Int", "x > seed", 0xa3),
        ("Int", "x <= seed", 0xa4),
        ("Boolean", "a == flag", 0x9f),
        ("Boolean", "a != flag", 0xa0),
    ] {
        for injected in [false, true] {
            for style in 0..6 {
                let source = source(ty, expr, injected, style);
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
                let branch = field + 4;
                assert_eq!(&code.code[start..field], load.as_slice());
                assert_eq!(&code.code[field..field + 2], &[0x2a, 0xb4]);
                assert_eq!(
                    &code.code[branch..branch + 8],
                    &[opcode, 0, 7, 3, 0xa7, 0, 4, 4]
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
                let frame_offset = frames.bytes.as_ptr() as usize - bytes.as_ptr() as usize;
                assert_eq!(
                    u16::from_be_bytes(frames.bytes[..2].try_into().unwrap()),
                    if style == 3 { 4 } else { 2 }
                );
                dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(&source,"Bytes.scala",SOURCE_ID,|batch| {
                    let plans:Vec<_>=batch.classes.iter().map(|p|p.tasty_plan).collect();
                    let proof=validate_jvm_tasty_batch(batch.jvm_unit,&plans).unwrap();let before=batch.jvm_unit.store.checkpoint();
                    for mutation in 0..17 {
                        let mut bad=artifacts.clone();let b=&mut bad.classfiles[1].classfile_bytes;
                        match mutation {
                            0=>b[offset+start]=0x03,
                            1=>b[offset+field+2..offset+field+4].fill(0),
                            2=>b[offset+branch]=opcode^1,
                            3=>b[offset+branch+2]=6,
                            4=>b[offset+branch+1..offset+branch+3].fill(0xff),
                            5=>b[offset+branch+3]=0x04,
                            6=>b[offset+branch+4]=0xa8,
                            7=>b[offset+branch+6]=3,
                            8=>b[offset+branch+7]=0x03,
                            9=>b[offset-7]+=1,
                            10=>b[offset-5]+=1,
                            11=>b[offset+invoke]=0xb7,
                            12=>b[offset+invoke+1..offset+invoke+3].fill(0),
                            13=>b[offset+invoke+3]=0xad,
                            14=>b[frame_offset+1]=0,
                            15=>b[frame_offset+4]^=1,
                            16=>*b.get_mut(frame_offset+frames.bytes.len()-1).unwrap()^=1,
                            _=>unreachable!(),
                        }
                        let expected_phase=if mutation>=14 {"StackMapTable"} else {"cross-class invocation"};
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
fn comparison_arguments_cover_mixed_results_neighbors_and_formal_positions() {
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
        ("Int", "(x + 1) >= seed"),
        ("Int", "(x < seed) ^ (x == seed)"),
        ("Boolean", "a == flag"),
        ("Boolean", "!(a != this.flag)"),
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
            "package example;class Target{{def accept(a:Boolean,b:Boolean):Boolean=a ^ b}};class Reader{{def call({params}):Boolean=target.accept(x < y,x == y)}}"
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
fn comparison_arguments_keep_bounded_scope_and_deterministic_identity() {
    for expr in [
        "(x < seed)",
        "((x + 1) >= (this.seed))",
        "1 == 2",
        "if (x < seed) true else false",
        "(x < seed) && (x != seed)",
        "(x < seed) || (x == seed)",
        "7 > 3",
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
        ("Boolean", "(a == flag): Boolean"),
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
fn comparison_argument_bindings_operator_identity_and_repeated_leaves_are_checked_read_only() {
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
    for (ty, expr) in [
        ("Int", "x < x"),
        ("Int", "x <= x"),
        ("Int", "x > x"),
        ("Int", "x >= x"),
        ("Int", "x == x"),
        ("Int", "x != x"),
        ("Boolean", "a == a"),
        ("Boolean", "a != a"),
    ] {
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
                    4 if ty == "Int" => assert!(matches!(error, PickleError::Unsupported { .. })),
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

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        include_str!("../fixtures/jvm_tasty_comparison_arguments/ComparisonArguments.scala"),
        "ComparisonArguments.scala",
        SOURCE_ID,
    )
    .unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dotty-comparison-call-arguments-{label}-{}",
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
fn comparison_argument_truth_tables_order_state_and_null_receivers_execute_on_jdk21() {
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
            "/tests/fixtures/jvm_tasty_comparison_arguments/JavaConsumer.java"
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
        "OK 17559 checks"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn comparison_arguments_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_comparison_arguments/run.py"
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
        stdout.contains("Original Rust comparison argument calls accepted by pinned Scala 3.9")
    );
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn comparison_arguments_keep_specialized_operator_and_boolean_callee_tasty_signatures() {
    use dotty_tasty::tasty::{
        RenderedNameSignature, RenderedParamSig, RenderedSignedName, SELECTIN_TAG, TastyFile,
    };
    for (ty, expr) in EXPRESSIONS[..6].iter().chain(EXPRESSIONS[11..13].iter()) {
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
