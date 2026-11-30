use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_class;

const SOURCE_ID: SourceId = SourceId::from_index(2495);

#[test]
fn unary_primitive_constructor_parameters_initialize_private_fields() {
    for ty in ["Boolean", "Long", "Float", "Double"] {
        for kind in ["val", "var"] {
            let source = format!(
                "package example;class Input(seed: {ty}) {{private {kind} current: {ty} = seed;def get(): {ty} = current}}"
            );
            emit_paired_jvm_tasty_class(&source, "Input.scala", SOURCE_ID).unwrap();
        }
    }
}

const SOURCE: &str =
    include_str!("../fixtures/jvm_tasty_unary_primitive_constructors/PrimitiveConstructors.scala");

fn fixture() -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch(
        SOURCE,
        "PrimitiveConstructors.scala",
        SOURCE_ID,
    )
    .unwrap()
}

#[test]
fn unary_primitive_factories_emit_all_complete_paired_classes() {
    let output = fixture();
    assert_eq!(
        output
            .classes()
            .iter()
            .map(|c| c.classfile_path())
            .collect::<Vec<_>>(),
        [
            "example/BoxI.class",
            "example/BoxB.class",
            "example/BoxL.class",
            "example/BoxF.class",
            "example/BoxD.class",
            "example/Factory.class"
        ]
    );
}

#[test]
fn unary_primitive_constructor_and_factory_bytecode_preserves_exact_abi() {
    use dotty_classfile::{
        attribute::Attribute,
        class_file::ClassFile,
        constant_pool::{ConstantPoolEntry, ConstantPoolIndex},
        reader::Reader,
    };
    let output = fixture();
    let factory =
        ClassFile::decode(&mut Reader::new(output.classes()[5].classfile_bytes())).unwrap();
    for (i, (suffix, descriptor, load, wide)) in [
        ("I", "I", 0x1b, false),
        ("B", "Z", 0x1b, false),
        ("L", "J", 0x1f, true),
        ("F", "F", 0x23, false),
        ("D", "D", 0x27, true),
    ]
    .into_iter()
    .enumerate()
    {
        let class =
            ClassFile::decode(&mut Reader::new(output.classes()[i].classfile_bytes())).unwrap();
        let owner = format!("example/Box{suffix}");
        assert_eq!(class.version.major, 65);
        assert_eq!(class.fields.len(), 4);
        assert_eq!(class.methods.len(), 8, "no synthesized accessors");
        for (i, (field, name)) in class
            .fields
            .iter()
            .zip(["initial", "current", "snapshot", "mirror"])
            .enumerate()
        {
            assert_eq!(class.constant_pool.utf8(field.name_index), Ok(name));
            assert_eq!(
                class.constant_pool.utf8(field.descriptor_index),
                Ok(descriptor)
            );
            assert_eq!(
                field.access_flags.0,
                if i % 2 == 0 { 0x0012 } else { 0x0002 }
            );
            assert!(field.attributes.is_empty());
        }
        let constructor = class
            .methods
            .iter()
            .find(|m| class.constant_pool.utf8(m.name_index) == Ok("<init>"))
            .unwrap();
        assert_eq!(
            class
                .constant_pool
                .utf8(constructor.descriptor_index)
                .unwrap(),
            format!("({descriptor})V")
        );
        let [Attribute::Code(code)] = constructor.attributes.as_slice() else {
            panic!()
        };
        assert_eq!(
            (code.max_stack, code.max_locals),
            if wide { (3, 3) } else { (2, 2) }
        );
        assert_eq!(code.code.len(), 28);
        assert_eq!(&code.code[..2], &[0x2a, 0xb7]);
        let field_ref = |pc: usize, op: u8, name: &str| {
            assert_eq!(code.code[pc], op);
            let index =
                ConstantPoolIndex(u16::from_be_bytes([code.code[pc + 1], code.code[pc + 2]]));
            let Some(ConstantPoolEntry::Fieldref {
                class_index,
                name_and_type_index,
            }) = class.constant_pool.get(index)
            else {
                panic!()
            };
            assert_eq!(class.constant_pool.class_name(*class_index).unwrap(), owner);
            assert_eq!(
                class.constant_pool.name_and_type(*name_and_type_index),
                Ok((name, descriptor))
            );
        };
        for (pc, name) in [(4, "initial"), (9, "current"), (22, "mirror")] {
            assert_eq!(&code.code[pc..pc + 2], &[0x2a, load]);
            field_ref(pc + 2, 0xb5, name);
        }
        assert_eq!(&code.code[14..16], &[0x2a, 0x2a]);
        field_ref(16, 0xb4, "current");
        field_ref(19, 0xb5, "snapshot");
        assert_eq!(code.code[27], 0xb1);
        let method_name = format!("make{suffix}");
        let make = factory
            .methods
            .iter()
            .find(|m| factory.constant_pool.utf8(m.name_index).unwrap() == method_name)
            .unwrap();
        assert_eq!(
            factory.constant_pool.utf8(make.descriptor_index).unwrap(),
            format!("({descriptor})L{owner};")
        );
        let [Attribute::Code(code)] = make.attributes.as_slice() else {
            panic!()
        };
        assert_eq!(
            (code.max_stack, code.max_locals),
            if wide { (4, 3) } else { (3, 2) }
        );
        assert_eq!(code.code.len(), 9);
        assert_eq!(
            (
                code.code[0],
                code.code[3],
                code.code[4],
                code.code[5],
                code.code[8]
            ),
            (0xbb, 0x59, load, 0xb7, 0xb0)
        );
        let index = |pc: usize| {
            ConstantPoolIndex(u16::from_be_bytes([code.code[pc + 1], code.code[pc + 2]]))
        };
        assert_eq!(factory.constant_pool.class_name(index(0)).unwrap(), owner);
        let Some(ConstantPoolEntry::Methodref {
            class_index,
            name_and_type_index,
        }) = factory.constant_pool.get(index(5))
        else {
            panic!()
        };
        assert_eq!(
            factory.constant_pool.class_name(*class_index).unwrap(),
            owner
        );
        assert_eq!(
            factory
                .constant_pool
                .name_and_type(*name_and_type_index)
                .unwrap(),
            ("<init>", format!("({descriptor})V").as_str())
        );
    }
}

#[test]
fn unary_primitive_factory_tasty_retains_exact_signed_constructor_parameter_types() {
    use dotty_tasty::tasty::{RenderedParamSig, RenderedSignedName, SELECTIN_TAG, TastyFile};
    let output = fixture();
    let file = TastyFile::parse_and_validate_scala_3_9(output.classes()[5].tasty_bytes()).unwrap();
    let index = file.ast_address_index().unwrap();
    let mut found = vec![];
    for node in index.iter().filter(|node| node.tag == SELECTIN_TAG) {
        let selected = node.decode_select_in().unwrap();
        let Some(RenderedSignedName::Signed {
            original,
            signature,
        }) = file.render_signed_name(selected.name).unwrap()
        else {
            panic!()
        };
        if original == "<init>" && !signature.parameters.is_empty() {
            found.push(signature);
        }
    }
    assert_eq!(found.len(), 5);
    for (signature, (suffix, ty)) in found.iter().zip([
        ("I", "Int"),
        ("B", "Boolean"),
        ("L", "Long"),
        ("F", "Float"),
        ("D", "Double"),
    ]) {
        assert_eq!(signature.result, format!("example.Box{suffix}"));
        assert_eq!(
            signature.parameters,
            [RenderedParamSig::TermParameter(format!("scala.{ty}"))]
        );
    }
}

#[test]
fn unary_primitive_inputs_compose_in_single_and_batch_source_plans() {
    use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch;
    for ty in ["Int", "Boolean", "Long", "Float", "Double"] {
        for kind in ["val", "var"] {
            for body in [
                format!("private {kind} current: {ty} = seed"),
                format!(
                    "private {kind} current: {ty} = seed;private val snapshot: {ty} = this.current;private var mirror: {ty} = seed;def get(): {ty} = snapshot"
                ),
                format!(
                    "private {kind} current: {ty} = seed;def echo(seed: {ty}): {ty} = seed;def get(): {ty} = this.current"
                ),
            ] {
                let source = format!("package example;class Input(seed: {ty}) {{{body}}}");
                emit_paired_jvm_tasty_class(&source, "Input.scala", SOURCE_ID).unwrap();
                let factory =
                    format!("class Maker {{def make(value: {ty}): Input = new Input(value)}}");
                emit_paired_jvm_tasty_batch(
                    &format!("{source};{factory}"),
                    "Input.scala",
                    SOURCE_ID,
                )
                .unwrap();
            }
        }
        let source = format!("package example;class Input(seed: {ty}) {{def ready(): Int = 0}}");
        emit_paired_jvm_tasty_class(&source, "Input.scala", SOURCE_ID).unwrap();
        emit_paired_jvm_tasty_batch(
            &format!("{source};class Control {{}}"),
            "Input.scala",
            SOURCE_ID,
        )
        .unwrap();
    }
}

#[test]
fn unary_primitive_outputs_are_deterministic_and_independent_of_names_and_class_order() {
    use dotty::jvm_tasty_artifacts::emit_paired_jvm_tasty_batch;
    let a = fixture();
    let b = emit_paired_jvm_tasty_batch(
        SOURCE,
        "PrimitiveConstructors.scala",
        SourceId::from_index(2496),
    )
    .unwrap();
    for (a, b) in a.classes().iter().zip(b.classes()) {
        assert_eq!(a.classfile_bytes(), b.classfile_bytes());
        assert_eq!(a.tasty_bytes(), b.tasty_bytes());
    }
    for ty in ["Int", "Boolean", "Long", "Float", "Double"] {
        let source = format!(
            "package example;class Input(seed: {ty}) {{private val value: {ty} = seed;def get(): {ty} = value}}"
        );
        let a = emit_paired_jvm_tasty_class(&source, "Input.scala", SOURCE_ID).unwrap();
        let b = emit_paired_jvm_tasty_class(&source, "Input.scala", SourceId::from_index(2496))
            .unwrap();
        assert_eq!(a.classfile_bytes(), b.classfile_bytes());
        assert_eq!(a.tasty_bytes(), b.tasty_bytes());
    }
    let factory = SOURCE.find("class Factory").unwrap();
    let reordered = format!(
        "package example\n{}\n{}",
        &SOURCE[factory..],
        &SOURCE["package example\n".len()..factory]
    );
    let renamed = reordered
        .replace("Box", "Payload")
        .replace("Factory", "Builder")
        .replace("seed", "start")
        .replace("value", "argument");
    let batch = emit_paired_jvm_tasty_batch(&renamed, "Renamed.scala", SOURCE_ID).unwrap();
    assert_eq!(batch.classes().len(), 6);
    assert_eq!(batch.classes()[0].classfile_path(), "example/Builder.class");
    for (pair, suffix) in batch.classes()[1..].iter().zip(["I", "B", "L", "F", "D"]) {
        assert_eq!(
            pair.classfile_path(),
            format!("example/Payload{suffix}.class")
        );
    }
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let directory = std::env::temp_dir().join(format!(
        "dotty-unary-primitive-{label}-{}",
        std::process::id()
    ));
    std::fs::create_dir_all(directory.join("example")).unwrap();
    for pair in fixture().classes() {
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
fn unary_primitive_constructors_and_factories_execute_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    let directory = write_fixture("java");
    let source = directory.join("JavaConsumer.java");
    std::fs::write(
        &source,
        include_str!("../fixtures/jvm_tasty_unary_primitive_constructors/JavaConsumer.java"),
    )
    .unwrap();
    let compile = std::process::Command::new("javac")
        .args(["--release", "21", "-cp"])
        .arg(&directory)
        .arg("-d")
        .arg(&directory)
        .arg(&source)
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
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "OK 930 checks");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn unary_primitive_inputs_retain_unsupported_constructor_and_initializer_boundaries() {
    use dotty::jvm_tasty_artifacts::{
        PairedArtifactError, PairedBatchArtifactError, emit_paired_jvm_tasty_batch,
    };
    use dotty::jvm_tasty_plan::PairedPlanError;
    use dotty_tasty_pickler::{PickleError, UnsupportedFeature};
    for (ty, literal) in [
        ("Int", "1"),
        ("Boolean", "true"),
        ("Long", "1L"),
        ("Float", "1f"),
        ("Double", "1.0"),
    ] {
        for initializer in [
            "current".to_owned(),
            "later".to_owned(),
            format!("{{val saved: {ty} = seed;saved}}"),
        ] {
            let class = format!(
                "class Input(seed: {ty}) {{private val current: {ty} = {initializer};private val later: {ty} = seed;def get(): {ty} = current}}"
            );
            let error = emit_paired_jvm_tasty_class(
                &format!("package example;{class}"),
                "Input.scala",
                SOURCE_ID,
            )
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
            let error = emit_paired_jvm_tasty_batch(
                &format!("package example;class Good {{def ready(): Int = 0}};{class}"),
                "Input.scala",
                SOURCE_ID,
            )
            .unwrap_err();
            assert!(
                matches!(
                    error,
                    PairedBatchArtifactError::Plan(PairedPlanError::BatchClass {
                        class_index: 1,
                        phase: "TASTy plan validation",
                        ..
                    })
                ),
                "{error:?}"
            );
        }
        for kind in ["val", "var"] {
            let source = format!(
                "package example;class Input({kind} seed: {ty}) {{def get(): {ty} = seed}}"
            );
            let error = emit_paired_jvm_tasty_class(&source, "Input.scala", SOURCE_ID).unwrap_err();
            assert!(
                matches!(
                    error,
                    PairedArtifactError::Plan(PairedPlanError::Tasty(PickleError::Kind {
                        expected: dotty::core::SymbolKind::Parameter,
                        actual: dotty::core::SymbolKind::Field,
                        ..
                    }))
                ),
                "{error:?}"
            );
        }
        for clause in [
            format!("(seed: {ty} = {literal})"),
            format!("(using seed: {ty})"),
            format!("(seed: {ty})(other: {ty})"),
        ] {
            let source = format!(
                "package example;class Input{clause} {{private val value: {ty} = seed;def get(): {ty} = value}}"
            );
            let error = emit_paired_jvm_tasty_class(&source, "Input.scala", SOURCE_ID).unwrap_err();
            assert!(
                matches!(
                    error,
                    PairedArtifactError::Plan(PairedPlanError::Jvm(
                        dotty::jvm::JvmCodegenError::InvalidPrimaryConstructor {
                            issue: dotty::jvm::JvmConstructorIssue::SourceShape,
                            ..
                        }
                    ))
                ),
                "{error:?}"
            );
        }
        for argument in [literal.to_owned(), format!("(value: {ty})")] {
            let source = format!(
                "package example;class Input(seed: {ty}) {{private val current: {ty} = seed;def get(): {ty} = current}};class Maker {{def make(value: {ty}): Input = new Input({argument})}}"
            );
            let error = emit_paired_jvm_tasty_batch(&source, "Input.scala", SOURCE_ID).unwrap_err();
            assert!(
                matches!(
                    error,
                    PairedBatchArtifactError::Plan(PairedPlanError::BatchUnit {
                        phase: "cross-class constructor-call identity proof",
                        ..
                    })
                ),
                "{error:?}"
            );
        }
    }
}

#[test]
fn unary_primitive_new_calls_require_every_source_edge_and_the_original_caller_formal() {
    use dotty::core::{
        TreeId, Typed, Untyped,
        ast::{AstArena, TreeKind},
    };
    use dotty_tasty_pickler::{
        ClassMemberPicklePlan, ClassStatePicklePlan, LimitKind, PickleError, PickleLimits,
        ProjectionLimits, ReferenceError, SourceTypedBindings, ValidationLimits,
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
        fn planned_class_symbols(&self) -> &[dotty::core::SymbolId] {
            self.0.planned_class_symbols()
        }
    }
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(SOURCE,"PrimitiveConstructors.scala",SOURCE_ID,|paired| {
        let raw=paired.classes[5].tasty_plan.plan();
        let before=raw.store.checkpoint();
        for (i,input_class) in paired.classes[..5].iter().enumerate() {
            let ClassMemberPicklePlan::Method {source_tree,symbol}=raw.members[i] else {panic!()};
            let TreeKind::DefDef(method)=&raw.source_ast.get(source_tree).kind else {panic!()};
            let rhs=method.rhs.unwrap();
            let TreeKind::Apply(apply)=&raw.source_ast.get(rhs).kind else {panic!()};
            let TreeKind::Select(select)=&raw.source_ast.get(apply.function).kind else {panic!()};
            let TreeKind::New(new)=&raw.source_ast.get(select.qualifier).kind else {panic!()};
            for removed in [rhs,apply.function,select.qualifier,new.tpt,apply.args[0]] {
                let bindings=Missing(raw.typed_bindings,removed);
                let candidate=ClassStatePicklePlan {typed_bindings:&bindings,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
                let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
                assert!(if removed==rhs { matches!(error,PickleError::MissingBody {method} if method==symbol) }
                    else { matches!(error,PickleError::BodyBinding {tree,actual:None,..} if tree==removed) },"{i}: {error:?}");
            }
            let mut typed=AstArena::new();
            for (_,tree) in raw.typed_ast.iter() {typed.alloc(tree.clone());}
            let typed_argument=raw.typed_bindings.typed_at(SOURCE_ID,apply.args[0]).unwrap();
            let ClassMemberPicklePlan::Field(field)=input_class.tasty_plan.plan().members[0] else {panic!()};
            // Same primitive type and NoPrefix, but a constructor-owned binder
            // cannot impersonate the factory method's original formal.
            typed.get_mut(typed_argument).ty=raw.typed_ast.get(field.typed_initializer).ty;
            let candidate=ClassStatePicklePlan {typed_ast:&typed,source:raw.source.clone(),constructor:raw.constructor.clone(),..*raw};
            let error=candidate.validate().and_then(|p|p.validate_method_bodies()).unwrap_err();
            assert!(matches!(error,PickleError::Reference {reason:ReferenceError::Owner,..}),"{i}: {error:?}");
        }
        assert_eq!(raw.validate_with_limits(ValidationLimits {max_items:0,..Default::default()}).err().unwrap(),PickleError::LimitExceeded {kind:LimitKind::Items,limit:0});
        assert_eq!(paired.classes[5].tasty_plan.pickle_with_limits(PickleLimits {projection:ProjectionLimits {max_items:0,..Default::default()},..Default::default()}).unwrap_err(),PickleError::LimitExceeded {kind:LimitKind::Items,limit:0});
        assert_eq!(before,raw.store.checkpoint());
    }).unwrap();
}

#[test]
fn unary_primitive_artifact_checker_rejects_wrong_loads_and_methodref_descriptors() {
    use dotty_classfile::{attribute::Attribute, class_file::ClassFile, reader::Reader};
    use dotty_jvm_tasty_contract::{
        JvmTastyBatchArtifacts, JvmTastyClassFileArtifact, JvmTastyContractError,
        JvmTastySidecarArtifact, validate_jvm_tasty_batch, validate_jvm_tasty_batch_artifacts,
    };
    let output = fixture();
    let original = JvmTastyBatchArtifacts {
        classfiles: output
            .classes()
            .iter()
            .map(|p| JvmTastyClassFileArtifact {
                classfile_path: p.classfile_path().into(),
                classfile_bytes: p.classfile_bytes().to_vec(),
            })
            .collect(),
        sidecars: output
            .classes()
            .iter()
            .map(|p| JvmTastySidecarArtifact {
                tasty_path: p.tasty_path().into(),
                tasty_bytes: p.tasty_bytes().to_vec(),
            })
            .collect(),
    };
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
        SOURCE,
        "PrimitiveConstructors.scala",
        SOURCE_ID,
        |paired| {
            let plans = paired
                .classes
                .iter()
                .map(|c| c.tasty_plan)
                .collect::<Vec<_>>();
            let checked = validate_jvm_tasty_batch(paired.jvm_unit, &plans).unwrap();
            validate_jvm_tasty_batch_artifacts(&checked, original.clone()).unwrap();
            let factory_bytes = &original.classfiles[5].classfile_bytes;
            let class = ClassFile::decode(&mut Reader::new(factory_bytes)).unwrap();
            for (suffix, descriptor, wrong_descriptor, wrong_load) in [
                ("I", b'I', b'Z', 0x23),
                ("B", b'Z', b'I', 0x23),
                ("L", b'J', b'D', 0x27),
                ("F", b'F', b'I', 0x1b),
                ("D", b'D', b'J', 0x1f),
            ] {
                let name = format!("make{suffix}");
                let method = class
                    .methods
                    .iter()
                    .find(|m| class.constant_pool.utf8(m.name_index).unwrap() == name)
                    .unwrap();
                let [Attribute::Code(code)] = method.attributes.as_slice() else {
                    panic!()
                };
                let load_offset = code.code.as_ptr() as usize - factory_bytes.as_ptr() as usize + 4;
                let utf8 = [1, 0, 4, b'(', descriptor, b')', b'V'];
                let offsets = factory_bytes
                    .windows(utf8.len())
                    .enumerate()
                    .filter_map(|(i, bytes)| (bytes == utf8).then_some(i + 4))
                    .collect::<Vec<_>>();
                assert_eq!(offsets.len(), 1);
                for (offset, value) in [(load_offset, wrong_load), (offsets[0], wrong_descriptor)] {
                    let mut forged = original.clone();
                    forged.classfiles[5].classfile_bytes[offset] = value;
                    let error = validate_jvm_tasty_batch_artifacts(&checked, forged).unwrap_err();
                    assert!(
                        matches!(
                            error,
                            JvmTastyContractError::BatchArtifact {
                                phase: "cross-class invocation",
                                ..
                            }
                        ),
                        "{suffix}: {error:?}"
                    );
                }
            }
        },
    )
    .unwrap();
}

#[test]
fn pinned_scala_consumes_original_and_rebuilt_unary_primitive_constructor_artifacts() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    for (label, single_inputs) in [("batch", false), ("single-inputs", true)] {
        let directory = write_fixture(label);
        if single_inputs {
            // Each input class is compiled through the public single-class path.
            // The already checked factory consumes those independent binary units.
            for declaration in SOURCE.split("class ").skip(1).take(5) {
                let source = format!("package example\nclass {declaration}");
                let pair =
                    emit_paired_jvm_tasty_class(&source, "PrimitiveConstructors.scala", SOURCE_ID)
                        .unwrap();
                std::fs::write(
                    directory.join(pair.classfile_path()),
                    pair.classfile_bytes(),
                )
                .unwrap();
                std::fs::write(directory.join(pair.tasty_path()), pair.tasty_bytes()).unwrap();
            }
        }
        let run = std::process::Command::new("python3")
            .arg(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/jvm_tasty_unary_primitive_constructors/run.py"
            ))
            .arg(&directory)
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&run.stdout),
            String::from_utf8_lossy(&run.stderr)
        );
        println!("{label}: {}", String::from_utf8_lossy(&run.stdout));
        std::fs::remove_dir_all(directory).unwrap();
    }
}
