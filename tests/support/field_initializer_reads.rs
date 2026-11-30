use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::{emit_paired_jvm_tasty_batch, emit_paired_jvm_tasty_class};

const SOURCE: &str =
    include_str!("../fixtures/jvm_tasty_field_initializer_reads/FieldInitializerReads.scala");
const SOURCE_ID: SourceId = SourceId::from_index(2492);
const TYPES: [(&str, &str); 5] = [
    ("Int", "1"),
    ("Boolean", "true"),
    ("Long", "1L"),
    ("Float", "-0.0f"),
    ("Double", "4.9e-324"),
];

fn fixture(id: SourceId) -> dotty::jvm_tasty_artifacts::PairedJvmTastyArtifacts {
    emit_paired_jvm_tasty_class(SOURCE, "FieldInitializerReads.scala", id).unwrap()
}

#[test]
fn earlier_field_copies_cover_all_primitive_mutabilities_and_receivers_in_both_paths() {
    for (ty, literal) in TYPES {
        for source_kind in ["val", "var"] {
            for destination_kind in ["val", "var"] {
                for rhs in ["first", "this.first"] {
                    let source = format!(
                        "package example;class FieldInitializerReads {{private {source_kind} first: {ty} = {literal};def between(): {ty} = first;private {destination_kind} second: {ty} = {rhs};private val third: {ty} = this.second;def get(): {ty} = third}}"
                    );
                    emit_paired_jvm_tasty_class(&source, "FieldInitializerReads.scala", SOURCE_ID)
                        .unwrap();
                    let batch = format!("{source};class Control {{def ready(): Int = 0}}");
                    let output = emit_paired_jvm_tasty_batch(
                        &batch,
                        "FieldInitializerReads.scala",
                        SOURCE_ID,
                    )
                    .unwrap();
                    assert_eq!(output.classes().len(), 2);
                }
            }
        }
        let source = format!(
            "package example;class FieldInitializerReads {{private val first: {ty} = {literal};private var second: {ty} = first;private val third: {ty} = this.second}}"
        );
        emit_paired_jvm_tasty_class(&source, "FieldInitializerReads.scala", SOURCE_ID).unwrap();
        emit_paired_jvm_tasty_batch(
            &format!("{source};class Control {{}}"),
            "FieldInitializerReads.scala",
            SOURCE_ID,
        )
        .unwrap();
    }
}

#[test]
fn field_copy_constructor_preserves_exact_fieldrefs_store_order_widths_and_finality() {
    use dotty_classfile::{
        attribute::Attribute,
        class_file::ClassFile,
        constant_pool::{ConstantPoolEntry, ConstantPoolIndex},
        reader::Reader,
    };
    let pair = fixture(SOURCE_ID);
    let class = ClassFile::decode(&mut Reader::new(pair.classfile_bytes())).unwrap();
    assert_eq!(class.version.major, 65);
    assert_eq!(class.fields.len(), 25);
    assert_eq!(class.methods.len(), 36, "no synthesized field accessors");
    let fields = "IBLFD"
        .chars()
        .zip("IZJFD".chars())
        .flat_map(|(suffix, descriptor)| {
            ["seed", "current", "snapshot", "mirror", "final"]
                .map(|stem| (format!("{stem}{suffix}"), descriptor.to_string()))
        })
        .collect::<Vec<_>>();
    for (i, (field, (name, descriptor))) in class.fields.iter().zip(&fields).enumerate() {
        assert_eq!(class.constant_pool.utf8(field.name_index).unwrap(), name);
        assert_eq!(
            class.constant_pool.utf8(field.descriptor_index).unwrap(),
            descriptor
        );
        assert_eq!(
            field.access_flags.0,
            if [0, 2, 4].contains(&(i % 5)) {
                0x0012
            } else {
                0x0002
            }
        );
        assert!(field.attributes.is_empty());
    }
    let constructor = class
        .methods
        .iter()
        .find(|m| class.constant_pool.utf8(m.name_index) == Ok("<init>"))
        .unwrap();
    assert_eq!(
        class.constant_pool.utf8(constructor.descriptor_index),
        Ok("(I)V")
    );
    let [Attribute::Code(code)] = constructor.attributes.as_slice() else {
        panic!()
    };
    assert_eq!((code.max_stack, code.max_locals), (3, 2));
    assert_eq!(&code.code[..2], &[0x2a, 0xb7]);
    let field_ref = |pc: usize, op: u8, field: &(String, String)| {
        assert_eq!(code.code[pc], op);
        let reference =
            ConstantPoolIndex(u16::from_be_bytes([code.code[pc + 1], code.code[pc + 2]]));
        let Some(ConstantPoolEntry::Fieldref {
            class_index,
            name_and_type_index,
        }) = class.constant_pool.get(reference)
        else {
            panic!()
        };
        assert_eq!(
            class.constant_pool.class_name(*class_index),
            Ok("example/FieldInitializerReads")
        );
        let Some(ConstantPoolEntry::NameAndType {
            name_index,
            descriptor_index,
        }) = class.constant_pool.get(*name_and_type_index)
        else {
            panic!()
        };
        assert_eq!(class.constant_pool.utf8(*name_index).unwrap(), field.0);
        assert_eq!(
            class.constant_pool.utf8(*descriptor_index).unwrap(),
            field.1
        );
    };
    let mut pc = 4;
    for group in 0..5 {
        assert_eq!(code.code[pc], 0x2a);
        let (load, length) = [(0x1b, 1), (0x04, 1), (0x14, 3), (0x12, 2), (0x14, 3)][group];
        assert_eq!(code.code[pc + 1], load);
        pc += 1 + length;
        field_ref(pc, 0xb5, &fields[group * 5]);
        pc += 3;
        for (destination, source) in [(1, 0), (2, 1), (3, 1), (4, 2)] {
            assert_eq!(&code.code[pc..pc + 2], &[0x2a, 0x2a]);
            field_ref(pc + 2, 0xb4, &fields[group * 5 + source]);
            field_ref(pc + 5, 0xb5, &fields[group * 5 + destination]);
            pc += 8;
        }
    }
    assert_eq!(&code.code[pc..], &[0xb1]);
}

#[test]
fn field_copy_tasty_uses_class_owned_valdefs_and_name_bearing_current_this_selects() {
    use dotty_tasty::tasty::{
        DefinitionBody, DefinitionTail, LOCAL_TAG, MUTABLE_TAG, PRIVATE_TAG, QUALTHIS_TAG, RawTree,
        SELECT_TAG, THIS_TAG, TastyFile,
    };
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_class_plan(SOURCE, "FieldInitializerReads.scala", SOURCE_ID, |paired| {
        let output = paired.tasty_plan.pickle().unwrap();
        let file = TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
        let index = file.ast_address_index().unwrap();
        let plan = paired.tasty_plan.plan();
        let mut count = 0;
        for member in plan.members {
            let dotty_tasty_pickler::ClassMemberPicklePlan::Field(field) = member else {continue};
            let declaration = output.declarations().iter().find(|d| d.symbol == field.symbol).unwrap();
            assert_eq!(declaration.owner, plan.class);
            let DefinitionBody::ValDef {rhs, tail, ..} = index.get(declaration.address).unwrap().decode_definition_body().unwrap() else {panic!()};
            let flags = tail.iter().map(|t| match t {DefinitionTail::Modifier(tag) => *tag, _ => panic!()}).collect::<Vec<_>>();
            assert_eq!(flags, if [1, 3].contains(&(count % 5)) {vec![PRIVATE_TAG, LOCAL_TAG, MUTABLE_TAG]} else {vec![PRIVATE_TAG, LOCAL_TAG]});
            if count % 5 != 0 {
                let RawTree::NatAst {tag, value, child, ..} = rhs.unwrap() else {panic!()};
                assert_eq!(tag, SELECT_TAG);
                let stem = ["", "seed", "current", "current", "snapshot"][count % 5];
                let suffix = ["I", "B", "L", "F", "D"][count / 5];
                assert_eq!(file.render_name(value).unwrap(), format!("{stem}{suffix}"));
                assert!(matches!(*child, RawTree::Ast {tag, ..} if tag == if count % 5 == 2 {THIS_TAG} else {QUALTHIS_TAG}));
            }
            count += 1;
        }
        assert_eq!(count, 25);
    }).unwrap();
}

#[test]
fn field_copies_are_deterministic_across_fresh_single_and_batch_sessions() {
    let a = fixture(SOURCE_ID);
    let b = fixture(SourceId::from_index(2493));
    assert_eq!(a.classfile_bytes(), b.classfile_bytes());
    assert_eq!(a.tasty_bytes(), b.tasty_bytes());
    let source = format!(
        "{SOURCE}\nclass Control {{private val ready: Boolean = true;def get(): Boolean = ready}}"
    );
    let a = emit_paired_jvm_tasty_batch(&source, "FieldInitializerReads.scala", SOURCE_ID).unwrap();
    let b = emit_paired_jvm_tasty_batch(
        &source,
        "FieldInitializerReads.scala",
        SourceId::from_index(2493),
    )
    .unwrap();
    assert_eq!(a.classes().len(), 2);
    for (a, b) in a.classes().iter().zip(b.classes()) {
        assert_eq!(a.classfile_path(), b.classfile_path());
        assert_eq!(a.classfile_bytes(), b.classfile_bytes());
        assert_eq!(a.tasty_bytes(), b.tasty_bytes());
    }
}

#[test]
fn field_copy_snapshots_and_independent_mutation_execute_on_jdk21_in_both_paths() {
    if !super::jdk_available() {
        return;
    }
    let single = fixture(SOURCE_ID);
    let source = format!("{SOURCE}\nclass Control {{}}");
    let batch =
        emit_paired_jvm_tasty_batch(&source, "FieldInitializerReads.scala", SOURCE_ID).unwrap();
    for pair in [&single, &batch.classes()[0]] {
        super::run_java_expected(
            pair,
            "JavaConsumer",
            include_str!("../fixtures/jvm_tasty_field_initializer_reads/JavaConsumer.java"),
            "OK 2151 checks",
        );
    }
}

#[test]
fn unsafe_field_copies_reject_the_complete_single_or_batch_result() {
    use dotty::jvm_tasty_artifacts::{PairedArtifactError, PairedBatchArtifactError};
    use dotty::jvm_tasty_plan::PairedPlanError;
    use dotty_tasty_pickler::{PickleError, UnsupportedFeature};
    for (ty, value) in TYPES {
        for rhs in [
            "second".into(),
            "this.second".into(),
            "later".into(),
            "this.later".into(),
            format!("{{val saved: {ty} = first;saved}}"),
        ] {
            let source = format!(
                "package example;class FieldInitializerReads {{private val first: {ty} = {value};private var second: {ty} = {rhs};private val later: {ty} = {value}}}"
            );
            let error =
                emit_paired_jvm_tasty_class(&source, "FieldInitializerReads.scala", SOURCE_ID)
                    .unwrap_err();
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
            let source = source.replace(
                "class FieldInitializerReads",
                "class Control {};class FieldInitializerReads",
            );
            let error =
                emit_paired_jvm_tasty_batch(&source, "FieldInitializerReads.scala", SOURCE_ID)
                    .unwrap_err();
            assert!(
                matches!(
                    error,
                    PairedBatchArtifactError::Plan(PairedPlanError::BatchClass {
                        phase: "TASTy plan validation",
                        ..
                    })
                ),
                "{error:?}"
            );
        }
    }
}

#[test]
fn field_copy_plans_require_exact_initializer_roots_edges_and_limits_read_only() {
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
    for (ty, literal) in TYPES {
        let source = format!(
            "package example;class FieldInitializerReads {{private var first: {ty} = {literal};private val second: {ty} = this.first}}"
        );
        dotty::jvm_tasty_plan::with_paired_jvm_tasty_class_plan(&source, "FieldInitializerReads.scala", SOURCE_ID, |paired| {
            let raw = paired.tasty_plan.plan();
            let before = format!("{:?}{:?}{:?}", raw.store, raw.source_ast, raw.typed_ast);
            let ClassMemberPicklePlan::Field(first) = raw.members[0] else {panic!()};
            let ClassMemberPicklePlan::Field(second) = raw.members[1] else {panic!()};
            let TreeKind::ValDef(definition) = &raw.source_ast.get(second.source_tree).kind else {panic!()};
            let rhs = definition.rhs.unwrap();
            let TreeKind::Select(selection) = &raw.source_ast.get(rhs).kind else {panic!()};
            for removed in [rhs, selection.qualifier] {
                let bindings = Missing(raw.typed_bindings, removed);
                let candidate = ClassStatePicklePlan {typed_bindings: &bindings, source: raw.source.clone(), constructor: raw.constructor.clone(), ..*raw};
                assert!(matches!(candidate.validate(), Err(PickleError::FieldInitializerBinding {source_tree, actual: None, ..}) if source_tree == removed));
            }
            let mut classes = paired.jvm_unit.classes.clone();
            classes[0].fields[1].initializer = Some(first.typed_initializer);
            let forged = dotty::jvm::JvmCompilationUnit {store: paired.jvm_unit.store, typed_ast: paired.jvm_unit.typed_ast, classes};
            let error = dotty_jvm_tasty_contract::validate_jvm_tasty_class(&forged, paired.tasty_plan).err().unwrap();
            assert!(matches!(error, dotty_jvm_tasty_contract::JvmTastyContractError::TypedRootMismatch {member, ..} if member == second.symbol));
            assert_eq!(raw.validate_with_limits(ValidationLimits {max_items: 0, ..Default::default()}).err().unwrap(), PickleError::LimitExceeded {kind: LimitKind::Items, limit: 0});
            assert_eq!(paired.tasty_plan.pickle_with_limits(PickleLimits {projection: ProjectionLimits {max_items: 0, ..Default::default()}, ..Default::default()}).unwrap_err(), PickleError::LimitExceeded {kind: LimitKind::Items, limit: 0});
            assert_eq!(before, format!("{:?}{:?}{:?}", raw.store, raw.source_ast, raw.typed_ast));
        }).unwrap();
    }
}

#[test]
fn pinned_scala_consumes_original_and_rebuilt_field_copy_artifacts_from_both_paths() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let single = fixture(SOURCE_ID);
    let batch = emit_paired_jvm_tasty_batch(
        &format!("{SOURCE}\nclass Control {{}}"),
        "FieldInitializerReads.scala",
        SOURCE_ID,
    )
    .unwrap();
    for (name, pair) in [("single", &single), ("batch", &batch.classes()[0])] {
        let directory = std::env::temp_dir().join(format!(
            "dotty-field-copy-scala-{name}-{}",
            std::process::id()
        ));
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
                "/tests/fixtures/jvm_tasty_field_initializer_reads/run.py"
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
        println!("{name}: {}", String::from_utf8_lossy(&result.stdout));
        std::fs::remove_dir_all(directory).unwrap();
    }
}
