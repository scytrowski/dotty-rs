use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2537);
const SIMPLE: &str = "x match {case (true | false) | true if flag => this.seed;case true | true if other => value;case false => this.seed;case _ => value}";

fn source(ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", "x: Boolean")
}
fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "BooleanAlternativeArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn boolean_alternatives_preserve_nested_structure_order_and_guards() {
    use dotty_tasty::tasty::{ALTERNATIVE_TAG, CASEDEF_TAG, RawTree, TastyFile, TermValue};
    // Keep the exact four historical negative expressions as positive controls.
    emit(&super::multi_int_match_call_arguments::source(
        "Int",
        "flag match {case true | false if other => this.seed;case _ => value}",
        false,
        0,
    ));
    for expression in [
        "flag match {case true | false if other => x;case _ => this.seed}",
        "flag match {case true | false => x}",
    ] {
        emit(&super::if_call_arguments::source(
            "Int", expression, false, 0,
        ));
    }
    emit(&source(
        "Int",
        "x match {case true | false if flag => this.seed;case _ => value}",
        false,
        0,
    ));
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
            let TermValue::Boolean(value) = p.value else {
                panic!()
            };
            value
        })
        .collect();
    assert_eq!(values, [true, false, true]);
}

#[test]
fn boolean_alternatives_compose_with_primitive_results_receivers_slots_and_closing_cases() {
    for (ty, _, _) in super::if_call_arguments::TYPES {
        for expression in [
            SIMPLE.to_owned(),
            "x match {case true | false => this.seed}".into(),
            "x match {case true | true => value;case false | false => this.seed}".into(),
            "x match {case true | false if flag => this.seed;case _:Boolean if other => value;case _ => this.seed}".into(),
            "x match {case true | false if (x match {case true | false => other}) => (if (flag) this.seed else value);case true | false => value}".into(),
            "((x:Boolean) match {case true | false => x}) match {case (true) | (false) if flag => this.seed;case _ => value}".into(),
            format!("(if (other) ({SIMPLE}) else value):{ty}"),
        ] {
            for injected in [false,true] {for style in 0..6 {
                let text=source(ty,&expression,injected,style);let first=emit(&text);let again=emit(&text);
                for (a,b) in first.classes().iter().zip(again.classes()) {assert_eq!(a.classfile_bytes(),b.classfile_bytes());assert_eq!(a.tasty_bytes(),b.tasty_bytes());}
            }}
        }
        let text = source(ty, SIMPLE, false, 0)
            .replace(
                &format!("def accept(b: {ty}): {ty} = b"),
                &format!("def accept(b: {ty}): Unit = {{}}"),
            )
            .replace(&format!("target: Target): {ty}"), "target: Target): Unit");
        emit(&text);
    }
    let many = (0..32)
        .map(|i| if i % 2 == 0 { "true" } else { "false" })
        .collect::<Vec<_>>()
        .join(" | ");
    emit(&source(
        "Double",
        &format!("x match {{case {many} if flag => this.seed;case _ => value}}"),
        true,
        4,
    ));
}

#[test]
fn boolean_alternatives_authenticate_exact_tests_guard_edges_closing_code_and_frames() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_classfile::{
        bytecode::{FullFrame, StackMapTable, VerificationTypeInfo as V},
        constant_pool::ConstantPoolIndex,
    };
    use dotty_jvm_tasty_contract::*;
    let mut corruptions = 0;
    for (ty, descriptor, width) in super::if_call_arguments::TYPES {
        for injected in [false, true] {
            for style in [0, 3, 4] {
                for sole in [false, true] {
                    let text = source(
                        ty,
                        if sole {
                            "x match {case (true | false) | true => this.seed}"
                        } else {
                            SIMPLE
                        },
                        injected,
                        style,
                    );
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
                            format!("(JDZ){descriptor}")
                        } else {
                            format!("(ZLexample/Target;){descriptor}")
                        }
                    );
                    let [Attribute::Code(code)] = method.attributes.as_slice() else {
                        panic!()
                    };
                    let slot = if injected { 6 } else { 3 };
                    assert_eq!(code.max_locals, slot + 1);
                    let peak = if sole { width } else { 2.max(width) };
                    assert_eq!(
                        code.max_stack,
                        match style {
                            0 => 1 + peak,
                            3 => 1 + width + peak,
                            4 => 3 + peak,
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
                            V::Integer,
                            V::Integer,
                        ]
                    } else {
                        vec![
                            V::Object(file.this_class),
                            V::Integer,
                            V::Object(target),
                            V::Integer,
                        ]
                    };
                    let field = |pc: usize, name: &str, desc: &str| {
                        assert_eq!(&code.code[pc..pc + 2], &[0x2a, 0xb4]);
                        let index = ConstantPoolIndex(u16::from_be_bytes(
                            code.code[pc + 2..pc + 4].try_into().unwrap(),
                        ));
                        let Some(dotty_classfile::constant_pool::ConstantPoolEntry::Fieldref {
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
                            Ok((name, desc))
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
                            assert_eq!(&code.code[pc..pc + 2], &[0x15, 5]);
                            pc += 2;
                        } else {
                            assert_eq!(code.code[pc], 0x1b);
                            pc += 1;
                        }
                        if injected {
                            assert_eq!(&code.code[pc..pc + 2], &[0x36, 6]);
                            pc += 2;
                        } else {
                            assert_eq!(code.code[pc], 0x3e);
                            pc += 1;
                        }
                        let mut joins = Vec::new();
                        if !sole {
                            for (patterns, guard, body) in [
                                (&[true, false, true][..], Some("flag"), "seed"),
                                (&[true, true][..], Some("other"), "value"),
                                (&[false][..], None, "seed"),
                            ] {
                                let mut hits = Vec::new();
                                let mut next = 0;
                                for (ordinal, &literal) in patterns.iter().enumerate() {
                                    if injected {
                                        assert_eq!(&code.code[pc..pc + 2], &[0x15, 6]);
                                        pc += 2;
                                    } else {
                                        assert_eq!(code.code[pc], 0x1d);
                                        pc += 1;
                                    }
                                    assert_eq!(code.code[pc], if literal { 0x04 } else { 0x03 });
                                    pc += 1;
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
                                if !hits.is_empty() {
                                    expected_frames.push(FullFrame {
                                        pc: pc as u32,
                                        locals: locals.clone(),
                                        stack: carried.clone(),
                                    });
                                }
                                if let Some(guard) = guard {
                                    field(pc, guard, "Z");
                                    pc += 4;
                                    assert_eq!(code.code[pc], 0x99);
                                    assert_eq!(destination(pc), next);
                                    pc += 3;
                                }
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
                        }
                        field(pc, if sole { "seed" } else { "value" }, descriptor);
                        pc += 4;
                        if !sole {
                            assert!(joins.iter().all(|&join| join == pc));
                            carried.push(value);
                            expected_frames.push(FullFrame {
                                pc: pc as u32,
                                locals: locals.clone(),
                                stack: carried,
                            });
                        }
                    }
                    if sole {
                        assert!(code.attributes.is_empty());
                    } else {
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
                    }
                    let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
                    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
                        &text,
                        "BooleanAlternativeArguments.scala",
                        SOURCE_ID,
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
                                    "{ty}/{injected}/{style}/{sole}/{pos}"
                                );
                                corruptions += 1;
                            }
                            if let [Attribute::Other(frames)] = code.attributes.as_slice() {
                                let f = frames.bytes.as_ptr() as usize - bytes.as_ptr() as usize;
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
    println!("Rejected {corruptions} Boolean alternative code/bound/frame corruptions");
}

#[test]
fn boolean_alternatives_authenticate_children_bindings_coverage_and_limits() {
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
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(&source("Int",SIMPLE,true,0),"BooleanAlternativeArguments.scala",SOURCE_ID,|batch| {
        let checked=batch.classes[1].tasty_plan;let raw=checked.plan();let before=raw.store.checkpoint();
        let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};let argument=call.args[0];
        let TreeKind::Match(matched)=&raw.typed_ast.get(argument).kind else {panic!()};let TreeKind::CaseDef(case)=raw.typed_ast.get(matched.cases[0]).kind else {panic!()};
        let TreeKind::CaseDef(last)=raw.typed_ast.get(matched.cases[3]).kind else {panic!()};
        let TreeKind::Alternative(outer)=&raw.typed_ast.get(case.pattern).kind else {panic!()};let inner=outer.alternatives[0];
        let TreeKind::Alternative(nested)=&raw.typed_ast.get(inner).kind else {panic!()};let leaf=nested.alternatives[0];
        for target in [matched.selector,case.pattern,inner,leaf,nested.alternatives[1],outer.alternatives[1],case.guard.unwrap(),last.pattern] {
            let removed=raw.source_ast.iter().find_map(|(id,_)|(raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(target)).then_some(id)).unwrap();let missing=Missing(raw.typed_bindings,removed);
            let candidate=ClassStatePicklePlan{typed_bindings:&missing,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
            assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual:None,..}) if tree==removed));assert_eq!(before,raw.store.checkpoint());
        }
        for mutation in 0..14 {
            let mut ast=AstArena::<Typed>::new();for (_,node) in raw.typed_ast.iter(){ast.alloc(node.clone());}
            match mutation {
                0=>{let TreeKind::Alternative(a)=&mut ast.get_mut(case.pattern).kind else {panic!()};a.alternatives.clear();},
                1=>{let TreeKind::Alternative(a)=&mut ast.get_mut(inner).kind else {panic!()};a.alternatives[0]=case.pattern;},
                2=>{let TreeKind::Alternative(a)=&mut ast.get_mut(inner).kind else {panic!()};a.alternatives.swap(0,1);},
                3=>{let TreeKind::Literal(l)=&mut ast.get_mut(leaf).kind else {panic!()};l.value=dotty::core::Constant::Boolean(false);},
                4=>ast.get_mut(inner).ty=raw.definitions.int,
                5=>{let TreeKind::Alternative(a)=&mut ast.get_mut(inner).kind else {panic!()};a.alternatives.push(leaf);},
                6=>ast.get_mut(leaf).kind=raw.typed_ast.get(last.pattern).kind.clone(),
                7=>{let TreeKind::Literal(l)=&mut ast.get_mut(leaf).kind else {panic!()};l.value=dotty::core::Constant::Int(1);},
                8=>{let TreeKind::CaseDef(c)=&mut ast.get_mut(matched.cases[3]).kind else {panic!()};c.guard=case.guard;},
                9=>ast.get_mut(case.guard.unwrap()).ty=raw.definitions.long,
                10=>ast.get_mut(case.pattern).ty=raw.definitions.int,
                11=>{let TreeKind::CaseDef(c)=&mut ast.get_mut(matched.cases[0]).kind else {panic!()};c.guard=Some(argument);},
                12=>ast.get_mut(leaf).ty=raw.definitions.boolean,
                13=>{let TreeKind::Match(m)=&mut ast.get_mut(argument).kind else {panic!()};m.cases[1]=matched.cases[0];},
                _=>unreachable!(),
            }
            let candidate=ClassStatePicklePlan{typed_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
            match mutation {
                0|5=>assert!(matches!(error,PickleError::SourceShape{..}),"{mutation}: {error:?}"),
                1|2=>assert!(matches!(error,PickleError::BodyBinding{..}),"{mutation}: {error:?}"),
                4|10|12=>assert!(matches!(error,PickleError::BodyType{..}),"{mutation}: {error:?}"),
                11|13=>assert!(matches!(error,PickleError::RepeatedExpression{..}),"{mutation}: {error:?}"),
                _=>assert!(matches!(error,PickleError::Unsupported{..}),"{mutation}: {error:?}"),
            }
            assert_eq!(before,raw.store.checkpoint());
        }
        for projection in [ProjectionLimits{max_items:1,..Default::default()},ProjectionLimits{max_expression_depth:1,..Default::default()}] {
            assert!(matches!(checked.pickle_with_limits(PickleLimits{projection,..Default::default()}),Err(PickleError::LimitExceeded{..})));assert_eq!(before,raw.store.checkpoint());
        }
        checked.pickle().unwrap();
    }).unwrap();
    for expression in [
        "x match {case true | true => this.seed}",
        "x match {case true | true if flag => this.seed;case false | false => value}",
        "x match {case true | false if true => this.seed}",
        "x match {case true | false if flag => this.seed;case false => value}",
        "x match {case true | _ => this.seed;case _ => value}",
        "x match {case true | (_:Boolean) if flag => this.seed;case _ => value}",
        "x match {case n @ (true | false) => this.seed}",
        "x match {case true | 0 => this.seed;case _ => value}",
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
    assert!(
        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &super::multi_int_match_call_arguments::source(
                "Int",
                "x match {case 0 | 1 => this.seed}",
                false,
                0
            ),
            "Bounds.scala",
            SOURCE_ID
        )
        .is_err()
    );
}

// Derive thirteen methods from the frozen source; keep its eight clients unchanged.
fn fixture_source() -> String {
    let mut holder = false;
    let mut changed = 0;
    let lines=include_str!("../fixtures/jvm_tasty_guarded_typed_matches/GuardedTypedMatches.scala").lines().map(|line| {
        if line.starts_with("class Holder(") {holder=true;}
        if line.contains("def choose") {
            changed+=1;let mut result=line.replace("(x match", "(flag match");
            for family in ["Int","Boolean","Long","Float","Double"] {
                result=result.replace(&format!("case _:{family} if flag"),"case (true | false) | true if flag")
                    .replace(&format!("case _:{family} if other"),"case false | true if other")
                    .replace(&format!("case _:{family} if guard"),"case true | false if guard")
                    .replace(&format!("case _:{family} =>"),"case (true | false) | false =>");
            }result
        }else if line.contains("def mixed(") {
            changed+=1;line.replace("case true if flag","case true | true if flag")
                .replace("case _:Boolean if other","case (false | true) | false if other")
                .replace("case false => 13","case false | false => 13")
        }else if line.contains("def soleBoolean(") {
            changed+=1;line.replace("case _:Boolean => x","case (true | false) | true => x")
        }else if holder && line.contains("def call") {
            changed+=1;let start=line.find("(wideKey match").unwrap();let end=line.rfind(')').unwrap();let operand=&line[start..end];
            format!("{}(flag match {{case true | false if other => {operand};case false | true => {operand}}}){}",&line[..start],&line[end..])
        }else if line.contains("def putInt(") {
            changed+=1;line.replace("(wideKey match {","(flag match {case true | false => (wideKey match {")
                .replace("}),x)","})}),x)")
        }else {line.to_owned()}
    }).collect::<Vec<_>>();
    assert_eq!(changed, 13);
    lines.join("\n") + "\n"
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = emit(&fixture_source());
    let directory = std::env::temp_dir().join(format!(
        "dotty-boolean-alternative-arguments-{label}-{}",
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
fn boolean_alternatives_execute_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    super::guarded_typed_match_arguments::execute_fixture_on_jdk21(write_fixture("java"));
}

#[test]
fn boolean_alternatives_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_boolean_match_alternatives/run.py"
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
    assert!(stdout.contains("Original Rust Boolean-alternative match primitive argument calls accepted by pinned Scala 3.9"));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
