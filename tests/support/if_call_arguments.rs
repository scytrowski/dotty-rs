use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2516);
pub(super) const TYPES: [(&str, &str, u16); 5] = [
    ("Int", "I", 1),
    ("Boolean", "Z", 1),
    ("Long", "J", 2),
    ("Float", "F", 1),
    ("Double", "D", 2),
];
const EXPRESSIONS: [(&str, &str); 29] = [
    ("Int", "if (if (flag) other else !other) x else this.seed"),
    ("Int", "if (flag) x else this.seed"),
    ("Int", "if (flag && other) this.seed else x"),
    ("Int", "if (flag) (if (other) x else this.seed) else x"),
    ("Int", "if (flag) -2147483648 else 2147483647"),
    ("Int", "(if (flag) x else seed) + 1"),
    ("Int", "if (x != 0 && flag) 100 / x else this.seed"),
    (
        "Boolean",
        "if (if (flag) other else !other) x else this.seed",
    ),
    ("Boolean", "if (flag) x else this.seed"),
    ("Boolean", "if (flag && other) this.seed else x"),
    ("Boolean", "if (flag) (if (other) x else this.seed) else x"),
    ("Boolean", "if (flag) false else true"),
    ("Boolean", "(if (flag) x else this.seed) && other"),
    ("Boolean", "if (x || flag) !this.seed else (x ^ other)"),
    ("Long", "if (if (flag) other else !other) x else this.seed"),
    ("Long", "if (flag) x else this.seed"),
    ("Long", "if (flag && other) this.seed else x"),
    ("Long", "if (flag) (if (other) x else this.seed) else x"),
    (
        "Long",
        "if (flag) -9223372036854775808L else 9223372036854775807L",
    ),
    ("Float", "if (if (flag) other else !other) x else this.seed"),
    ("Float", "if (flag) x else this.seed"),
    ("Float", "if (flag && other) this.seed else x"),
    ("Float", "if (flag) (if (other) x else this.seed) else x"),
    ("Float", "if (flag) -0.0f else 1.4e-45f"),
    (
        "Double",
        "if (if (flag) other else !other) x else this.seed",
    ),
    ("Double", "if (flag) x else this.seed"),
    ("Double", "if (flag && other) this.seed else x"),
    ("Double", "if (flag) (if (other) x else this.seed) else x"),
    ("Double", "if (flag) -0.0d else 4.9e-324"),
];
const EXCEPTIONS: [&str; 8] = [
    "if (x == 0) 7 else 100 / x",
    "if (x != 0) 100 / x else 7",
    "if (x == 0) 100 / x else 7",
    "if (x != 0) 7 else 100 / x",
    "if (true) 7 else 1 / zero",
    "if (false) 1 / zero else 7",
    "if (1 / x > 0) 7 else 9",
    "if (x != 0 && 100 / x > 0) 7 else 9",
];

pub(super) fn source(ty: &str, expression: &str, injected: bool, style: usize) -> String {
    let (ctor, alias, recv) = if injected {
        (
            "(target: Target)",
            "private val inner: Target = target;",
            "inner",
        )
    } else {
        ("", "", "target")
    };
    let initial = match ty {
        "Int" => "7",
        "Boolean" => "true",
        "Long" => "7L",
        "Float" => "1.25f",
        "Double" => "2.5d",
        _ => unreachable!(),
    };
    let params = if injected {
        format!("noise: Long,unused: Double,x: {ty}")
    } else {
        format!("x: {ty},target: Target")
    };
    let e = format!("({expression})");
    let (sig, args, result) = match style {
        0 => (format!("b: {ty}"), e, "b"),
        1 => (format!("l: {ty},r: {ty}"), format!("{e},this.seed"), "l"),
        2 => (format!("l: {ty},r: {ty}"), format!("this.seed,{e}"), "r"),
        3 => (format!("l: {ty},r: {ty}"), format!("{e},{e}"), "r"),
        4 => (format!("l: Long,r: {ty}"), format!("4294967297L,{e}"), "r"),
        5 => (format!("l: {ty},r: Double"), format!("{e},-0.0d"), "l"),
        _ => unreachable!(),
    };
    format!(
        "package example;class Target {{def accept({sig}): {ty} = {result}}};class Reader{ctor} {{{alias}private var flag: Boolean = true;private var other: Boolean = false;private var seed: {ty} = {initial};private val zero: Int = 0;def call({params}): {ty} = {recv}.accept({args})}}"
    )
}

#[test]
fn if_argument_minimal_regression_has_exact_primitive_signature_and_stack() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    for (ty, descriptor, width) in TYPES {
        let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &source(ty, "if (flag) x else this.seed", false, 0),
            "IfArguments.scala",
            SOURCE_ID,
        )
        .unwrap();
        let file =
            ClassFile::decode(&mut Reader::new(output.classes()[1].classfile_bytes())).unwrap();
        let method = file
            .methods
            .iter()
            .find(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
            .unwrap();
        assert_eq!(
            file.constant_pool.utf8(method.descriptor_index).unwrap(),
            format!("({descriptor}Lexample/Target;){descriptor}")
        );
        let [Attribute::Code(code)] = method.attributes.as_slice() else {
            panic!()
        };
        assert_eq!(code.max_stack, 1 + width);
        assert_eq!(code.max_locals, 2 + width);
        assert_eq!(&code.code[5..8], &[0x99, 0, 7]);
        assert_eq!(&code.code[9..12], &[0xa7, 0, 7]);
    }
}

#[test]
fn if_argument_research_and_trap_forms_emit_paired_output() {
    for (ty, expr) in EXPRESSIONS
        .into_iter()
        .chain(EXCEPTIONS.map(|e| ("Int", e)))
    {
        for injected in [false, true] {
            for style in 0..6 {
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &source(ty, expr, injected, style),
                    "IfArguments.scala",
                    SOURCE_ID,
                )
                .unwrap_or_else(|e| panic!("{ty}/{expr}/{injected}/{style}: {e:?}"));
            }
        }
    }
}

#[test]
fn if_argument_branch_targets_categories_frames_and_bounds_are_exact() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_jvm_tasty_contract::*;
    for (ty, _, width) in TYPES {
        for condition in ["flag", "true", "false"] {
            for injected in [false, true] {
                for style in 0..6 {
                    let text = source(
                        ty,
                        &format!("if ({condition}) x else this.seed"),
                        injected,
                        style,
                    );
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
                    assert_eq!(
                        code.max_stack,
                        [
                            1 + width,
                            1 + 2 * width,
                            1 + 2 * width,
                            1 + 2 * width,
                            3 + width,
                            3 + width
                        ][style]
                    );
                    assert_eq!(
                        code.max_locals,
                        if injected { 5 + width } else { 2 + width }
                    );
                    assert!(code.exception_table.is_empty());
                    let start = (if injected { 4 } else { 1 })
                        + match style {
                            2 => 4,
                            4 => 3,
                            _ => 0,
                        };
                    let if_pc = start + if condition == "flag" { 4 } else { 1 };
                    let then_pc = if_pc + 3;
                    let (load, compact) = match ty {
                        "Int" | "Boolean" => (0x15, 0x1b),
                        "Long" => (0x16, 0x1f),
                        "Float" => (0x17, 0x23),
                        "Double" => (0x18, 0x27),
                        _ => unreachable!(),
                    };
                    let expected_load = if injected {
                        vec![load, 5]
                    } else {
                        vec![compact]
                    };
                    let goto_pc = then_pc + expected_load.len();
                    let else_pc = goto_pc + 3;
                    assert_eq!(
                        &code.code[if_pc..then_pc],
                        &[0x99, 0, 6 + expected_load.len() as u8]
                    );
                    assert_eq!(&code.code[then_pc..goto_pc], expected_load.as_slice());
                    assert_eq!(&code.code[goto_pc..else_pc], &[0xa7, 0, 7]);
                    assert_eq!(&code.code[else_pc..else_pc + 2], &[0x2a, 0xb4]);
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
            let plans:Vec<_>=batch.classes.iter().map(|p|p.tasty_plan).collect();let proof=validate_jvm_tasty_batch(batch.jvm_unit,&plans).unwrap();let before=batch.jvm_unit.store.checkpoint();
            for mutation in 0..17 {
                let mut bad=artifacts.clone();let b=&mut bad.classfiles[1].classfile_bytes;
                match mutation {
                    0=>b[offset+start]=0x00,1=>b[offset+if_pc]=0x9a,2=>b[offset+if_pc+2]-=1,
                    3=>b[offset+if_pc+1..offset+if_pc+3].fill(0xff),4=>b[offset+then_pc]=0x00,
                    5=>b[offset+goto_pc]=0xa8,6=>b[offset+goto_pc+2]=6,7=>b[offset+else_pc]=0x2b,
                    8=>b[offset+else_pc+2..offset+else_pc+4].fill(0),9=>b[offset-7]+=1,10=>b[offset-5]+=1,
                    11=>b[offset+invoke]=0xb7,12=>b[offset+invoke+1..offset+invoke+3].fill(0),13=>b[offset+invoke+3]^=1,
                    14=>b[frame_offset+1]=0,15=>b[frame_offset+4]^=1,16=>b[frame_offset+frames.bytes.len()-1]^=1,_=>unreachable!(),
                }
                let phase_expected=if mutation>=14 {"StackMapTable"}else{"cross-class invocation"};
                assert!(matches!(validate_jvm_tasty_batch_artifacts(&proof,bad),Err(JvmTastyContractError::BatchArtifact{class_index:1,phase,..}) if phase==phase_expected),"{ty}/{condition}/{injected}/{style}/{mutation}");
                assert_eq!(before,batch.jvm_unit.store.checkpoint());
            }
            validate_jvm_tasty_batch_artifacts(&proof,artifacts.clone()).unwrap();
        }).unwrap();
                }
            }
        }
    }
}

#[test]
fn if_arguments_cover_mixed_results_neighbors_and_formal_positions() {
    let categories = [
        ("Int", "7"),
        ("Boolean", "true"),
        ("Long", "4294967297L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
        ("Unit", "()"),
    ];
    let mut cases = 0;
    for (ty, _, _) in TYPES {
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
                            format!("noise:Long,unused:Double,x:{ty},other:{other}")
                        } else {
                            format!("x:{ty},other:{other},target:Target")
                        };
                        let (sig, args) = if position == 0 {
                            (format!("a:{ty},b:{other}"), "(if (flag) x else x),other")
                        } else {
                            (format!("a:{other},b:{ty}"), "other,(if (flag) x else x)")
                        };
                        let text = format!(
                            "package example;class Target{{def accept({sig}):{result} = {literal}}};class Reader{ctor}{{{alias}private var flag:Boolean=true;def call({params}):{result}={recv}.accept({args})}}"
                        );
                        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                            &text,
                            "Matrix.scala",
                            SOURCE_ID,
                        )
                        .unwrap_or_else(|e| panic!("{text}: {e:?}"));
                        cases += 1;
                    }
                }
            }
        }
    }
    assert_eq!(cases, 600);
    for (ty, _, _) in TYPES {
        for params in [
            format!("x:{ty},y:{ty},target:Target"),
            format!("x:{ty},target:Target,y:{ty}"),
            format!("target:Target,x:{ty},y:{ty}"),
        ] {
            let text = format!(
                "package example;class Target{{def accept(a:{ty},b:{ty}):{ty}=a}};class Reader{{private var flag:Boolean=true;def call({params}):{ty}=target.accept(if(flag)x else y,if(flag)y else x)}}"
            );
            dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                &text,
                "Positions.scala",
                SOURCE_ID,
            )
            .unwrap();
        }
    }
}

#[test]
fn if_arguments_keep_canonical_callee_types_singletons_determinism_and_scope() {
    use dotty_tasty::tasty::{
        RenderedNameSignature, RenderedParamSig, RenderedSignedName, SELECTIN_TAG, TastyFile,
    };
    for (ty, _, _) in TYPES {
        let literal = match ty {
            "Int" => "7",
            "Boolean" => "true",
            "Long" => "7L",
            "Float" => "-0.0f",
            "Double" => "-0.0d",
            _ => unreachable!(),
        };
        for expr in [
            "if (flag) x else x".to_owned(),
            format!("if (flag) {literal} else {literal}"),
        ] {
            let text = source(ty, &expr, false, 0);
            let a = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                &text,
                "Stable.scala",
                SOURCE_ID,
            )
            .unwrap();
            assert_eq!(
                a,
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &text,
                    "Stable.scala",
                    SOURCE_ID
                )
                .unwrap()
            );
            let file =
                TastyFile::parse_and_validate_scala_3_9(a.classes()[1].tasty_bytes()).unwrap();
            let expected = RenderedSignedName::Signed {
                original: "accept".into(),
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
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &renamed,
                    "Renamed.scala",
                    SOURCE_ID
                )
                .unwrap()
                .classes()[0]
                    .classfile_path(),
                "example/Client.class"
            );
        }
    }
    for expr in [
        "if (flag) {val saved:Int=x;saved} else x",
        "if (flag) (x: Int) else x",
        "if (flag) target.accept(x) else x",
        "if (flag) return x else x",
        "if (flag) x",
        "if (flag) x else 1L",
        "if (1) x else this.seed",
        "if (flag) (x match {case _=>x}) else this.seed",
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
fn if_arguments_preserve_bindings_types_repeated_nodes_and_limits_read_only() {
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
    for (ty, _, _) in TYPES {
        for condition in ["flag", "true", "false"] {
            dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(&source(ty,&format!("if ({condition}) x else this.seed"),false,3),"Identity.scala",SOURCE_ID,|batch| {
            let checked=batch.classes[1].tasty_plan;let raw=checked.plan();let before=raw.store.checkpoint();
            let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};let argument=call.args[0];
            let TreeKind::If(branch)=raw.typed_ast.get(argument).kind else {panic!()};
            let source_argument=raw.source_ast.iter().find_map(|(id,node)|(matches!(node.kind,TreeKind::If(_))&&raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(argument)).then_some(id)).unwrap();
            let TreeKind::If(source_if)=raw.source_ast.get(source_argument).kind else {panic!()};
            for removed in [source_argument,source_if.cond,source_if.then_branch,source_if.else_branch] {
                let missing=Missing{base:raw.typed_bindings,removed};let candidate=ClassStatePicklePlan{typed_bindings:&missing,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual:None,..}) if tree==removed));
                assert_eq!(before,raw.store.checkpoint());
            }
            for mutation in 0..6 {
                let mut typed=AstArena::new();for (_,node) in raw.typed_ast.iter(){typed.alloc(node.clone());}
                match mutation {
                    0=>typed.get_mut(argument).ty=if ty=="Boolean" {raw.definitions.int}else{raw.definitions.boolean},
                    1=>typed.get_mut(branch.cond).ty=raw.definitions.int,
                    2=>{let TreeKind::If(b)=&mut typed.get_mut(argument).kind else {panic!()};b.else_branch=branch.then_branch;},
                    3=>{let TreeKind::If(b)=&mut typed.get_mut(argument).kind else {panic!()};std::mem::swap(&mut b.then_branch,&mut b.else_branch);},
                    4=>{let TreeKind::Apply(c)=&mut typed.get_mut(root).kind else {panic!()};c.args[1]=argument;},
                    5=>{let foreign=batch.jvm_unit.classes[0].methods[0].body.unwrap();typed.get_mut(branch.then_branch).ty=raw.typed_ast.get(foreign).ty;},
                    _=>unreachable!(),
                }
                let candidate=ClassStatePicklePlan{typed_ast:&typed,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
                match mutation {
                    0=>assert!(matches!(error,PickleError::BodyType{tree,..} if tree==argument),"{ty}/{condition}: {error:?}"),
                    1 if condition=="flag"=>assert!(matches!(error,PickleError::Unsupported{..}),"{error:?}"),
                    1=>assert!(matches!(error,PickleError::BodyType{tree,..} if tree==branch.cond),"{error:?}"),
                    2=>assert!(matches!(error,PickleError::RepeatedExpression{tree} if tree==branch.then_branch),"{ty}/{condition}: {error:?}"),
                    3|5=>assert!(matches!(error,PickleError::Unsupported{..}),"{error:?}"),
                    4=>assert!(matches!(error,PickleError::BodyBinding{source: SOURCE_ID,expected,actual:Some(actual),..} if expected==argument && actual==call.args[1]),"{ty}/{condition}: {error:?}"),
                    _=>unreachable!(),
                }
                assert_eq!(before,raw.store.checkpoint());
            }
            assert_eq!(checked.pickle_with_limits(PickleLimits{projection:ProjectionLimits{max_expression_depth:0,..Default::default()},..Default::default()}).unwrap_err(),PickleError::LimitExceeded{kind:LimitKind::ExpressionDepth,limit:0});
            assert_eq!(before,raw.store.checkpoint());checked.pickle().unwrap();
        }).unwrap();
        }
    }
}

#[test]
fn conditional_arguments_encode_if_condition_and_arms_under_the_signed_call() {
    use dotty_tasty::tasty::{APPLY_TAG, IF_TAG, TastyFile};
    for (ty, _, _) in TYPES {
        let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &source(
                ty,
                "if (if (flag) other else !other) x else this.seed",
                false,
                0,
            ),
            "Wire.scala",
            SOURCE_ID,
        )
        .unwrap();
        let file =
            TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
        let index = file.ast_address_index().unwrap();
        let call = index
            .iter()
            .find(|n| {
                n.tag == APPLY_TAG && index.children_of(n.offset as u32).any(|c| c.tag == IF_TAG)
            })
            .unwrap();
        let argument = index
            .children_of(call.offset as u32)
            .find(|n| n.tag == IF_TAG)
            .unwrap();
        let children: Vec<_> = index.children_of(argument.offset as u32).collect();
        assert_eq!(children.len(), 3);
        assert_eq!(children[0].tag, IF_TAG);
        assert_eq!(index.iter().filter(|n| n.tag == IF_TAG).count(), 2);
    }
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        include_str!("../fixtures/jvm_tasty_if_arguments/IfArguments.scala"),
        "IfArguments.scala",
        SOURCE_ID,
    )
    .unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dotty-if-call-arguments-{label}-{}",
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
fn if_argument_truth_tables_order_state_and_null_receivers_execute_on_jdk21() {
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
fn if_arguments_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_if_arguments/run.py"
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
    assert!(stdout.contains(
        "Original Rust conditional primitive argument calls accepted by pinned Scala 3.9"
    ));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
