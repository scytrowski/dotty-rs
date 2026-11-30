use dotty::core::SourceId;
use dotty::jvm_tasty_artifacts::{emit_paired_jvm_tasty_batch, emit_paired_jvm_tasty_class};

const SOURCE_ID: SourceId = SourceId::from_index(2498);
const TYPES: [(&str, &str); 5] = [
    ("Int", "7"),
    ("Boolean", "true"),
    ("Long", "9000000000L"),
    ("Float", "-0.0f"),
    ("Double", "4.9e-324"),
];

#[test]
fn primitive_binders_emit_through_the_public_batch_api() {
    for (ty, literal) in TYPES {
        for pattern in [
            "value".into(),
            format!("value: {ty}"),
            format!("value @ (_: {ty})"),
            format!("value @ {literal}"),
        ] {
            let fallback = if pattern.ends_with(literal) {
                ";case _ => x"
            } else {
                ""
            };
            let source = format!(
                "package example;class Matcher {{def run(x: {ty}): {ty} = x match {{case {pattern} => value{fallback}}}}}"
            );
            emit_paired_jvm_tasty_class(&source, "Patterns.scala", SOURCE_ID).unwrap();
            let output = emit_paired_jvm_tasty_batch(
                &format!("{source};class Control {{def ready(): Int = 0}}"),
                "Patterns.scala",
                SOURCE_ID,
            )
            .unwrap();
            assert_eq!(output.classes().len(), 2);
        }
    }
}

#[test]
fn primitive_wildcards_already_emit_without_binder_evidence() {
    for (ty, _) in TYPES {
        let source = format!(
            "package example;class Matcher {{def run(x: {ty}): {ty} = x match {{case _: {ty} => x}}}};class Control {{}}"
        );
        assert_eq!(
            emit_paired_jvm_tasty_batch(&source, "Patterns.scala", SOURCE_ID)
                .unwrap()
                .classes()
                .len(),
            2
        );
    }
}

#[test]
fn batch_binders_retain_exact_source_typed_case_scope_and_symbol_identity() {
    use dotty::core::ast::TreeKind;
    use dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan;
    for (ty, _) in TYPES {
        let method = format!(
            "def run(x: {ty}, flag: Boolean): {ty} = x match {{case value: {ty} if flag => {{val saved: {ty} = value;saved}};case value @ (_: {ty}) => value}}"
        );
        let source = format!("package example;class First {{{method}}};class Second {{{method}}}");
        with_paired_jvm_tasty_batch_plan(&source, "Patterns.scala", SOURCE_ID, |batch| {
            let mut symbols = vec![];
            let mut scopes = vec![];
            for (class, paired) in batch.jvm_unit.classes.iter().zip(batch.classes) {
                let method = &class.methods[0];
                let plan = paired.tasty_plan.plan();
                let bindings = plan
                    .typed_bindings
                    .pattern_value_bindings(SOURCE_ID, method.method);
                assert_eq!(bindings.len(), 2);
                assert_eq!(
                    plan.typed_bindings
                        .local_value_bindings(SOURCE_ID, method.method)
                        .len(),
                    1
                );
                assert!(
                    plan.typed_bindings
                        .pattern_value_bindings(SourceId::from_index(2499), method.method)
                        .is_empty()
                );
                assert!(
                    method
                        .locals
                        .windows(2)
                        .all(|w| w[0].declaration.index() < w[1].declaration.index())
                );
                for binding in bindings {
                    let local = method
                        .locals
                        .iter()
                        .find(|l| l.symbol == binding.symbol)
                        .unwrap();
                    assert_eq!(local.declaration, binding.typed_declaration);
                    assert!(!local.mutable);
                    assert_eq!(
                        plan.typed_bindings.typed_at(SOURCE_ID, binding.source_tree),
                        Some(binding.typed_declaration)
                    );
                    let (scope, case) = local.pattern_case().unwrap();
                    assert_eq!(scope, binding.scope);
                    let TreeKind::CaseDef(case) = &plan.typed_ast.get(case).kind else {
                        panic!()
                    };
                    assert_eq!(case.pattern, binding.typed_declaration);
                    let TreeKind::Bind(typed_bind) =
                        &plan.typed_ast.get(binding.typed_declaration).kind
                    else {
                        panic!()
                    };
                    match &plan.source_ast.get(binding.source_tree).kind {
                        TreeKind::Typed(source) => {
                            assert_eq!(
                                plan.typed_bindings.typed_at(SOURCE_ID, source.expr),
                                Some(binding.typed_declaration)
                            );
                            assert!(!plan.source_ast.iter().any(|(source, _)| {
                                plan.typed_bindings.typed_at(SOURCE_ID, source)
                                    == Some(typed_bind.body)
                            }));
                        }
                        TreeKind::Bind(source) => assert_eq!(
                            plan.typed_bindings.typed_at(SOURCE_ID, source.body),
                            Some(typed_bind.body)
                        ),
                        _ => panic!("expected implicit or explicit typed binder"),
                    }
                    let symbol = plan.store.symbols.get(binding.symbol);
                    assert_eq!(symbol.owner, Some(method.method));
                    let scope = plan.store.scopes.get(scope);
                    assert_eq!(scope.owner, Some(method.method));
                    assert_eq!(scope.lookup_all(&symbol.name), &[binding.symbol]);
                    assert!(!symbols.contains(&binding.symbol));
                    assert!(!scopes.contains(&binding.scope));
                    symbols.push(binding.symbol);
                    scopes.push(binding.scope);
                }
            }
            assert_eq!(symbols.len(), 4);
        })
        .unwrap();
    }
}

#[test]
fn batch_binders_compose_with_existing_primitive_value_flow_and_result_types() {
    for (ty, literal) in TYPES {
        let bodies = [
            "x match {case value if flag => value;case _ => x}".into(),
            format!("x match {{case value: {ty} if flag => value;case _ => x}}"),
            format!("x match {{case value @ (_: {ty}) if flag => value;case _ => x}}"),
            format!("x match {{case {literal} => x;case value: {ty} => value}}"),
            format!("x match {{case value: {ty} if flag => value;case value: {ty} => value}}"),
            format!("x match {{case value: {ty} => value match {{case inner: {ty} => inner}}}}"),
            format!("x match {{case value: {ty} => value match {{case value: {ty} => value}}}}"),
            format!("x match {{case value: {ty} => {{val saved: {ty} = value;saved}}}}"),
            format!("x match {{case value: {ty} => {{var saved: {ty} = value;saved = x;saved}}}}"),
            format!("{{val saved: {ty} = x match {{case value: {ty} => value}};saved}}"),
            format!("{{var saved: {ty} = x;saved = x match {{case value: {ty} => value}};saved}}"),
            format!("{{val saved: {ty} = x;saved match {{case value: {ty} => value}}}}"),
            format!("{{var saved: {ty} = x;saved match {{case value: {ty} => value}}}}"),
            format!("x match {{case value: {ty} => return value}}"),
            format!(
                "x match {{case value: {ty} if flag => return value;case value: {ty} => return value}}"
            ),
            format!("x match {{case value: {ty} => (value: {ty})}}"),
            format!("{literal} match {{case value: {ty} => value}}"),
            format!("x match {{case value: {ty} => this.id(value)}}"),
        ];
        let prefix = format!(
            "package example;class Matcher {{def id(x: {ty}): {ty} = x;def sink(x: {ty}): Unit = ();"
        );
        for body in bodies {
            let source = format!(
                "{prefix}def run(x: {ty},flag: Boolean): {ty} = {body}}};class Control {{}}"
            );
            emit_paired_jvm_tasty_batch(&source, "Patterns.scala", SOURCE_ID)
                .unwrap_or_else(|e| panic!("{source}: {e:?}"));
        }
        for result in ["Int", "Boolean", "Long", "Float", "Double", "Unit"] {
            let (parameter, body) = if result == "Unit" {
                (String::new(), "()".to_owned())
            } else {
                (format!(", r: {result}"), "r".to_owned())
            };
            let source = format!(
                "{prefix}def run(x: {ty}{parameter}): {result} = x match {{case value: {ty} => {body}}}}};class Control {{}}"
            );
            emit_paired_jvm_tasty_batch(&source, "Patterns.scala", SOURCE_ID).unwrap();
        }
        for body in ["value", "this.sink(value)"] {
            let source = format!(
                "{prefix}def run(x: {ty}): Unit = x match {{case value: {ty} => {body}}}}};class Control {{}}"
            );
            emit_paired_jvm_tasty_batch(&source, "Patterns.scala", SOURCE_ID).unwrap();
        }
    }
}

#[test]
fn batch_pattern_registration_preserves_existing_rejection_boundaries() {
    use dotty::jvm_tasty_artifacts::PairedBatchArtifactError;
    use dotty::jvm_tasty_plan::PairedPlanError;
    for (ty, _) in TYPES {
        let wrong = if ty == "Long" { "Int" } else { "Long" };
        for (body, phase, reason) in [
            (
                format!("x match {{case value: {ty} if flag => value}}"),
                "JVM/TASTy cross-contract validation",
                "BodyExpression",
            ),
            (
                format!("x match {{case value: {ty} => {{value = x;value}}}}"),
                "method body typing",
                "AssignmentTargetImmutable",
            ),
            (
                format!("{{x match {{case value: {ty} => value}};value}}"),
                "method body typing",
                "TermNameNotFound",
            ),
            (
                format!("x match {{case value: {ty} => value;case _ => x}}"),
                "JVM/TASTy cross-contract validation",
                "BodyExpression",
            ),
            (
                format!("x match {{case value: {wrong} => x}}"),
                "method body typing",
                "TypedPatternTypeMismatch",
            ),
            (
                format!("x match {{case (value: {ty}) => value}}"),
                "JVM/TASTy cross-contract validation",
                "BodyExpression",
            ),
        ] {
            let source = format!(
                "package example;class Matcher {{def run(x: {ty},flag: Boolean): {ty} = {body}}};class Control {{}}"
            );
            let error =
                emit_paired_jvm_tasty_batch(&source, "Patterns.scala", SOURCE_ID).unwrap_err();
            assert!(
                matches!(&error, PairedBatchArtifactError::Plan(PairedPlanError::BatchClass {class_index:0, phase:actual_phase, reason:actual_reason, ..}) if *actual_phase == phase && actual_reason.contains(reason)),
                "{source}: {error:?}"
            );
        }
    }
    for source in [
        "package example;class Matcher {def run(x: Matcher): Matcher = x match {case value => value}};class Control {}",
        "package example;class Box(seed: Long) {};class Matcher {def run(x: Long): Box = x match {case value: Long => new Box(value)}}",
        "package example;class Other {def get(): Long = 1L};class Matcher {def run(x: Long, other: Other): Long = x match {case value: Long => other.get()}}",
    ] {
        let error = emit_paired_jvm_tasty_batch(source, "Patterns.scala", SOURCE_ID).unwrap_err();
        assert!(
            matches!(error, PairedBatchArtifactError::Plan(_)),
            "{error:?}"
        );
    }
    let consumed = std::cell::Cell::new(false);
    let source = "package example;class First {def run(x: Long): Long = x match {case n: Long => n}};class Second {def run(x: Long, flag: Boolean): Long = x match {case n: Long if flag => n}}";
    let error = dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
        source,
        "Patterns.scala",
        SOURCE_ID,
        |_| consumed.set(true),
    )
    .unwrap_err();
    assert!(!consumed.get());
    assert!(
        matches!(
            error,
            PairedPlanError::BatchClass {
                class_index: 1,
                phase: "JVM/TASTy cross-contract validation",
                ..
            }
        ),
        "{error:?}"
    );
}

const EVIDENCE_SOURCE: &str = "package example;class First {def run(x: Long, flag: Boolean): Long = x match {case value: Long if flag => value;case value: Long => value}};class Second {def run(x: Long): Long = x match {case value: Long => value}}";

#[test]
fn forged_jvm_binder_case_scope_and_local_evidence_are_rejected_read_only() {
    use dotty::jvm::{JvmCompilationUnit, JvmLocalBinding};
    use dotty_jvm_tasty_contract::{JvmTastyContractError, validate_jvm_tasty_class};
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
        EVIDENCE_SOURCE,
        "Patterns.scala",
        SOURCE_ID,
        |batch| {
            let original = batch.jvm_unit.classes.clone();
            let before = batch.jvm_unit.store.checkpoint();
            for mutation in 0..7 {
                let mut classes = original.clone();
                let foreign = classes[1].methods[0].locals[0];
                let locals = &mut classes[0].methods[0].locals;
                let first = locals[0];
                let second = locals[1];
                let (scope, case) = first.pattern_case().unwrap();
                let (other_scope, other_case) = second.pattern_case().unwrap();
                match mutation {
                    0 => locals.clear(),
                    1 => {
                        locals[0] = JvmLocalBinding::pattern(
                            first.declaration,
                            first.symbol,
                            other_scope,
                            case,
                        )
                    }
                    2 => {
                        locals[0] = JvmLocalBinding::pattern(
                            first.declaration,
                            first.symbol,
                            scope,
                            other_case,
                        )
                    }
                    3 => locals[0] = foreign,
                    4 => {
                        locals[0] =
                            JvmLocalBinding::ordinary(first.declaration, first.symbol, false)
                    }
                    5 => locals[0].mutable = true,
                    6 => locals.push(first),
                    _ => unreachable!(),
                }
                let unit = JvmCompilationUnit {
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
                assert_eq!(batch.jvm_unit.store.checkpoint(), before);
                validate_jvm_tasty_class(batch.jvm_unit, batch.classes[0].tasty_plan).unwrap();
            }
        },
    )
    .unwrap();
}

#[test]
fn forged_tasty_binder_identity_and_case_scope_are_rejected_read_only() {
    use dotty::core::{SymbolId, TreeId, Typed, Untyped};
    use dotty_tasty_pickler::{
        ClassStatePicklePlan, LocalValueBinding, PickleError, ReferenceError, SourceTypedBindings,
        UnsupportedFeature,
    };
    struct Bindings<'a> {
        base: &'a dyn SourceTypedBindings,
        method: SymbolId,
        patterns: Vec<LocalValueBinding>,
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
            self.base.local_value_bindings(source, method)
        }
        fn pattern_value_bindings(
            &self,
            source: SourceId,
            method: SymbolId,
        ) -> Vec<LocalValueBinding> {
            if source == SOURCE_ID && method == self.method {
                self.patterns.clone()
            } else {
                self.base.pattern_value_bindings(source, method)
            }
        }
    }
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
        EVIDENCE_SOURCE,
        "Patterns.scala",
        SOURCE_ID,
        |batch| {
            let raw = batch.classes[0].tasty_plan.plan();
            let method = batch.jvm_unit.classes[0].methods[0].method;
            let original = raw.typed_bindings.pattern_value_bindings(SOURCE_ID, method);
            let foreign = raw
                .typed_bindings
                .pattern_value_bindings(SOURCE_ID, batch.jvm_unit.classes[1].methods[0].method)[0];
            let before = raw.store.checkpoint();
            for mutation in 0..7 {
                let mut patterns = original.clone();
                match mutation {
                    0 => patterns.clear(),
                    1 => patterns[0].scope = patterns[1].scope,
                    2 => patterns[0].typed_declaration = patterns[1].typed_declaration,
                    3 => patterns[0].symbol = patterns[1].symbol,
                    4 => patterns[0] = foreign,
                    5 => patterns[0].source_tree = patterns[1].source_tree,
                    6 => patterns.push(patterns[0]),
                    _ => unreachable!(),
                }
                let bindings = Bindings {
                    base: raw.typed_bindings,
                    method,
                    patterns,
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
                    match mutation {
                        0 | 4 => matches!(
                            error,
                            PickleError::Unsupported {
                                feature: UnsupportedFeature::BodyExpression,
                                ..
                            }
                        ),
                        1..=2 => matches!(
                            error,
                            PickleError::Reference {
                                reason: ReferenceError::Owner,
                                ..
                            }
                        ),
                        3 | 5 | 6 => matches!(error, PickleError::DuplicateDeclaration { .. }),
                        _ => unreachable!(),
                    },
                    "{mutation}: {error:?}"
                );
                assert_eq!(raw.store.checkpoint(), before);
                batch.classes[0].tasty_plan.pickle().unwrap();
            }
        },
    )
    .unwrap();
}

#[test]
fn binder_bytecode_keeps_exact_primitive_descriptors_slots_and_guard_join_frames() {
    use dotty_classfile::{attribute::Attribute, class_file::ClassFile, reader::Reader};
    fn types(r: &mut Reader<'_>) -> Vec<u8> {
        let n = r.read_u16().unwrap();
        (0..n)
            .map(|_| {
                let t = r.read_u8().unwrap();
                if t == 7 || t == 8 {
                    r.read_u16().unwrap();
                }
                t
            })
            .collect()
    }
    for ((ty, _), descriptor) in TYPES.into_iter().zip(["I", "Z", "J", "F", "D"]) {
        let source = format!(
            "package example;class Matcher {{def run(x: {ty},flag: Boolean): {ty} = x match {{case value: {ty} if flag => value;case value: {ty} => value}}}};class Control {{}}"
        );
        let output = emit_paired_jvm_tasty_batch(&source, "Patterns.scala", SOURCE_ID).unwrap();
        let file =
            ClassFile::decode(&mut Reader::new(output.classes()[0].classfile_bytes())).unwrap();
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
        let wide = ty == "Long" || ty == "Double";
        assert_eq!(code.max_locals, if wide { 10 } else { 6 });
        assert_eq!(code.max_stack, if wide { 2 } else { 1 });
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
        let n = r.read_u16().unwrap();
        let mut frames = vec![];
        let mut previous = -1i32;
        for _ in 0..n {
            assert_eq!(r.read_u8().unwrap(), 255);
            let pc = previous + i32::from(r.read_u16().unwrap()) + 1;
            previous = pc;
            frames.push((pc, types(&mut r), types(&mut r)));
        }
        assert!(r.is_at_end());
        let (expected, tag): (&[u8], u8) = match ty {
            "Int" | "Boolean" => (
                &[
                    0x1b, 0x36, 5, 0x15, 5, 0x3e, 0x1c, 0x99, 0, 7, 0x1d, 0xa7, 0, 9, 0x15, 5,
                    0x36, 4, 0x15, 4, 0xac,
                ],
                1,
            ),
            "Long" => (
                &[
                    0x1f, 0x37, 8, 0x16, 8, 0x37, 4, 0x1d, 0x99, 0, 8, 0x16, 4, 0xa7, 0, 9, 0x16,
                    8, 0x37, 6, 0x16, 6, 0xad,
                ],
                4,
            ),
            "Float" => (
                &[
                    0x23, 0x38, 5, 0x17, 5, 0x46, 0x1c, 0x99, 0, 7, 0x25, 0xa7, 0, 9, 0x17, 5,
                    0x38, 4, 0x17, 4, 0xae,
                ],
                2,
            ),
            "Double" => (
                &[
                    0x27, 0x39, 8, 0x18, 8, 0x39, 4, 0x1d, 0x99, 0, 8, 0x18, 4, 0xa7, 0, 9, 0x18,
                    8, 0x39, 6, 0x18, 6, 0xaf,
                ],
                3,
            ),
            _ => unreachable!(),
        };
        assert_eq!(code.code, expected);
        let locals = if wide {
            vec![7, tag, 1, tag, 0, 0, tag]
        } else {
            vec![7, tag, 1, tag, 0, tag]
        };
        assert_eq!(
            frames,
            [
                (if wide { 16 } else { 14 }, locals.clone(), vec![]),
                (if wide { 22 } else { 20 }, locals, vec![tag])
            ]
        );
    }
}

#[test]
fn batch_pattern_output_is_deterministic_and_preserves_validation_limits() {
    use dotty_tasty_pickler::{
        LimitKind, PickleError, PickleLimits, ProjectionLimits, ValidationLimits,
    };
    let a = emit_paired_jvm_tasty_batch(EVIDENCE_SOURCE, "Patterns.scala", SOURCE_ID).unwrap();
    let b = emit_paired_jvm_tasty_batch(
        EVIDENCE_SOURCE,
        "Patterns.scala",
        SourceId::from_index(2499),
    )
    .unwrap();
    for (a, b) in a.classes().iter().zip(b.classes()) {
        assert_eq!(a.classfile_bytes(), b.classfile_bytes());
        assert_eq!(a.tasty_bytes(), b.tasty_bytes());
    }
    let (first, second) = EVIDENCE_SOURCE.split_once(";class Second").unwrap();
    let reordered = format!(
        "package example;class Second{second};{}",
        first.strip_prefix("package example;").unwrap()
    )
    .replace("value", "bound")
    .replace("First", "WorkerA")
    .replace("Second", "WorkerB");
    let renamed = emit_paired_jvm_tasty_batch(&reordered, "Renamed.scala", SOURCE_ID).unwrap();
    assert_eq!(
        renamed.classes()[0].classfile_path(),
        "example/WorkerB.class"
    );
    assert_eq!(
        renamed.classes()[1].classfile_path(),
        "example/WorkerA.class"
    );
    dotty::jvm_tasty_plan::with_paired_jvm_tasty_batch_plan(
        EVIDENCE_SOURCE,
        "Patterns.scala",
        SOURCE_ID,
        |batch| {
            let checked = batch.classes[0].tasty_plan;
            let raw = checked.plan();
            let before = raw.store.checkpoint();
            assert_eq!(
                raw.validate_with_limits(ValidationLimits {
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
            assert_eq!(raw.store.checkpoint(), before);
        },
    )
    .unwrap();
}

fn fixture_source() -> String {
    let mut source = "package example\n".to_owned();
    for class in [
        include_str!("../fixtures/jvm_tasty_typed_primitive_patterns/TypedPrimitivePatterns.scala"),
        include_str!("../fixtures/jvm_tasty_long_selector_matches/LongSelectorMatches.scala"),
        include_str!(
            "../fixtures/jvm_tasty_floating_selector_matches/FloatingSelectorMatches.scala"
        ),
    ] {
        source.push_str(class.strip_prefix("package example\n").unwrap());
        source.push('\n');
    }
    source
}

fn fixture() -> dotty::jvm_tasty_artifacts::PairedJvmTastyBatchArtifacts {
    emit_paired_jvm_tasty_batch(&fixture_source(), "BatchPatterns.scala", SOURCE_ID).unwrap()
}

#[test]
fn three_existing_fixtures_emit_complete_batch_tasty_patterns_and_class_methods() {
    use dotty_classfile::{class_file::ClassFile, reader::Reader};
    use dotty_tasty::tasty::*;
    let output = fixture();
    assert_eq!(output.classes().len(), 3);
    for (pair, (name, methods, matches, binds, typed, returns)) in output.classes().iter().zip([
        ("TypedPrimitivePatterns", 45, 47, 37, 58, 4),
        ("LongSelectorMatches", 51, 55, 38, 25, 15),
        ("FloatingSelectorMatches", 103, 111, 76, 44, 30),
    ]) {
        assert_eq!(pair.classfile_path(), format!("example/{name}.class"));
        let file = ClassFile::decode(&mut Reader::new(pair.classfile_bytes())).unwrap();
        assert_eq!(file.version.major, 65);
        assert_eq!(file.methods.len(), methods + 1);
        let tasty = TastyFile::parse_and_validate_scala_3_9(pair.tasty_bytes()).unwrap();
        assert_eq!(
            (
                tasty.header().major_version,
                tasty.header().minor_version,
                tasty.header().experimental_version
            ),
            (28, 9, 0)
        );
        let index = tasty.ast_address_index().unwrap();
        for (tag, count) in [
            (MATCH_TAG, matches),
            (BIND_TAG, binds),
            (TYPED_TAG, typed),
            (RETURN_TAG, returns),
        ] {
            assert_eq!(
                index.iter().filter(|n| n.tag == tag).count(),
                count,
                "{name} tag {tag}"
            );
        }
    }
}

fn write_fixture(label: &str) -> std::path::PathBuf {
    let directory = std::env::temp_dir().join(format!(
        "dotty-batch-patterns-{label}-{}",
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
fn batch_binder_selectors_guards_effects_and_values_execute_on_jdk21() {
    if !super::jdk_available() {
        return;
    }
    let directory = write_fixture("java");
    for (fixture, checks) in [
        ("typed_primitive_patterns", 576),
        ("long_selector_matches", 1122),
        ("floating_selector_matches", 3502),
    ] {
        let consumer = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "tests/fixtures/jvm_tasty_{fixture}/JavaConsumer.java"
        ));
        let out = directory.join(fixture);
        std::fs::create_dir(&out).unwrap();
        let compile = std::process::Command::new("javac")
            .args(["--release", "21", "-cp"])
            .arg(&directory)
            .arg("-d")
            .arg(&out)
            .arg(consumer)
            .output()
            .unwrap();
        assert!(
            compile.status.success(),
            "{fixture}: {}",
            String::from_utf8_lossy(&compile.stderr)
        );
        let cp = std::env::join_paths([&out, &directory]).unwrap();
        let run = std::process::Command::new("java")
            .args(["-Xverify:all", "-ea", "-cp"])
            .arg(cp)
            .arg("JavaConsumer")
            .output()
            .unwrap();
        assert!(
            run.status.success(),
            "{fixture}: {}",
            String::from_utf8_lossy(&run.stderr)
        );
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            format!("OK {checks} checks")
        );
    }
    std::fs::remove_dir_all(directory).unwrap();
}

#[test]
fn pinned_scala_consumes_public_batch_patterns_and_isolated_from_tasty_output() {
    if std::env::var("DOTTY_REQUIRE_SCALA_TASTY_CONSUMER").as_deref() != Ok("1") {
        return;
    }
    let directory = write_fixture("scala");
    let run = std::process::Command::new("python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/jvm_tasty_batch_primitive_patterns/run.py"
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
    assert!(stdout.contains("Original Rust batch primitive patterns accepted by pinned Scala 3.9"));
    println!("{stdout}");
    std::fs::remove_dir_all(directory).unwrap();
}
