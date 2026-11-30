use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_class;

#[test]
fn primitive_val_declarations_emit_complete_paired_artifacts() {
    for (ty, value) in [
        ("Int", "42"),
        ("Boolean", "true"),
        ("Long", "9000000000L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
    ] {
        emit_paired_jvm_tasty_class(
            &format!("package example;class PrimitiveVals {{private val value: {ty} = {value}}}"),
            "PrimitiveVals.scala",
            SourceId::from_index(2490),
        )
        .unwrap();
        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
            &format!("package example;class PrimitiveVals {{private val value: {ty} = {value};def get(): {ty} = this.value}};class Control {{def ready(): Int = 0}}"),
            "PrimitiveVals.scala",
            SourceId::from_index(2490),
        ).unwrap();
    }
}

const SOURCE: &str = include_str!("../fixtures/jvm_tasty_primitive_vals/PrimitiveVals.scala");
const SOURCE_ID: SourceId = SourceId::from_index(2490);

fn fixture(id: SourceId) -> dotty::jvm_tasty_artifacts::PairedJvmTastyArtifacts {
    emit_paired_jvm_tasty_class(SOURCE, "PrimitiveVals.scala", id).unwrap()
}

#[test]
fn primitive_vals_are_deterministic_in_fresh_single_and_batch_sessions() {
    let a = fixture(SOURCE_ID);
    let b = fixture(SourceId::from_index(2491));
    assert_eq!(a.classfile_bytes(), b.classfile_bytes());
    assert_eq!(a.tasty_bytes(), b.tasty_bytes());
    // Batch coordination does not yet register primitive locals (also for var).
    // Exercise all other fixture members without expanding that separate boundary.
    let batch_source = SOURCE
        .lines()
        .filter(|line| !line.contains("def local(") && !line.contains("def copyLoop("))
        .collect::<Vec<_>>()
        .join("\n");
    let source = format!(
        "{batch_source}\nclass Control {{private val ready: Boolean = true;def get(): Boolean = ready}}"
    );
    let a = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        &source,
        "PrimitiveVals.scala",
        SOURCE_ID,
    )
    .unwrap();
    let b = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        &source,
        "PrimitiveVals.scala",
        SourceId::from_index(2491),
    )
    .unwrap();
    assert_eq!(a.classes().len(), 2);
    for ((a, b), name) in a
        .classes()
        .iter()
        .zip(b.classes())
        .zip(["PrimitiveVals", "Control"])
    {
        assert_eq!(a.classfile_path(), format!("example/{name}.class"));
        assert_eq!(a.classfile_bytes(), b.classfile_bytes());
        assert_eq!(a.tasty_bytes(), b.tasty_bytes());
    }
}

#[test]
fn primitive_vals_execute_exact_values_shadowing_and_mixed_state_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    super::run_java_expected(
        &fixture(SOURCE_ID),
        "JavaConsumer",
        include_str!("../fixtures/jvm_tasty_primitive_vals/JavaConsumer.java"),
        "OK 327 checks",
    );
}

#[test]
fn pinned_scala_consumes_original_and_recompiled_primitive_val_artifacts() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let pair = fixture(SOURCE_ID);
    let directory =
        std::env::temp_dir().join(format!("dotty-primitive-vals-scala-{}", std::process::id()));
    std::fs::create_dir_all(directory.join("example")).unwrap();
    std::fs::write(
        directory.join(pair.classfile_path()),
        pair.classfile_bytes(),
    )
    .unwrap();
    std::fs::write(directory.join(pair.tasty_path()), pair.tasty_bytes()).unwrap();
    let result = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_primitive_vals/run.py"
        ))
        .arg(&directory)
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&result.stdout),
        String::from_utf8_lossy(&result.stderr)
    );
    println!("{}", String::from_utf8_lossy(&result.stdout));
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn primitive_val_abi_has_exact_final_fields_constructor_stores_and_getters() {
    use dotty_classfile::{
        attribute::Attribute,
        class_file::ClassFile,
        constant_pool::{ConstantPoolEntry, ConstantPoolIndex},
        reader::Reader,
    };
    let pair = fixture(SOURCE_ID);
    let class = ClassFile::decode(&mut Reader::new(pair.classfile_bytes())).unwrap();
    let fields = [
        ("seed", "I"),
        ("flag", "Z"),
        ("whole", "J"),
        ("low", "J"),
        ("high", "J"),
        ("ratio", "F"),
        ("precise", "D"),
        ("scratch", "J"),
        ("copies", "I"),
    ];
    assert_eq!(class.fields.len(), fields.len());
    assert_eq!(
        class.methods.len(),
        32,
        "no synthesized public field accessors"
    );
    for (i, (field, (name, descriptor))) in class.fields.iter().zip(fields).enumerate() {
        assert_eq!(class.constant_pool.utf8(field.name_index), Ok(name));
        assert_eq!(
            class.constant_pool.utf8(field.descriptor_index),
            Ok(descriptor)
        );
        assert_eq!(field.access_flags.0, if i < 7 { 0x0012 } else { 0x0002 });
        assert!(field.attributes.is_empty());
    }
    let field_ref = |code: &[u8], pc: usize, op: u8, name: &str, descriptor: &str| {
        assert_eq!(code[pc], op);
        let reference = ConstantPoolIndex(u16::from_be_bytes([code[pc + 1], code[pc + 2]]));
        let Some(ConstantPoolEntry::Fieldref {
            class_index,
            name_and_type_index,
        }) = class.constant_pool.get(reference)
        else {
            panic!()
        };
        assert_eq!(
            class.constant_pool.class_name(*class_index),
            Ok("example/PrimitiveVals")
        );
        let Some(ConstantPoolEntry::NameAndType {
            name_index,
            descriptor_index,
        }) = class.constant_pool.get(*name_and_type_index)
        else {
            panic!()
        };
        assert_eq!(class.constant_pool.utf8(*name_index), Ok(name));
        assert_eq!(class.constant_pool.utf8(*descriptor_index), Ok(descriptor));
    };
    for (name, field, descriptor, ret, stack) in [
        ("getSeed", "seed", "I", 0xac, 1),
        ("getB", "flag", "Z", 0xac, 1),
        ("getL", "whole", "J", 0xad, 2),
        ("getF", "ratio", "F", 0xae, 1),
        ("getD", "precise", "D", 0xaf, 2),
        ("explicitSeed", "seed", "I", 0xac, 1),
        ("explicitB", "flag", "Z", 0xac, 1),
        ("explicitL", "whole", "J", 0xad, 2),
        ("explicitF", "ratio", "F", 0xae, 1),
        ("explicitD", "precise", "D", 0xaf, 2),
    ] {
        let m = class
            .methods
            .iter()
            .find(|m| class.constant_pool.utf8(m.name_index) == Ok(name))
            .unwrap();
        assert_eq!(
            class.constant_pool.utf8(m.descriptor_index).unwrap(),
            format!("(){descriptor}")
        );
        let [Attribute::Code(code)] = m.attributes.as_slice() else {
            panic!()
        };
        assert_eq!((code.max_stack, code.max_locals), (stack, 1));
        assert_eq!(code.code.len(), 5);
        assert_eq!(code.code[0], 0x2a);
        field_ref(code.code, 1, 0xb4, field, descriptor);
        assert_eq!(code.code[4], ret);
    }
    let ctor = class
        .methods
        .iter()
        .find(|m| class.constant_pool.utf8(m.name_index) == Ok("<init>"))
        .unwrap();
    assert_eq!(class.constant_pool.utf8(ctor.descriptor_index), Ok("(I)V"));
    let [Attribute::Code(code)] = ctor.attributes.as_slice() else {
        panic!()
    };
    assert_eq!((code.max_stack, code.max_locals), (3, 2));
    assert_eq!(code.code.len(), 59);
    assert_eq!(&code.code[..2], &[0x2a, 0xb7]);
    assert_eq!(code.code[58], 0xb1);
    for ((name, descriptor), pc) in fields.into_iter().zip([6, 11, 18, 25, 32, 38, 45, 50, 55]) {
        field_ref(code.code, pc, 0xb5, name, descriptor);
    }
    for (pc, load) in [
        (4, &[0x2a, 0x1b][..]),
        (9, &[0x2a, 0x04]),
        (14, &[0x2a, 0x14]),
        (21, &[0x2a, 0x14]),
        (28, &[0x2a, 0x14]),
        (35, &[0x2a, 0x12]),
        (41, &[0x2a, 0x14]),
        (48, &[0x2a, 0x09]),
        (53, &[0x2a, 0x03]),
    ] {
        assert_eq!(&code.code[pc..pc + 2], load);
    }
    for (pc, expected) in [
        (15, ConstantPoolEntry::Long(9_000_000_000)),
        (22, ConstantPoolEntry::Long(i64::MIN)),
        (29, ConstantPoolEntry::Long(i64::MAX)),
    ] {
        assert_eq!(
            class
                .constant_pool
                .get(ConstantPoolIndex(u16::from_be_bytes([
                    code.code[pc + 1],
                    code.code[pc + 2]
                ]))),
            Some(&expected)
        );
    }
    let Some(ConstantPoolEntry::Float(f)) = class
        .constant_pool
        .get(ConstantPoolIndex(u16::from(code.code[37])))
    else {
        panic!()
    };
    assert_eq!(f.to_bits(), 0x80000000);
    let Some(ConstantPoolEntry::Double(d)) =
        class
            .constant_pool
            .get(ConstantPoolIndex(u16::from_be_bytes([
                code.code[43],
                code.code[44],
            ])))
    else {
        panic!()
    };
    assert_eq!(d.to_bits(), 1);
}

#[test]
fn primitive_val_tasty_retains_source_owned_declarations_without_mutable_or_final() {
    use dotty_tasty::tasty::{
        DefinitionBody, DefinitionTail, LOCAL_TAG, MUTABLE_TAG, PRIVATE_TAG, TastyFile,
    };
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_class_plan(
        SOURCE,
        "PrimitiveVals.scala",
        SOURCE_ID,
        |paired| {
            let output = paired.tasty_plan.pickle().unwrap();
            let file = TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
            let index = file.ast_address_index().unwrap();
            let plan = paired.tasty_plan.plan();
            let fields = plan
                .members
                .iter()
                .filter_map(|m| {
                    if let dotty_tasty_pickler::ClassMemberPicklePlan::Field(f) = m {
                        Some(f)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            assert_eq!(fields.len(), 9);
            for (i, field) in fields.iter().enumerate() {
                let declaration = output
                    .declarations()
                    .iter()
                    .find(|d| d.symbol == field.symbol)
                    .unwrap();
                assert_eq!(declaration.owner, plan.class);
                let DefinitionBody::ValDef { tail, .. } = index
                    .get(declaration.address)
                    .unwrap()
                    .decode_definition_body()
                    .unwrap()
                else {
                    panic!()
                };
                let flags = tail
                    .iter()
                    .map(|t| match t {
                        DefinitionTail::Modifier(tag) => *tag,
                        _ => panic!(),
                    })
                    .collect::<Vec<_>>();
                assert_eq!(
                    flags,
                    if i < 7 {
                        vec![PRIVATE_TAG, LOCAL_TAG]
                    } else {
                        vec![PRIVATE_TAG, LOCAL_TAG, MUTABLE_TAG]
                    }
                );
            }
        },
    )
    .unwrap();
}

#[test]
fn primitive_vals_compose_with_each_existing_value_context() {
    for (ty, value) in [
        ("Int", "42"),
        ("Boolean", "true"),
        ("Long", "9000000000L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
    ] {
        for method in [
            format!("def get(): {ty} = (this.value: {ty})"),
            format!("def get(): {ty} = {{var saved: {ty} = value;saved = this.value;saved}}"),
            format!("def get(b: Boolean,x: {ty}): {ty} = if b then value else x"),
            format!("def get(i: Int,x: {ty}): {ty} = i match {{case 0 => value;case _ => x}}"),
            format!("def get(): {ty} = return value"),
            format!("def id(x: {ty}): {ty} = x;def get(): {ty} = id(this.value)"),
            format!("def get(value: {ty}): {ty} = value"),
            format!("def get(): {ty} = {{val value: {ty} = {value};value}}"),
            "def get(): Int = {this.value;7}".to_owned(),
            format!("private var copied: {ty} = {value};def copy(): Unit = copied = this.value"),
        ] {
            let source = format!(
                "package example;class PrimitiveVals {{private val value: {ty} = {value};{method}}}"
            );
            emit_paired_jvm_tasty_class(&source, "PrimitiveVals.scala", SOURCE_ID)
                .unwrap_or_else(|e| panic!("{ty} {method}: {e:?}"));
        }
    }
}

#[test]
fn primitive_vals_reject_writes_and_unsafe_initializers_before_artifacts() {
    use dotty::jvm_tasty_artifacts::PairedArtifactError;
    use dotty::jvm_tasty_plan::PairedPlanError;
    use dotty_tasty_pickler::{PickleError, UnsupportedFeature};
    for (ty, value) in [
        ("Int", "42"),
        ("Boolean", "true"),
        ("Long", "9L"),
        ("Float", "-0.0f"),
        ("Double", "1.25"),
    ] {
        for lhs in ["value", "this.value"] {
            let source = format!(
                "package example;class PrimitiveVals {{private val value: {ty} = {value};def set(x: {ty}): Unit = {lhs} = x}}"
            );
            let error =
                emit_paired_jvm_tasty_class(&source, "PrimitiveVals.scala", SOURCE_ID).unwrap_err();
            assert!(
                matches!(
                    error,
                    PairedArtifactError::Plan(PairedPlanError::Typer(
                        dotty::typer::TyperError::AssignmentTargetImmutable { .. }
                    ))
                ),
                "{error:?}"
            );
        }
        for initializer in [
            "value".to_owned(),
            "other".to_owned(),
            format!("{{val saved: {ty} = {value};saved}} "),
        ] {
            let source = format!(
                "package example;class PrimitiveVals {{private val other: {ty} = {value};private val value: {ty} = {initializer}}}"
            );
            let error =
                emit_paired_jvm_tasty_class(&source, "PrimitiveVals.scala", SOURCE_ID).unwrap_err();
            assert!(
                matches!(
                    error,
                    PairedArtifactError::Plan(PairedPlanError::Tasty(PickleError::Unsupported {
                        feature: UnsupportedFeature::UnsafeFieldInitializer,
                        ..
                    }))
                ),
                "{error:?}"
            );
        }
    }
}

#[test]
fn primitive_val_plans_require_initializer_and_read_edges_and_obey_limits_read_only() {
    use dotty::core::{TreeId, Typed, Untyped, ast::TreeKind};
    use dotty_tasty_pickler::{
        ClassMemberPicklePlan, ClassStatePicklePlan, LimitKind, PickleError, PickleLimits,
        ProjectionLimits, SourceTypedBindings, ValidationLimits,
    };
    struct Missing<'a>(&'a dyn SourceTypedBindings, TreeId<Untyped>);
    impl SourceTypedBindings for Missing<'_> {
        fn typed_at(&self, source: SourceId, tree: TreeId<Untyped>) -> Option<TreeId<Typed>> {
            if tree == self.1 {
                None
            } else {
                self.0.typed_at(source, tree)
            }
        }
    }
    for (ty, value) in [
        ("Int", "42"),
        ("Boolean", "true"),
        ("Long", "9L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
    ] {
        let source = format!(
            "package example;class PrimitiveVals {{private val value: {ty} = {value};def get(): {ty} = if true then this.value else this.value}}"
        );
        dotty::jvm_tasty_plan::with_paired_jvm_tasty_class_plan(
            &source,
            "PrimitiveVals.scala",
            SOURCE_ID,
            |paired| {
                let raw = paired.tasty_plan.plan();
                let before = format!("{:?}{:?}{:?}", raw.store, raw.source_ast, raw.typed_ast);
                let ClassMemberPicklePlan::Field(field) = raw.members[0] else { panic!() };
                let TreeKind::ValDef(def) = &raw.source_ast.get(field.source_tree).kind else { panic!() };
                let initializer = def.rhs.unwrap();
                let (read, qualifier) = raw.source_ast.iter().find_map(|(id, tree)| {
                    if let TreeKind::Select(select) = &tree.kind {
                        Some((id, select.qualifier))
                    } else {
                        None
                    }
                }).unwrap();
                for removed in [initializer, read, qualifier] {
                    let bindings = Missing(raw.typed_bindings, removed);
                    let candidate = ClassStatePicklePlan {
                        typed_bindings: &bindings,
                        source: raw.source.clone(),
                        constructor: raw.constructor.clone(),
                        ..*raw
                    };
                    let error = candidate.validate().and_then(|p| p.validate_method_bodies()).unwrap_err();
                    if removed == initializer {
                        assert!(matches!(error, PickleError::FieldInitializerBinding {source_tree, actual: None, ..} if source_tree == removed), "{error:?}");
                    } else {
                        assert!(matches!(error, PickleError::BodyBinding {tree, actual: None, ..} if tree == removed), "{error:?}");
                    }
                }
                assert_eq!(
                    raw.validate_with_limits(ValidationLimits {max_items: 0, ..Default::default()}).err().unwrap(),
                    PickleError::LimitExceeded {kind: LimitKind::Items, limit: 0}
                );
                assert_eq!(
                    paired.tasty_plan.pickle_with_limits(PickleLimits {
                        projection: ProjectionLimits {max_items: 0, ..Default::default()},
                        ..Default::default()
                    }).unwrap_err(),
                    PickleError::LimitExceeded {kind: LimitKind::Items, limit: 0}
                );
                assert_eq!(before, format!("{:?}{:?}{:?}", raw.store, raw.source_ast, raw.typed_ast));
            },
        ).unwrap();
    }
}
