use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2534);

fn source(selector: &str, ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", &format!("x: {selector}"))
}

fn simple(selector: &str) -> String {
    format!(
        "x match {{case _:{selector} if flag => this.seed;case _:{selector} if other => value;case _:{selector} => this.seed}}"
    )
}

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "GuardedTypedMatches.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn guarded_typed_match_arguments_preserve_patterns_guards_and_order() {
    use dotty_tasty::tasty::{CASEDEF_TAG, IDENT_TAG, IDENTTPT_TAG, RawTree, TYPED_TAG, TastyFile};
    for (selector, _, _) in super::if_call_arguments::TYPES {
        let expression = simple(selector);
        let text = source(selector, "Int", &expression, false, 0);
        emit(
            &text
                .replace(&format!("target.accept(({expression}))"), &expression)
                .replace(",target: Target", ""),
        );
        let output = emit(&text);
        let file =
            TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
        let index = file.ast_address_index().unwrap();
        let cases: Vec<_> = index
            .iter()
            .filter(|n| n.tag == CASEDEF_TAG)
            .map(|n| n.decode_case_def().unwrap())
            .collect();
        assert_eq!(
            cases.iter().map(|c| c.guard.is_some()).collect::<Vec<_>>(),
            [true, true, false]
        );
        for case in cases {
            let RawTree::LengthNode(pattern) = case.pattern else {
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
            assert_eq!(file.render_name(value).unwrap(), selector);
        }
    }
}

const SELECTORS: [(&str, &str); 5] = [
    ("Int", "0"),
    ("Boolean", "true"),
    ("Long", "0L"),
    ("Float", "-0.0f"),
    ("Double", "-0.0d"),
];

#[test]
fn guarded_typed_match_arguments_compose_across_families_results_receivers_and_slots() {
    for (selector, literal) in SELECTORS {
        for (ty, _, _) in super::if_call_arguments::TYPES {
            for expression in [
                simple(selector),
                format!(
                    "x match {{case {literal} if flag => this.seed;case _:{selector} if other => value;case {literal} => this.seed;case _ => value}}"
                ),
                format!(
                    "(x:{selector}) match {{case _:{selector} if (x match {{case _:{selector} if other => flag;case _:{selector} => other}}) => (if (flag) this.seed else value);case _:{selector} => value}}"
                ),
                if selector == "Boolean" {
                    "x match {case true if flag => this.seed;case true => value;case false => this.seed}".to_owned()
                } else {
                    format!(
                        "x match {{case _:{selector} if flag && other => value;case {literal} if flag => this.seed;case _:{selector} => value}}"
                    )
                },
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
                    }
                }
            }
            let text = source(selector, ty, &simple(selector), false, 0)
                .replace(
                    &format!("def accept(b: {ty}): {ty} = b"),
                    &format!("def accept(b: {ty}): Unit = {{}}"),
                )
                .replace(&format!("target: Target): {ty}"), "target: Target): Unit");
            emit(&text);
        }
    }
    emit(&source(
        "Boolean",
        "Int",
        "x match {case true if flag => this.seed;case false => value;case _ => this.seed}",
        false,
        0,
    ));
    emit(&super::multi_int_match_call_arguments::source(
        "Int",
        "flag match {case true if other => this.seed;case false => value;case _ => value}",
        false,
        0,
    ));
}

#[test]
fn guarded_typed_match_arguments_authenticate_exact_guards_frames_slots_and_bounds() {
    authenticate_guard_only_matches(simple, SOURCE_ID, "GuardedTypedMatches.scala");
}

// Typed and plain wildcard guard prefixes have identical JVM instructions.
// Share independent expectations, while each test keeps its own source/TASTy shape.
pub(super) fn authenticate_guard_only_matches(
    expression: impl Fn(&str) -> String,
    source_id: SourceId,
    file_name: &str,
) {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_classfile::{
        bytecode::{FullFrame, StackMapTable, VerificationTypeInfo as V},
        constant_pool::{ConstantPoolEntry, ConstantPoolIndex},
    };
    use dotty_jvm_tasty_contract::*;
    let mut corruptions = 0;
    for (selector, sd, sw, load, store, compact_load, compact_store, verification) in [
        ("Int", "I", 1, 0x15, 0x36, 0x1a, 0x3b, V::Integer),
        ("Boolean", "Z", 1, 0x15, 0x36, 0x1a, 0x3b, V::Integer),
        ("Long", "J", 2, 0x16, 0x37, 0x1e, 0x3f, V::Long),
        ("Float", "F", 1, 0x17, 0x38, 0x22, 0x43, V::Float),
        ("Double", "D", 2, 0x18, 0x39, 0x26, 0x47, V::Double),
    ] {
        for (ty, descriptor, width) in super::if_call_arguments::TYPES {
            for injected in [false, true] {
                for style in [0, 3, 4] {
                    let text = source(selector, ty, &expression(selector), injected, style);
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
                    let slot = if injected { 5 + sw } else { 2 + sw };
                    assert_eq!(code.max_locals, slot + sw);
                    assert_eq!(
                        code.max_stack,
                        match style {
                            0 => 1 + sw.max(width),
                            3 => 1 + width + sw.max(width),
                            4 => 3 + sw.max(width),
                            _ => unreachable!(),
                        }
                    );
                    let count = u16::from_be_bytes(bytes[8..10].try_into().unwrap());
                    let target = ConstantPoolIndex(
                        (1..count)
                            .find(|&i| {
                                file.constant_pool.class_name(ConstantPoolIndex(i))
                                    == Ok("example/Target")
                            })
                            .unwrap(),
                    );
                    let value = match ty {
                        "Int" | "Boolean" => V::Integer,
                        "Long" => V::Long,
                        "Float" => V::Float,
                        "Double" => V::Double,
                        _ => unreachable!(),
                    };
                    let locals = if injected {
                        vec![
                            V::Object(file.this_class),
                            V::Long,
                            V::Double,
                            verification,
                            verification,
                        ]
                    } else {
                        vec![
                            V::Object(file.this_class),
                            verification,
                            V::Object(target),
                            verification,
                        ]
                    };
                    let field = |pc: usize, name: &str, descriptor: &str| {
                        assert_eq!(&code.code[pc..pc + 2], &[0x2a, 0xb4]);
                        let index = ConstantPoolIndex(u16::from_be_bytes(
                            code.code[pc + 2..pc + 4].try_into().unwrap(),
                        ));
                        let Some(ConstantPoolEntry::Fieldref {
                            class_index,
                            name_and_type_index,
                        }) = file.constant_pool.get(index)
                        else {
                            panic!()
                        };
                        assert_eq!(
                            file.constant_pool.class_name(*class_index),
                            Ok("example/Reader")
                        );
                        assert_eq!(
                            file.constant_pool.name_and_type(*name_and_type_index),
                            Ok((name, descriptor))
                        );
                    };
                    let destination = |pc: usize| {
                        (pc as i64
                            + i64::from(i16::from_be_bytes(
                                code.code[pc + 1..pc + 3].try_into().unwrap(),
                            ))) as usize
                    };
                    let mut pc = (if injected { 4 } else { 1 }) + if style == 4 { 3 } else { 0 };
                    let mut expected_frames = Vec::new();
                    for argument in 0..if style == 3 { 2 } else { 1 } {
                        let mut carried = vec![V::Object(target)];
                        if style == 4 {
                            carried.push(V::Long);
                        } else if argument == 1 {
                            carried.push(value);
                        }
                        if injected {
                            assert_eq!(&code.code[pc..pc + 2], &[load, 5]);
                            pc += 2;
                        } else {
                            assert_eq!(code.code[pc], compact_load + 1);
                            pc += 1;
                        }
                        if slot <= 3 {
                            assert_eq!(code.code[pc], compact_store + slot as u8);
                            pc += 1;
                        } else {
                            assert_eq!(&code.code[pc..pc + 2], &[store, slot as u8]);
                            pc += 2;
                        }
                        let mut joins = Vec::new();
                        for (guard, body) in [("flag", "seed"), ("other", "value")] {
                            field(pc, guard, "Z");
                            pc += 4;
                            assert_eq!(code.code[pc], 0x99);
                            let next = destination(pc);
                            pc += 3;
                            field(pc, body, descriptor);
                            pc += 4;
                            assert_eq!(code.code[pc], 0xa7);
                            joins.push(destination(pc));
                            pc += 3;
                            assert_eq!(next, pc);
                            expected_frames.push(FullFrame {
                                pc: pc as u32,
                                locals: locals.clone(),
                                stack: carried.clone(),
                            });
                        }
                        field(pc, "seed", descriptor);
                        pc += 4;
                        assert!(joins.iter().all(|&join| join == pc));
                        carried.push(value);
                        expected_frames.push(FullFrame {
                            pc: pc as u32,
                            locals: locals.clone(),
                            stack: carried,
                        });
                    }
                    let [Attribute::Other(frames)] = code.attributes.as_slice() else {
                        panic!()
                    };
                    assert_eq!(
                        file.constant_pool.utf8(frames.name_index),
                        Ok("StackMapTable")
                    );
                    assert_eq!(
                        frames.bytes,
                        StackMapTable {
                            frames: expected_frames
                        }
                        .encode_payload(&file.constant_pool)
                        .unwrap()
                    );
                    let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
                    let f = frames.bytes.as_ptr() as usize - bytes.as_ptr() as usize;
                    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
                        &text,
                        file_name,
                        source_id,
                        |batch| {
                            let plans: Vec<_> =
                                batch.classes.iter().map(|p| p.tasty_plan).collect();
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
                                    "{selector}/{ty}/{injected}/{style}/{pos}"
                                );
                                corruptions += 1;
                            }
                            for pos in [f + 1, f + 4, f + frames.bytes.len() - 1] {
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
                            assert_eq!(before, batch.jvm_unit.store.checkpoint());
                            validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
                        },
                    )
                    .unwrap();
                }
            }
        }
    }
    println!("Rejected {corruptions} guard-only match code/bound/frame corruptions");
}

#[test]
fn guarded_typed_match_arguments_authenticate_children_bindings_limits_and_reject_other_patterns() {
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
        let expression = simple(selector);
        dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(&source(selector,"Int",&expression,true,0),"GuardedTypedMatches.scala",SOURCE_ID,|batch| {
            let checked=batch.classes[1].tasty_plan;let raw=checked.plan();let before=raw.store.checkpoint();
            let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};let argument=call.args[0];
            let TreeKind::Match(matched)=&raw.typed_ast.get(argument).kind else {panic!()};
            let TreeKind::CaseDef(first)=raw.typed_ast.get(matched.cases[0]).kind else {panic!()};
            let TreeKind::CaseDef(last)=raw.typed_ast.get(matched.cases[2]).kind else {panic!()};
            let TreeKind::Typed(pattern)=raw.typed_ast.get(last.pattern).kind else {panic!()};
            let TreeKind::Typed(prefix)=raw.typed_ast.get(first.pattern).kind else {panic!()};
            for target in [matched.selector,first.pattern,prefix.tpt,prefix.expr,first.guard.unwrap(),last.pattern,pattern.tpt,pattern.expr] {
                let removed=raw.source_ast.iter().find_map(|(id,_)|(raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(target)).then_some(id)).unwrap();let missing=Missing(raw.typed_bindings,removed);
                let candidate=ClassStatePicklePlan{typed_bindings:&missing,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual:None,..}) if tree==removed));assert_eq!(before,raw.store.checkpoint());
            }
            for mutation in 0..18 {
                let mut ast=AstArena::<Typed>::new();for (_,node) in raw.typed_ast.iter(){ast.alloc(node.clone());}
                match mutation {
                    0=>ast.get_mut(last.pattern).ty=raw.definitions.unit,
                    1=>ast.get_mut(pattern.tpt).ty=raw.definitions.unit,
                    2=>ast.get_mut(pattern.expr).ty=raw.definitions.unit,
                    3=>{let TreeKind::Typed(p)=&mut ast.get_mut(last.pattern).kind else {panic!()};p.expr=last.pattern;},
                    4=>{let TreeKind::Typed(p)=&mut ast.get_mut(last.pattern).kind else {panic!()};p.tpt=last.pattern;},
                    5=>{let TreeKind::CaseDef(c)=&mut ast.get_mut(matched.cases[2]).kind else {panic!()};c.guard=first.guard;},
                    6=>{let TreeKind::Ident(i)=&mut ast.get_mut(pattern.expr).kind else {panic!()};i.backquoted=true;},
                    7=>ast.get_mut(pattern.tpt).kind=ast.get(pattern.expr).kind.clone(),
                    8=>{let TreeKind::Match(m)=&mut ast.get_mut(argument).kind else {panic!()};m.cases.swap(0,2);},
                    9=>{let TreeKind::Ident(i)=&mut ast.get_mut(pattern.expr).kind else {panic!()};let TreeKind::Ident(flag)=raw.typed_ast.get(first.guard.unwrap()).kind else {panic!()};i.name=flag.name;},
                    10=>ast.get_mut(matched.selector).ty=raw.definitions.unit,
                    11=>ast.get_mut(last.pattern).ty=if selector=="Int" {raw.definitions.long} else {raw.definitions.int},
                    12=>ast.get_mut(first.pattern).ty=raw.definitions.unit,
                    13=>ast.get_mut(prefix.tpt).ty=raw.definitions.unit,
                    14=>ast.get_mut(prefix.expr).ty=raw.definitions.unit,
                    15=>ast.get_mut(first.guard.unwrap()).ty=raw.definitions.long,
                    16=>{let TreeKind::CaseDef(c)=&mut ast.get_mut(matched.cases[0]).kind else {panic!()};c.guard=Some(argument);},
                    17=>{let TreeKind::CaseDef(c)=&mut ast.get_mut(matched.cases[0]).kind else {panic!()};c.guard=None;},
                    _=>unreachable!(),
                }
                let candidate=ClassStatePicklePlan{typed_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
                match mutation {
                    3|4|16=>assert!(matches!(error,PickleError::RepeatedExpression{..}),"{mutation}: {error:?}"),
                    5|8|15|17=>assert!(matches!(error,PickleError::Unsupported{..}),"{mutation}: {error:?}"),
                    _=>assert!(matches!(error,PickleError::BodyType{..}),"{mutation}: {error:?}"),
                }
                assert_eq!(before,raw.store.checkpoint());
            }
            for projection in [ProjectionLimits{max_items:20,..Default::default()},ProjectionLimits{max_expression_depth:3,..Default::default()}] {
                assert!(matches!(checked.pickle_with_limits(PickleLimits{projection,..Default::default()}),Err(PickleError::LimitExceeded{..})));assert_eq!(before,raw.store.checkpoint());
            }
            checked.pickle().unwrap();
        }).unwrap();
        for expression in [
            format!("x match {{case _:{selector} if flag => this.seed}}"),
            format!("x match {{case _:{selector} => this.seed;case _ => value}}"),
            format!("x match {{case n:{selector} if flag => this.seed;case _ => value}}"),
            format!("x match {{case _:scala.{selector} if flag => this.seed;case _ => value}}"),
            format!(
                "x match {{case {literal} | (_:{selector}) if flag => this.seed;case _ => value}}"
            ),
            format!(
                "x match {{case _:{selector} if flag => this.seed;case _:{selector} if other => value}}"
            ),
            format!("x match {{case _:{selector} if true => this.seed}}"),
            "x match {case _ => value}".to_owned(),
        ] {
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
    for expression in [
        "x match {case true if flag => this.seed;case false => value}",
        "x match {case true | false if flag => this.seed;case _ => value}",
    ] {
        assert!(
            dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                &source("Boolean", "Int", expression, false, 0),
                "Bounds.scala",
                SOURCE_ID
            )
            .is_err(),
            "{expression}"
        );
    }
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        include_str!("../fixtures/jvm_tasty_guarded_typed_matches/GuardedTypedMatches.scala"),
        "GuardedTypedMatches.scala",
        SOURCE_ID,
    )
    .unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dotty-guarded-typed-match-call-arguments-{label}-{}",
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
fn guarded_typed_match_arguments_execute_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    execute_fixture_on_jdk21(write_fixture("java"));
}

pub(super) fn execute_fixture_on_jdk21(directory: std::path::PathBuf) {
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
    let compile = std::process::Command::new("javac")
        .args(["--release", "21", "-cp"])
        .arg(&directory)
        .arg("-d")
        .arg(&directory)
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_guarded_typed_matches/GuardedTypedConsumer.java"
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
        .arg("GuardedTypedConsumer")
        .output()
        .unwrap();
    assert!(
        run.status.success(),
        "{}",
        String::from_utf8_lossy(&run.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        "OK 2368 checks"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn guarded_typed_matches_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_guarded_typed_matches/run.py"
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
        "Original Rust guarded-typed match primitive argument calls accepted by pinned Scala 3.9"
    ));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
