use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::{PairedJvmTastyArtifacts, emit_paired_jvm_tasty_class};

#[test]
fn numeric_field_declarations_emit_complete_paired_artifacts() {
    for (ty, value) in [
        ("Long", "9000000000L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
    ] {
        emit_paired_jvm_tasty_class(
            &format!("package example;class NumericFields {{private var value: {ty} = {value}}}"),
            "NumericFields.scala",
            SourceId::from_index(2488),
        )
        .unwrap();
    }
}

#[test]
fn numeric_field_reference_retains_declarations_and_complete_methods() {
    let oracle = include_str!("../fixtures/jvm_tasty_numeric_fields/oracle.txt");
    for name in ["whole", "fraction", "precise", "copied"] {
        assert!(
            oracle.contains(&format!("private[this] var {name}:")),
            "{name}"
        );
    }
    for name in ["explicitL", "setL", "chooseSet", "copy", "exceptional"] {
        assert!(oracle.contains(&format!("def {name}(")), "{name}");
    }
}

const SOURCE: &str = include_str!("../fixtures/jvm_tasty_numeric_fields/NumericFields.scala");
const SOURCE_ID: SourceId = SourceId::from_index(2488);

fn fixture(id: SourceId) -> PairedJvmTastyArtifacts {
    emit_paired_jvm_tasty_class(SOURCE, "NumericFields.scala", id).unwrap()
}

#[test]
fn complete_numeric_field_fixture_is_deterministic() {
    let first = fixture(SOURCE_ID);
    let second = fixture(SourceId::from_index(2489));
    assert_eq!(first.classfile_bytes(), second.classfile_bytes());
    assert_eq!(first.tasty_bytes(), second.tasty_bytes());
}

fn emit(
    methods: &str,
) -> Result<PairedJvmTastyArtifacts, dotty::jvm_tasty_artifacts::PairedArtifactError> {
    emit_paired_jvm_tasty_class(
        &format!("package example;class NumericFields {{{methods}}}"),
        "NumericFields.scala",
        SOURCE_ID,
    )
}

#[test]
fn numeric_fields_execute_values_shadowing_effects_and_exceptions_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    super::run_java_expected(
        &fixture(SOURCE_ID),
        "JavaConsumer",
        include_str!("../fixtures/jvm_tasty_numeric_fields/JavaConsumer.java"),
        "OK 310 checks",
    );
}

#[test]
fn pinned_scala_consumes_original_and_recompiled_numeric_field_artifacts() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let pair = fixture(SOURCE_ID);
    let directory =
        std::env::temp_dir().join(format!("dotty-numeric-fields-scala-{}", std::process::id()));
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
            "/tests/fixtures/jvm_tasty_numeric_fields/run.py"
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
fn numeric_field_abi_retains_descriptors_flags_initialization_order_and_exact_accesses() {
    use dotty_classfile::{
        attribute::Attribute,
        class_file::ClassFile,
        constant_pool::{ConstantPoolEntry, ConstantPoolIndex},
        reader::Reader,
    };
    let pair = fixture(SOURCE_ID);
    let class = ClassFile::decode(&mut Reader::new(pair.classfile_bytes())).unwrap();
    let fields = [
        ("whole", "J"),
        ("fraction", "F"),
        ("precise", "D"),
        ("copied", "J"),
        ("visits", "I"),
        ("enabled", "Z"),
    ];
    assert_eq!(class.fields.len(), fields.len());
    for (field, (name, descriptor)) in class.fields.iter().zip(fields) {
        assert_eq!(class.constant_pool.utf8(field.name_index), Ok(name));
        assert_eq!(
            class.constant_pool.utf8(field.descriptor_index),
            Ok(descriptor)
        );
        assert_eq!(field.access_flags.0, 0x0002);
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
            Ok("example/NumericFields")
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
    for (name, descriptor, field, field_descriptor, prefix, ret, stack, locals) in [
        ("getL", "()J", "whole", "J", &[0x2a][..], 0xad, 2, 1),
        ("getF", "()F", "fraction", "F", &[0x2a][..], 0xae, 1, 1),
        ("getD", "()D", "precise", "D", &[0x2a][..], 0xaf, 2, 1),
        (
            "setL",
            "(J)V",
            "whole",
            "J",
            &[0x2a, 0x4e, 0x1f, 0x37, 4, 0x2d, 0x16, 4][..],
            0xb1,
            3,
            6,
        ),
        (
            "setF",
            "(F)V",
            "fraction",
            "F",
            &[0x2a, 0x4d, 0x23, 0x46, 0x2c, 0x25][..],
            0xb1,
            2,
            4,
        ),
        (
            "setD",
            "(D)V",
            "precise",
            "D",
            &[0x2a, 0x4e, 0x27, 0x39, 4, 0x2d, 0x18, 4][..],
            0xb1,
            3,
            6,
        ),
    ] {
        let method = class
            .methods
            .iter()
            .find(|m| class.constant_pool.utf8(m.name_index) == Ok(name))
            .unwrap();
        assert_eq!(
            class.constant_pool.utf8(method.descriptor_index),
            Ok(descriptor)
        );
        let [Attribute::Code(code)] = method.attributes.as_slice() else {
            panic!()
        };
        assert_eq!((code.max_stack, code.max_locals), (stack, locals));
        assert_eq!(&code.code[..prefix.len()], prefix);
        assert_eq!(code.code.len(), prefix.len() + 4);
        assert_eq!(code.code.last(), Some(&ret));
        field_ref(
            code.code,
            prefix.len(),
            if name.starts_with("get") { 0xb4 } else { 0xb5 },
            field,
            field_descriptor,
        );
    }
    let constructor = class
        .methods
        .iter()
        .find(|m| class.constant_pool.utf8(m.name_index) == Ok("<init>"))
        .unwrap();
    let [Attribute::Code(code)] = constructor.attributes.as_slice() else {
        panic!()
    };
    assert_eq!((code.max_stack, code.max_locals), (3, 1));
    for ((name, descriptor), pc) in fields.into_iter().zip([8, 14, 21, 28, 33, 38]) {
        field_ref(code.code, pc, 0xb5, name, descriptor);
    }
    let constant_index =
        |pc: usize| ConstantPoolIndex(u16::from_be_bytes([code.code[pc + 1], code.code[pc + 2]]));
    assert_eq!(code.code[5], 0x14);
    assert_eq!(
        class.constant_pool.get(constant_index(5)),
        Some(&ConstantPoolEntry::Long(9_000_000_000))
    );
    assert_eq!(code.code[12], 0x12);
    let Some(ConstantPoolEntry::Float(value)) = class
        .constant_pool
        .get(ConstantPoolIndex(u16::from(code.code[13])))
    else {
        panic!()
    };
    assert_eq!(value.to_bits(), 0x80000000);
    let Some(ConstantPoolEntry::Double(value)) = class.constant_pool.get(constant_index(18)) else {
        panic!()
    };
    assert_eq!(value.to_bits(), 1);
    assert_eq!(
        class.constant_pool.get(constant_index(25)),
        Some(&ConstantPoolEntry::Long(i64::MIN))
    );
}

#[test]
fn numeric_field_assignment_if_joins_keep_exact_numeric_stack_and_temporary_kinds() {
    use dotty_classfile::{
        attribute::Attribute, class_file::ClassFile, constant_pool::ConstantPoolIndex,
        reader::Reader,
    };
    let pair = fixture(SOURCE_ID);
    let class = ClassFile::decode(&mut Reader::new(pair.classfile_bytes())).unwrap();
    let method = class
        .methods
        .iter()
        .find(|m| class.constant_pool.utf8(m.name_index) == Ok("chooseSet"))
        .unwrap();
    assert_eq!(
        class.constant_pool.utf8(method.descriptor_index),
        Ok("(ZJFD)V")
    );
    let [Attribute::Code(code)] = method.attributes.as_slice() else {
        panic!()
    };
    assert_eq!((code.max_stack, code.max_locals), (3, 10));
    let raw = code
        .attributes
        .iter()
        .find_map(|a| match a {
            Attribute::Other(raw)
                if class.constant_pool.utf8(raw.name_index) == Ok("StackMapTable") =>
            {
                Some(raw.bytes)
            }
            _ => None,
        })
        .unwrap();
    let mut reader = Reader::new(raw);
    let types = |r: &mut Reader<'_>| {
        (0..r.read_u16().unwrap())
            .map(|_| {
                let tag = r.read_u8().unwrap();
                if tag == 7 {
                    assert_eq!(
                        class
                            .constant_pool
                            .class_name(ConstantPoolIndex(r.read_u16().unwrap())),
                        Ok("example/NumericFields")
                    );
                }
                tag
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(reader.read_u16().unwrap(), 6);
    let mut pc = -1;
    for (expected, local_tail, stack) in [
        (11, None, vec![]),
        (15, None, vec![4]),
        (36, Some(4), vec![]),
        (40, Some(4), vec![2]),
        (61, Some(2), vec![]),
        (65, Some(2), vec![3]),
    ] {
        assert_eq!(reader.read_u8().unwrap(), 255);
        pc += i32::from(reader.read_u16().unwrap()) + 1;
        assert_eq!(pc, expected);
        let mut locals = vec![7, 1, 4, 2, 3, 7];
        locals.extend(local_tail);
        assert_eq!(types(&mut reader), locals);
        assert_eq!(types(&mut reader), stack);
    }
    assert_eq!(reader.remaining(), 0);
}

#[test]
fn numeric_fields_compose_with_existing_numeric_value_contexts_and_batches() {
    for (ty, value) in [
        ("Long", "9000000000L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
    ] {
        let field = format!("private var value: {ty} = {value};");
        for method in [
            format!("def get(): {ty} = (this.value: {ty})"),
            format!("def get(): {ty} = {{var saved: {ty} = value;saved = this.value;saved}}"),
            format!("def set(x: {ty}): Unit = value = {{val saved: {ty} = x;saved}}"),
            format!("def get(): Int = value match {{case {value} => 1;case _ => 2}}"),
            format!("def set(x: {ty},b: Boolean): Unit = this.value = if b then x else this.value"),
            format!("def set(x: {ty}): Unit = {{if true then return;this.value = x}}"),
            format!("def set(x: {ty}): Unit = (this.value = x)"),
        ] {
            emit(&format!("{field}{method}")).unwrap_or_else(|e| panic!("{method}: {e:?}"));
        }
    }
    let source = "package example;class First {private var value: Long = 1L;def set(value: Long): Unit = this.value = value;def get(): Long = value};class Second {private var value: Double = 1.25;def get(): Double = this.value}";
    let first =
        dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(source, "Batch.scala", SOURCE_ID)
            .unwrap();
    let second = dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        source,
        "Batch.scala",
        SourceId::from_index(2489),
    )
    .unwrap();
    assert_eq!(first.classes().len(), 2);
    for ((a, b), name) in first
        .classes()
        .iter()
        .zip(second.classes())
        .zip(["First", "Second"])
    {
        assert_eq!(a.classfile_path(), format!("example/{name}.class"));
        assert_eq!(a.classfile_bytes(), b.classfile_bytes());
        assert_eq!(a.tasty_bytes(), b.tasty_bytes());
    }
}

#[test]
fn numeric_fields_reject_unsafe_initializers_and_unsupported_signatures_before_artifacts() {
    use dotty::jvm_tasty_artifacts::PairedArtifactError;
    use dotty::jvm_tasty_plan::PairedPlanError;
    use dotty_tasty_pickler::{PickleError, UnsupportedFeature};
    for (ty, value) in [("Long", "1L"), ("Float", "1f"), ("Double", "1.25")] {
        for initializer in [
            "value".to_owned(),
            format!("{{val saved: {ty} = {value};saved}}"),
            "other".to_owned(),
        ] {
            let error = emit(&format!(
                "private var value: {ty} = {initializer};private var other: {ty} = {value}"
            ))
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
        }
        assert!(matches!(
            emit(&format!("private val value: {ty} = {value}")),
            Err(PairedArtifactError::Plan(
                PairedPlanError::UnsupportedSourceShape(_)
            ))
        ));
        assert!(matches!(
            emit(&format!("var value: {ty} = {value}")),
            Err(PairedArtifactError::Plan(
                PairedPlanError::UnsupportedSourceShape(_)
            ))
        ));
        let source = format!(
            "package example;class NumericFields(x: {ty}) {{private var value: {ty} = {value}}}"
        );
        let error =
            emit_paired_jvm_tasty_class(&source, "NumericFields.scala", SOURCE_ID).unwrap_err();
        assert!(
            matches!(
                error,
                PairedArtifactError::Plan(PairedPlanError::Tasty(
                    PickleError::UnsupportedTypeReference { .. }
                ))
            ),
            "{error:?}"
        );
    }
}

#[test]
fn numeric_field_assignment_requires_each_source_edge_and_rejects_limits_read_only() {
    use dotty::core::{TreeId, Typed, Untyped, ast::TreeKind};
    use dotty_tasty_pickler::{
        ClassStatePicklePlan, LimitKind, LocalValueBinding, PickleError, PickleLimits,
        ProjectionLimits, SourceTypedBindings, ValidationLimits,
    };
    struct Missing<'a> {
        original: &'a dyn SourceTypedBindings,
        removed: TreeId<Untyped>,
    }
    impl SourceTypedBindings for Missing<'_> {
        fn typed_at(&self, source: SourceId, tree: TreeId<Untyped>) -> Option<TreeId<Typed>> {
            if tree == self.removed {
                None
            } else {
                self.original.typed_at(source, tree)
            }
        }
        fn local_value_bindings(
            &self,
            source: SourceId,
            method: dotty::core::SymbolId,
        ) -> Vec<LocalValueBinding> {
            self.original.local_value_bindings(source, method)
        }
        fn planned_class_symbols(&self) -> &[dotty::core::SymbolId] {
            self.original.planned_class_symbols()
        }
    }
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_class_plan(
        SOURCE,
        "NumericFields.scala",
        SOURCE_ID,
        |paired| {
            let raw = paired.tasty_plan.plan();
            let before = format!("{:?}{:?}{:?}", raw.store, raw.source_ast, raw.typed_ast);
            let (root, assignment, select) = raw
                .source_ast
                .iter()
                .find_map(|(id, node)| {
                    let TreeKind::Assign(a) = &node.kind else {
                        return None;
                    };
                    let TreeKind::Select(s) = &raw.source_ast.get(a.lhs).kind else {
                        return None;
                    };
                    Some((id, a, s))
                })
                .unwrap();
            for removed in [root, assignment.lhs, select.qualifier, assignment.rhs] {
                let bindings = Missing {
                    original: raw.typed_bindings,
                    removed,
                };
                let candidate = ClassStatePicklePlan {
                    typed_bindings: &bindings,
                    source: raw.source.clone(),
                    constructor: raw.constructor.clone(),
                    ..*raw
                };
                let error = candidate
                    .validate()
                    .and_then(|p| p.validate_method_bodies())
                    .unwrap_err();
                assert!(
                    matches!(error,PickleError::BodyBinding{tree,actual:None,..} if tree==removed),
                    "{error:?}"
                );
            }
            let error = paired
                .tasty_plan
                .pickle_with_limits(PickleLimits {
                    projection: ProjectionLimits {
                        max_expression_depth: 0,
                        ..Default::default()
                    },
                    ..Default::default()
                })
                .unwrap_err();
            assert_eq!(
                error,
                PickleError::LimitExceeded {
                    kind: LimitKind::ExpressionDepth,
                    limit: 0
                }
            );
            let error = raw
                .validate_with_limits(ValidationLimits {
                    max_items: 0,
                    ..Default::default()
                })
                .err()
                .unwrap();
            assert_eq!(
                error,
                PickleError::LimitExceeded {
                    kind: LimitKind::Items,
                    limit: 0
                }
            );
            assert_eq!(
                before,
                format!("{:?}{:?}{:?}", raw.store, raw.source_ast, raw.typed_ast)
            );
        },
    )
    .unwrap();
}
