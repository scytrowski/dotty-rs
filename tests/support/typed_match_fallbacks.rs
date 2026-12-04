use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2532);

fn source(selector: &str, ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", &format!("x: {selector}"))
}

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "TypedMatchFallbacks.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn typed_match_fallbacks_keep_pattern_type_and_single_selector_evaluation() {
    let expression = "x match {case 0L if flag => this.seed;case _:Long => value}";
    let text = source("Long", "Int", expression, false, 0);
    emit(
        &text
            .replace(&format!("target.accept(({expression}))"), expression)
            .replace(",target: Target", ""),
    );
    let output = emit(&text);
    use dotty_tasty::tasty::{CASEDEF_TAG, IDENT_TAG, IDENTTPT_TAG, RawTree, TYPED_TAG, TastyFile};
    let file = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    let index = file.ast_address_index().unwrap();
    let cases: Vec<_> = index
        .iter()
        .filter(|n| n.tag == CASEDEF_TAG)
        .map(|n| n.decode_case_def().unwrap())
        .collect();
    let RawTree::LengthNode(pattern) = &cases[1].pattern else {
        panic!()
    };
    assert_eq!(pattern.tag, TYPED_TAG);
    let typed = pattern.decode_typed().unwrap();
    let RawTree::NatAst { tag, value, .. } = typed.expression else {
        panic!()
    };
    assert_eq!(tag, IDENT_TAG);
    assert_eq!(file.render_name(value).unwrap(), "_");
    let RawTree::NatAst { tag, value, .. } = typed.type_tree else {
        panic!()
    };
    assert_eq!(tag, IDENTTPT_TAG);
    assert_eq!(file.render_name(value).unwrap(), "Long");
}

const SELECTORS: [(&str, &str); 5] = [
    ("Int", "0"),
    ("Boolean", "true"),
    ("Long", "0L"),
    ("Float", "-0.0f"),
    ("Double", "-0.0d"),
];

#[test]
fn typed_match_fallbacks_compose_and_preserve_existing_prefix_code_and_frames() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    for (selector, literal) in SELECTORS {
        let prefix =
            format!("x match {{case {literal} if flag => this.seed;case _:{selector} => value}}");
        for (ty, _, _) in super::if_call_arguments::TYPES {
            for expression in [
                prefix.clone(),
                format!("x match {{case _:{selector} => value}}"),
                format!(
                    "({literal}:{selector}) match {{case (_:{selector}) => if (other) this.seed else value}}"
                ),
                format!(
                    "x match {{case {literal} if (x match {{case _:{selector} => flag}}) => (x match {{case _:{selector} => this.seed}});case _:{selector} => value}}"
                ),
            ] {
                for injected in [false, true] {
                    for style in 0..6 {
                        let text = source(selector, ty, &expression, injected, style);
                        let output = emit(&text);
                        let again = emit(&text);
                        for (left, right) in output.classes().iter().zip(again.classes()) {
                            assert_eq!(left.classfile_bytes(), right.classfile_bytes());
                            assert_eq!(left.tasty_bytes(), right.tasty_bytes());
                        }
                        if expression == prefix {
                            let control = emit(&text.replace(&format!("_:{selector}"), "_"));
                            let decode=|pair:&dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts| {
                            let f=ClassFile::decode(&mut Reader::new(pair.classes()[1].classfile_bytes())).unwrap();
                            let m=f.methods.iter().find(|m|f.constant_pool.utf8(m.name_index)==Ok("call")).unwrap();
                            let [Attribute::Code(c)]=m.attributes.as_slice() else {panic!()};
                            let frames:Vec<_>=c.attributes.iter().map(|a| {let Attribute::Other(a)=a else {panic!()};(f.constant_pool.utf8(a.name_index).unwrap().to_owned(),a.bytes.to_vec())}).collect();
                            (c.max_stack,c.max_locals,c.code.to_vec(),frames)
                        };
                            assert_eq!(decode(&output), decode(&control));
                        }
                    }
                }
            }
            let text = source(selector, ty, &prefix, false, 0)
                .replace(
                    &format!("def accept(b: {ty}): {ty} = b"),
                    &format!("def accept(b: {ty}): Unit = {{}}"),
                )
                .replace(&format!("target: Target): {ty}"), "target: Target): Unit");
            emit(&text);
        }
    }
}

#[test]
fn single_typed_fallbacks_have_exact_slots_code_bounds_and_no_type_test_or_frames() {
    authenticate_single_case_code(
        |selector| format!("x match {{case _:{selector} => value}}"),
        SOURCE_ID,
        "TypedMatchFallbacks.scala",
    );
}

// A plain and a same-family typed irrefutable case share the same JVM sequence.
// Keep independent expectations while testing each original source/TASTy shape.
pub(super) fn authenticate_single_case_code(
    expression: impl Fn(&str) -> String,
    source_id: SourceId,
    file_name: &str,
) {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_classfile::constant_pool::{ConstantPoolEntry, ConstantPoolIndex};
    use dotty_jvm_tasty_contract::*;
    let mut corruptions = 0;
    for (selector, sd, sw, load, store, compact_load, compact_store) in [
        ("Int", "I", 1, 0x15, 0x36, 0x1a, 0x3b),
        ("Boolean", "Z", 1, 0x15, 0x36, 0x1a, 0x3b),
        ("Long", "J", 2, 0x16, 0x37, 0x1e, 0x3f),
        ("Float", "F", 1, 0x17, 0x38, 0x22, 0x43),
        ("Double", "D", 2, 0x18, 0x39, 0x26, 0x47),
    ] {
        for (ty, descriptor, width) in super::if_call_arguments::TYPES {
            for injected in [false, true] {
                let text = source(selector, ty, &expression(selector), injected, 0);
                let artifacts = super::binary_sibling_calls::owned_artifacts(
                    &dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                        &text, file_name, source_id,
                    )
                    .unwrap(),
                );
                let bytes = &artifacts.classfiles[1].classfile_bytes;
                let file = ClassFile::decode(&mut Reader::new(bytes)).unwrap();
                let method = file
                    .methods
                    .iter()
                    .find(|m| file.constant_pool.utf8(m.name_index) == Ok("call"))
                    .unwrap();
                assert_eq!(
                    file.constant_pool.utf8(method.descriptor_index).unwrap(),
                    if injected {
                        format!("(JD{sd}){descriptor}")
                    } else {
                        format!("({sd}Lexample/Target;){descriptor}")
                    }
                );
                let [Attribute::Code(code)] = method.attributes.as_slice() else {
                    panic!()
                };
                assert_eq!(code.max_stack, 1 + sw.max(width));
                assert_eq!(
                    code.max_locals,
                    if injected { 5 + 2 * sw } else { 2 + 2 * sw }
                );
                assert!(code.attributes.is_empty());
                let pool_count = u16::from_be_bytes(bytes[8..10].try_into().unwrap());
                let member = |name: &str, descriptor: &str, is_method: bool| {
                    (1..pool_count)
                        .find(|&i| {
                            let entry = file.constant_pool.get(ConstantPoolIndex(i));
                            let parts = match (entry, is_method) {
                                (
                                    Some(ConstantPoolEntry::Fieldref {
                                        class_index,
                                        name_and_type_index,
                                    }),
                                    false,
                                )
                                | (
                                    Some(ConstantPoolEntry::Methodref {
                                        class_index,
                                        name_and_type_index,
                                    }),
                                    true,
                                ) => Some((*class_index, *name_and_type_index)),
                                _ => None,
                            };
                            parts.is_some_and(|(owner, nat)| {
                                file.constant_pool.class_name(owner)
                                    == Ok(if is_method {
                                        "example/Target"
                                    } else {
                                        "example/Reader"
                                    })
                                    && file.constant_pool.name_and_type(nat)
                                        == Ok((name, descriptor))
                            })
                        })
                        .unwrap()
                        .to_be_bytes()
                };
                let slot = if injected { 5 + sw } else { 2 + sw };
                let mut expected = Vec::new();
                if injected {
                    expected.extend([0x2a, 0xb4]);
                    expected.extend(member("inner", "Lexample/Target;", false));
                    expected.extend([load, 5]);
                } else {
                    expected.extend([0x2a + (1 + sw) as u8, compact_load + 1]);
                }
                if slot <= 3 {
                    expected.push(compact_store + slot as u8);
                } else {
                    expected.extend([store, slot as u8]);
                }
                expected.extend([0x2a, 0xb4]);
                expected.extend(member("value", descriptor, false));
                expected.push(0xb6);
                expected.extend(member(
                    "accept",
                    &format!("({descriptor}){descriptor}"),
                    true,
                ));
                expected.push(match ty {
                    "Int" | "Boolean" => 0xac,
                    "Long" => 0xad,
                    "Float" => 0xae,
                    "Double" => 0xaf,
                    _ => unreachable!(),
                });
                assert_eq!(code.code, expected);
                let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
                dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
                    &text,
                    file_name,
                    source_id,
                    |batch| {
                        let plans: Vec<_> = batch.classes.iter().map(|p| p.tasty_plan).collect();
                        let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
                        let before = batch.jvm_unit.store.checkpoint();
                        for pos in
                            (offset..offset + code.code.len()).chain([offset - 7, offset - 5])
                        {
                            let mut bad = artifacts.clone();
                            bad.classfiles[1].classfile_bytes[pos] ^= 1;
                            assert!(
                                matches!(
                                    validate_jvm_tasty_batch_artifacts(&proof, bad),
                                    Err(JvmTastyContractError::BatchArtifact {
                                        class_index: 1,
                                        phase: "cross-class invocation",
                                        ..
                                    })
                                ),
                                "{selector}/{ty}/{injected}/{pos}"
                            );
                            corruptions += 1;
                        }
                        assert_eq!(before, batch.jvm_unit.store.checkpoint());
                        validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
                    },
                )
                .unwrap();
            }
        }
    }
    println!("Rejected {corruptions} single irrefutable-case byte/bound corruptions");
}

#[test]
fn typed_match_fallbacks_authenticate_children_bindings_limits_and_reject_other_patterns() {
    use dotty::core::{
        SymbolId, TreeId,
        ast::{AstArena, TreeKind, Typed, Untyped},
    };
    use dotty_tasty_pickler::{
        ClassStatePicklePlan, PickleError, PickleLimits, ProjectionLimits, SourceTypedBindings,
    };
    struct Missing<'a>(&'a dyn SourceTypedBindings, TreeId<Untyped>);
    impl SourceTypedBindings for Missing<'_> {
        fn typed_at(&self, source: SourceId, tree: TreeId<Untyped>) -> Option<TreeId<Typed>> {
            (tree != self.1)
                .then(|| self.0.typed_at(source, tree))
                .flatten()
        }
        fn planned_class_symbols(&self) -> &[SymbolId] {
            self.0.planned_class_symbols()
        }
        fn planned_method_symbols(&self) -> &[SymbolId] {
            self.0.planned_method_symbols()
        }
    }
    for (selector, literal) in SELECTORS {
        let expression =
            format!("x match {{case {literal} if flag => this.seed;case _:{selector} => value}}");
        dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(&source(selector,"Int",&expression,true,0),"TypedMatchFallbacks.scala",SOURCE_ID,|batch| {
            let checked=batch.classes[1].tasty_plan;let raw=checked.plan();let before=raw.store.checkpoint();
            let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};let argument=call.args[0];
            let TreeKind::Match(matched)=&raw.typed_ast.get(argument).kind else {panic!()};
            let TreeKind::CaseDef(first)=raw.typed_ast.get(matched.cases[0]).kind else {panic!()};
            let TreeKind::CaseDef(last)=raw.typed_ast.get(matched.cases[1]).kind else {panic!()};
            let TreeKind::Typed(pattern)=raw.typed_ast.get(last.pattern).kind else {panic!()};
            for target in [last.pattern,pattern.tpt,pattern.expr] {
                let removed=raw.source_ast.iter().find_map(|(id,_)|(raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(target)).then_some(id)).unwrap();let missing=Missing(raw.typed_bindings,removed);
                let candidate=ClassStatePicklePlan{typed_bindings:&missing,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual:None,..}) if tree==removed));assert_eq!(before,raw.store.checkpoint());
            }
            for mutation in 0..12 {
                let mut ast=AstArena::<Typed>::new();for (_,node) in raw.typed_ast.iter(){ast.alloc(node.clone());}
                match mutation {
                    0=>ast.get_mut(last.pattern).ty=raw.definitions.unit,
                    1=>ast.get_mut(pattern.tpt).ty=raw.definitions.unit,
                    2=>ast.get_mut(pattern.expr).ty=raw.definitions.unit,
                    3=>{let TreeKind::Typed(p)=&mut ast.get_mut(last.pattern).kind else {panic!()};p.expr=last.pattern;},
                    4=>{let TreeKind::Typed(p)=&mut ast.get_mut(last.pattern).kind else {panic!()};p.tpt=last.pattern;},
                    5=>{let TreeKind::CaseDef(c)=&mut ast.get_mut(matched.cases[1]).kind else {panic!()};c.guard=first.guard;},
                    6=>{let TreeKind::Ident(i)=&mut ast.get_mut(pattern.expr).kind else {panic!()};i.backquoted=true;},
                    7=>ast.get_mut(pattern.tpt).kind=ast.get(pattern.expr).kind.clone(),
                    8=>{let TreeKind::Match(m)=&mut ast.get_mut(argument).kind else {panic!()};m.cases.swap(0,1);},
                    9=>{let TreeKind::Ident(i)=&mut ast.get_mut(pattern.expr).kind else {panic!()};let TreeKind::Ident(flag)=raw.typed_ast.get(first.guard.unwrap()).kind else {panic!()};i.name=flag.name;},
                    10=>ast.get_mut(matched.selector).ty=raw.definitions.unit,
                    11=>ast.get_mut(last.pattern).ty=if selector=="Int" {raw.definitions.long} else {raw.definitions.int},
                    _=>unreachable!(),
                }
                let candidate=ClassStatePicklePlan{typed_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
                match mutation {
                    3|4=>assert!(matches!(error,PickleError::RepeatedExpression{..}),"{mutation}: {error:?}"),
                    5|8=>assert!(matches!(error,PickleError::Unsupported{..}),"{mutation}: {error:?}"),
                    _=>assert!(matches!(error,PickleError::BodyType{..}),"{mutation}: {error:?}"),
                }
                assert_eq!(before,raw.store.checkpoint());
            }
            for projection in [ProjectionLimits{max_items:20,..Default::default()},ProjectionLimits{max_expression_depth:3,..Default::default()}] {
                assert!(matches!(checked.pickle_with_limits(PickleLimits{projection,..Default::default()}),Err(PickleError::LimitExceeded{..})));assert_eq!(before,raw.store.checkpoint());
            }
            checked.pickle().unwrap();
        }).unwrap();
        for pattern in [
            format!("_:scala.{selector}"),
            format!("_:`{selector}`"),
            "_:Any".into(),
            format!("n:{selector}"),
            format!("n @ (_:{selector})"),
            format!("{literal} | (_:{selector})"),
        ] {
            let expression =
                format!("x match {{case {literal} => this.seed;case {pattern} => value}}");
            assert!(
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &source(selector, "Int", &expression, false, 0),
                    "Bounds.scala",
                    SOURCE_ID
                )
                .is_err(),
                "{pattern}"
            );
        }
        {
            let expression = format!(
                "x match {{case {literal} => this.seed;case _:{selector} if flag => value}}"
            );
            assert!(
                dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                    &source(selector, "Int", &expression, false, 0),
                    "Bounds.scala",
                    SOURCE_ID
                )
                .is_err(),
                "{expression}"
            );
        }
    }
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        include_str!("../fixtures/jvm_tasty_typed_match_fallbacks/TypedMatchFallbacks.scala"),
        "TypedMatchFallbacks.scala",
        SOURCE_ID,
    )
    .unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dotty-typed-match-fallback-call-arguments-{label}-{}",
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
fn typed_match_fallbacks_execute_on_jdk21() {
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
            "/tests/fixtures/jvm_tasty_multi_int_match_arguments/JavaConsumer.java"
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
        "OK 4128 checks"
    );
    let compile = std::process::Command::new("javac")
        .args(["--release", "21", "-cp"])
        .arg(&directory)
        .arg("-d")
        .arg(&directory)
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_floating_match_arguments/EdgeConsumer.java"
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
        .arg("EdgeConsumer")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        "OK 2240 checks"
    );
    let compile = std::process::Command::new("javac")
        .args(["--release", "21", "-cp"])
        .arg(&directory)
        .arg("-d")
        .arg(&directory)
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_typed_match_fallbacks/TypedFallbackConsumer.java"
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
        .arg("TypedFallbackConsumer")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "OK 140 checks");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn typed_fallbacks_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_typed_match_fallbacks/run.py"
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
        "Original Rust typed-fallback match primitive argument calls accepted by pinned Scala 3.9"
    ));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
