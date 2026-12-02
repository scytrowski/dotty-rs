use dotty::core::SourceId;
const SOURCE_ID: SourceId = SourceId::from_index(2518);
const FORMS: [(&str, &str); 25] = [
    ("Int", "x & 255"),
    ("Int", "x & seed"),
    ("Int", "(x & -1) & seed"),
    ("Int", "x & 0"),
    ("Int", "(x + seed) & 255"),
    ("Int", "(x & 255) + seed"),
    ("Int", "((x:Int) & (seed:Int):Int)"),
    ("Int", "if (flag) (x & 255) else (seed & x)"),
    ("Int", "(if (flag) x else seed) & 255"),
    ("Int", "(100 / ((x & 7) + 1)) & seed"),
    ("Int", "x % ((seed & 7) + 1)"),
    ("Int", "(x & seed) & (x & 255)"),
    ("Boolean", "(x & 255) == 0"),
    ("Boolean", "(x & seed) != 0"),
    ("Boolean", "(x & 1) < seed"),
    ("Boolean", "flag && ((x & 255) > 0)"),
    ("Boolean", "flag || ((x & 255) == 0)"),
    ("Boolean", "((x & 255) > 0) & flag"),
    (
        "Boolean",
        "if (flag) ((x & 1) != 0) else ((x & 255) == seed)",
    ),
    ("Boolean", "(((x:Int) & seed) == 0:Boolean)"),
    (
        "Int",
        "if (((x:Int) & (255:Int)) == 0) value else 2147483647",
    ),
    ("Boolean", "if (((x:Int) & (255:Int)) == 0) value else true"),
    (
        "Long",
        "if (((x:Int) & (255:Int)) == 0) value else 9223372036854775807L",
    ),
    (
        "Float",
        "if (((x:Int) & (255:Int)) == 0) value else 1.4e-45f",
    ),
    (
        "Double",
        "if (((x:Int) & (255:Int)) == 0) value else 4.9e-324",
    ),
];
fn source(ty: &str, expr: &str, injected: bool, style: usize) -> String {
    let low = match ty {
        "Int" => "-2147483648",
        "Boolean" => "false",
        "Long" => "-9223372036854775808L",
        "Float" => "-0.0f",
        "Double" => "-0.0d",
        _ => unreachable!(),
    };
    let (ctor, alias, recv) = if injected {
        (
            "(target:Target)",
            "private val inner:Target=target;",
            "inner",
        )
    } else {
        ("", "", "target")
    };
    let params = if injected {
        "noise:Long,unused:Double,x:Int"
    } else {
        "x:Int,target:Target"
    };
    let simple = match ty {
        "Int" => "seed",
        "Boolean" => "flag",
        _ => low,
    };
    let e = format!("({expr})");
    let (sig, args, result) = match style {
        0 => (format!("b:{ty}"), e, "b"),
        1 => (format!("l:{ty},r:{ty}"), format!("{e},{simple}"), "l"),
        2 => (format!("l:{ty},r:{ty}"), format!("{simple},{e}"), "r"),
        3 => (format!("l:{ty},r:{ty}"), format!("{e},{e}"), "r"),
        4 => (format!("l:Long,r:{ty}"), format!("4294967297L,{e}"), "r"),
        5 => (format!("l:{ty},r:Double"), format!("{e},-0.0d"), "l"),
        _ => unreachable!(),
    };
    format!(
        "package example;class Target {{def accept({sig}): {ty} = {result}}};class Reader{ctor} {{{alias}private var flag:Boolean=true;private var seed:Int=7;private val zero:Int=0;private val value:{ty} = {low};def call({params}): {ty} = {recv}.accept({args})}}"
    )
}
fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(text, "MaskArguments.scala", SOURCE_ID)
        .unwrap()
}
#[test]
fn int_mask_argument_has_canonical_iand_and_exact_primitive_signature() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_tasty::tasty::{
        RenderedNameSignature, RenderedParamSig, RenderedSignedName, SELECTIN_TAG, TastyFile,
    };
    let output = emit(&source("Int", "x & 255", false, 0));
    let file = ClassFile::decode(&mut Reader::new(output.classes()[1].classfile_bytes())).unwrap();
    let method = file
        .methods
        .iter()
        .find(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
        .unwrap();
    assert_eq!(
        file.constant_pool.utf8(method.descriptor_index),
        Ok("(ILexample/Target;)I")
    );
    let [Attribute::Code(code)] = method.attributes.as_slice() else {
        panic!()
    };
    assert_eq!(&code.code[..6], &[0x2c, 0x1b, 0x11, 0, 0xff, 0x7e]);
    assert_eq!(code.max_stack, 3);
    assert_eq!(code.max_locals, 3);
    let tasty = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    let expected = RenderedSignedName::Signed {
        original: "&".into(),
        signature: RenderedNameSignature {
            result: "scala.Int".into(),
            parameters: vec![RenderedParamSig::TermParameter("scala.Int".into())],
        },
    };
    assert!(
        tasty
            .ast_address_index()
            .unwrap()
            .iter()
            .filter(|n| n.tag == SELECTIN_TAG)
            .any(|n| tasty
                .names()
                .render_signed_name(n.decode_select_in().unwrap().name)
                .unwrap()
                == Some(expected.clone()))
    );
}
#[test]
fn int_masks_compose_in_all_researched_argument_categories_and_layouts() {
    for (ty, expr) in FORMS {
        for injected in [false, true] {
            for style in 0..6 {
                emit(&source(ty, expr, injected, style));
            }
        }
    }
}

fn identity_source() -> String {
    let mut s = source("Int", "x & x", false, 1);
    s.pop();
    s.push_str(";def eager():Boolean=flag & flag}");
    s
}

#[test]
fn int_mask_operator_identity_types_bindings_and_limits_are_read_only() {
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
        &identity_source(),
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
            let source_argument = raw.source_ast.iter().find_map(|(id, node)| {
                (matches!(node.kind,TreeKind::PhaseSpecific(dotty::core::ast::UntypedNode::InfixOp(_))) && raw.typed_bindings.typed_at(SOURCE_ID, id) == Some(argument)).then_some(id)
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
            for mutation in 0..6 {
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
                    5 => {
                        let eager=batch.jvm_unit.classes[1].methods[1].body.unwrap();
                        let TreeKind::Apply(call)=&raw.typed_ast.get(eager).kind else {panic!()};
                        typed.get_mut(operator.function).ty=raw.typed_ast.get(call.function).ty;
                    }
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
                    5 => assert!(matches!(error,PickleError::BodyType{tree,..} if tree==argument)),
                    _ => unreachable!(),
                }
                assert_eq!(before, raw.store.checkpoint());
            }
            let mut changed_source=AstArena::<Untyped>::new();for (_,node) in raw.source_ast.iter(){changed_source.alloc(node.clone());}
            let TreeKind::PhaseSpecific(dotty::core::ast::UntypedNode::InfixOp(op))=&mut changed_source.get_mut(source_argument).kind else {panic!()};
            op.op=raw.store.symbols.get(raw.definitions.int_primitive_operator_symbols(raw.store).unwrap().plus).name;
            let candidate=ClassStatePicklePlan{source_ast:&changed_source,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
            assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::SourceShape{tree,..}) if tree==source_argument));
            assert_eq!(before,raw.store.checkpoint());
            let error = checked.pickle_with_limits(PickleLimits {
                projection: ProjectionLimits { max_expression_depth: 0, ..Default::default() },
                ..Default::default()
            }).unwrap_err();
            assert_eq!(error, PickleError::LimitExceeded { kind: LimitKind::ExpressionDepth, limit: 0 });
            assert_eq!(before, raw.store.checkpoint());
            assert!(matches!(checked.pickle_with_limits(PickleLimits{projection:ProjectionLimits{max_items:0,..Default::default()},..Default::default()}),Err(PickleError::LimitExceeded{limit:0,..})));
            checked.pickle().unwrap();
        },
    ).unwrap();
    use dotty_tasty::tasty::{
        RenderedNameSignature, RenderedParamSig, RenderedSignedName, SELECTIN_TAG, TastyFile,
    };
    let output = emit(&identity_source());
    let file = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    for ty in ["Int", "Boolean"] {
        let expected = RenderedSignedName::Signed {
            original: "&".into(),
            signature: RenderedNameSignature {
                result: format!("scala.{ty}"),
                parameters: vec![RenderedParamSig::TermParameter(format!("scala.{ty}"))],
            },
        };
        assert!(
            file.ast_address_index()
                .unwrap()
                .iter()
                .filter(|n| n.tag == SELECTIN_TAG)
                .any(|n| file
                    .names()
                    .render_signed_name(n.decode_select_in().unwrap().name)
                    .unwrap()
                    == Some(expected.clone()))
        );
    }
}

#[test]
fn int_masks_keep_mixed_results_neighbors_determinism_and_scope() {
    let categories = [
        ("Int", "7"),
        ("Boolean", "true"),
        ("Long", "4294967297L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
        ("Unit", "()"),
    ];
    let mut cases = 0;
    for (arg, e) in [
        ("Int", "((x:Int) & (seed:Int):Int)"),
        ("Boolean", "((x & 255) > 0) & flag"),
    ] {
        for (result, literal) in categories {
            for (other, _) in &categories[..5] {
                for position in 0..2 {
                    for injected in [false, true] {
                        let (ctor, alias, recv) = if injected {
                            (
                                "(target:Target)",
                                "private val inner:Target=target;",
                                "inner",
                            )
                        } else {
                            ("", "", "target")
                        };
                        let params = if injected {
                            format!("noise:Long,unused:Double,x:Int,other:{other}")
                        } else {
                            format!("x:Int,target:Target,other:{other}")
                        };
                        let (sig, args) = if position == 0 {
                            (format!("a:{arg},b:{other}"), format!("({e}),other"))
                        } else {
                            (format!("a:{other},b:{arg}"), format!("other,({e})"))
                        };
                        emit(&format!(
                            "package example;class Target{{def accept({sig}): {result} = {literal}}};class Reader{ctor}{{{alias}private var seed:Int=7;private var flag:Boolean=true;def call({params}): {result} = {recv}.accept({args})}}"
                        ));
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 240);
    let text = source("Int", "((x:Int) & (seed:Int):Int)", false, 0);
    assert_eq!(emit(&text), emit(&text));
    let (target, reader) = text.split_once(";class Reader").unwrap();
    let renamed = format!(
        "package example;class Reader{reader};{}",
        target.strip_prefix("package example;").unwrap()
    )
    .replace("Target", "Provider")
    .replace("Reader", "Client")
    .replace("seed", "state")
    .replace("accept", "forwarded");
    assert_eq!(
        emit(&renamed).classes()[0].classfile_path(),
        "example/Client.class"
    );
    for expr in [
        "x | 255",
        "x ^ 255",
        "x << 1",
        "x & 255L",
        "x & flag",
        "flag & flag",
        "({val saved:Int=x;saved}) & 255",
        "(x match {case _=>x}) & 255",
        "target.accept(x) & 255",
        "x.&(255)",
        "return (x & 255)",
    ] {
        assert!(
            dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                &source("Int", expr, false, 0),
                "Bounds.scala",
                SOURCE_ID
            )
            .is_err(),
            "{expr}"
        );
    }
}

#[test]
fn int_mask_bytecode_order_frames_and_bounds_are_exact() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_jvm_tasty_contract::*;
    let mut forms = vec![("Int", "x & seed"), ("Boolean", "((x & 255) > 0) & flag")];
    forms.extend_from_slice(&FORMS[20..]);
    let mut corruptions = 0;
    for (ty, expr) in forms {
        for injected in [false, true] {
            for style in 0..6 {
                let text = source(ty, expr, injected, style);
                let output = emit(&text);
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
                let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
                let width = if ty == "Long" || ty == "Double" { 2 } else { 1 };
                assert_eq!(
                    code.max_stack,
                    [3, 1 + 2 * width, 3 + width, 3 + width, 5, 3 + width][style]
                );
                assert_eq!(code.max_locals, if injected { 6 } else { 3 });
                assert!(code.exception_table.is_empty());
                let frames = code.attributes.iter().find_map(|a| match a {
                    Attribute::Other(f)
                        if file.constant_pool.utf8(f.name_index) == Ok("StackMapTable") =>
                    {
                        Some(f)
                    }
                    _ => None,
                });
                if expr == "x & seed" {
                    assert!(frames.is_none());
                } else {
                    let n = u16::from_be_bytes(frames.unwrap().bytes[..2].try_into().unwrap());
                    assert_eq!(
                        n,
                        (if expr.starts_with("if ") { 4 } else { 2 })
                            * (if style == 3 { 2 } else { 1 })
                    );
                }
                dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
                    &text,
                    "MaskArguments.scala",
                    SOURCE_ID,
                    |batch| {
                        let plans: Vec<_> = batch.classes.iter().map(|p| p.tasty_plan).collect();
                        let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
                        let before = batch.jvm_unit.store.checkpoint();
                        for pos in 0..code.code.len() {
                            let mut bad = artifacts.clone();
                            bad.classfiles[1].classfile_bytes[offset + pos] ^= 1;
                            assert!(
                                matches!(
                                    validate_jvm_tasty_batch_artifacts(&proof, bad),
                                    Err(JvmTastyContractError::BatchArtifact {
                                        class_index: 1,
                                        phase: "cross-class invocation",
                                        ..
                                    })
                                ),
                                "{ty}/{injected}/{style}/{pos}"
                            );
                            corruptions += 1;
                        }
                        for pos in [offset - 7, offset - 5] {
                            let mut bad = artifacts.clone();
                            bad.classfiles[1].classfile_bytes[pos] ^= 1;
                            assert!(matches!(
                                validate_jvm_tasty_batch_artifacts(&proof, bad),
                                Err(JvmTastyContractError::BatchArtifact {
                                    class_index: 1,
                                    phase: "cross-class invocation",
                                    ..
                                })
                            ));
                            corruptions += 1;
                        }
                        if let Some(frames) = frames {
                            let f = frames.bytes.as_ptr() as usize - bytes.as_ptr() as usize;
                            for pos in [f + 1, f + frames.bytes.len() - 1] {
                                let mut bad = artifacts.clone();
                                bad.classfiles[1].classfile_bytes[pos] ^= 1;
                                assert!(matches!(
                                    validate_jvm_tasty_batch_artifacts(&proof, bad),
                                    Err(JvmTastyContractError::BatchArtifact {
                                        class_index: 1,
                                        phase: "StackMapTable",
                                        ..
                                    })
                                ));
                                corruptions += 1;
                            }
                        }
                        assert_eq!(before, batch.jvm_unit.store.checkpoint());
                        validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
                    },
                )
                .unwrap();
            }
        }
    }
    println!("Audited {corruptions} independent mask corruptions");
    assert!(corruptions > 2500);
}

#[test]
fn int_masks_preserve_eager_and_selected_skipped_argument_shapes() {
    let cases = [
        "0 & (100 / x)",
        "(100 / x) & 0",
        "if (x == 0) (0 & (100 / x)) else 7",
        "if (x != 0) 7 else (0 & (100 / x))",
        "if (true) (7 & -1) else (1 / zero)",
        "if (false) (1 / zero) else (7 & -1)",
        "if ((-1 & (1 / x)) > 0) 7 else 9",
        "if (x != 0 && ((100 / x) & -1) > 0) 7 else 9",
    ];
    for e in cases {
        for injected in [false, true] {
            for style in 0..6 {
                emit(&source("Int", e, injected, style));
            }
        }
    }
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        include_str!("../fixtures/jvm_tasty_int_mask_arguments/MaskArguments.scala"),
        "MaskArguments.scala",
        SOURCE_ID,
    )
    .unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dotty-int-mask-call-arguments-{label}-{}",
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
fn int_mask_arguments_order_eagerness_state_and_null_receivers_execute_on_jdk21() {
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
            "/tests/fixtures/jvm_tasty_if_arguments/JavaConsumer.java"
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
        "OK 73212 checks"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn int_masks_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_int_mask_arguments/run.py"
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
        stdout.contains(
            "Original Rust Int mask primitive argument calls accepted by pinned Scala 3.9"
        )
    );
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
