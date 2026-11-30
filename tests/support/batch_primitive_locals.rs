use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::{emit_paired_jvm_tasty_batch, emit_paired_jvm_tasty_class};

const SOURCE_ID: SourceId = SourceId::from_index(2497);

#[test]
fn ordinary_primitive_locals_emit_through_the_public_batch_api() {
    for ty in ["Int", "Boolean", "Long", "Float", "Double"] {
        for body in [
            format!("{{val result: {ty} = x;result}}"),
            format!("{{val first: {ty} = x;var result: {ty} = first;result = x;result}}"),
        ] {
            let source = format!("package example;class Local {{def run(x: {ty}): {ty} = {body}}}");
            emit_paired_jvm_tasty_class(&source, "Local.scala", SOURCE_ID).unwrap();
            let result = emit_paired_jvm_tasty_batch(
                &format!("{source};class Control {{def ready(): Int = 0}}"),
                "Local.scala",
                SOURCE_ID,
            );
            assert_eq!(result.unwrap().classes().len(), 2);
        }
    }
}

#[test]
fn primitive_single_declaration_blocks_do_not_require_reference_factory_receipts() {
    for (ty, literal) in [
        ("Int", "7"),
        ("Boolean", "true"),
        ("Long", "9000000000L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
    ] {
        for kind in ["val", "var"] {
            for annotation in [format!(": {ty}"), String::new()] {
                for result in [ty, "Unit"] {
                    let source = format!(
                        "package example;class Local {{def run(): {result} = {{{kind} value{annotation} = {literal};value}}}};class Control {{def ready(): Int = 0}}"
                    );
                    emit_paired_jvm_tasty_batch(&source, "Local.scala", SOURCE_ID)
                        .unwrap_or_else(|error| panic!("{source}: {error:?}"));
                }
            }
        }
    }
}

#[test]
fn primitive_blocks_still_reject_unsupported_sibling_initializers() {
    let source = "package example;class Other {def get(): Long = 1L};class Local {def run(other: Other): Long = {val value: Long = other.get();value}}";
    let error = emit_paired_jvm_tasty_batch(source, "Local.scala", SOURCE_ID).unwrap_err();
    assert!(
        format!("{error:?}").contains("TastyPlan(Unsupported { feature: BodyExpression,"),
        "{error:?}"
    );
}

#[test]
fn batch_locals_retain_exact_typer_declarations_symbols_scopes_and_mutability() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    for ty in ["Int", "Boolean", "Long", "Float", "Double"] {
        let source = format!(
            "package example;class Local {{def run(x: {ty}): {ty} = {{val first = x;var result = first;result = x;result}}}};class Control {{def run(x: {ty}): {ty} = {{val first = x;first}}}}"
        );
        with_paired_jvm_tasty_batch_plan(&source, "Local.scala", SOURCE_ID, |batch| {
            for (class, paired) in batch.jvm_unit.classes.iter().zip(batch.classes) {
                let method = &class.methods[0];
                let tasty = paired.tasty_plan.plan();
                let bindings = tasty
                    .typed_bindings
                    .local_value_bindings(SOURCE_ID, method.method);
                assert_eq!(bindings.len(), method.locals.len());
                for (binding, local) in bindings.iter().zip(&method.locals) {
                    assert_eq!(binding.symbol, local.symbol);
                    assert_eq!(binding.typed_declaration, local.declaration);
                    assert_eq!(
                        tasty
                            .typed_bindings
                            .typed_at(SOURCE_ID, binding.source_tree),
                        Some(local.declaration)
                    );
                    assert_eq!(
                        tasty.store.symbols.get(local.symbol).owner,
                        Some(method.method)
                    );
                    assert!(
                        tasty
                            .store
                            .scopes
                            .get(binding.scope)
                            .entered_symbols()
                            .any(|symbol| symbol == binding.symbol)
                    );
                    assert_eq!(
                        local.mutable,
                        tasty
                            .store
                            .symbols
                            .get(local.symbol)
                            .flags
                            .contains(dotty::core::SymbolFlags::MUTABLE)
                    );
                }
                assert!(!method.locals[0].mutable);
                if method.locals.len() == 2 {
                    assert!(method.locals[1].mutable);
                }
            }
            assert_ne!(
                batch.jvm_unit.classes[0].methods[0].locals[0].symbol,
                batch.jvm_unit.classes[1].methods[0].locals[0].symbol
            );
        })
        .unwrap();
    }
}

#[test]
fn ordinary_batch_locals_compose_with_the_existing_primitive_body_subset() {
    for (ty, literal) in [
        ("Int", "7"),
        ("Boolean", "true"),
        ("Long", "9000000000L"),
        ("Float", "-0.0f"),
        ("Double", "4.9e-324"),
    ] {
        let bodies = [
            format!("{{val result: {ty} = {literal};result}}"),
            format!("{{var result: {ty} = {literal};result}}"),
            "{val result = x;result}".into(),
            "{var result = x;result = seed;result}".into(),
            format!("{{var result: {ty} = x;result = seed;result}}"),
            format!("{{val result: {ty} = seed;result}}"),
            format!("{{val result: {ty} = this.seed;result}}"),
            format!("{{val first: {ty} = x;var second: {ty} = first;second = seed;second}}"),
            format!("{{val x: {ty} = seed;x}}"),
            format!("{{val seed: {ty} = x;seed}}"),
            format!("{{val first: {ty} = x;{{var second: {ty} = first;second = seed;second}}}}"),
            format!(
                "{{var result: {ty} = x;var running: Boolean = flag;while running do {{result = seed;running = false}};result}}"
            ),
            format!(
                "key match {{case 0 => {{val result: {ty} = x;result}};case _ => {{val result: {ty} = seed;result}}}}"
            ),
            format!("{{val result: {ty} = x;return result}}"),
            format!("{{var result: {ty} = x;if flag then return result;result = seed;result}}"),
            format!(
                "{{val first: {ty} = x;var second: {ty} = this.id(first);second = this.id(seed);second}}"
            ),
            format!("{{val result: {ty} = x;this.current = result;this.current}}"),
            format!("{{var result: {ty} = if flag then x else seed;result}}"),
        ];
        let prefix = format!(
            "package example;class Local {{private val seed: {ty} = {literal};private var current: {ty} = {literal};def id(x: {ty}): {ty} = x;def sink(x: {ty}): Unit = ();"
        );
        for body in bodies {
            let source = format!(
                "{prefix}def run(x: {ty},flag: Boolean,key: Int): {ty} = {body}}};class Control {{def ready(): Int = 0}}"
            );
            emit_paired_jvm_tasty_batch(&source, "Local.scala", SOURCE_ID)
                .unwrap_or_else(|error| panic!("{source}: {error:?}"));
        }
        for body in [
            format!("{{val result: {ty} = x;this.sink(result)}}"),
            format!("{{val result: {ty} = x;result}}"),
        ] {
            emit_paired_jvm_tasty_batch(
                &format!("{prefix}def run(x: {ty}): Unit = {body}}};class Control {{}}"),
                "Local.scala",
                SOURCE_ID,
            )
            .unwrap();
        }
        if ty != "Int" {
            let body = format!(
                "if flag then {{val result: {ty} = x;result}} else {{val result: {ty} = seed;result}}"
            );
            emit_paired_jvm_tasty_batch(
                &format!(
                    "{prefix}def run(x: {ty},flag: Boolean): {ty} = {body}}};class Control {{}}"
                ),
                "Local.scala",
                SOURCE_ID,
            )
            .unwrap();
        }
    }
}

#[test]
fn primitive_local_registration_preserves_unsupported_reference_and_constructor_boundaries() {
    use dotty::jvm_tasty_artifacts::PairedBatchArtifactError;
    use dotty::jvm_tasty_plan::PairedPlanError;
    for (i, source) in [
        "package example;class Box(seed: Long) {};class Maker {def make(x: Long): Box = {val saved: Long = x;new Box(saved)}}",
        "package example;class Box {};class Maker {def identity(x: Box): Box = {val saved: Box = x;saved}}",
        "package example;class Box {};class Maker {def identity(x: Box): Box = {var saved: Box = x;saved}}",
    ].into_iter().enumerate() {
        let error = emit_paired_jvm_tasty_batch(source, "Local.scala", SOURCE_ID).unwrap_err();
        if i == 0 { assert!(matches!(error, PairedBatchArtifactError::Plan(PairedPlanError::BatchUnit {phase: "cross-class constructor-call identity proof", ..})), "{error:?}"); } else { assert!(matches!(error, PairedBatchArtifactError::Plan(PairedPlanError::BatchClass {class_index: 1, phase: "JVM/TASTy cross-contract validation", ..})), "{error:?}"); }
    }
}

#[test]
fn malformed_jvm_local_evidence_is_rejected_without_changing_the_original_plan() {
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    use dotty_jvm_tasty_contract::{JvmTastyContractError, validate_jvm_tasty_class};
    let source = "package example;class Local {def run(x: Long): Long = {val first: Long = x;var second: Long = first;second = x;second}};class Other {def run(x: Long): Long = {val first: Long = x;first}}";
    with_paired_jvm_tasty_batch_plan(source, "Local.scala", SOURCE_ID, |batch| {
        let original = batch.jvm_unit.classes.clone();
        for mutation in 0..6 {
            let mut classes = original.clone();
            let foreign = classes[1].methods[0].locals[0];
            let method = &mut classes[0].methods[0];
            match mutation {
                0 => method.locals.clear(),
                1 => method.locals[0].mutable = true,
                2 => method.locals[1].symbol = foreign.symbol,
                3 => method.locals[1].declaration = foreign.declaration,
                4 => method.locals.swap(0, 1),
                5 => method.locals.push(method.locals[0]),
                _ => unreachable!(),
            }
            let unit = dotty::jvm::JvmCompilationUnit {
                store: batch.jvm_unit.store,
                typed_ast: batch.jvm_unit.typed_ast,
                classes,
            };
            let error = validate_jvm_tasty_class(&unit, batch.classes[0].tasty_plan)
                .err()
                .unwrap();
            assert!(
                matches!(
                    error,
                    JvmTastyContractError::JvmPlan(_)
                        | JvmTastyContractError::LocalBindingMismatch { .. }
                ),
                "{mutation}: {error:?}"
            );
            assert_eq!(batch.jvm_unit.classes, original);
            validate_jvm_tasty_class(batch.jvm_unit, batch.classes[0].tasty_plan).unwrap();
        }
    })
    .unwrap();
}

const SOURCE: &str = include_str!("../fixtures/jvm_tasty_batch_primitive_locals/BatchLocals.scala");

fn fixture() -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    emit_paired_jvm_tasty_batch(SOURCE, "BatchLocals.scala", SOURCE_ID).unwrap()
}

#[test]
fn primitive_local_fixture_composes_with_all_five_existing_unary_factories() {
    let output = fixture();
    assert_eq!(
        output
            .classes()
            .iter()
            .map(|c| c.classfile_path())
            .collect::<Vec<_>>(),
        [
            "example/LocalI.class",
            "example/LocalB.class",
            "example/LocalL.class",
            "example/LocalF.class",
            "example/LocalD.class",
            "example/Factory.class",
            "example/Mixed.class"
        ]
    );
    let references = include_str!(
        "../fixtures/jvm_tasty_reference_local_constructor_flows/CounterOwnerFactory.scala"
    );
    let source = format!(
        "{references}\n\nclass Primitive {{def run(x: Double): Double = {{var result: Double = x;result = x;result}}}}\n"
    );
    let mixed = emit_paired_jvm_tasty_batch(&source, "Mixed.scala", SOURCE_ID).unwrap();
    assert_eq!(mixed.classes().len(), 4);
    assert_eq!(
        mixed.classes()[3].classfile_path(),
        "example/Primitive.class"
    );
}

#[test]
fn batch_local_bytecode_preserves_descriptors_slots_instructions_and_loop_frames() {
    use dotty_classfile::{attribute::Attribute, class_file::ClassFile, reader::Reader};
    let output = fixture();
    for (i, (descriptor, expected, slots, tag)) in [
        ("I", [0x1b, 0x3d, 0x1c, 0xac], 6, 1),
        ("Z", [0x1b, 0x3d, 0x1c, 0xac], 6, 1),
        ("J", [0x1f, 0x42, 0x21, 0xad], 9, 4),
        ("F", [0x23, 0x45, 0x24, 0xae], 6, 2),
        ("D", [0x27, 0x4a, 0x29, 0xaf], 9, 3),
    ]
    .into_iter()
    .enumerate()
    {
        let file =
            ClassFile::decode(&mut Reader::new(output.classes()[i].classfile_bytes())).unwrap();
        let method = file
            .methods
            .iter()
            .find(|m| file.constant_pool.utf8(m.name_index) == Ok("value"))
            .unwrap();
        assert_eq!(
            file.constant_pool.utf8(method.descriptor_index).unwrap(),
            format!("({descriptor}){descriptor}")
        );
        let [Attribute::Code(code)] = method.attributes.as_slice() else {
            panic!()
        };
        assert_eq!(code.code, expected);
        assert_eq!(code.max_locals, if slots == 9 { 5 } else { 3 });
        assert_eq!(code.max_stack, if slots == 9 { 2 } else { 1 });
        let method = file
            .methods
            .iter()
            .find(|m| file.constant_pool.utf8(m.name_index) == Ok("run"))
            .unwrap();
        assert_eq!(
            file.constant_pool.utf8(method.descriptor_index).unwrap(),
            format!("({descriptor}Z){descriptor}")
        );
        let [Attribute::Code(code)] = method.attributes.as_slice() else {
            panic!()
        };
        assert_eq!(code.max_locals, slots);
        let raw = code
            .attributes
            .iter()
            .find_map(|a| match a {
                Attribute::Other(raw)
                    if file.constant_pool.utf8(raw.name_index) == Ok("StackMapTable") =>
                {
                    Some(raw.bytes)
                }
                _ => None,
            })
            .unwrap();
        let mut r = Reader::new(raw);
        assert_eq!(r.read_u16().unwrap(), 2);
        let mut pcs = vec![];
        let mut previous = -1i32;
        for _ in 0..2 {
            assert_eq!(r.read_u8().unwrap(), 255);
            let pc = previous + i32::from(r.read_u16().unwrap()) + 1;
            previous = pc;
            pcs.push(pc);
            assert_eq!(r.read_u16().unwrap(), 6);
            for expected in [7, tag, 1, tag, tag, 1] {
                assert_eq!(r.read_u8().unwrap(), expected);
                if expected == 7 {
                    r.read_u16().unwrap();
                }
            }
            assert_eq!(r.read_u16().unwrap(), 0);
        }
        assert_eq!(
            pcs,
            if slots == 9 {
                vec![21, 38]
            } else {
                vec![18, 34]
            }
        );
    }
    let file = ClassFile::decode(&mut Reader::new(output.classes()[6].classfile_bytes())).unwrap();
    let method = file
        .methods
        .iter()
        .find(|m| file.constant_pool.utf8(m.name_index) == Ok("run"))
        .unwrap();
    assert_eq!(
        file.constant_pool.utf8(method.descriptor_index).unwrap(),
        "(IZJFD)D"
    );
    let [Attribute::Code(code)] = method.attributes.as_slice() else {
        panic!()
    };
    assert_eq!(code.max_locals, 15);
}

#[test]
fn batch_tasty_local_results_target_their_own_valdefs_and_preserve_mutability() {
    use dotty_tasty::tasty::*;
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
        SOURCE,
        "BatchLocals.scala",
        SOURCE_ID,
        |batch| {
            for class in &batch.classes[..5] {
                let output = class.tasty_plan.pickle().unwrap();
                let file = TastyFile::parse_and_validate_scala_3_9(output.bytes()).unwrap();
                let index = file.ast_address_index().unwrap();
                for (name, mutable) in [("value", false), ("mutable", true), ("shadow", false)] {
                    let method = index
                        .iter()
                        .filter(|n| n.tag == DEFDEF_TAG)
                        .find(|n| {
                            file.render_name(n.decode_defdef_body().unwrap().name)
                                .unwrap()
                                == name
                        })
                        .unwrap()
                        .decode_defdef_body()
                        .unwrap();
                    let RawTree::LengthNode(rhs) = method.rhs.unwrap() else {
                        panic!()
                    };
                    let block = rhs.decode_block().unwrap();
                    let [RawTree::LengthNode(local)] = block.stats.as_slice() else {
                        panic!()
                    };
                    let DefinitionBody::ValDef { tail, .. } =
                        local.decode_definition_body().unwrap()
                    else {
                        panic!()
                    };
                    assert_eq!(
                        tail,
                        if mutable {
                            vec![DefinitionTail::Modifier(MUTABLE_TAG)]
                        } else {
                            vec![]
                        }
                    );
                    let RawTree::Leaf(result) = block.expression else {
                        panic!()
                    };
                    assert_eq!(result.tag, TERMREFDIRECT_TAG);
                    let target = index.get(result.ast_ref().unwrap().address).unwrap();
                    assert_eq!(target.tag, VALDEF_TAG);
                    // Nested decoders have relative offsets. The borrowed payload
                    // must identify these exact declaration bytes, even when other
                    // methods use the same local name and initializer.
                    assert!(std::ptr::eq(target.payload, local.payload));
                }
            }
        },
    )
    .unwrap();
}

#[test]
fn batch_primitive_locals_are_deterministic_and_retain_limits() {
    use dotty_tasty_pickler::{
        LimitKind, PickleError, PickleLimits, ProjectionLimits, ValidationLimits,
    };
    let a = fixture();
    let b = emit_paired_jvm_tasty_batch(SOURCE, "BatchLocals.scala", SourceId::from_index(2498))
        .unwrap();
    for (a, b) in a.classes().iter().zip(b.classes()) {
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
        .replace("Local", "Payload")
        .replace("Factory", "Builder")
        .replace("result", "answer");
    let output = emit_paired_jvm_tasty_batch(&renamed, "Renamed.scala", SOURCE_ID).unwrap();
    assert_eq!(output.classes().len(), 7);
    assert_eq!(
        output.classes()[0].classfile_path(),
        "example/Builder.class"
    );
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
        SOURCE,
        "BatchLocals.scala",
        SOURCE_ID,
        |batch| {
            let checked = batch.classes[0].tasty_plan;
            let plan = checked.plan();
            let before = plan.store.checkpoint();
            assert_eq!(
                plan.validate_with_limits(ValidationLimits {
                    max_items: 0,
                    ..Default::default()
                })
                .err()
                .unwrap(),
                PickleError::LimitExceeded {
                    kind: LimitKind::Items,
                    limit: 0
                }
            );
            assert_eq!(
                checked
                    .pickle_with_limits(PickleLimits {
                        projection: ProjectionLimits {
                            max_items: 0,
                            ..Default::default()
                        },
                        ..Default::default()
                    })
                    .unwrap_err(),
                PickleError::LimitExceeded {
                    kind: LimitKind::Items,
                    limit: 0
                }
            );
            checked.pickle().unwrap();
            assert_eq!(before, plan.store.checkpoint());
        },
    )
    .unwrap();
}

#[test]
fn forged_batch_local_tasty_bindings_fail_read_only() {
    use dotty::core::{SymbolId, TreeId, Typed, Untyped};
    use dotty_tasty_pickler::{ClassStatePicklePlan, LocalValueBinding, SourceTypedBindings};
    struct Bindings<'a> {
        base: &'a dyn SourceTypedBindings,
        method: SymbolId,
        locals: Vec<LocalValueBinding>,
    }
    impl SourceTypedBindings for Bindings<'_> {
        fn typed_at(&self, source: SourceId, tree: TreeId<Untyped>) -> Option<TreeId<Typed>> {
            self.base.typed_at(source, tree)
        }
        fn planned_class_symbols(&self) -> &[SymbolId] {
            self.base.planned_class_symbols()
        }
        fn planned_method_symbols(&self) -> &[SymbolId] {
            self.base.planned_method_symbols()
        }
        fn local_value_bindings(
            &self,
            source: SourceId,
            method: SymbolId,
        ) -> Vec<LocalValueBinding> {
            if method == self.method {
                self.locals.clone()
            } else {
                self.base.local_value_bindings(source, method)
            }
        }
    }
    let source = "package example;class Local {def run(x: Long): Long = {val first: Long = x;var second: Long = first;second = x;second}};class Other {def run(x: Long): Long = {val first: Long = x;first}}";
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(source, "Local.scala", SOURCE_ID, |batch| {
        let raw = batch.classes[0].tasty_plan.plan();
        let method = batch.jvm_unit.classes[0].methods[0].method;
        let foreign = raw.typed_bindings.local_value_bindings(SOURCE_ID, batch.jvm_unit.classes[1].methods[0].method)[0];
        let before = raw.store.checkpoint();
        for mutation in 0..6 {
            let mut locals = raw.typed_bindings.local_value_bindings(SOURCE_ID, method);
            match mutation {
                0 => locals.clear(),
                1 => locals[0].scope = foreign.scope,
                2 => locals[0].typed_declaration = foreign.typed_declaration,
                3 => locals[0].symbol = foreign.symbol,
                4 => locals[0].source_tree = foreign.source_tree,
                5 => locals.push(locals[0]),
                _ => unreachable!(),
            }
            let bindings = Bindings {base: raw.typed_bindings, method, locals};
            let plan = ClassStatePicklePlan {typed_bindings: &bindings, source: raw.source.clone(), constructor: raw.constructor.clone(), ..*raw};
            let error = plan.validate().and_then(|p| p.validate_method_bodies()).unwrap_err();
            use dotty_tasty_pickler::{PickleError, UnsupportedFeature};
            assert!(match mutation {
                0 | 4 => matches!(error, PickleError::Unsupported {feature: UnsupportedFeature::BodyExpression, symbol: Some(owner)} if owner == method),
                1 => matches!(error, PickleError::ScopeMembers {owner} if owner == method),
                2 => matches!(error, PickleError::BodyBinding {source: SOURCE_ID, ..}),
                3 => matches!(error, PickleError::Owner {symbol, expected: Some(owner), ..} if symbol == foreign.symbol && owner == method),
                5 => matches!(error, PickleError::DuplicateDeclaration {..}),
                _ => unreachable!(),
            }, "{mutation}: {error:?}");
            assert_eq!(raw.store.checkpoint(), before);
        }
        batch.classes[0].tasty_plan.pickle().unwrap();
    }).unwrap();
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let directory =
        std::env::temp_dir().join(format!("dotty-batch-locals-{label}-{}", std::process::id()));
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
fn batch_primitive_locals_execute_with_the_mandatory_jdk_verifier() {
    if !super::jdk_available() {
        return;
    }
    let directory = write_fixture("java");
    let source = directory.join("JavaConsumer.java");
    std::fs::write(
        &source,
        include_str!("../fixtures/jvm_tasty_batch_primitive_locals/JavaConsumer.java"),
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
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "OK 212 checks");
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn pinned_scala_consumes_original_batch_locals_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_batch_primitive_locals/run.py"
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
    assert!(stdout.contains("Original Rust batch primitive locals accepted by pinned Scala 3.9"));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
