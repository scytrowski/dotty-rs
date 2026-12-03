use super::multi_int_match_call_arguments::source;
use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2526);
const SIMPLE: &str = "x match {case (0 | -2147483648) | 0 if flag => this.seed;case 0 | 65536 if other => value;case 2147483647 => this.seed;case _ => value}";

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "IntAlternativeArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn int_alternative_arguments_preserve_nested_patterns_order_and_guards() {
    use dotty_tasty::tasty::{ALTERNATIVE_TAG, CASEDEF_TAG, TastyFile};
    let text = source("Int", SIMPLE, false, 0);
    emit(
        &text
            .replace(&format!("target.accept(({SIMPLE}))"), SIMPLE)
            .replace(",target: Target", ""),
    );
    let output = emit(&text);
    let file = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    let index = file.ast_address_index().unwrap();
    assert_eq!(index.iter().filter(|n| n.tag == ALTERNATIVE_TAG).count(), 3);
    let cases: Vec<_> = index
        .iter()
        .filter(|n| n.tag == CASEDEF_TAG)
        .map(|n| n.decode_case_def().unwrap())
        .collect();
    assert_eq!(
        cases.iter().map(|c| c.guard.is_some()).collect::<Vec<_>>(),
        [true, true, false, false]
    );
    use dotty_tasty::tasty::{RawTree, TermValue};
    let RawTree::LengthNode(root) = &cases[0].pattern else {
        panic!()
    };
    let root = root.decode_alternative().unwrap();
    assert_eq!(root.alternatives.len(), 2);
    let RawTree::LengthNode(inner) = &root.alternatives[0] else {
        panic!()
    };
    let inner = inner.decode_alternative().unwrap();
    assert_eq!(inner.alternatives.len(), 2);
    let values: Vec<_> = inner
        .alternatives
        .iter()
        .chain([&root.alternatives[1]])
        .map(|p| {
            let RawTree::Leaf(p) = p else { panic!() };
            let TermValue::Int(value) = p.value else {
                panic!()
            };
            value
        })
        .collect();
    assert_eq!(values, [0, i32::MIN, 0]);
}

#[test]
fn int_alternative_arguments_compose_across_categories_receivers_and_slots() {
    for (ty, _, _) in super::if_call_arguments::TYPES {
        for expression in [
            SIMPLE.to_owned(),
            "x match {case 0 | 1 if flag => this.seed;case _ => value}".to_owned(),
            "x match {case 0 => this.seed;case 1 | 2 => value;case _ => value}".to_owned(),
            "x match {case (0) | (-1) if flag => this.seed;case (65536 | 0) if other => value;case _ => this.seed}".to_owned(),
            format!("(if (other) ({SIMPLE}) else value):{ty}"),
            format!("(x match {{case 0 | 1 => 65536;case _ => x}}) match {{case 65536 | -1 if (x match {{case 0 | 1 if flag => other;case _ => flag}}) => ({SIMPLE});case _ => value}}"),
        ] {
            for injected in [false,true] {
                for style in 0..6 {
                    let text=source(ty,&expression,injected,style);
                    let output=emit(&text);let again=emit(&text);
                    for (left,right) in output.classes().iter().zip(again.classes()) {
                        assert_eq!(left.classfile_bytes(),right.classfile_bytes());
                        assert_eq!(left.tasty_bytes(),right.tasty_bytes());
                    }
                }
            }
        }
        let text = source(ty, SIMPLE, false, 0)
            .replace(
                &format!("def accept(b: {ty}): {ty} = b"),
                &format!("def accept(b: {ty}): Unit = {{}}"),
            )
            .replace(&format!("target: Target): {ty}"), "target: Target): Unit");
        emit(&text);
    }
}

#[test]
fn int_alternative_arguments_authenticate_hits_misses_guards_joins_and_frames() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_classfile::constant_pool::{ConstantPoolEntry, ConstantPoolIndex};
    use dotty_jvm_tasty_contract::*;
    let mut corruptions = 0;
    for (ty, descriptor, width) in super::if_call_arguments::TYPES {
        for injected in [false, true] {
            for style in 0..6 {
                let text = source(ty, SIMPLE, injected, style);
                let artifacts = super::binary_sibling_calls::owned_artifacts(&emit(&text));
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
                        format!("(JDI){descriptor}")
                    } else {
                        format!("(ILexample/Target;){descriptor}")
                    }
                );
                let [Attribute::Code(code)] = method.attributes.as_slice() else {
                    panic!()
                };
                let slot = if injected { 6 } else { 3 };
                assert_eq!(code.max_locals, slot + 1);
                assert_eq!(
                    code.max_stack,
                    [3, 3.max(1 + 2 * width), 3 + width, 3 + width, 5, 3 + width][style]
                );
                let destination = |pc: usize| {
                    (pc as i64
                        + i64::from(i16::from_be_bytes(
                            code.code[pc + 1..pc + 3].try_into().unwrap(),
                        ))) as usize
                };
                let start = (if injected { 4 } else { 1 })
                    + match style {
                        2 => 4,
                        4 => 3,
                        _ => 0,
                    };
                let store = start + if injected { 2 } else { 1 };
                assert_eq!(code.code[store], if injected { 0x36 } else { 0x3e });
                let mut pc = store + if injected { 2 } else { 1 };
                let mut joins = Vec::new();
                for (patterns, guarded) in [
                    (&[0, i32::MIN, 0][..], true),
                    (&[0, 65536][..], true),
                    (&[i32::MAX][..], false),
                ] {
                    let mut hits = Vec::new();
                    let mut next = 0;
                    for (ordinal, &value) in patterns.iter().enumerate() {
                        if injected {
                            assert_eq!(&code.code[pc..pc + 2], &[0x15, slot as u8]);
                            pc += 2;
                        } else {
                            assert_eq!(code.code[pc], 0x1d);
                            pc += 1;
                        }
                        if value == 0 {
                            assert_eq!(code.code[pc], 0x03);
                            pc += 1;
                        } else {
                            assert_eq!(code.code[pc], 0x12);
                            assert_eq!(
                                file.constant_pool
                                    .get(ConstantPoolIndex(u16::from(code.code[pc + 1]))),
                                Some(&ConstantPoolEntry::Integer(value))
                            );
                            pc += 2;
                        }
                        let last = ordinal + 1 == patterns.len();
                        assert_eq!(code.code[pc], if last { 0xa0 } else { 0x9f });
                        if last {
                            next = destination(pc);
                        } else {
                            hits.push(destination(pc));
                        }
                        pc += 3;
                    }
                    assert!(hits.iter().all(|&hit| hit == pc));
                    if guarded {
                        pc += 4;
                        assert_eq!(code.code[pc], 0x99);
                        assert_eq!(destination(pc), next);
                        pc += 3;
                    }
                    pc += 4;
                    assert_eq!(code.code[pc], 0xa7);
                    joins.push(destination(pc));
                    pc += 3;
                    assert_eq!(next, pc);
                }
                assert!(joins.iter().all(|&join| join == pc + 4));
                let [Attribute::Other(frames)] = code.attributes.as_slice() else {
                    panic!()
                };
                assert_eq!(
                    file.constant_pool.utf8(frames.name_index),
                    Ok("StackMapTable")
                );
                assert_eq!(
                    u16::from_be_bytes(frames.bytes[..2].try_into().unwrap()),
                    if style == 3 { 12 } else { 6 }
                );
                let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
                let f = frames.bytes.as_ptr() as usize - bytes.as_ptr() as usize;
                let constant = bytes.windows(5).position(|w| w == [3, 0, 1, 0, 0]).unwrap() + 4;
                dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
                    &text,
                    "IntAlternativeArguments.scala",
                    SOURCE_ID,
                    |batch| {
                        let plans: Vec<_> = batch.classes.iter().map(|p| p.tasty_plan).collect();
                        let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
                        let before = batch.jvm_unit.store.checkpoint();
                        for pos in (offset..offset + code.code.len()).chain([
                            offset - 7,
                            offset - 5,
                            constant,
                        ]) {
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
                                "{ty}/{injected}/{style}/{pos}"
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
    println!("Rejected {corruptions} independent alternative byte/bound/pool/frame corruptions");
}

#[test]
fn int_alternative_arguments_reject_malformed_children_and_missing_bindings_read_only() {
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
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(&source("Int",SIMPLE,false,0),"IntAlternativeArguments.scala",SOURCE_ID,|batch| {
        let checked=batch.classes[1].tasty_plan;let raw=checked.plan();let before=raw.store.checkpoint();
        let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};
        let argument=call.args[0];let TreeKind::Match(matched)=&raw.typed_ast.get(argument).kind else {panic!()};
        let TreeKind::CaseDef(case)=raw.typed_ast.get(matched.cases[0]).kind else {panic!()};
        let TreeKind::Alternative(outer)=&raw.typed_ast.get(case.pattern).kind else {panic!()};
        let inner=outer.alternatives[0];let TreeKind::Alternative(nested)=&raw.typed_ast.get(inner).kind else {panic!()};let leaf=nested.alternatives[0];
        for target in [case.pattern,inner,leaf,case.guard.unwrap()] {
            let removed=raw.source_ast.iter().find_map(|(id,_)|(raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(target)).then_some(id)).unwrap();
            let missing=Missing(raw.typed_bindings,removed);
            let candidate=ClassStatePicklePlan{typed_bindings:&missing,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
            assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual:None,..}) if tree==removed));assert_eq!(before,raw.store.checkpoint());
        }
        for mutation in 0..9 {
            let mut ast=AstArena::<Typed>::new();for (_,node) in raw.typed_ast.iter(){ast.alloc(node.clone());}
            match mutation {
                0=>{let TreeKind::Alternative(a)=&mut ast.get_mut(case.pattern).kind else {panic!()};a.alternatives.clear();},
                1=>{let TreeKind::Alternative(a)=&mut ast.get_mut(inner).kind else {panic!()};a.alternatives[0]=case.pattern;},
                2=>{let TreeKind::Alternative(a)=&mut ast.get_mut(inner).kind else {panic!()};a.alternatives.swap(0,1);},
                3=>{let TreeKind::Literal(l)=&mut ast.get_mut(leaf).kind else {panic!()};l.value=dotty::core::Constant::Int(1);},
                4=>ast.get_mut(inner).ty=raw.definitions.boolean,
                5=>{let TreeKind::Alternative(a)=&mut ast.get_mut(inner).kind else {panic!()};a.alternatives.push(leaf);},
                6=>{let TreeKind::CaseDef(last)=raw.typed_ast.get(matched.cases[3]).kind else {panic!()};ast.get_mut(leaf).kind=raw.typed_ast.get(last.pattern).kind.clone();},
                7=>{let TreeKind::Literal(l)=&mut ast.get_mut(leaf).kind else {panic!()};l.value=dotty::core::Constant::Boolean(false);},
                8=>{let TreeKind::CaseDef(c)=&mut ast.get_mut(matched.cases[3]).kind else {panic!()};c.pattern=case.pattern;},
                _=>unreachable!(),
            }
            let candidate=ClassStatePicklePlan{typed_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
            let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
            match mutation {
                0|5=>assert!(matches!(error,PickleError::SourceShape{..}),"{mutation}: {error:?}"),
                1|2=>assert!(matches!(error,PickleError::BodyBinding{..}),"{mutation}: {error:?}"),
                3|4|7=>assert!(matches!(error,PickleError::BodyType{..}),"{mutation}: {error:?}"),
                _=>assert!(matches!(error,PickleError::Unsupported{..}),"{mutation}: {error:?}"),
            }
            assert_eq!(before,raw.store.checkpoint());
        }
        for projection in [ProjectionLimits{max_items:20,..Default::default()},ProjectionLimits{max_expression_depth:3,..Default::default()}] {
            assert!(matches!(checked.pickle_with_limits(PickleLimits{projection,..Default::default()}),Err(PickleError::LimitExceeded{..})));assert_eq!(before,raw.store.checkpoint());
        }
        checked.pickle().unwrap();
    }).unwrap();
    let alternatives = (0..32)
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(" | ");
    emit(&source(
        "Double",
        &format!("x match {{case {alternatives} if flag => this.seed;case _ => value}}"),
        true,
        4,
    ));
    for expression in [
        "flag match {case true | false if other => this.seed;case _ => value}",
        "x match {case 0 | 1 => this.seed}",
        "x match {case 0 | 1 => this.seed;case _ if flag => value}",
        "x match {case 0 | _ => this.seed;case _ => value}",
        "x match {case n @ (0 | 1) => this.seed;case _ => value}",
        "x match {case 0 | 1L => this.seed;case _ => value}",
        "x match {case 0 | (_:Int) => this.seed;case _ => value}",
        "x match {case 0 | 1 if target.accept(x)>0 => this.seed;case _ => value}",
    ] {
        assert!(
            dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
                &source("Int", expression, false, 0),
                "Bounds.scala",
                SOURCE_ID
            )
            .is_err(),
            "{expression}"
        );
    }
}

#[test]
fn int_alternative_arguments_authenticate_wide_constant_pushes_and_hit_targets() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_classfile::constant_pool::{ConstantPoolEntry, ConstantPoolIndex};
    use dotty_jvm_tasty_contract::*;
    let pads = (0..140)
        .map(|i| format!("def pad{i}():Int = {};", 100000 + i))
        .collect::<String>();
    let text = source(
        "Int",
        "x match {case 0 | 2147483647 | 65536 if flag => this.seed;case _ => value}",
        false,
        0,
    )
    .replace("def call(", &format!("{pads}def call("));
    let artifacts = super::binary_sibling_calls::owned_artifacts(&emit(&text));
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
    for (pc, value, opcode) in [(9, i32::MAX, 0x9f), (16, 65536, 0xa0)] {
        assert_eq!(code.code[pc], 0x13);
        let index = u16::from_be_bytes(code.code[pc + 1..pc + 3].try_into().unwrap());
        assert!(index > 255);
        assert_eq!(
            file.constant_pool.get(ConstantPoolIndex(index)),
            Some(&ConstantPoolEntry::Integer(value))
        );
        assert_eq!(code.code[pc + 3], opcode);
    }
    let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
    let constant = bytes
        .windows(5)
        .position(|w| w == [3, 0x7f, 0xff, 0xff, 0xff])
        .unwrap()
        + 4;
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
        &text,
        "IntAlternativeArguments.scala",
        SOURCE_ID,
        |batch| {
            let plans: Vec<_> = batch.classes.iter().map(|p| p.tasty_plan).collect();
            let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
            for pos in (offset + 9..offset + 22).chain([constant]) {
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
                    "{pos}"
                );
            }
            validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
        },
    )
    .unwrap();
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        include_str!(
            "../fixtures/jvm_tasty_int_alternative_arguments/IntAlternativeArguments.scala"
        ),
        "IntAlternativeArguments.scala",
        SOURCE_ID,
    )
    .unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dotty-int-alternative-call-arguments-{label}-{}",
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
fn int_alternative_arguments_execute_on_jdk21() {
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
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn int_alternatives_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_int_alternative_arguments/run.py"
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
        "Original Rust Int alternative primitive argument calls accepted by pinned Scala 3.9"
    ));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
