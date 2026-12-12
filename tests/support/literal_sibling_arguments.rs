use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch;

const SOURCE_ID: SourceId = SourceId::from_index(2503);
pub(super) const LITERALS: [(&str, &[&str]); 5] = [
    (
        "Int",
        &[
            "0",
            "5",
            "6",
            "127",
            "128",
            "32767",
            "32768",
            "-2147483648",
            "2147483647",
            "0xffffffff",
            "1_000",
        ],
    ),
    ("Boolean", &["false", "true"]),
    (
        "Long",
        &[
            "0L",
            "1L",
            "-9223372036854775808L",
            "9223372036854775807L",
            "4294967297L",
        ],
    ),
    (
        "Float",
        &["0.0f", "-0.0f", "1.0f", "2.0f", "1.4e-45f", "3.4028235e38f"],
    ),
    (
        "Double",
        &[
            "0.0d",
            "-0.0d",
            "1.0d",
            "4.9e-324",
            "1.7976931348623157e308d",
        ],
    ),
];

fn source(ty: &str, literal: &str, style: usize) -> String {
    let (constructor, field, params, receiver) = if style == 0 {
        (
            "(target: Target)",
            "private val inner: Target = target;",
            format!("value: {ty}"),
            "inner",
        )
    } else {
        ("", "", format!("target: Target,value: {ty}"), "target")
    };
    let (callee, args, result) = match style {
        0 | 1 => (format!("value: {ty}"), literal.to_string(), "value"),
        2 => (
            format!("left: {ty},right: {ty}"),
            format!("{literal},value"),
            "right",
        ),
        3 => (
            format!("left: {ty},right: {ty}"),
            format!("value,{literal}"),
            "right",
        ),
        4 => (
            format!("left: {ty},right: {ty}"),
            format!("{literal},{literal}"),
            "right",
        ),
        _ => unreachable!(),
    };
    format!(
        "package example;class Target {{def accept({callee}): {ty} = {result}}};class Reader{constructor} {{{field}def call({params}): {ty} = {receiver}.accept({args})}}"
    )
}

#[test]
fn literal_arguments_emit_all_145_research_forms() {
    for (ty, literals) in LITERALS {
        for literal in literals {
            for style in 0..5 {
                assert!(
                    emit_paired_jvm_tasty_batch(
                        &source(ty, literal, style),
                        "Literals.scala",
                        SOURCE_ID
                    )
                    .is_ok()
                );
            }
        }
    }
}

#[test]
fn binary_formal_argument_artifacts_are_frozen_before_literal_support() {
    for style in 0..6 {
        let source =
            super::binary_sibling_calls::source("Long", "Double", "Double", "4.9e-324", style);
        let output =
            emit_paired_jvm_tasty_batch(&source, "Binary.scala", SourceId::from_index(2502))
                .unwrap();
        let hash = output
            .classes()
            .iter()
            .flat_map(|p| p.classfile_bytes().iter().chain(p.tasty_bytes()))
            .fold(0xcbf29ce484222325u64, |h, b| {
                (h ^ u64::from(*b)).wrapping_mul(0x100000001b3)
            });
        assert_eq!(
            hash,
            [
                0x359dc7cf3a7489dd,
                0x6ef8c25dac3527d5,
                0xa23a46b69a5ccb00,
                0x926220a261af0724,
                0x926220a261af0724,
                0x378cf097c9edd019
            ][style]
        );
    }
}

#[test]
fn literal_arguments_pickle_exact_values_in_all_145_research_forms() {
    use dotty::core::{ast::TreeKind, types::Constant};
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_tasty::tasty::*;
    for (ty, literals) in LITERALS {
        for literal in literals {
            for style in 0..5 {
                with_paired_jvm_tasty_batch_plan(
                    &source(ty, literal, style),
                    "Literals.scala",
                    SOURCE_ID,
                    |batch| {
                        let output = batch.classes[1].tasty_plan.pickle().unwrap();
                        let file = TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
                        let payload = file.section(StandardSection::Asts).unwrap().payload;
                        let actual: Vec<_> = file
                            .ast_address_index()
                            .unwrap()
                            .iter_nodes()
                            .filter(|n| {
                                matches!(
                                    n.tag,
                                    INTCONST_TAG
                                        | LONGCONST_TAG
                                        | FLOATCONST_TAG
                                        | DOUBLECONST_TAG
                                        | TRUECONST_TAG
                                        | FALSECONST_TAG
                                )
                            })
                            .map(|n| {
                                let RawTree::Leaf(term) =
                                    RawTree::decode(&mut Reader::new(&payload[n.offset..]))
                                        .unwrap()
                                else {
                                    panic!()
                                };
                                term.constant_value().unwrap().unwrap()
                            })
                            .collect();
                        let raw = batch.classes[1].tasty_plan.plan();
                        let TreeKind::Apply(call) = &raw
                            .typed_ast
                            .get(batch.jvm_unit.classes[1].methods[0].body.unwrap())
                            .kind
                        else {
                            panic!()
                        };
                        let expected: Vec<_> = call
                            .args
                            .iter()
                            .filter_map(|&arg| match &raw.typed_ast.get(arg).kind {
                                TreeKind::Literal(l) => Some(match l.value {
                                    Constant::Int(v) => ConstantValue::Int(v),
                                    Constant::Boolean(v) => ConstantValue::Boolean(v),
                                    Constant::Long(v) => ConstantValue::Long(v),
                                    Constant::FloatBits(v) => ConstantValue::FloatBits(v),
                                    Constant::DoubleBits(v) => ConstantValue::DoubleBits(v),
                                    _ => unreachable!(),
                                }),
                                _ => None,
                            })
                            .collect();
                        assert_eq!(actual, expected);
                    },
                )
                .unwrap_or_else(|e| panic!("{ty}/{literal}/{style}: {e:?}"));
            }
        }
    }
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let padding = (0..130)
        .map(|i| format!("def padding{i}(): Int = {};", 200000 + i))
        .collect::<String>();
    let source = include_str!("../fixtures/jvm_tasty_literal_arguments/LiteralCalls.scala")
        .replace("class Reader {", &format!("class Reader {{{padding}"));
    let output = emit_paired_jvm_tasty_batch(&source, "LiteralCalls.scala", SOURCE_ID).unwrap();
    assert_eq!(output.classes().len(), 3);
    // The same minimum Int argument must exercise both pool-index widths.
    for (class, opcode, offset) in [(1, 0x12, 4), (2, 0x13, 1)] {
        use dotty_classfile::{attribute::Attribute, class_file::ClassFile, reader::Reader};
        let file =
            ClassFile::decode(&mut Reader::new(output.classes()[class].classfile_bytes())).unwrap();
        let method = file
            .methods
            .iter()
            .find(|m| file.constant_pool.utf8(m.name_index) == Ok("lit7"))
            .unwrap();
        let [Attribute::Code(code)] = method.attributes.as_slice() else {
            panic!()
        };
        assert_eq!(code.code[offset], opcode);
    }
    let directory = std::env::temp_dir().join(format!(
        "dotty-literal-sibling-{label}-{}",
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
fn literal_sibling_arguments_results_effects_aliases_and_nulls_execute_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    let directory = write_fixture("java");
    let compiled = std::process::Command::new("javac")
        .args(["--release", "21", "-cp"])
        .arg(&directory)
        .arg("-d")
        .arg(&directory)
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_literal_arguments/JavaConsumer.java"
        ))
        .output()
        .unwrap();
    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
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
        "OK 7976 checks"
    );
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn literal_sibling_pinned_scala_consumes_original_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_literal_arguments/run.py"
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
    assert!(stdout.contains("Original Rust literal sibling calls accepted by pinned Scala 3.9"));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn literal_and_formal_matrix_covers_2880_ordered_signatures_and_receiver_forms() {
    const TYPES: [(&str, &str); 6] = [
        ("Int", "32768"),
        ("Boolean", "true"),
        ("Long", "4294967297L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
        ("Unit", "()"),
    ];
    for (left, ll) in &TYPES[..5] {
        for (result, rl) in TYPES {
            for style in 0..6 {
                let source = super::unary_sibling_calls::source(left, result, rl, style)
                    .replace("accept(value)", &format!("accept({ll})"));
                assert!(
                    emit_paired_jvm_tasty_batch(&source, "Matrix.scala", SOURCE_ID).is_ok(),
                    "{source}"
                );
            }
        }
        for (right, rr) in &TYPES[..5] {
            for (result, rl) in TYPES {
                for style in 0..6 {
                    let source =
                        super::binary_sibling_calls::source(left, right, result, rl, style);
                    for args in [
                        format!("{ll},right"),
                        format!("left,{rr}"),
                        format!("{ll},{rr}"),
                    ] {
                        let source =
                            source.replace("accept(left,right)", &format!("accept({args})"));
                        assert!(
                            emit_paired_jvm_tasty_batch(&source, "Matrix.scala", SOURCE_ID).is_ok(),
                            "{source}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn literal_argument_bytes_reject_changed_values_tags_indices_and_bounds() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_classfile::{
        attribute::Attribute,
        class_file::ClassFile,
        constant_pool::{ConstantPool, ConstantPoolEntry, ConstantPoolIndex},
        reader::Reader,
    };
    use dotty_jvm_tasty_contract::*;
    for (ty, literals) in LITERALS {
        for literal in literals {
            for style in 0..5 {
                let source = source(ty, literal, style);
                let output =
                    emit_paired_jvm_tasty_batch(&source, "Literals.scala", SOURCE_ID).unwrap();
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
                let start = if style == 0 {
                    4
                } else if style == 3 {
                    2
                } else {
                    1
                };
                let opcode = code.code[start];
                let cp = match opcode {
                    0x12 => Some(u16::from(code.code[start + 1])),
                    0x13 | 0x14 => Some(u16::from_be_bytes([
                        code.code[start + 1],
                        code.code[start + 2],
                    ])),
                    _ => None,
                };
                let offset = code.code.as_ptr() as usize - bytes.as_ptr() as usize;
                let invoke = code.code.len() - 4;
                assert_eq!(code.code[invoke], 0xb6);
                let width = if ["Long", "Double"].contains(&ty) {
                    2
                } else {
                    1
                };
                assert_eq!(code.max_stack, 1 + width * if style < 2 { 1 } else { 2 });
                assert_eq!(
                    code.max_locals,
                    if style == 0 { 1 + width } else { 2 + width }
                );
                with_paired_jvm_tasty_batch_plan(&source, "Literals.scala", SOURCE_ID, |batch| {
                    let plans: Vec<_> = batch.classes.iter().map(|p| p.tasty_plan).collect();
                    let proof = validate_jvm_tasty_batch(batch.jvm_unit, &plans).unwrap();
                    let before = batch.jvm_unit.store.checkpoint();
                    for mutation in 0..8 {
                        let mut bad = artifacts.clone();
                        let b = &mut bad.classfiles[1].classfile_bytes;
                        match mutation {
                            0 => b[offset + start] = 0x01,
                            1 if cp.is_some() => {
                                b[offset + start + 1] = 0;
                                if opcode != 0x12 {
                                    b[offset + start + 2] = 0;
                                }
                            }
                            1 if opcode == 0x10 || opcode == 0x11 => b[offset + start + 1] ^= 1,
                            1 => b[offset + start] = if opcode == 0x03 { 0x04 } else { 0x03 },
                            2 | 3 if cp.is_some() => {
                                let index = cp.unwrap();
                                let count = u16::from_be_bytes([bytes[8], bytes[9]]);
                                let mut entries: Vec<_> = (1..count)
                                    .map(|i| file.constant_pool.get(ConstantPoolIndex(i)).cloned())
                                    .collect();
                                let old = entries[usize::from(index) - 1].take().unwrap();
                                let changed = match (mutation, old) {
                                    (2, ConstantPoolEntry::Integer(v)) => {
                                        ConstantPoolEntry::Integer(v ^ 1)
                                    }
                                    (2, ConstantPoolEntry::Long(v)) => {
                                        ConstantPoolEntry::Long(v ^ 1)
                                    }
                                    (2, ConstantPoolEntry::Float(v)) => {
                                        ConstantPoolEntry::Float(f32::from_bits(v.to_bits() ^ 1))
                                    }
                                    (2, ConstantPoolEntry::Double(v)) => {
                                        ConstantPoolEntry::Double(f64::from_bits(v.to_bits() ^ 1))
                                    }
                                    (3, ConstantPoolEntry::Integer(_)) => {
                                        ConstantPoolEntry::Float(7.0)
                                    }
                                    (3, ConstantPoolEntry::Float(_)) => {
                                        ConstantPoolEntry::Integer(7)
                                    }
                                    (3, ConstantPoolEntry::Long(_)) => {
                                        ConstantPoolEntry::Double(7.0)
                                    }
                                    (3, ConstantPoolEntry::Double(_)) => ConstantPoolEntry::Long(7),
                                    _ => unreachable!(),
                                };
                                entries[usize::from(index) - 1] = Some(changed);
                                let mut file = ClassFile::decode(&mut Reader::new(bytes)).unwrap();
                                file.constant_pool = ConstantPool::from_entries(entries);
                                *b = file.encode().unwrap();
                            }
                            2 => b[offset + invoke] = 0xb7,
                            3 => b[offset] = if style == 0 { 0x2b } else { 0x2a },
                            4 => {
                                b[offset + invoke + 3] = if code.code[invoke + 3] == 0xac {
                                    0xad
                                } else {
                                    0xac
                                }
                            }
                            5 => b[offset - 7] += 1,
                            6 => b[offset - 5] += 1,
                            7 => b[offset + invoke + 1..offset + invoke + 3].fill(0),
                            _ => unreachable!(),
                        }
                        let error = validate_jvm_tasty_batch_artifacts(&proof, bad).unwrap_err();
                        assert!(
                            matches!(
                                error,
                                JvmTastyContractError::BatchArtifact {
                                    class_index: 1,
                                    phase: "cross-class invocation",
                                    ..
                                }
                            ),
                            "{ty}/{literal}/{style}/{mutation}: {error:?}"
                        );
                        assert_eq!(before, batch.jvm_unit.store.checkpoint());
                    }
                    validate_jvm_tasty_batch_artifacts(&proof, artifacts.clone()).unwrap();
                })
                .unwrap();
            }
        }
    }
}

#[test]
fn literal_source_edges_values_and_singleton_types_are_authenticated_read_only() {
    use dotty::core::{
        SymbolId, TreeId,
        ast::{AstArena, TreeKind, Typed, Untyped},
        types::Constant,
    };
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_tasty_pickler::{
        ClassMemberPicklePlan, ClassStatePicklePlan, PickleError, SourceTypedBindings,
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
    for (ty, values) in LITERALS {
        for style in [0, 1, 4] {
            with_paired_jvm_tasty_batch_plan(&source(ty,values[values.len()-1],style),"Literals.scala",SOURCE_ID,|batch| {
                let raw=batch.classes[1].tasty_plan.plan();
                let root=batch.jvm_unit.classes[1].methods[0].body.unwrap();
                let TreeKind::Apply(call)=&raw.typed_ast.get(root).kind else {panic!()};
                let ClassMemberPicklePlan::Method{source_tree,..}=raw.members.iter().find(|m|matches!(m,ClassMemberPicklePlan::Method{..})).unwrap() else {panic!()};
                let TreeKind::DefDef(def)=&raw.source_ast.get(*source_tree).kind else {panic!()};
                let rhs=def.rhs.unwrap();let TreeKind::Apply(source_call)=&raw.source_ast.get(rhs).kind else {panic!()};
                let before=raw.store.checkpoint();
                for &removed in &source_call.args {
                    let bindings=Missing{base:raw.typed_bindings,removed};
                    let candidate=ClassStatePicklePlan{typed_bindings:&bindings,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                    assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::BodyBinding{tree,actual:None,..}) if tree==removed));
                }
                for (i,&arg) in call.args.iter().enumerate() {
                    let TreeKind::Literal(original)=&raw.typed_ast.get(arg).kind else {panic!()};
                    let wrong=match original.value {
                        Constant::Int(v)=>Constant::Int(v^1),Constant::Boolean(v)=>Constant::Boolean(!v),Constant::Long(v)=>Constant::Long(v^1),
                        Constant::FloatBits(v)=>Constant::FloatBits(v^1),Constant::DoubleBits(v)=>Constant::DoubleBits(v^1),_=>unreachable!(),
                    };
                    for mutation in 0..3 {
                        let mut typed=AstArena::new();for (_,node) in raw.typed_ast.iter(){typed.alloc(node.clone());}
                        let mut source=AstArena::new();for (_,node) in raw.source_ast.iter(){source.alloc(node.clone());}
                        match mutation {
                            0=>{let TreeKind::Literal(l)=&mut typed.get_mut(arg).kind else {panic!()};l.value=wrong.clone();},
                            1=>typed.get_mut(arg).ty=raw.definitions.int,
                            2=>source.get_mut(source_call.args[i]).kind=TreeKind::Literal(dotty::core::ast::Literal{value:wrong.clone()}),
                            _=>unreachable!(),
                        }
                        let candidate=ClassStatePicklePlan{typed_ast:&typed,source_ast:&source,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                        let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
                        assert!(matches!(error,PickleError::BodyType{..}|PickleError::BodySourceValue{..}|PickleError::SourceShape{..}),"{ty}/{style}/{i}/{mutation}: {error:?}");
                    }
                }
                if style==4 {
                    let mut typed=AstArena::new();for (_,node) in raw.typed_ast.iter(){typed.alloc(node.clone());}
                    let TreeKind::Apply(changed)=&mut typed.get_mut(root).kind else {panic!()};changed.args[1]=changed.args[0];
                    let candidate=ClassStatePicklePlan{typed_ast:&typed,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                    assert!(matches!(candidate.validate().and_then(|p|p.validate_method_bodies()),Err(PickleError::RepeatedExpression{tree}) if tree==call.args[0]));
                }
                assert_eq!(before,raw.store.checkpoint());batch.classes[1].tasty_plan.pickle().unwrap();
            }).unwrap();
        }
    }
}

#[test]
fn literal_calls_retain_expression_bounds_determinism_and_read_only_limits() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_tasty_pickler::{
        LimitKind, PickleError, PickleLimits, ProjectionLimits, ValidationLimits,
    };
    for (ty, values) in LITERALS {
        let literal = values[values.len() - 1];
        let source = source(ty, literal, 0);
        for arg in [
            format!("({literal})"),
            format!("({literal}: {ty})"),
            format!("value = {literal}"),
            "value".into(),
            format!("{{val saved: {ty} = {literal};saved}}"),
        ] {
            let changed = source.replace(&format!("accept({literal})"), &format!("accept({arg})"));
            if arg == "value"
                || arg == format!("({literal}: {ty})")
                || arg == format!("({literal})")
            {
                assert!(emit_paired_jvm_tasty_batch(&changed, "Literals.scala", SOURCE_ID).is_ok());
            } else {
                assert!(
                    emit_paired_jvm_tasty_batch(&changed, "Literals.scala", SOURCE_ID).is_err(),
                    "{changed}"
                );
            }
        }
        let (target, reader) = source.split_once(";class Reader").unwrap();
        let renamed = format!(
            "package example;class Reader{reader};{}",
            target.strip_prefix("package example;").unwrap()
        )
        .replace("Target", "Provider")
        .replace("Reader", "Client")
        .replace("accept", "forwarded");
        assert_eq!(
            emit_paired_jvm_tasty_batch(&renamed, "Renamed.scala", SOURCE_ID)
                .unwrap()
                .classes()[0]
                .classfile_path(),
            "example/Client.class"
        );
        let a = emit_paired_jvm_tasty_batch(&source, "Literals.scala", SOURCE_ID).unwrap();
        let b = emit_paired_jvm_tasty_batch(&source, "Literals.scala", SOURCE_ID).unwrap();
        for (a, b) in a.classes().iter().zip(b.classes()) {
            assert_eq!(a.classfile_bytes(), b.classfile_bytes());
            assert_eq!(a.tasty_bytes(), b.tasty_bytes());
        }
        with_paired_jvm_tasty_batch_plan(&source, "Literals.scala", SOURCE_ID, |batch| {
            let checked = batch.classes[1].tasty_plan;
            let raw = checked.plan();
            let before = raw.store.checkpoint();
            let error = raw
                .validate_with_limits(ValidationLimits {
                    max_items: 0,
                    ..Default::default()
                })
                .and_then(|p| p.validate_method_bodies())
                .unwrap_err();
            assert_eq!(
                error,
                PickleError::LimitExceeded {
                    kind: LimitKind::Items,
                    limit: 0
                }
            );
            assert!(
                checked
                    .pickle_with_limits(PickleLimits {
                        projection: ProjectionLimits {
                            max_items: 0,
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .is_err()
            );
            assert_eq!(before, raw.store.checkpoint());
            checked.pickle().unwrap();
        })
        .unwrap();
    }
}
