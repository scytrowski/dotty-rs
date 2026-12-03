use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2525);
const SIMPLE: &str = "x match {case 0 if flag => this.seed;case 0 => value;case 65536 if other => this.seed;case _ => value}";

pub(super) fn source(ty: &str, expression: &str, injected: bool, style: usize) -> String {
    let value = match ty {
        "Int" => "-2147483648",
        "Boolean" => "false",
        "Long" => "-9223372036854775808L",
        "Float" => "-0.0f",
        "Double" => "-0.0d",
        _ => unreachable!(),
    };
    super::if_call_arguments::source(ty, expression, injected, style)
        .replace(&format!("x: {ty}"), "x: Int")
        .replace(
            "def call(",
            &format!("private val value:{ty} = {value};def call("),
        )
}

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "MultiIntMatchArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn multi_int_match_arguments_preserve_ordered_patterns_and_guards() {
    use dotty_tasty::tasty::{CASEDEF_TAG, TastyFile};
    let text = source("Int", SIMPLE, false, 0);
    // The identical standalone expression is already supported by both producers.
    emit(
        &text
            .replace(&format!("target.accept(({SIMPLE}))"), SIMPLE)
            .replace(",target: Target", ""),
    );
    let output = emit(&text);
    let file = TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
    let cases: Vec<_> = file
        .ast_address_index()
        .unwrap()
        .iter()
        .filter(|n| n.tag == CASEDEF_TAG)
        .map(|n| n.decode_case_def().unwrap().guard.is_some())
        .collect();
    assert_eq!(cases, [true, false, true, false]);
}

#[test]
fn multi_int_match_arguments_compose_across_categories_receivers_and_slots() {
    for (ty, _, _) in super::if_call_arguments::TYPES {
        for expression in [
            SIMPLE.to_owned(),
            "x match {case 0 => this.seed;case 1 => value;case _ => value}".to_owned(),
            format!("({SIMPLE}):{ty}"),
            format!("if (other) ({SIMPLE}) else value"),
            "x match {case -2147483648 if flag => value;case 2147483647 if other => this.seed;case -32769 => value;case 32767 if !other => this.seed;case _ => value}".into(),
            format!("(x match {{case 0 => 65536;case 1 if flag => -1;case _ => x}}) match {{case -1 if (x match {{case 0 if flag => other;case 1 => !other;case _ => flag}}) => ({SIMPLE});case 65536 => value;case _ => this.seed}}"),
        ] {
            for injected in [false, true] {
                for style in 0..6 {
                    let text = source(ty, &expression, injected, style);
                    let output = emit(&text);
                    let again = emit(&text);
                    for (left, right) in output.classes().iter().zip(again.classes()) {
                        assert_eq!(left.classfile_bytes(), right.classfile_bytes());
                        assert_eq!(left.tasty_bytes(), right.tasty_bytes());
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
fn multi_int_match_arguments_authenticate_each_next_case_join_frame_and_bound() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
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
                let mut pc = store + if injected { 2 } else { 1 };
                let mut joins = Vec::new();
                for (ordinal, guarded) in [true, false, true].into_iter().enumerate() {
                    if injected {
                        assert_eq!(&code.code[pc..pc + 2], &[0x15, slot as u8]);
                        pc += 2;
                    } else {
                        assert_eq!(code.code[pc], 0x1d);
                        pc += 1;
                    }
                    assert_eq!(code.code[pc], if ordinal == 2 { 0x12 } else { 0x03 });
                    pc += if ordinal == 2 { 2 } else { 1 };
                    assert_eq!(code.code[pc], 0xa0);
                    let next = destination(pc);
                    pc += 3;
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
                    if style == 3 { 8 } else { 4 }
                );
                let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
                let f = frames.bytes.as_ptr() as usize - bytes.as_ptr() as usize;
                let constant = bytes.windows(5).position(|w| w == [3, 0, 1, 0, 0]).unwrap() + 4;
                dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
                    &text,
                    "MultiIntMatchArguments.scala",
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
    println!("Rejected {corruptions} independent multi-case byte/bound/pool/frame corruptions");
}

#[test]
fn multi_int_match_arguments_reject_malformed_middle_cases_read_only() {
    use dotty::core::ast::{AstArena, TreeKind, Typed};
    use dotty_tasty_pickler::{ClassStatePicklePlan, PickleError, PickleLimits, ProjectionLimits};
    struct Missing<'a>(
        &'a dyn dotty_tasty_pickler::SourceTypedBindings,
        dotty::core::TreeId<dotty::core::ast::Untyped>,
    );
    impl dotty_tasty_pickler::SourceTypedBindings for Missing<'_> {
        fn typed_at(
            &self,
            source: SourceId,
            tree: dotty::core::TreeId<dotty::core::ast::Untyped>,
        ) -> Option<dotty::core::TreeId<Typed>> {
            (tree != self.1)
                .then(|| self.0.typed_at(source, tree))
                .flatten()
        }
        fn planned_class_symbols(&self) -> &[dotty::core::SymbolId] {
            self.0.planned_class_symbols()
        }
        fn planned_method_symbols(&self) -> &[dotty::core::SymbolId] {
            self.0.planned_method_symbols()
        }
    }
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(&source("Int",SIMPLE,false,0),"MultiIntMatchArguments.scala",SOURCE_ID,|batch| {
        let checked=batch.classes[1].tasty_plan;let raw=checked.plan();let before=raw.store.checkpoint();
        let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();
        let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};
        let argument=call.args[0];
        let TreeKind::Match(matched)=&raw.typed_ast.get(argument).kind else {panic!()};
        let middle=matched.cases[2];
        let TreeKind::CaseDef(case)=raw.typed_ast.get(middle).kind else {panic!()};
        for target in [middle, case.pattern, case.guard.unwrap(), case.body] {
            let removed=raw.source_ast.iter().find_map(|(id,_)| (raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(target)).then_some(id)).unwrap();
            let missing=Missing(raw.typed_bindings,removed);
            let candidate=ClassStatePicklePlan{typed_bindings:&missing,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
            assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual:None,..}) if tree==removed));
            assert_eq!(before,raw.store.checkpoint());
        }
        for mutation in 0..7 {
            let mut ast=AstArena::<Typed>::new();for (_,node) in raw.typed_ast.iter(){ast.alloc(node.clone());}
            match mutation {
                0=>{let TreeKind::Match(m)=&mut ast.get_mut(argument).kind else {panic!()};m.cases[2]=m.cases[0];},
                1=>{let TreeKind::Literal(l)=&mut ast.get_mut(case.pattern).kind else {panic!()};l.value=dotty::core::Constant::Int(-65536);},
                2=>{let TreeKind::CaseDef(c)=&mut ast.get_mut(middle).kind else {panic!()};c.guard=Some(argument);},
                3=>ast.get_mut(case.guard.unwrap()).ty=raw.definitions.int,
                4=>ast.get_mut(middle).ty=raw.definitions.boolean,
                5=>{let TreeKind::CaseDef(c)=&mut ast.get_mut(matched.cases[3]).kind else {panic!()};c.guard=case.guard;},
                6=>{let TreeKind::Match(m)=&mut ast.get_mut(argument).kind else {panic!()};m.cases.swap(1,2);},
                _=>unreachable!(),
            }
            let candidate=ClassStatePicklePlan{typed_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
            let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
            match mutation {
                0|2=>assert!(matches!(error,PickleError::RepeatedExpression{..}),"{mutation}: {error:?}"),
                1=>assert!(matches!(error,PickleError::BodyType{..}),"{mutation}: {error:?}"),
                6=>assert!(matches!(error,PickleError::BodyBinding{..}|PickleError::Unsupported{..}),"{mutation}: {error:?}"),
                _=>assert!(matches!(error,PickleError::Unsupported{..}),"{mutation}: {error:?}"),
            }
            assert_eq!(before,raw.store.checkpoint());
        }
        for max_items in [0,20] {
            assert!(matches!(checked.pickle_with_limits(PickleLimits{projection:ProjectionLimits{max_items,..Default::default()},..Default::default()}),Err(PickleError::LimitExceeded{limit,..}) if limit==max_items));
            assert_eq!(before,raw.store.checkpoint());
        }
        checked.pickle().unwrap();
    }).unwrap();
    let cases = (0..32)
        .map(|i| format!("case {i} if flag => this.seed;"))
        .collect::<String>();
    emit(&source(
        "Double",
        &format!("x match {{{cases}case _ => value}}"),
        true,
        4,
    ));
    for expression in [
        "flag match {case true if other => this.seed;case false => value;case _ => value}",
        "x match {case 0 => this.seed;case 1 => value;case 2 => value}",
        "x match {case 0 => this.seed;case _ => value;case 1 => value}",
        "x match {case 0 => this.seed;case 1 => value;case _ if flag => value}",
        "x match {case 0 => this.seed;case 1 | 2 => value;case _ => value}",
        "x match {case 0 => this.seed;case n @ 1 => value;case _ => value}",
        "x match {case 0 => this.seed;case _:Int => value;case _ => value}",
        "x match {case 0 => this.seed;case 1L => value;case _ => value}",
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

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        include_str!(
            "../fixtures/jvm_tasty_multi_int_match_arguments/MultiIntMatchArguments.scala"
        ),
        "MultiIntMatchArguments.scala",
        SOURCE_ID,
    )
    .unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dotty-multi-int-match-call-arguments-{label}-{}",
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
fn multi_int_match_arguments_execute_on_jdk21() {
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
fn multi_int_matches_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_multi_int_match_arguments/run.py"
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
        "Original Rust multi-case Int match primitive argument calls accepted by pinned Scala 3.9"
    ));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
