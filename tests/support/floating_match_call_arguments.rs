use dotty::core::SourceId;

const SOURCE_ID: SourceId = SourceId::from_index(2530);

fn source(selector: &str, ty: &str, expression: &str, injected: bool, style: usize) -> String {
    super::multi_int_match_call_arguments::source(ty, expression, injected, style)
        .replace("x: Int", &format!("x: {selector}"))
}

fn simple(suffix: &str) -> String {
    format!(
        "x match {{case 0.0{suffix} | -0.0{suffix} if flag => this.seed;case -0.0{suffix} | 1.0{suffix} if other => value;case 1.5{suffix} => this.seed;case _ => value}}"
    )
}

fn emit(text: &str) -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        text,
        "FloatingMatchArguments.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn floating_match_arguments_preserve_literal_bits_alternatives_and_guards() {
    use dotty_tasty::tasty::{
        ALTERNATIVE_TAG, CASEDEF_TAG, DOUBLECONST_TAG, FLOATCONST_TAG, RawTree, TastyFile,
        TermValue,
    };
    for (selector, suffix) in [("Float", "f"), ("Double", "d")] {
        let expression = simple(suffix);
        let text = source(selector, "Int", &expression, false, 0);
        // The identical standalone expression is already accepted by both outputs.
        emit(
            &text
                .replace(&format!("target.accept(({expression}))"), &expression)
                .replace(",target: Target", ""),
        );
        let output = emit(&text);
        let file =
            TastyFile::parse_and_validate_scala_3_9(output.classes()[1].tasty_bytes()).unwrap();
        let index = file.ast_address_index().unwrap();
        assert_eq!(index.iter().filter(|n| n.tag == ALTERNATIVE_TAG).count(), 2);
        let cases: Vec<_> = index
            .iter()
            .filter(|n| n.tag == CASEDEF_TAG)
            .map(|n| n.decode_case_def().unwrap())
            .collect();
        assert_eq!(
            cases.iter().map(|c| c.guard.is_some()).collect::<Vec<_>>(),
            [true, true, false, false]
        );
        let RawTree::LengthNode(first) = &cases[0].pattern else {
            panic!()
        };
        for (ordinal, pattern) in first
            .decode_alternative()
            .unwrap()
            .alternatives
            .into_iter()
            .enumerate()
        {
            let RawTree::Leaf(leaf) = pattern else {
                panic!()
            };
            assert_eq!(
                leaf.tag,
                if selector == "Float" {
                    FLOATCONST_TAG
                } else {
                    DOUBLECONST_TAG
                }
            );
            assert_eq!(
                leaf.value,
                if selector == "Float" {
                    TermValue::Int(if ordinal == 0 { 0 } else { i32::MIN })
                } else {
                    TermValue::LongInt(if ordinal == 0 { 0 } else { i64::MIN })
                }
            );
        }
    }
}

#[test]
fn floating_match_arguments_compose_across_results_receivers_and_slots() {
    for (selector, suffix) in [("Float", "f"), ("Double", "d")] {
        let simple = simple(suffix);
        for (ty, _, _) in super::if_call_arguments::TYPES {
            for expression in [
                simple.clone(),
                format!(
                    "(1.0{suffix}:{selector}) match {{case 1.0{suffix} => this.seed;case _ => value}}"
                ),
                format!(
                    "(x:{selector}) match {{case -0.0{suffix} if flag => value;case 1.0{suffix} => this.seed;case _ => value}}"
                ),
                format!(
                    "(if (flag) 0.0{suffix} else x) match {{case (0.0{suffix}) | (-0.0{suffix}) if other => this.seed;case (1.0{suffix} | 1.5{suffix}) => value;case _ => this.seed}}"
                ),
                format!("(if (other) ({simple}) else value):{ty}"),
                format!(
                    "(x match {{case 0.0{suffix} | -0.0{suffix} => 1.5{suffix};case _ => x}}) match {{case 1.5{suffix} | 1.0{suffix} if (x match {{case 0.0{suffix} | -0.0{suffix} if flag => other;case _ => flag}}) => ({simple});case _ => value}}"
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
                    }
                }
            }
            let text = source(selector, ty, &simple, false, 0)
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
fn floating_match_arguments_authenticate_slots_branches_bounds_and_entire_frames() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_classfile::{
        bytecode::{FullFrame, StackMapTable, VerificationTypeInfo as V},
        constant_pool::{ConstantPoolEntry, ConstantPoolIndex},
    };
    use dotty_jvm_tasty_contract::*;
    let mut corruptions = 0;
    for (selector, suffix, sd, sw, verification) in [
        ("Float", "f", "F", 1, V::Float),
        ("Double", "d", "D", 2, V::Double),
    ] {
        let simple = simple(suffix);
        for (ty, descriptor, width) in super::if_call_arguments::TYPES {
            for injected in [false, true] {
                for style in 0..6 {
                    let text = source(selector, ty, &simple, injected, style);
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
                        [
                            (1 + 2 * sw).max(1 + width),
                            (1 + 2 * sw).max(1 + 2 * width),
                            1 + 2 * sw + width,
                            1 + 2 * sw + width,
                            3 + 2 * sw,
                            (1 + 2 * sw).max(3 + width)
                        ][style]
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
                    let mut expected_frames = Vec::new();
                    let destination = |pc: usize| {
                        (pc as i64
                            + i64::from(i16::from_be_bytes(
                                code.code[pc + 1..pc + 3].try_into().unwrap(),
                            ))) as usize
                    };
                    let mut pc = (if injected { 4 } else { 1 })
                        + match style {
                            2 => 4,
                            4 => 3,
                            _ => 0,
                        };
                    for argument in 0..if style == 3 { 2 } else { 1 } {
                        let mut carried = vec![V::Object(target)];
                        if style == 2 || (style == 3 && argument == 1) {
                            carried.push(value);
                        } else if style == 4 {
                            carried.push(V::Long);
                        }
                        if injected {
                            assert_eq!(
                                &code.code[pc..pc + 2],
                                &[if sw == 1 { 0x17 } else { 0x18 }, 5]
                            );
                            pc += 2;
                        } else {
                            assert_eq!(code.code[pc], if sw == 1 { 0x23 } else { 0x27 });
                            pc += 1;
                        }
                        if slot <= 3 {
                            assert_eq!(code.code[pc], 0x43 + slot as u8);
                            pc += 1;
                        } else {
                            assert_eq!(
                                &code.code[pc..pc + 2],
                                &[if sw == 1 { 0x38 } else { 0x39 }, slot as u8]
                            );
                            pc += 2;
                        }
                        let mut joins = Vec::new();
                        for (patterns, guarded) in [
                            (&[0.0f64, -0.0][..], true),
                            (&[-0.0, 1.0][..], true),
                            (&[1.5][..], false),
                        ] {
                            let mut hits = Vec::new();
                            let mut next = 0;
                            for (ordinal, &pattern) in patterns.iter().enumerate() {
                                if slot <= 3 {
                                    assert_eq!(code.code[pc], 0x22 + slot as u8);
                                    pc += 1;
                                } else {
                                    assert_eq!(
                                        &code.code[pc..pc + 2],
                                        &[if sw == 1 { 0x17 } else { 0x18 }, slot as u8]
                                    );
                                    pc += 2;
                                }
                                if pattern.to_bits() == 0 || pattern == 1.0 {
                                    assert_eq!(
                                        code.code[pc],
                                        if sw == 1 { 0x0b } else { 0x0e }
                                            + u8::from(pattern == 1.0)
                                    );
                                    pc += 1;
                                } else {
                                    assert_eq!(code.code[pc], if sw == 1 { 0x12 } else { 0x14 });
                                    let index = if sw == 1 {
                                        u16::from(code.code[pc + 1])
                                    } else {
                                        u16::from_be_bytes(
                                            code.code[pc + 1..pc + 3].try_into().unwrap(),
                                        )
                                    };
                                    match file.constant_pool.get(ConstantPoolIndex(index)).unwrap()
                                    {
                                        ConstantPoolEntry::Float(value) if sw == 1 => {
                                            assert_eq!(value.to_bits(), (pattern as f32).to_bits())
                                        }
                                        ConstantPoolEntry::Double(value) if sw == 2 => {
                                            assert_eq!(value.to_bits(), pattern.to_bits())
                                        }
                                        value => panic!("unexpected constant {value:?}"),
                                    }
                                    pc += if sw == 1 { 2 } else { 3 };
                                }
                                assert_eq!(code.code[pc], if sw == 1 { 0x95 } else { 0x97 });
                                pc += 1;
                                let last = ordinal + 1 == patterns.len();
                                assert_eq!(code.code[pc], if last { 0x9a } else { 0x99 });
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
                            expected_frames.push(FullFrame {
                                pc: pc as u32,
                                locals: locals.clone(),
                                stack: carried.clone(),
                            });
                        }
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
                    let raw: Vec<u8> = if sw == 1 {
                        vec![4, 0x3f, 0xc0, 0, 0]
                    } else {
                        vec![6, 0x3f, 0xf8, 0, 0, 0, 0, 0, 0]
                    };
                    let constant = bytes.windows(raw.len()).position(|w| w == raw).unwrap() + 1;
                    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
                        &text,
                        "FloatingMatchArguments.scala",
                        SOURCE_ID,
                        |batch| {
                            let plans: Vec<_> =
                                batch.classes.iter().map(|p| p.tasty_plan).collect();
                            let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
                            let before = batch.jvm_unit.store.checkpoint();
                            for pos in (offset..offset + code.code.len()).chain([
                                offset - 7,
                                offset - 5,
                                constant,
                            ]) {
                                let mut bad = artifacts.clone();
                                bad.classfiles[1].classfile_bytes[pos] ^= 1;
                                let result=validate_jvm_tasty_batch_artifacts(&proof, bad);
                                assert!(
                                    matches!(
                                        result,
                                        Err(JvmTastyContractError::BatchArtifact {
                                            class_index: 1,
                                            phase: "cross-class invocation",
                                            ..
                                        })
                                    ),
                                    "{selector}/{ty}/{injected}/{style}/{pos} offset={offset} constant={constant}: {result:?}"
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
    println!("Rejected {corruptions} independent floating match byte/bound/pool/frame corruptions");
}

#[test]
fn floating_match_arguments_reject_malformed_families_children_and_bindings_read_only() {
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
    for (selector, suffix) in [("Float", "f"), ("Double", "d")] {
        let simple = simple(suffix);
        dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(&source(selector,"Int",&simple,false,0),"FloatingMatchArguments.scala",SOURCE_ID,|batch| {
        let checked=batch.classes[1].tasty_plan;let raw=checked.plan();let before=raw.store.checkpoint();
        let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};let argument=call.args[0];
        let TreeKind::Match(matched)=&raw.typed_ast.get(argument).kind else {panic!()};
        let TreeKind::CaseDef(case)=raw.typed_ast.get(matched.cases[0]).kind else {panic!()};
        let TreeKind::Alternative(alternative)=&raw.typed_ast.get(case.pattern).kind else {panic!()};let leaf=alternative.alternatives[0];
        for target in [matched.selector,case.pattern,leaf,case.guard.unwrap()] {
            let removed=raw.source_ast.iter().find_map(|(id,_)|(raw.typed_bindings.typed_at(SOURCE_ID,id)==Some(target)).then_some(id)).unwrap();let missing=Missing(raw.typed_bindings,removed);
            let candidate=ClassStatePicklePlan{typed_bindings:&missing,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
            assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual:None,..}) if tree==removed));assert_eq!(before,raw.store.checkpoint());
        }
        for mutation in 0..12 {
            let mut ast=AstArena::<Typed>::new();for (_,node) in raw.typed_ast.iter(){ast.alloc(node.clone());}
            match mutation {
                0=>{let TreeKind::Alternative(a)=&mut ast.get_mut(case.pattern).kind else {panic!()};a.alternatives.clear();},
                1=>{let TreeKind::Alternative(a)=&mut ast.get_mut(case.pattern).kind else {panic!()};a.alternatives[0]=case.pattern;},
                2=>{let TreeKind::Alternative(a)=&mut ast.get_mut(case.pattern).kind else {panic!()};a.alternatives.swap(0,1);},
                3=>{let TreeKind::Literal(l)=&mut ast.get_mut(leaf).kind else {panic!()};l.value=if selector=="Float" {dotty::core::Constant::FloatBits(0x80000000)} else {dotty::core::Constant::DoubleBits(0x8000000000000000)};},
                4=>ast.get_mut(case.pattern).ty=raw.definitions.int,
                5=>{let TreeKind::Alternative(a)=&mut ast.get_mut(case.pattern).kind else {panic!()};a.alternatives.push(leaf);},
                6=>ast.get_mut(matched.selector).ty=raw.definitions.int,
                7=>ast.get_mut(case.guard.unwrap()).ty=raw.definitions.long,
                8=>{let TreeKind::CaseDef(c)=&mut ast.get_mut(matched.cases[3]).kind else {panic!()};c.guard=case.guard;},
                9=>{let TreeKind::Literal(l)=&mut ast.get_mut(leaf).kind else {panic!()};l.value=dotty::core::Constant::Int(0);},
                10=>{let TreeKind::Match(m)=&mut ast.get_mut(argument).kind else {panic!()};m.cases.swap(1,2);},
                11=>{let TreeKind::CaseDef(c)=&mut ast.get_mut(matched.cases[0]).kind else {panic!()};c.guard=Some(argument);},
                _=>unreachable!(),
            }
            let candidate=ClassStatePicklePlan{typed_ast:&ast,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
            match mutation {
                0|5=>assert!(matches!(error,PickleError::SourceShape{..}),"{mutation}: {error:?}"),
                1|2=>assert!(matches!(error,PickleError::BodyBinding{..}),"{mutation}: {error:?}"),
                3|4|9=>assert!(matches!(error,PickleError::BodyType{..}),"{mutation}: {error:?}"),
                11=>assert!(matches!(error,PickleError::RepeatedExpression{..}),"{mutation}: {error:?}"),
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
            .map(|i| format!("{i}.0{suffix}"))
            .collect::<Vec<_>>()
            .join(" | ");
        emit(&source(
            selector,
            "Double",
            &format!("x match {{case {alternatives} if flag => this.seed;case _ => value}}"),
            true,
            4,
        ));
        for expression in [
            format!("x match {{case 0.0{suffix} => this.seed}}"),
            format!("x match {{case 0.0{suffix} => this.seed;case 1.0{suffix} => value}}"),
            format!(
                "x match {{case 0.0{suffix} | 1.0{suffix} => this.seed;case _ if flag => value}}"
            ),
            format!("x match {{case 0.0{suffix} | _ => this.seed;case _ => value}}"),
            format!(
                "x match {{case n @ (0.0{suffix} | 1.0{suffix}) => this.seed;case _ => value}}"
            ),
            format!("x match {{case 0.0{suffix} | 1L => this.seed;case _ => value}}"),
            format!("x match {{case 0.0{suffix} | (_:{selector}) => this.seed;case _ => value}}"),
            format!("x match {{case (1.0{suffix}) => this.seed;case _ => value}}"),
            format!("(x + 1.0{suffix}) match {{case 0.0{suffix} => this.seed;case _ => value}}"),
            format!("x match {{case n: {selector} => this.seed;case _ => value}}"),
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
}

#[test]
fn floating_match_arguments_authenticate_wide_pool_indexes_and_signed_zero_bits() {
    use dotty::classfile::{Attribute, ClassFile, Reader};
    use dotty_classfile::constant_pool::{ConstantPoolEntry, ConstantPoolIndex};
    use dotty_jvm_tasty_contract::*;
    for (selector, suffix, single) in [("Float", "f", true), ("Double", "d", false)] {
        let pads = (0..140)
            .map(|i| format!("def pad{i}():Int={};", 100000 + i))
            .collect::<String>();
        let text=source(selector,"Int",&format!("x match {{case 0.0{suffix} | 1.5{suffix} | -0.0{suffix} if flag => this.seed;case _ => value}}"),false,0).replace("def call(",&format!("{pads}def call("));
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
        let mut pc = if single { 3 } else { 4 };
        let mut operands = Vec::new();
        for (ordinal, value) in [0.0f64, 1.5, -0.0].into_iter().enumerate() {
            pc += if single { 1 } else { 2 };
            if ordinal == 0 {
                assert_eq!(code.code[pc], if single { 0x0b } else { 0x0e });
                pc += 1;
            } else {
                operands.push(pc);
                assert_eq!(code.code[pc], if single { 0x13 } else { 0x14 });
                let index = u16::from_be_bytes(code.code[pc + 1..pc + 3].try_into().unwrap());
                assert!(index > 255);
                match file.constant_pool.get(ConstantPoolIndex(index)).unwrap() {
                    ConstantPoolEntry::Float(v) if single => {
                        assert_eq!(v.to_bits(), (value as f32).to_bits())
                    }
                    ConstantPoolEntry::Double(v) if !single => {
                        assert_eq!(v.to_bits(), value.to_bits())
                    }
                    v => panic!("unexpected constant {v:?}"),
                }
                pc += 3;
            }
            assert_eq!(code.code[pc], if single { 0x95 } else { 0x97 });
            assert_eq!(code.code[pc + 1], if ordinal == 2 { 0x9a } else { 0x99 });
            pc += 4;
        }
        let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
        let raw: Vec<u8> = if single {
            vec![4, 0x80, 0, 0, 0]
        } else {
            vec![6, 0x80, 0, 0, 0, 0, 0, 0, 0]
        };
        let zero = bytes.windows(raw.len()).position(|w| w == raw).unwrap() + 1;
        dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
            &text,
            "FloatingMatchArguments.scala",
            SOURCE_ID,
            |batch| {
                let plans: Vec<_> = batch.classes.iter().map(|p| p.tasty_plan).collect();
                let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
                let before = batch.jvm_unit.store.checkpoint();
                for pos in (offset + operands[0]..offset + pc).chain([zero]) {
                    let mut bad = artifacts.clone();
                    bad.classfiles[1].classfile_bytes[pos] ^= if pos == zero { 0x80 } else { 1 };
                    assert!(
                        matches!(
                            validate_jvm_tasty_batch_artifacts(&proof, bad),
                            Err(JvmTastyContractError::BatchArtifact {
                                class_index: 1,
                                phase: "cross-class invocation",
                                ..
                            })
                        ),
                        "{selector}/{pos}"
                    );
                }
                assert_eq!(before, batch.jvm_unit.store.checkpoint());
                validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
            },
        )
        .unwrap();
    }
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let output = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        include_str!("../fixtures/jvm_tasty_floating_match_arguments/FloatingMatchArguments.scala"),
        "FloatingMatchArguments.scala",
        SOURCE_ID,
    )
    .unwrap();
    let directory = std::env::temp_dir().join(format!(
        "dotty-floating-match-call-arguments-{label}-{}",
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
fn floating_match_arguments_execute_on_jdk21() {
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
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn floating_matches_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_floating_match_arguments/run.py"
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
        "Original Rust floating-selector match primitive argument calls accepted by pinned Scala 3.9"
    ));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
