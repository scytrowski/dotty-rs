use super::if_call_arguments::{TYPES, source};
use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2517);

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "AscribedArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

fn expressions(ty: &str) -> Vec<String> {
    let literal = match ty {
        "Int" => "-2147483648",
        "Boolean" => "false",
        "Long" => "-9223372036854775808L",
        "Float" => "-0.0f",
        "Double" => "-0.0d",
        _ => unreachable!(),
    };
    let mut values = vec![
        format!("(x:{ty})"),
        format!("((x:{ty}):{ty})"),
        format!("(this.seed:{ty})"),
        format!("({literal}:{ty})"),
        format!("((if ((flag:Boolean)) x else seed):{ty})"),
        format!("if (flag) (x:{ty}) else (seed:{ty})"),
    ];
    let extra: &[&str] = match ty {
        "Int" => &[
            "((x:Int)+(seed:Int):Int)",
            "((x:Int)/((if (flag) 2 else -1):Int):Int)",
            "if ((x>0:Boolean)) (x:Int) else (seed:Int)",
        ],
        "Boolean" => &[
            "(!(x:Boolean):Boolean)",
            "((x:Boolean)&&(seed:Boolean):Boolean)",
            "((x:Boolean)==(seed:Boolean):Boolean)",
        ],
        _ => &[],
    };
    values.extend(extra.iter().map(|s| (*s).to_owned()));
    values
}

#[test]
fn ascribed_arguments_preserve_exact_signatures_instructions_and_typed_nodes() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_tasty::tasty::{TYPED_TAG, TastyFile};
    for (ty, descriptor, width) in TYPES {
        for injected in [false, true] {
            for style in 0..6 {
                let result = emit(&source(ty, &format!("((x:{ty}):{ty})"), injected, style));
                let plain = emit(&source(ty, "x", injected, style).replace("(x)", "x"));
                let decode = |bytes| ClassFile::decode(&mut Reader::new(bytes)).unwrap();
                let annotated = decode(result.classes()[1].classfile_bytes());
                let erased = decode(plain.classes()[1].classfile_bytes());
                let method = |file: &ClassFile<'_>| {
                    file.methods
                        .iter()
                        .position(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
                        .unwrap()
                };
                let a = &annotated.methods[method(&annotated)];
                let b = &erased.methods[method(&erased)];
                assert_eq!(
                    annotated.constant_pool.utf8(a.descriptor_index).unwrap(),
                    if injected {
                        format!("(JD{descriptor}){descriptor}")
                    } else {
                        format!("({descriptor}Lexample/Target;){descriptor}")
                    }
                );
                let ([Attribute::Code(a)], [Attribute::Code(b)]) =
                    (a.attributes.as_slice(), b.attributes.as_slice())
                else {
                    panic!()
                };
                assert_eq!(a, b);
                assert_eq!(a.max_locals, if injected { 5 + width } else { 2 + width });
                let tasty =
                    TastyFile::parse_and_validate_scala_3_9(result.classes()[1].tasty_bytes())
                        .unwrap();
                assert_eq!(
                    tasty
                        .ast_address_index()
                        .unwrap()
                        .iter()
                        .filter(|n| n.tag == TYPED_TAG)
                        .count(),
                    if style == 3 { 4 } else { 2 }
                );
            }
        }
    }
}

#[test]
fn ascribed_argument_research_forms_compose_with_current_operand_trees() {
    for (ty, _, _) in TYPES {
        for expr in expressions(ty) {
            for injected in [false, true] {
                for style in 0..6 {
                    emit(&source(ty, &expr, injected, style));
                }
            }
        }
    }
}

#[test]
fn ascribed_arguments_preserve_bindings_types_identity_and_limits_read_only() {
    use dotty::core::{
        SymbolId, TreeId,
        ast::{AstArena, TreeKind, Typed, Untyped},
    };
    use dotty_tasty_pickler::{
        ClassStatePicklePlan, LimitKind, PickleError, PickleLimits, ProjectionLimits,
        SourceTypedBindings,
    };
    struct Missing<'a>(&'a dyn SourceTypedBindings, TreeId<Untyped>);
    impl SourceTypedBindings for Missing<'_> {
        fn typed_at(&self, s: SourceId, t: TreeId<Untyped>) -> Option<TreeId<Typed>> {
            if t == self.1 {
                None
            } else {
                self.0.typed_at(s, t)
            }
        }
        fn planned_class_symbols(&self) -> &[SymbolId] {
            self.0.planned_class_symbols()
        }
        fn planned_method_symbols(&self) -> &[SymbolId] {
            self.0.planned_method_symbols()
        }
    }
    for (ty, _, _) in TYPES {
        dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(&source(ty,&format!("((x:{ty}):{ty})"),false,3),"Identity.scala",SOURCE_ID,|batch| {
            let checked=batch.classes[1].tasty_plan;let raw=checked.plan();let before=raw.store.checkpoint();
            let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};let argument=call.args[0];
            let TreeKind::Typed(outer)=raw.typed_ast.get(argument).kind else {panic!()};let TreeKind::Typed(inner)=raw.typed_ast.get(outer.expr).kind else {panic!()};
            for id in [argument,outer.tpt,outer.expr,inner.tpt,inner.expr] {
                // Parentheses and the inner source node can bind the same typed root.
                for (removed,_) in raw.source_ast.iter().filter(|(s,_)|raw.typed_bindings.typed_at(SOURCE_ID,*s)==Some(id)) {
                    let missing=Missing(raw.typed_bindings,removed);let candidate=ClassStatePicklePlan{typed_bindings:&missing,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                    assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual:None,..}) if tree==removed));
                    assert_eq!(before,raw.store.checkpoint());
                }
            }
            for mutation in 0..7 {
                let mut typed=AstArena::new();for (_,node) in raw.typed_ast.iter(){typed.alloc(node.clone());}
                let wrong=match ty {"Long"=>raw.definitions.double,"Double"=>raw.definitions.long,"Float"=>raw.definitions.int,_=>raw.definitions.float};
                match mutation {
                    0=>typed.get_mut(argument).ty=wrong,
                    1=>typed.get_mut(outer.tpt).ty=wrong,
                    2=>typed.get_mut(outer.tpt).kind=raw.typed_ast.get(inner.expr).kind.clone(),
                    3=>{let TreeKind::Typed(v)=&mut typed.get_mut(argument).kind else {panic!()};v.expr=argument;},
                    4=>typed.get_mut(inner.expr).ty=raw.typed_ast.get(batch.jvm_unit.classes[0].methods[0].body.unwrap()).ty,
                    5=>{let TreeKind::Apply(c)=&mut typed.get_mut(root).kind else {panic!()};c.args[1]=argument;},
                    6=>typed.get_mut(outer.tpt).position=raw.typed_ast.get(inner.expr).position,
                    _=>unreachable!(),
                }
                let candidate=ClassStatePicklePlan{typed_ast:&typed,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
                match mutation {
                    0=>assert!(matches!(error,PickleError::BodyType{tree,..} if tree==argument),"{error:?}"),
                    1|2=>assert!(matches!(error,PickleError::BodyType{tree,..} if tree==outer.tpt),"{error:?}"),
                    3=>assert!(matches!(error,PickleError::RepeatedExpression{tree} if tree==argument),"{error:?}"),
                    4=>assert!(matches!(error,PickleError::Unsupported{..}),"{error:?}"),
                    5=>assert!(matches!(error,PickleError::BodyBinding{expected,actual:Some(actual),..} if expected==argument && actual==call.args[1]),"{error:?}"),
                    6=>assert!(matches!(error,PickleError::BodySpan{tree} if tree==outer.tpt),"{error:?}"),
                    _=>unreachable!(),
                }
                assert_eq!(before,raw.store.checkpoint());
            }
            assert_eq!(checked.pickle_with_limits(PickleLimits{projection:ProjectionLimits{max_expression_depth:0,..Default::default()},..Default::default()}).unwrap_err(),PickleError::LimitExceeded{kind:LimitKind::ExpressionDepth,limit:0});
            assert!(matches!(checked.pickle_with_limits(PickleLimits{projection:ProjectionLimits{max_items:0,..Default::default()},..Default::default()}),Err(PickleError::LimitExceeded{limit:0,..})));
            assert_eq!(before,raw.store.checkpoint());checked.pickle().unwrap();
        }).unwrap();
    }
}

#[test]
fn ascribed_arguments_keep_categories_results_determinism_and_scope() {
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
                            format!("x:{ty},target:Target,other:{other}")
                        };
                        let e = format!("((if ((true:Boolean)) (x:{ty}) else x):{ty})");
                        let (sig, args) = if position == 0 {
                            (format!("a:{ty},b:{other}"), format!("{e},(other:{other})"))
                        } else {
                            (format!("a:{other},b:{ty}"), format!("(other:{other}),{e}"))
                        };
                        let text = format!(
                            "package example;class Target{{def accept({sig}): {result} = {literal}}};class Reader{ctor}{{{alias}def call({params}): {result} = {recv}.accept({args})}}"
                        );
                        emit(&text);
                        cases += 1;
                    }
                }
            }
        }
        let text = source(ty, &format!("((x:{ty}):{ty})"), false, 0);
        let first = emit(&text);
        assert_eq!(first, emit(&text));
        let (target, reader) = text.split_once(";class Reader").unwrap();
        let reordered = format!(
            "package example;class Reader{reader};{}",
            target.strip_prefix("package example;").unwrap()
        )
        .replace("Target", "Provider")
        .replace("Reader", "Client")
        .replace("accept", "forwarded")
        .replace("seed", "state");
        assert_eq!(
            emit(&reordered).classes()[0].classfile_path(),
            "example/Client.class"
        );
    }
    assert_eq!(cases, 600);
    for expr in [
        "({val saved:Int=x;saved}:Int)",
        "((x match {case _=>x}):Int)",
        "(target.accept(x):Int)",
        "(return x:Int)",
        "(x:Long)",
        "(x:Float)",
        "(x:Unit)",
        "(x:Any)",
        "(x:scala.Int)",
        "(x:1)",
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
fn ascribed_arguments_keep_typed_nodes_under_apply_and_canonical_signed_types() {
    use dotty_tasty::tasty::{
        APPLY_TAG, IF_TAG, RenderedNameSignature, RenderedParamSig, RenderedSignedName,
        SELECTIN_TAG, TYPED_TAG, TastyFile,
    };
    for (ty, _, _) in TYPES {
        let output = emit(&source(
            ty,
            &format!("((if ((flag:Boolean)) (x:{ty}) else (this.seed:{ty})):{ty})"),
            false,
            0,
        ));
        let file =
            TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
        let index = file.ast_address_index().unwrap();
        let call = index
            .iter()
            .find(|n| {
                n.tag == APPLY_TAG
                    && index
                        .children_of(n.offset as u32)
                        .any(|c| c.tag == TYPED_TAG)
            })
            .unwrap();
        let argument = index
            .children_of(call.offset as u32)
            .find(|n| n.tag == TYPED_TAG)
            .unwrap();
        assert!(
            index
                .children_of(argument.offset as u32)
                .any(|n| n.tag == IF_TAG)
        );
        assert_eq!(index.iter().filter(|n| n.tag == TYPED_TAG).count(), 4);
        let expected = RenderedSignedName::Signed {
            original: "accept".into(),
            signature: RenderedNameSignature {
                result: format!("scala.{ty}"),
                parameters: vec![RenderedParamSig::TermParameter(format!("scala.{ty}"))],
            },
        };
        assert!(index.iter().filter(|n| n.tag == SELECTIN_TAG).any(|n| {
            file.names()
                .render_signed_name(n.decode_select_in().unwrap().name)
                .unwrap()
                == Some(expected.clone())
        }));
    }
}

#[test]
fn ascribed_argument_bytecode_frames_and_bounds_remain_exact() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_jvm_tasty_contract::*;
    let mut corruptions = 0;
    for (ty, _, _) in TYPES {
        for injected in [false, true] {
            for style in 0..6 {
                let plain = "if (flag) x else this.seed";
                let text = source(
                    ty,
                    &format!("((if ((flag:Boolean)) (x:{ty}) else (this.seed:{ty})):{ty})"),
                    injected,
                    style,
                );
                let output = emit(&text);
                let erased = emit(&source(ty, plain, injected, style));
                let artifacts = super::binary_sibling_calls::owned_artifacts(&output);
                let bytes = &artifacts.classfiles[1].classfile_bytes;
                let file = ClassFile::decode(&mut Reader::new(bytes)).unwrap();
                let untyped =
                    ClassFile::decode(&mut Reader::new(erased.classes()[1].classfile_bytes()))
                        .unwrap();
                let method = |file: &ClassFile<'_>| {
                    file.methods
                        .iter()
                        .position(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
                        .unwrap()
                };
                let ([Attribute::Code(code)], [Attribute::Code(reference)]) = (
                    file.methods[method(&file)].attributes.as_slice(),
                    untyped.methods[method(&untyped)].attributes.as_slice(),
                ) else {
                    panic!()
                };
                assert_eq!(code, reference);
                let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
                let [Attribute::Other(frames)] = code.attributes.as_slice() else {
                    panic!()
                };
                let frame_offset = frames.bytes.as_ptr() as usize - bytes.as_ptr() as usize;
                dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(&text,"AscribedArguments.scala",SOURCE_ID,|batch|{
                    let plans:Vec<_>=batch.classes.iter().map(|p|p.tasty_plan).collect();let proof=validate_jvm_tasty_batch(batch.jvm_unit,&plans).unwrap();let before=batch.jvm_unit.store.checkpoint();
                    // Each operand byte (including branch offsets and pool references)
                    // is independently corrupted without changing the attribute length.
                    for pos in 0..code.code.len() {
                        let mut bad=artifacts.clone();bad.classfiles[1].classfile_bytes[offset+pos]^=1;
                        assert!(matches!(validate_jvm_tasty_batch_artifacts(&proof,bad),Err(JvmTastyContractError::BatchArtifact{class_index:1,phase:"cross-class invocation",..})),"{ty}/{injected}/{style}/{pos}");corruptions+=1;
                    }
                    for pos in [offset-7,offset-5,frame_offset+1,frame_offset+frames.bytes.len()-1] {
                        let mut bad=artifacts.clone();bad.classfiles[1].classfile_bytes[pos]^=1;
                        let phase_expected=if pos<offset {"cross-class invocation"}else{"StackMapTable"};
                        assert!(matches!(validate_jvm_tasty_batch_artifacts(&proof,bad),Err(JvmTastyContractError::BatchArtifact{class_index:1,phase,..}) if phase==phase_expected));corruptions+=1;
                    }
                    assert_eq!(before,batch.jvm_unit.store.checkpoint());validate_jvm_tasty_batch_artifacts(&proof,artifacts.clone()).unwrap();
                }).unwrap();
            }
        }
    }
    println!("Audited {corruptions} independent corruptions");
    assert!(corruptions > 1500);
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        include_str!("../fixtures/jvm_tasty_ascribed_arguments/AscribedArguments.scala"),
        "AscribedArguments.scala",
        SOURCE_ID,
    )
    .unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dotty-ascribed-call-arguments-{label}-{}",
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
fn ascribed_argument_truth_tables_order_state_and_null_receivers_execute_on_jdk21() {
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
fn ascribed_arguments_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_ascribed_arguments/run.py"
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
            "Original Rust ascribed primitive argument calls accepted by pinned Scala 3.9"
        )
    );
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
