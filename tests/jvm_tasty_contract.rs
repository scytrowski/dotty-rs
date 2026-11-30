use dotty::jvm_tasty_plan::{PairedPlanError, with_paired_jvm_tasty_batch_plan};
use dotty_classfile::access_flags::{ACC_FINAL, ACC_PRIVATE};
use dotty_classfile::attribute::Attribute;
use dotty_classfile::classfile::{
    ClassFile, ClassFileBuilder, ClassFileVersion, Reader, TastyLinkId,
};
use dotty_classfile::constant_pool::{ConstantPool, ConstantPoolEntry, ConstantPoolIndex};
use dotty_core::ast::TreeKind;
use dotty_core::{Definitions, Packages, SemanticStore, SourceId, SourceText, SymbolKind};
use dotty_jvm::emit_class_with_tasty_link;
use dotty_jvm::{
    JvmClassInitializationPlan, JvmClassPlan, JvmCompilationUnit, JvmFieldPlan,
    JvmFieldSourceVisibility, JvmMethodPlan, JvmPrimaryConstructorPlan,
};
use dotty_jvm_tasty_contract::{
    JvmTastyBatchArtifacts, JvmTastyClassFileArtifact, JvmTastyContractError,
    JvmTastySidecarArtifact, validate_classfile_tasty_link, validate_jvm_tasty_batch,
    validate_jvm_tasty_batch_artifacts, validate_jvm_tasty_class,
};
use dotty_lexer::ContextualScanner;
use dotty_namer::{NamingOutcome, SourceParseStatus, name_compilation_unit_with_diagnostics};
use dotty_parser::parse_compilation_unit;
use dotty_tasty::tasty::TastyFile;
use dotty_tasty_pickler::{
    ClassFieldPicklePlan, ClassMemberPicklePlan, ClassStatePicklePlan, PrimaryConstructorInputPlan,
    SourceMetadata,
};
use dotty_typer::SourceTyper;

const COUNTER: &str = "package example\n\nclass Counter(start: Int):\n  private var current: Int = start\n\n  def get(): Int = current\n  def set(value: Int): Unit = current = value\n";
const COUNTER_GAUGE: &str = include_str!("fixtures/jvm_tasty_multiclass/CounterGauge.scala");
const COUNTER_READER: &str = include_str!("fixtures/jvm_tasty_cross_class/Reader.scala");
const COUNTER_FACTORY: &str =
    include_str!("fixtures/jvm_tasty_cross_class_factories/CounterFactory.scala");
const COUNTER_OWNER: &str =
    include_str!("fixtures/jvm_tasty_object_composition/CounterOwner.scala");
const THREE_CLASSES: &str = "package example\n\nclass Counter(start: Int):\n  private var current: Int = start\n  def get(): Int = current\n  def set(value: Int): Unit = current = value\n\nclass Gauge(start: Int):\n  private var reading: Int = start\n  def get(): Int = reading\n  def set(value: Int): Unit = reading = value\n\nclass Thermometer(start: Int):\n  private var temperature: Int = start\n  def get(): Int = temperature\n  def set(value: Int): Unit = temperature = value\n";
const SAME_BATCH_REFERENCE_FIELD: &str = "package example\nclass Counter(start: Int):\n  private var current: Int = start\n  def get(): Int = current\nclass CounterOwner(seed: Int):\n  private val inner: Counter = new Counter(seed)\n  def constant(): Int = 0\n";
const SAME_BATCH_REFERENCE_ALIAS: &str =
    include_str!("fixtures/jvm_tasty_constructor_injection/CounterOwner.scala");
const REFERENCE_CONSTRUCTOR_BATCH: &str =
    include_str!("fixtures/jvm_tasty_reference_constructor_calls/CounterOwnerFactory.scala");
const NESTED_CONSTRUCTOR_BATCH: &str =
    include_str!("fixtures/jvm_tasty_nested_constructor_calls/NestedConstructorCalls.scala");

const IMMUTABLE_REFERENCE_LOCAL_PAIR_BATCH: &str =
    include_str!("fixtures/jvm_tasty_immutable_reference_local_pair/PairFactory.scala");
const TWO_IMMUTABLE_REFERENCE_LOCALS_BATCH: &str =
    include_str!("fixtures/jvm_tasty_two_immutable_reference_locals/TwoLocals.scala");

#[test]
fn two_immutable_reference_locals_reach_paired_tasty_output() {
    let mut callback_reached = false;
    with_paired_jvm_tasty_batch_plan(
        TWO_IMMUTABLE_REFERENCE_LOCALS_BATCH,
        "TwoLocals.scala",
        SourceId::from_index(21221),
        |batch| {
            let proof = batch
                .constructor_call_proofs
                .iter()
                .find(|proof| {
                    proof.argument_proof().kind()
                        == dotty::jvm_tasty_cross_class::ConstructorArgumentProofKind::LocalValPair
                })
                .expect("both Pair arguments preserve LocalValPair provenance");
            let owner = batch
                .jvm_unit
                .store
                .symbols
                .get(proof.method())
                .owner
                .unwrap();
            let factory = batch
                .classes
                .iter()
                .find(|class| class.class == owner)
                .unwrap();
            factory.tasty_plan.validate_method_bodies().unwrap();
            let output = factory.tasty_plan.pickle().unwrap();
            assert!(!output.bytes().is_empty());
            callback_reached = true;
        },
    )
    .expect("the authenticated two-local method emits TASTy");
    assert!(callback_reached, "the accepted output callback was reached");
}

#[test]
fn two_local_contract_binds_reversed_declarations_to_their_seed_formals() {
    let reversed_declarations = TWO_IMMUTABLE_REFERENCE_LOCALS_BATCH.replace(
        "    val first: Counter = new Counter(firstSeed)\n    val second: Counter = new Counter(secondSeed)",
        "    val second: Counter = new Counter(secondSeed)\n    val first: Counter = new Counter(firstSeed)",
    );

    for (source, source_id) in [
        (TWO_IMMUTABLE_REFERENCE_LOCALS_BATCH, 21261),
        (reversed_declarations.as_str(), 21262),
    ] {
        with_paired_jvm_tasty_batch_plan(
            source,
            "TwoLocals.scala",
            SourceId::from_index(source_id),
            |source_batch| {
                let plans = source_batch
                    .classes
                    .iter()
                    .map(|class| class.tasty_plan)
                    .collect::<Vec<_>>();
                let validated = validate_jvm_tasty_batch(source_batch.jvm_unit, &plans).expect(
                    "source local order does not change the method's authenticated formal order",
                );
                let valid = encode_batch_for_contract_test(&source_batch);
                validate_jvm_tasty_batch_artifacts(&validated, valid.clone())
                    .expect("both original initializer paths match their own seed formals");

                if source_id == 21262 {
                    let mut swapped_seed_loads = valid;
                    let factory = swapped_seed_loads
                        .classfiles
                        .iter_mut()
                        .find(|artifact| artifact.classfile_path == "example/PairFactory.class")
                        .unwrap();
                    let (code_offset, seed_load_offsets) = {
                        let mut reader = Reader::new(&factory.classfile_bytes);
                        let class = ClassFile::decode(&mut reader).unwrap();
                        let create = class
                            .methods
                            .iter()
                            .find(|method| {
                                class.constant_pool.utf8(method.name_index).unwrap() == "create"
                            })
                            .unwrap();
                        let [Attribute::Code(code)] = create.attributes.as_slice() else {
                            panic!("PairFactory.create has one Code attribute");
                        };
                        let offsets = (0..code.code.len().saturating_sub(4))
                            .filter(|offset| {
                                code.code[*offset] == 0xbb
                                    && code.code[*offset + 3] == 0x59
                                    && matches!(code.code[*offset + 4], 0x1b | 0x1c)
                            })
                            .map(|offset| offset + 4)
                            .collect::<Vec<_>>();
                        let absolute =
                            code.code.as_ptr() as usize - factory.classfile_bytes.as_ptr() as usize;
                        (absolute, offsets)
                    };
                    assert_eq!(
                        seed_load_offsets.len(),
                        2,
                        "both Counter initializer seed loads are located"
                    );
                    for offset in seed_load_offsets {
                        let opcode = &mut factory.classfile_bytes[code_offset + offset];
                        *opcode = match *opcode {
                            0x1b => 0x1c,
                            0x1c => 0x1b,
                            other => panic!("unexpected initializer seed load opcode: {other:#x}"),
                        };
                    }
                    assert!(matches!(
                        validate_jvm_tasty_batch_artifacts(&validated, swapped_seed_loads),
                        Err(JvmTastyContractError::BatchArtifact {
                            class_index: 2,
                            phase: "cross-class invocation",
                            ..
                        })
                    ));
                }
            },
        )
        .unwrap();
    }
}

#[test]
fn two_immutable_reference_locals_variations_record_first_observed_rejection() {
    let exact = TWO_IMMUTABLE_REFERENCE_LOCALS_BATCH;
    let renamed = exact
        .replace("package example", "package renamed")
        .replace("Counter", "Gauge")
        .replace("PairFactory", "DuoFactory")
        .replace("Pair", "Duo")
        .replace("firstSeed", "leftSeed")
        .replace("secondSeed", "rightSeed")
        .replace("val first:", "val item:")
        .replace("val second:", "val item2:")
        .replace("new Duo(first, second)", "new Duo(item, item2)");
    let counter_start = exact.find("class Counter(").unwrap();
    let pair_start = exact.find("class Pair(").unwrap();
    let factory_start = exact.find("class PairFactory:").unwrap();
    let reordered = format!(
        "{}{}{}{}",
        &exact[..counter_start],
        &exact[pair_start..factory_start],
        &exact[counter_start..pair_start],
        &exact[factory_start..]
    );
    let reversed_declarations = exact.replace(
        "    val first: Counter = new Counter(firstSeed)\n    val second: Counter = new Counter(secondSeed)",
        "    val second: Counter = new Counter(secondSeed)\n    val first: Counter = new Counter(firstSeed)",
    );
    let reversed_pair_args = exact.replace("new Pair(first, second)", "new Pair(second, first)");
    let aliased_pair_args = exact.replace("new Pair(first, second)", "new Pair(first, first)");
    let swapped_initializer_args = exact
        .replace("new Counter(firstSeed)", "new Counter($swap)")
        .replace("new Counter(secondSeed)", "new Counter(firstSeed)")
        .replace("new Counter($swap)", "new Counter(secondSeed)");
    let third_local = exact.replace(
        "    val second: Counter = new Counter(secondSeed)\n    new Pair(first, second)",
        "    val second: Counter = new Counter(secondSeed)\n    val third: Counter = new Counter(firstSeed)\n    new Pair(first, second)",
    );
    let mutable_local = exact.replace("val first: Counter", "var first: Counter");
    let missing_initializer = exact.replace(
        "val first: Counter = new Counter(firstSeed)",
        "val first: Counter",
    );
    let duplicate_local = exact
        .replace("val second: Counter", "val first: Counter")
        .replace("new Pair(first, second)", "new Pair(first, first)");
    let use_before_declaration = exact.replace(
        "    val first: Counter = new Counter(firstSeed)\n    val second: Counter = new Counter(secondSeed)\n    new Pair(first, second)",
        "    val result: Pair = new Pair(first, second)\n    val first: Counter = new Counter(firstSeed)\n    val second: Counter = new Counter(secondSeed)\n    result",
    );
    let shadowed_formal = exact.replace(
        "val first: Counter = new Counter(firstSeed)",
        "val firstSeed: Counter = new Counter(firstSeed)",
    );
    let wrong_type = exact.replace(
        "val first: Counter = new Counter(firstSeed)",
        "val first: String = new Counter(firstSeed)",
    );
    let wrong_constructor_signature =
        exact.replace("new Pair(first, second)", "new Pair(firstSeed, secondSeed)");
    let helper_initializer = exact.replace(
        "    val first: Counter = new Counter(firstSeed)",
        "    def make(seed: Int): Counter = new Counter(seed)\n    val first: Counter = make(firstSeed)",
    );
    let conditional_initializer = exact.replace(
        "val first: Counter = new Counter(firstSeed)",
        "val first: Counter = if firstSeed > 0 then new Counter(firstSeed) else new Counter(0)",
    );
    let nested_initializer = exact.replace(
        "val first: Counter = new Counter(firstSeed)",
        "val first: Counter = new Counter(new Counter(firstSeed).get())",
    );
    let branch_local = exact.replace(
        "    val first: Counter = new Counter(firstSeed)\n    val second: Counter = new Counter(secondSeed)\n    new Pair(first, second)",
        "    if firstSeed > 0 then\n      val first: Counter = new Counter(firstSeed)\n      val second: Counter = new Counter(secondSeed)\n      new Pair(first, second)\n    else\n      val first: Counter = new Counter(firstSeed)\n      val second: Counter = new Counter(secondSeed)\n      new Pair(first, second)",
    );
    struct ExpectedFailure {
        label: &'static str,
        source: String,
        phase: &'static str,
        reason_prefix: &'static str,
        class_and_declaration: Option<(usize, usize)>,
    }
    let cases = [
        ExpectedFailure {
            label: "third local",
            source: third_local,
            phase: "cross-class constructor-call identity proof",
            reason_prefix: "SourceShape(\"factory body must be a direct Apply or a bounded local Pair block\")",
            class_and_declaration: None,
        },
        ExpectedFailure {
            label: "mutable local",
            source: mutable_local,
            phase: "cross-class constructor-call identity proof",
            reason_prefix: "SourceIdentity(\"local must be the original immutable method-owned local\")",
            class_and_declaration: None,
        },
        ExpectedFailure {
            label: "missing initializer",
            source: missing_initializer,
            phase: "method body typing",
            reason_prefix: "LocalValueRightHandSideMissing {",
            class_and_declaration: Some((2, 0)),
        },
        ExpectedFailure {
            label: "duplicate local",
            source: duplicate_local,
            phase: "method body typing",
            reason_prefix: "DuplicateLocalValue {",
            class_and_declaration: Some((2, 0)),
        },
        ExpectedFailure {
            label: "use before declaration",
            source: use_before_declaration,
            phase: "method body typing",
            reason_prefix: "TermNameNotFound {",
            class_and_declaration: Some((2, 0)),
        },
        ExpectedFailure {
            label: "shadowed formal",
            source: shadowed_formal,
            phase: "method body typing",
            reason_prefix: "RecursiveLocalValueInitializer {",
            class_and_declaration: Some((2, 0)),
        },
        ExpectedFailure {
            label: "wrong local type",
            source: wrong_type,
            phase: "method body typing",
            reason_prefix: "TypeNameNotFound {",
            class_and_declaration: Some((2, 0)),
        },
        ExpectedFailure {
            label: "wrong Pair constructor signature",
            source: wrong_constructor_signature,
            phase: "method body typing",
            reason_prefix: "ApplicationArgumentTypeMismatch {",
            class_and_declaration: Some((2, 0)),
        },
        ExpectedFailure {
            label: "helper initializer",
            source: helper_initializer,
            phase: "cross-class constructor-call identity proof",
            reason_prefix: "SourceShape(\"factory body must be a direct Apply or a bounded local Pair block\")",
            class_and_declaration: None,
        },
        ExpectedFailure {
            label: "conditional initializer",
            source: conditional_initializer,
            phase: "cross-class constructor-call identity proof",
            reason_prefix: "SourceShape(\"local initializer must be the original direct constructor Apply\")",
            class_and_declaration: None,
        },
        ExpectedFailure {
            label: "nested initializer",
            source: nested_initializer,
            phase: "cross-class constructor-call identity proof",
            reason_prefix: "SourceShape(\"initializer argument must be the original seed Ident\")",
            class_and_declaration: None,
        },
        ExpectedFailure {
            label: "branch-local declarations",
            source: branch_local,
            phase: "JVM/TASTy cross-contract validation",
            reason_prefix: "TastyPlan(BodyType {",
            class_and_declaration: Some((2, 99)),
        },
    ];
    for (index, expected) in cases.into_iter().enumerate() {
        let mut callback_reached = false;
        let error = with_paired_jvm_tasty_batch_plan(
            &expected.source,
            "TwoLocals.scala",
            SourceId::from_index(21230 + index as u32),
            |_| callback_reached = true,
        )
        .expect_err("each variation is rejected before the paired-plan callback");
        assert!(
            !callback_reached,
            "{} must not reach later paired-plan stages",
            expected.label
        );
        let reason = match (error, expected.class_and_declaration) {
            (PairedPlanError::BatchUnit { phase, reason }, None) => {
                assert_eq!(
                    phase, expected.phase,
                    "{} first failure phase",
                    expected.label
                );
                reason
            }
            (
                PairedPlanError::BatchClass {
                    class_index,
                    declaration_index,
                    phase,
                    reason,
                },
                Some((expected_class, expected_declaration)),
            ) => {
                assert_eq!(
                    class_index, expected_class,
                    "{} first failure class",
                    expected.label
                );
                assert_eq!(
                    declaration_index, expected_declaration,
                    "{} first failure declaration",
                    expected.label
                );
                assert_eq!(
                    phase, expected.phase,
                    "{} first failure phase",
                    expected.label
                );
                reason
            }
            (other, _) => panic!(
                "{} returned the wrong first-error category: {other:?}",
                expected.label
            ),
        };
        assert!(
            reason.starts_with(expected.reason_prefix),
            "{} first failure must be {} in {}, got {reason}",
            expected.label,
            expected.reason_prefix,
            expected.phase
        );
        eprintln!(
            "TWO_LOCAL_VARIATION {}: phase={} reason={reason} later_paired_plan_stages=masked",
            expected.label, expected.phase
        );
    }
    for (index, source) in [
        renamed,
        reordered,
        reversed_pair_args,
        aliased_pair_args,
        swapped_initializer_args,
        reversed_declarations,
    ]
    .into_iter()
    .enumerate()
    {
        let mut callback_reached = false;
        with_paired_jvm_tasty_batch_plan(
            &source,
            "TwoLocals.scala",
            SourceId::from_index(21260 + index as u32),
            |batch| {
                let proof = batch
                    .constructor_call_proofs
                    .iter()
                    .find(|proof| {
                        proof.argument_proof().kind()
                            == dotty::jvm_tasty_cross_class::ConstructorArgumentProofKind::LocalValPair
                    })
                    .expect("valid source variants retain their LocalValPair proof");
                let owner = batch.jvm_unit.store.symbols.get(proof.method()).owner.unwrap();
                let factory = batch.classes.iter().find(|class| class.class == owner).unwrap();
                factory.tasty_plan.validate_method_bodies().unwrap();
                assert!(!factory.tasty_plan.pickle().unwrap().bytes().is_empty());
                callback_reached = true;
            },
        )
        .expect("rename, class order and local argument order preserve the narrow body shape");
        assert!(callback_reached);
    }
}

#[test]
fn immutable_reference_local_pair_source_variation_first_error_matrix() {
    let renamed = IMMUTABLE_REFERENCE_LOCAL_PAIR_BATCH
        .replace("package example", "package renamed")
        .replace("Counter", "Gauge")
        .replace("Pair", "Duo")
        .replace("create", "build")
        .replace("fresh", "item");
    assert!(
        with_paired_jvm_tasty_batch_plan(
            &renamed,
            "PairFactory.scala",
            SourceId::from_index(20640),
            |_| ()
        )
        .is_ok(),
        "package/class/method/local renames preserve the authenticated local/formal pair"
    );
    let source = IMMUTABLE_REFERENCE_LOCAL_PAIR_BATCH;
    let counter_start = source.find("class Counter(").unwrap();
    let pair_start = source.find("class Pair(").unwrap();
    let factory_start = source.find("class PairFactory:").unwrap();
    let reordered = format!(
        "{}{}{}{}",
        &source[..counter_start],
        &source[pair_start..factory_start],
        &source[counter_start..pair_start],
        &source[factory_start..]
    );
    assert!(
        with_paired_jvm_tasty_batch_plan(
            &reordered,
            "PairFactory.scala",
            SourceId::from_index(20641),
            |_| ()
        )
        .is_ok(),
        "class declaration order preserves the authenticated local/formal pair"
    );

    let cases = [
        (
            "missing initializer",
            "LocalValueRightHandSideMissing",
            IMMUTABLE_REFERENCE_LOCAL_PAIR_BATCH
                .replace("val fresh: Counter = new Counter(seed)", "val fresh: Counter"),
        ),
        (
            "two locals",
            "factory signature must preserve its two canonical Int formals",
            IMMUTABLE_REFERENCE_LOCAL_PAIR_BATCH.replace(
                "    val fresh: Counter = new Counter(seed)",
                "    val extra: Counter = new Counter(seed)\n    val fresh: Counter = new Counter(seed)",
            ),
        ),
        (
            "mutable local",
            "local must be the original immutable method-owned local",
            IMMUTABLE_REFERENCE_LOCAL_PAIR_BATCH.replace("val fresh:", "var fresh:"),
        ),
        (
            "shadowed formal",
            "local must retain its source name without shadowing a formal",
            IMMUTABLE_REFERENCE_LOCAL_PAIR_BATCH
                .replace("val fresh:", "val existing:")
                .replace("new Pair(existing, fresh)", "new Pair(existing, existing)"),
        ),
        (
            "use before initialization",
            "TermNameNotFound",
            IMMUTABLE_REFERENCE_LOCAL_PAIR_BATCH.replace(
                "    val fresh: Counter = new Counter(seed)\n    new Pair(existing, fresh)",
                "    new Pair(existing, fresh)\n    val fresh: Counter = new Counter(seed)",
            ),
        ),
        (
            "wrong local type",
            "TypeNameNotFound",
            IMMUTABLE_REFERENCE_LOCAL_PAIR_BATCH.replace(
                "val fresh: Counter = new Counter(seed)",
                "val fresh: String = new Counter(seed)",
            ),
        ),
        (
            "wrong argument type",
            "ApplicationArgumentTypeMismatch",
            IMMUTABLE_REFERENCE_LOCAL_PAIR_BATCH.replace(
                "new Pair(existing, fresh)",
                "new Pair(existing, seed)",
            ),
        ),
        (
            "wrong constructor arity",
            "ApplicationArityMismatch",
            IMMUTABLE_REFERENCE_LOCAL_PAIR_BATCH.replace(
                "new Pair(existing, fresh)",
                "new Pair(existing)",
            ),
        ),
        (
            "nested result block",
            "final Block expression must be the original Pair constructor Apply",
            IMMUTABLE_REFERENCE_LOCAL_PAIR_BATCH.replace(
                "    val fresh: Counter = new Counter(seed)\n    new Pair(existing, fresh)",
                "    val fresh: Counter = new Counter(seed);\n    { new Pair(existing, fresh) }",
            ),
        ),
        (
            "conditional initializer",
            "local initializer must be the original direct constructor Apply",
            IMMUTABLE_REFERENCE_LOCAL_PAIR_BATCH.replace(
                "val fresh: Counter = new Counter(seed)",
                "val fresh: Counter = if seed > 0 then new Counter(seed) else new Counter(0)",
            ),
        ),
        (
            "helper initializer",
            "initializer function must be the constructor Select",
            IMMUTABLE_REFERENCE_LOCAL_PAIR_BATCH
                .replace(
                    "class PairFactory:\n  def create",
                    "class PairFactory:\n  def make(seed: Int): Counter = new Counter(seed)\n  def create",
                )
                .replace("val fresh: Counter = new Counter(seed)", "val fresh: Counter = make(seed)"),
        ),
        (
            "wrong constructor owner",
            "typed final Apply must retain the method's canonical Pair result type",
            IMMUTABLE_REFERENCE_LOCAL_PAIR_BATCH
                .replace(
                    "class PairFactory:",
                    "class Other(first: Counter, second: Counter)\nclass PairFactory:",
                )
                .replace("new Pair(existing, fresh)", "new Other(existing, fresh)"),
        ),
        (
            "third constructor allocation",
            "ApplicationArityMismatch",
            IMMUTABLE_REFERENCE_LOCAL_PAIR_BATCH.replace(
                "new Pair(existing, fresh)",
                "new Pair(existing, fresh, new Counter(seed))",
            ),
        ),
    ];
    for (index, (name, expected_first_error, source)) in cases.into_iter().enumerate() {
        let first_error = match with_paired_jvm_tasty_batch_plan(
            &source,
            "PairFactory.scala",
            SourceId::from_index(20640 + index as u32),
            |_| (),
        ) {
            Ok(()) => "ACCEPTED".to_owned(),
            Err(error) => format!("{error:?}"),
        };
        assert!(
            first_error.contains(expected_first_error),
            "{name} should first fail with {expected_first_error}, got {first_error}"
        );
    }
}

#[test]
fn whole_batch_proves_distinct_class_abi_and_rejects_partial_or_swapped_artifacts() {
    with_paired_jvm_tasty_batch_plan(
        COUNTER_GAUGE,
        "CounterGauge.scala",
        SourceId::from_index(70),
        |source_batch| {
            let tasty_plans = source_batch
                .classes
                .iter()
                .map(|class| class.tasty_plan)
                .collect::<Vec<_>>();
            let batch = validate_jvm_tasty_batch(source_batch.jvm_unit, &tasty_plans).unwrap();
            assert_eq!(batch.source_id(), source_batch.source_id);
            assert_eq!(
                batch
                    .classes()
                    .iter()
                    .map(|class| class.proof().internal_name())
                    .collect::<Vec<_>>(),
                ["example/Counter", "example/Gauge"]
            );
            assert_eq!(
                batch
                    .classes()
                    .iter()
                    .map(|class| class.classfile_path())
                    .collect::<Vec<_>>(),
                ["example/Counter.class", "example/Gauge.class"]
            );

            let artifacts = encode_batch_for_contract_test(&source_batch);
            let mut reversed = artifacts.clone();
            reversed.classfiles.reverse();
            reversed.sidecars.reverse();
            validate_jvm_tasty_batch_artifacts(&batch, reversed.clone()).unwrap();

            let mut missing = reversed.clone();
            missing.classfiles.pop();
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&batch, missing),
                Err(JvmTastyContractError::BatchArtifactPaths {
                    reason: "missing expected class-file path",
                    ..
                })
            ));

            let mut missing_sidecar = reversed.clone();
            missing_sidecar.sidecars.pop();
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&batch, missing_sidecar),
                Err(JvmTastyContractError::BatchArtifactPaths {
                    reason: "missing expected TASTy sidecar path",
                    ..
                })
            ));

            let mut duplicate = reversed.clone();
            duplicate.classfiles.push(duplicate.classfiles[0].clone());
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&batch, duplicate),
                Err(JvmTastyContractError::BatchArtifactPaths {
                    reason: "duplicate artifact path",
                    ..
                })
            ));

            let mut swapped = artifacts;
            let tasty0 = swapped.sidecars[0].tasty_bytes.clone();
            swapped.sidecars[0].tasty_bytes = swapped.sidecars[1].tasty_bytes.clone();
            swapped.sidecars[1].tasty_bytes = tasty0;
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&batch, swapped),
                Err(JvmTastyContractError::BatchArtifact {
                    phase: "class-file/TASTy link",
                    ..
                })
            ));

            let mut wrong_package_path = reversed.clone();
            wrong_package_path.classfiles[0].classfile_path = "wrong/Gauge.class".into();
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&batch, wrong_package_path),
                Err(JvmTastyContractError::BatchArtifactPaths {
                    reason: "missing expected class-file path",
                    ..
                })
            ));

            let mut truncated_sidecar = reversed.clone();
            truncated_sidecar.sidecars[0].tasty_bytes.truncate(5);
            assert!(validate_jvm_tasty_batch_artifacts(&batch, truncated_sidecar).is_err());

            let mut bad_second_class = reversed.clone();
            let second = bad_second_class
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/Gauge.class")
                .unwrap();
            second.classfile_bytes.truncate(7);
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&batch, bad_second_class),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "class-file decode",
                    ..
                })
            ));

            let mut wrong_version = reversed.clone();
            let counter = wrong_version
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/Counter.class")
                .unwrap();
            counter.classfile_bytes[6..8].copy_from_slice(&61u16.to_be_bytes());
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&batch, wrong_version),
                Err(JvmTastyContractError::BatchArtifact {
                    phase: "class-file version",
                    ..
                })
            ));

            let mut wrong_field_flags = reversed.clone();
            let counter = wrong_field_flags
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/Counter.class")
                .unwrap();
            let mut reader = Reader::new(&counter.classfile_bytes);
            let mut classfile = ClassFile::decode(&mut reader).unwrap();
            classfile.fields[0].access_flags.0 |= ACC_FINAL;
            counter.classfile_bytes = classfile.encode().unwrap();
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&batch, wrong_field_flags),
                Err(JvmTastyContractError::BatchArtifact {
                    phase: "member ABI",
                    ..
                })
            ));

            let mut unexpected_interface = reversed.clone();
            let gauge = unexpected_interface
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/Gauge.class")
                .unwrap();
            let mut reader = Reader::new(&gauge.classfile_bytes);
            let mut classfile = ClassFile::decode(&mut reader).unwrap();
            classfile.interfaces.push(classfile.this_class);
            gauge.classfile_bytes = classfile.encode().unwrap();
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&batch, unexpected_interface),
                Err(JvmTastyContractError::BatchArtifact {
                    phase: "class ABI",
                    ..
                })
            ));

            let mut extra = reversed.clone();
            let mut unexpected = extra.classfiles[0].clone();
            unexpected.classfile_path = "example/Unexpected.class".into();
            extra.classfiles.push(unexpected);
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&batch, extra),
                Err(JvmTastyContractError::BatchArtifactPaths {
                    reason: "unexpected extra class file",
                    ..
                })
            ));

            let mut orphan = reversed.clone();
            let mut extra_sidecar = orphan.sidecars[0].clone();
            extra_sidecar.tasty_path = "example/Unexpected.tasty".into();
            orphan.sidecars.push(extra_sidecar);
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&batch, orphan),
                Err(JvmTastyContractError::BatchArtifactPaths {
                    reason: "unexpected extra TASTy sidecar",
                    ..
                })
            ));
        },
    )
    .unwrap();
}

#[test]
fn private_immutable_same_batch_reference_field_matches_jvm_batch_abi() {
    with_paired_jvm_tasty_batch_plan(
        SAME_BATCH_REFERENCE_FIELD,
        "CounterOwner.scala",
        SourceId::from_index(1716),
        |source_batch| {
            let tasty_plans = source_batch
                .classes
                .iter()
                .map(|class| class.tasty_plan)
                .collect::<Vec<_>>();
            let batch = validate_jvm_tasty_batch(source_batch.jvm_unit, &tasty_plans).unwrap();
            assert_eq!(batch.classes().len(), 2);
            assert_eq!(
                batch
                    .classes()
                    .iter()
                    .map(|class| class.proof().internal_name())
                    .collect::<Vec<_>>(),
                ["example/Counter", "example/CounterOwner"]
            );
            assert_eq!(
                source_batch.classes[1]
                    .tasty_plan
                    .same_batch_reference_fields()
                    .count(),
                1
            );
        },
    )
    .unwrap();
}

#[test]
fn constructor_reference_alias_proves_exact_parameter_abi_and_rejects_forged_loads() {
    with_paired_jvm_tasty_batch_plan(
        SAME_BATCH_REFERENCE_ALIAS,
        "CounterOwner.scala",
        SourceId::from_index(17561),
        |source_batch| {
            let plans = source_batch
                .classes
                .iter()
                .map(|class| class.tasty_plan)
                .collect::<Vec<_>>();
            let validated = validate_jvm_tasty_batch(source_batch.jvm_unit, &plans).unwrap();
            let owner_plan = &source_batch.classes[1];
            let reference_field = owner_plan
                .tasty_plan
                .same_batch_reference_fields()
                .next()
                .unwrap();
            assert_eq!(
                reference_field.target_class(),
                source_batch.classes[0].class
            );
            let template_parameter = reference_field.template_parameter_alias().unwrap();
            let owner_tasty = owner_plan.tasty_plan.plan();
            let TreeKind::DefDef(constructor) = &owner_tasty
                .source_ast
                .get(owner_tasty.constructor.source_tree)
                .kind
            else {
                panic!("owner has its original source constructor");
            };
            let parameter_tree = constructor.value_param_clauses[0][0];
            let derived_parameter = owner_tasty.constructor.parameter_clauses[0][0];
            assert_eq!(
                owner_tasty
                    .source_index
                    .symbol_at(owner_tasty.source.id, parameter_tree),
                Some(template_parameter)
            );
            assert_eq!(
                owner_tasty.source_index.derived_symbol_at(
                    owner_tasty.constructor.symbol,
                    owner_tasty.source.id,
                    parameter_tree
                ),
                Some(derived_parameter)
            );
            assert_ne!(template_parameter, derived_parameter);

            let artifacts = encode_batch_for_contract_test(&source_batch);
            validate_jvm_tasty_batch_artifacts(&validated, artifacts.clone()).unwrap();
            let mut missing_owner_sidecar = artifacts.clone();
            missing_owner_sidecar
                .sidecars
                .retain(|artifact| artifact.tasty_path != "example/CounterOwner.tasty");
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, missing_owner_sidecar),
                Err(JvmTastyContractError::BatchArtifactPaths {
                    reason: "missing expected TASTy sidecar path",
                    path,
                }) if path == "example/CounterOwner.tasty"
            ));
            let mut corrupt_owner_class = artifacts.clone();
            corrupt_owner_class
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
                .unwrap()
                .classfile_bytes
                .truncate(7);
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, corrupt_owner_class),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "class-file decode",
                    ..
                })
            ));
            let owner_artifact = artifacts
                .classfiles
                .iter()
                .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
                .unwrap();
            let mut reader = Reader::new(&owner_artifact.classfile_bytes);
            let class = ClassFile::decode(&mut reader).unwrap();
            assert!(reader.is_at_end());
            assert_eq!(class.fields.len(), 1);
            assert_eq!(
                class
                    .constant_pool
                    .utf8(class.fields[0].name_index)
                    .unwrap(),
                "inner"
            );
            assert_eq!(
                class
                    .constant_pool
                    .utf8(class.fields[0].descriptor_index)
                    .unwrap(),
                "Lexample/Counter;"
            );
            assert!(class.fields[0].access_flags.contains(ACC_PRIVATE));
            assert!(class.fields[0].access_flags.contains(ACC_FINAL));
            let constructor = class
                .methods
                .iter()
                .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "<init>")
                .unwrap();
            assert_eq!(
                class
                    .constant_pool
                    .utf8(constructor.descriptor_index)
                    .unwrap(),
                "(Lexample/Counter;)V"
            );
            let [Attribute::Code(code)] = constructor.attributes.as_slice() else {
                panic!("reference alias constructor has one Code attribute");
            };
            assert_eq!(code.max_locals, 2);
            assert_eq!(code.code.len(), 10);
            assert_eq!(code.code[0], 0x2a, "aload_0");
            assert_eq!(code.code[1], 0xb7, "invokespecial");
            assert_eq!(code.code[4], 0x2a, "aload_0 before putfield");
            assert_eq!(code.code[5], 0x2b, "aload_1 preserves injected reference");
            assert_eq!(code.code[6], 0xb5, "putfield");
            assert_eq!(code.code[9], 0xb1);
            let constructor_code = code.code.to_vec();
            let field_ref = ConstantPoolIndex(u16::from_be_bytes([code.code[7], code.code[8]]));
            let Some(ConstantPoolEntry::Fieldref {
                class_index,
                name_and_type_index,
            }) = class.constant_pool.get(field_ref)
            else {
                panic!("alias initializer stores through a Fieldref");
            };
            assert_eq!(
                class.constant_pool.class_name(*class_index).unwrap(),
                "example/CounterOwner"
            );
            assert_eq!(
                class
                    .constant_pool
                    .name_and_type(*name_and_type_index)
                    .unwrap(),
                ("inner", "Lexample/Counter;")
            );

            let mut forged_load = artifacts;
            let owner = forged_load
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
                .unwrap();
            let [offset] = owner
                .classfile_bytes
                .windows(constructor_code.len())
                .enumerate()
                .filter_map(|(index, bytes)| (bytes == constructor_code).then_some(index))
                .collect::<Vec<_>>()[..]
            else {
                panic!("alias constructor Code occurs exactly once in class bytes");
            };
            owner.classfile_bytes[offset + 5] = 0x2a;
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, forged_load),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "reference-field initializer",
                    reason,
                    ..
                }) if reason.contains("bounded super/aload_0/aload_1/putfield/return alias shape")
            ));
        },
    )
    .unwrap();
}

#[test]
fn three_class_reference_constructor_artifacts_are_validated_as_one_linked_graph() {
    with_paired_jvm_tasty_batch_plan(
        REFERENCE_CONSTRUCTOR_BATCH,
        "CounterOwnerFactory.scala",
        SourceId::from_index(17975),
        |source_batch| {
            assert_eq!(source_batch.classes.len(), 3);
            assert_eq!(source_batch.constructor_call_proofs.len(), 1);
            let plans = source_batch
                .classes
                .iter()
                .map(|class| class.tasty_plan)
                .collect::<Vec<_>>();
            let validated = validate_jvm_tasty_batch(source_batch.jvm_unit, &plans).unwrap();
            let artifacts = encode_batch_for_contract_test(&source_batch);
            validate_jvm_tasty_batch_artifacts(&validated, artifacts.clone()).unwrap();

            let mut missing_factory = artifacts.clone();
            missing_factory
                .classfiles
                .retain(|artifact| artifact.classfile_path != "example/CounterOwnerFactory.class");
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, missing_factory),
                Err(JvmTastyContractError::BatchArtifactPaths {
                    reason: "missing expected class-file path",
                    path,
                }) if path == "example/CounterOwnerFactory.class"
            ));

            let mut corrupted_factory_sidecar = artifacts.clone();
            let factory = corrupted_factory_sidecar
                .sidecars
                .iter_mut()
                .find(|artifact| artifact.tasty_path == "example/CounterOwnerFactory.tasty")
                .unwrap();
            factory.tasty_bytes[0] ^= 0xff;
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, corrupted_factory_sidecar),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 2,
                    phase: "class-file/TASTy link",
                    ..
                }) | Err(JvmTastyContractError::BatchArtifact {
                    class_index: 2,
                    phase: "TASTy decode",
                    ..
                })
            ));

            let mut wrong_constructor = artifacts;
            let factory = wrong_constructor
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/CounterOwnerFactory.class")
                .unwrap();
            let mut reader = Reader::new(&factory.classfile_bytes);
            let class = ClassFile::decode(&mut reader).unwrap();
            assert!(reader.is_at_end());
            let object_class = (1..256)
                .find_map(|index| {
                    let index = ConstantPoolIndex(index);
                    matches!(
                        class.constant_pool.get(index),
                        Some(ConstantPoolEntry::Class { .. })
                    )
                    .then(|| {
                        (class.constant_pool.class_name(index).ok() == Some("java/lang/Object"))
                            .then_some(index)
                    })
                    .flatten()
                })
                .expect("Factory class pool contains Object");
            let wrap = class
                .methods
                .iter()
                .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "wrap")
                .unwrap();
            let [Attribute::Code(code)] = wrap.attributes.as_slice() else {
                panic!("Factory.wrap has one Code attribute");
            };
            let code_bytes = code.code.to_vec();
            let [code_offset] = factory
                .classfile_bytes
                .windows(code_bytes.len())
                .enumerate()
                .filter_map(|(index, bytes)| (bytes == code_bytes).then_some(index))
                .collect::<Vec<_>>()[..]
            else {
                panic!("Factory.wrap Code occurs exactly once in class bytes");
            };
            factory.classfile_bytes[code_offset + 1..code_offset + 3]
                .copy_from_slice(&object_class.0.to_be_bytes());
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_constructor),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 2,
                    phase: "cross-class invocation",
                    ..
                })
            ));
        },
    )
    .unwrap();
}

#[test]
fn constructor_reference_alias_artifacts_reject_invalid_runtime_abi_and_dispatch() {
    with_paired_jvm_tasty_batch_plan(
        SAME_BATCH_REFERENCE_ALIAS,
        "CounterOwner.scala",
        SourceId::from_index(17573),
        |source_batch| {
            let plans = source_batch
                .classes
                .iter()
                .map(|class| class.tasty_plan)
                .collect::<Vec<_>>();
            let validated = validate_jvm_tasty_batch(source_batch.jvm_unit, &plans).unwrap();
            let artifacts = encode_batch_for_contract_test(&source_batch);

            let mut wrong_constructor_descriptor = artifacts.clone();
            mutate_decoded_owner_artifact(&mut wrong_constructor_descriptor, |class| {
                let read_descriptor = class
                    .methods
                    .iter()
                    .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "read")
                    .unwrap()
                    .descriptor_index;
                let constructor = class
                    .methods
                    .iter_mut()
                    .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "<init>")
                    .unwrap();
                constructor.descriptor_index = read_descriptor;
            });
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_constructor_descriptor),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "member ABI",
                    ..
                })
            ));

            let mut wrong_field_descriptor = artifacts.clone();
            mutate_decoded_owner_artifact(&mut wrong_field_descriptor, |class| {
                let read_descriptor = class
                    .methods
                    .iter()
                    .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "read")
                    .unwrap()
                    .descriptor_index;
                class.fields[0].descriptor_index = read_descriptor;
            });
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_field_descriptor),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "member ABI",
                    ..
                })
            ));

            let mut missing_final = artifacts.clone();
            mutate_decoded_owner_artifact(&mut missing_final, |class| {
                class.fields[0].access_flags.0 &= !ACC_FINAL;
            });
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, missing_final),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "member ABI",
                    ..
                })
            ));

            let mut wrong_get_ref = artifacts.clone();
            let owner_artifact = wrong_get_ref
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
                .unwrap();
            let (code, super_method_ref) = {
                let mut reader = Reader::new(&owner_artifact.classfile_bytes);
                let class = ClassFile::decode(&mut reader).unwrap();
                let constructor = class
                    .methods
                    .iter()
                    .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "<init>")
                    .unwrap();
                let [Attribute::Code(constructor_code)] = constructor.attributes.as_slice() else {
                    panic!("reference constructor has a Code attribute");
                };
                let read = class
                    .methods
                    .iter()
                    .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "read")
                    .unwrap();
                let [Attribute::Code(read_code)] = read.attributes.as_slice() else {
                    panic!("read has a Code attribute");
                };
                (
                    read_code.code.to_vec(),
                    u16::from_be_bytes([constructor_code.code[2], constructor_code.code[3]]),
                )
            };
            let [offset] = owner_artifact
                .classfile_bytes
                .windows(code.len())
                .enumerate()
                .filter_map(|(index, bytes)| (bytes == code).then_some(index))
                .collect::<Vec<_>>()[..]
            else {
                panic!("CounterOwner.read Code occurs exactly once in class bytes");
            };
            owner_artifact.classfile_bytes[offset + 5..offset + 7]
                .copy_from_slice(&super_method_ref.to_be_bytes());
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_get_ref),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "cross-class invocation",
                    ..
                })
            ));

            let owner_artifact = artifacts
                .classfiles
                .iter()
                .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
                .unwrap();
            let (constructor_code, field_ref, super_ref) = {
                let mut reader = Reader::new(&owner_artifact.classfile_bytes);
                let class = ClassFile::decode(&mut reader).unwrap();
                let constructor = class
                    .methods
                    .iter()
                    .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "<init>")
                    .unwrap();
                let [Attribute::Code(code)] = constructor.attributes.as_slice() else {
                    panic!("reference constructor has a Code attribute");
                };
                (
                    code.code.to_vec(),
                    u16::from_be_bytes([code.code[7], code.code[8]]),
                    u16::from_be_bytes([code.code[2], code.code[3]]),
                )
            };
            let [offset] = owner_artifact
                .classfile_bytes
                .windows(constructor_code.len())
                .enumerate()
                .filter_map(|(index, bytes)| (bytes == constructor_code).then_some(index))
                .collect::<Vec<_>>()[..]
            else {
                panic!("reference constructor Code occurs exactly once in class bytes");
            };

            let mut allocated_counter = artifacts.clone();
            let owner = allocated_counter
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
                .unwrap();
            owner.classfile_bytes[offset + 5] = 0xbb;
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, allocated_counter),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "reference-field initializer",
                    ..
                })
            ));

            let mut field_written_before_super = artifacts;
            let owner = field_written_before_super
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
                .unwrap();
            owner.classfile_bytes[offset..offset + 10].copy_from_slice(&[
                0x2a,
                0x2b,
                0xb5,
                field_ref.to_be_bytes()[0],
                field_ref.to_be_bytes()[1],
                0x2a,
                0xb7,
                super_ref.to_be_bytes()[0],
                super_ref.to_be_bytes()[1],
                0xb1,
            ]);
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, field_written_before_super),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "reference-field initializer",
                    ..
                })
            ));
        },
    )
    .unwrap();
}

fn mutate_decoded_owner_artifact(
    artifacts: &mut JvmTastyBatchArtifacts,
    mutate: impl FnOnce(&mut ClassFile<'_>),
) {
    let owner = artifacts
        .classfiles
        .iter_mut()
        .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
        .unwrap();
    let mut reader = Reader::new(&owner.classfile_bytes);
    let mut class = ClassFile::decode(&mut reader).unwrap();
    assert!(reader.is_at_end());
    mutate(&mut class);
    owner.classfile_bytes = class.encode().unwrap();
}

#[test]
fn cross_class_call_artifact_rejects_a_different_methodref() {
    with_paired_jvm_tasty_batch_plan(
        COUNTER_READER,
        "tests/fixtures/jvm_tasty_cross_class/Reader.scala",
        SourceId::from_index(1675),
        |source_batch| {
            let plans = source_batch
                .classes
                .iter()
                .map(|class| class.tasty_plan)
                .collect::<Vec<_>>();
            let validated = validate_jvm_tasty_batch(source_batch.jvm_unit, &plans).unwrap();
            let mut artifacts = encode_batch_for_contract_test(&source_batch);
            let reader_artifact = artifacts
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/Reader.class")
                .unwrap();
            let mut reader = Reader::new(&reader_artifact.classfile_bytes);
            let class = ClassFile::decode(&mut reader).unwrap();
            assert!(reader.is_at_end());

            let read = class
                .methods
                .iter()
                .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "read")
                .unwrap();
            let [Attribute::Code(read_code)] = read.attributes.as_slice() else {
                panic!("Reader.read has one Code attribute");
            };
            let actual_index = u16::from_be_bytes([read_code.code[2], read_code.code[3]]);

            let constructor = class
                .methods
                .iter()
                .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "<init>")
                .unwrap();
            let [Attribute::Code(constructor_code)] = constructor.attributes.as_slice() else {
                panic!("Reader constructor has one Code attribute");
            };
            assert_eq!(constructor_code.code[1], 0xb7);
            let wrong_index =
                u16::from_be_bytes([constructor_code.code[2], constructor_code.code[3]]);
            assert_ne!(actual_index, wrong_index);
            assert!(matches!(
                class
                    .constant_pool
                    .get(ConstantPoolIndex(wrong_index))
                    .unwrap(),
                ConstantPoolEntry::Methodref { .. }
            ));

            let needle = [
                0x2b,
                0xb6,
                actual_index.to_be_bytes()[0],
                actual_index.to_be_bytes()[1],
                0xac,
            ];
            let positions = reader_artifact
                .classfile_bytes
                .windows(needle.len())
                .enumerate()
                .filter_map(|(index, bytes)| (bytes == needle).then_some(index))
                .collect::<Vec<_>>();
            let [offset] = positions.as_slice() else {
                panic!("Reader.read's exact invokevirtual byte sequence occurs once");
            };
            reader_artifact.classfile_bytes[offset + 2..offset + 4]
                .copy_from_slice(&wrong_index.to_be_bytes());

            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, artifacts),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "cross-class invocation",
                    reason,
                    ..
                }) if reason.contains("expected example/Counter.get()I")
            ));

            let mut wrong_descriptor = encode_batch_for_contract_test(&source_batch);
            let reader_artifact = wrong_descriptor
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/Reader.class")
                .unwrap();
            let mut reader = Reader::new(&reader_artifact.classfile_bytes);
            let mut class = ClassFile::decode(&mut reader).unwrap();
            let constructor_descriptor = class
                .methods
                .iter()
                .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "<init>")
                .unwrap()
                .descriptor_index;
            let read_index = class
                .methods
                .iter()
                .position(|method| class.constant_pool.utf8(method.name_index).unwrap() == "read")
                .unwrap();
            class.methods[read_index].descriptor_index = constructor_descriptor;
            reader_artifact.classfile_bytes = class.encode().unwrap();
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_descriptor),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "member ABI",
                    ..
                })
            ));

            let mut missing_reader = encode_batch_for_contract_test(&source_batch);
            missing_reader
                .classfiles
                .retain(|artifact| artifact.classfile_path != "example/Reader.class");
            missing_reader
                .sidecars
                .retain(|artifact| artifact.tasty_path != "example/Reader.tasty");
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, missing_reader),
                Err(JvmTastyContractError::BatchArtifactPaths {
                    reason: "missing expected class-file path",
                    path,
                }) if path == "example/Reader.class"
            ));
        },
    )
    .unwrap();
}

#[test]
fn reference_field_receiver_artifact_rejects_a_forged_fieldref_and_missing_final_flag() {
    with_paired_jvm_tasty_batch_plan(
        COUNTER_OWNER,
        "tests/fixtures/jvm_tasty_object_composition/CounterOwner.scala",
        SourceId::from_index(1719),
        |source_batch| {
            let plans = source_batch
                .classes
                .iter()
                .map(|class| class.tasty_plan)
                .collect::<Vec<_>>();
            let validated = validate_jvm_tasty_batch(source_batch.jvm_unit, &plans).unwrap();
            let artifacts = encode_batch_for_contract_test(&source_batch);

            let mut wrong_field_ref = artifacts.clone();
            let owner_artifact = wrong_field_ref
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
                .unwrap();
            let (method_ref_index, offset) = {
                let mut reader = Reader::new(&owner_artifact.classfile_bytes);
                let class = ClassFile::decode(&mut reader).unwrap();
                assert!(reader.is_at_end());
                let read = class
                    .methods
                    .iter()
                    .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "read")
                    .unwrap();
                let [Attribute::Code(read_code)] = read.attributes.as_slice() else {
                    panic!("CounterOwner.read has one Code attribute");
                };
                assert_eq!(&read_code.code[..2], &[0x2a, 0xb4]);
                assert_eq!(read_code.code[4], 0xb6);
                let method_ref_index = u16::from_be_bytes([read_code.code[5], read_code.code[6]]);
                let positions = owner_artifact
                    .classfile_bytes
                    .windows(read_code.code.len())
                    .enumerate()
                    .filter_map(|(index, bytes)| (bytes == read_code.code).then_some(index))
                    .collect::<Vec<_>>();
                let [offset] = positions.as_slice() else {
                    panic!("CounterOwner.read's exact code sequence occurs once in class bytes");
                };
                (method_ref_index, *offset)
            };
            owner_artifact.classfile_bytes[offset + 2..offset + 4]
                .copy_from_slice(&method_ref_index.to_be_bytes());
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_field_ref),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "cross-class invocation",
                    reason,
                    ..
                }) if reason.contains("getfield does not reference CONSTANT_Fieldref")
            ));

            let mut wrong_seed = artifacts.clone();
            let owner_artifact = wrong_seed
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
                .unwrap();
            let constructor_code = {
                let mut reader = Reader::new(&owner_artifact.classfile_bytes);
                let class = ClassFile::decode(&mut reader).unwrap();
                let constructor = class
                    .methods
                    .iter()
                    .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "<init>")
                    .unwrap();
                let [Attribute::Code(code)] = constructor.attributes.as_slice() else {
                    panic!("CounterOwner constructor has one Code attribute");
                };
                code.code.to_vec()
            };
            assert_eq!(
                constructor_code[9], 0x1b,
                "constructor loads seed with iload_1"
            );
            let [constructor_offset] = owner_artifact
                .classfile_bytes
                .windows(constructor_code.len())
                .enumerate()
                .filter_map(|(index, bytes)| (bytes == constructor_code).then_some(index))
                .collect::<Vec<_>>()[..]
            else {
                panic!("CounterOwner constructor Code occurs once in class bytes");
            };
            owner_artifact.classfile_bytes[constructor_offset + 9] = 0x03;
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_seed),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "reference-field initializer",
                    reason,
                    ..
                }) if reason.contains("iload_1")
            ));

            let mut wrong_field_store = artifacts.clone();
            let owner_artifact = wrong_field_store
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
                .unwrap();
            let (constructor_code, read_method_ref) = {
                let mut reader = Reader::new(&owner_artifact.classfile_bytes);
                let class = ClassFile::decode(&mut reader).unwrap();
                let constructor = class
                    .methods
                    .iter()
                    .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "<init>")
                    .unwrap();
                let [Attribute::Code(constructor_code)] = constructor.attributes.as_slice() else {
                    panic!("CounterOwner constructor has one Code attribute");
                };
                let read = class
                    .methods
                    .iter()
                    .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "read")
                    .unwrap();
                let [Attribute::Code(read_code)] = read.attributes.as_slice() else {
                    panic!("CounterOwner.read has one Code attribute");
                };
                (
                    constructor_code.code.to_vec(),
                    u16::from_be_bytes([read_code.code[5], read_code.code[6]]),
                )
            };
            let [constructor_offset] = owner_artifact
                .classfile_bytes
                .windows(constructor_code.len())
                .enumerate()
                .filter_map(|(index, bytes)| (bytes == constructor_code).then_some(index))
                .collect::<Vec<_>>()[..]
            else {
                panic!("CounterOwner constructor Code occurs once in class bytes");
            };
            owner_artifact.classfile_bytes[constructor_offset + 14..constructor_offset + 16]
                .copy_from_slice(&read_method_ref.to_be_bytes());
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_field_store),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "reference-field initializer",
                    reason,
                    ..
                }) if reason.contains("putfield does not reference CONSTANT_Fieldref")
            ));

            let mut mutable_field = artifacts;
            let owner_artifact = mutable_field
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
                .unwrap();
            let mut reader = Reader::new(&owner_artifact.classfile_bytes);
            let mut class = ClassFile::decode(&mut reader).unwrap();
            assert!(reader.is_at_end());
            class.fields[0].access_flags.0 &= !ACC_FINAL;
            owner_artifact.classfile_bytes = class.encode().unwrap();
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, mutable_field),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "member ABI",
                    ..
                })
            ));
        },
    )
    .unwrap();
}

#[test]
fn reference_field_owner_batch_rejects_forged_constructor_and_dispatch_shapes() {
    with_paired_jvm_tasty_batch_plan(
        COUNTER_OWNER,
        "tests/fixtures/jvm_tasty_object_composition/CounterOwner.scala",
        SourceId::from_index(1720),
        |source_batch| {
            let plans = source_batch
                .classes
                .iter()
                .map(|class| class.tasty_plan)
                .collect::<Vec<_>>();
            let validated = validate_jvm_tasty_batch(source_batch.jvm_unit, &plans).unwrap();
            let artifacts = encode_batch_for_contract_test(&source_batch);
            let owner_artifact = artifacts
                .classfiles
                .iter()
                .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
                .unwrap();
            let (
                owner_class_index,
                counter_class_index,
                object_constructor_ref,
                counter_constructor_ref,
                counter_get_method_ref,
            ) = {
                let mut reader = Reader::new(&owner_artifact.classfile_bytes);
                let class = ClassFile::decode(&mut reader).unwrap();
                let constructor = class
                    .methods
                    .iter()
                    .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "<init>")
                    .unwrap();
                let [Attribute::Code(code)] = constructor.attributes.as_slice() else {
                    panic!("CounterOwner constructor has one Code attribute");
                };
                let read = class
                    .methods
                    .iter()
                    .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "read")
                    .unwrap();
                let [Attribute::Code(read_code)] = read.attributes.as_slice() else {
                    panic!("CounterOwner.read has one Code attribute");
                };
                (
                    class.this_class.0,
                    u16::from_be_bytes([code.code[6], code.code[7]]),
                    u16::from_be_bytes([code.code[2], code.code[3]]),
                    u16::from_be_bytes([code.code[11], code.code[12]]),
                    u16::from_be_bytes([read_code.code[5], read_code.code[6]]),
                )
            };

            let mut wrong_allocation_owner = artifacts.clone();
            mutate_owner_method_code(
                &mut wrong_allocation_owner,
                "<init>",
                6,
                &owner_class_index.to_be_bytes(),
            );
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_allocation_owner),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "reference-field initializer",
                    reason,
                    ..
                }) if reason.contains("allocates example/CounterOwner")
            ));

            let mut wrong_constructor_owner = artifacts.clone();
            mutate_owner_method_code(
                &mut wrong_constructor_owner,
                "<init>",
                11,
                &object_constructor_ref.to_be_bytes(),
            );
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_constructor_owner),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "reference-field initializer",
                    reason,
                    ..
                }) if reason.contains("expected example/Counter.<init>(I)V")
            ));

            let mut wrong_constructor_descriptor = artifacts.clone();
            mutate_owner_method_code(
                &mut wrong_constructor_descriptor,
                "<init>",
                11,
                &counter_get_method_ref.to_be_bytes(),
            );
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_constructor_descriptor),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "reference-field initializer",
                    reason,
                    ..
                }) if reason.contains("expected example/Counter.<init>(I)V")
            ));

            let mut missing_dup = artifacts.clone();
            mutate_owner_method_code(&mut missing_dup, "<init>", 8, &[0x00]);
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, missing_dup),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "reference-field initializer",
                    reason,
                    ..
                }) if reason.contains("iload_1")
            ));

            let mut wrong_parameter_slot = artifacts.clone();
            mutate_owner_method_code(&mut wrong_parameter_slot, "<init>", 9, &[0x2a]);
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_parameter_slot),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "reference-field initializer",
                    reason,
                    ..
                }) if reason.contains("iload_1")
            ));

            let mut wrong_field_owner = artifacts.clone();
            let owner_artifact = wrong_field_owner
                .classfiles
                .iter()
                .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
                .unwrap();
            let field_ref = {
                let mut reader = Reader::new(&owner_artifact.classfile_bytes);
                let class = ClassFile::decode(&mut reader).unwrap();
                let constructor = class
                    .methods
                    .iter()
                    .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "<init>")
                    .unwrap();
                let [Attribute::Code(code)] = constructor.attributes.as_slice() else {
                    panic!("CounterOwner constructor has one Code attribute");
                };
                ConstantPoolIndex(u16::from_be_bytes([code.code[14], code.code[15]]))
            };
            mutate_fieldref_owner(
                &mut wrong_field_owner,
                field_ref,
                ConstantPoolIndex(counter_class_index),
            );
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_field_owner),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "reference-field initializer",
                    reason,
                    ..
                }) if reason.contains("constructor initializes example/Counter.inner")
            ));

            let mut wrong_field_descriptor = artifacts.clone();
            mutate_fieldref_descriptor(
                &mut wrong_field_descriptor,
                field_ref,
                "Ljava/lang/Object;",
            );
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_field_descriptor),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "reference-field initializer",
                    reason,
                    ..
                }) if reason.contains("expected example/CounterOwner.inner:Lexample/Counter;")
            ));

            let mut wrong_declared_field_descriptor = artifacts.clone();
            mutate_declared_field_descriptor(
                &mut wrong_declared_field_descriptor,
                "Lexample/Account;",
            );
            let owner_classfile = wrong_declared_field_descriptor
                .classfiles
                .iter()
                .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
                .unwrap();
            let mut reader = Reader::new(&owner_classfile.classfile_bytes);
            let owner = ClassFile::decode(&mut reader).unwrap();
            assert_eq!(
                owner.constant_pool.utf8(owner.fields[0].descriptor_index),
                Ok("Lexample/Account;")
            );
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_declared_field_descriptor),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "member ABI",
                    reason,
                    ..
                }) if reason == "decoded fields differ from checked source ABI"
            ));

            let mut wrong_dispatch_target = artifacts.clone();
            mutate_owner_method_code(
                &mut wrong_dispatch_target,
                "read",
                5,
                &counter_constructor_ref.to_be_bytes(),
            );
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_dispatch_target),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "cross-class invocation",
                    reason,
                    ..
                }) if reason.contains("expected example/Counter.get()I")
            ));

            let mut missing_counter = artifacts;
            missing_counter
                .classfiles
                .retain(|artifact| artifact.classfile_path != "example/Counter.class");
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, missing_counter),
                Err(JvmTastyContractError::BatchArtifactPaths {
                    reason: "missing expected class-file path",
                    path,
                }) if path == "example/Counter.class"
            ));
        },
    )
    .unwrap();
}

fn mutate_owner_method_code(
    artifacts: &mut JvmTastyBatchArtifacts,
    method_name: &str,
    code_offset: usize,
    replacement: &[u8],
) {
    let artifact = artifacts
        .classfiles
        .iter_mut()
        .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
        .unwrap();
    let code = {
        let mut reader = Reader::new(&artifact.classfile_bytes);
        let class = ClassFile::decode(&mut reader).unwrap();
        let method = class
            .methods
            .iter()
            .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == method_name)
            .unwrap();
        let [Attribute::Code(code)] = method.attributes.as_slice() else {
            panic!("CounterOwner method has one Code attribute");
        };
        code.code.to_vec()
    };
    assert!(code_offset + replacement.len() <= code.len());
    let positions = artifact
        .classfile_bytes
        .windows(code.len())
        .enumerate()
        .filter_map(|(index, bytes)| (bytes == code).then_some(index))
        .collect::<Vec<_>>();
    let [code_offset_in_class] = positions.as_slice() else {
        panic!("CounterOwner method Code occurs exactly once in class bytes");
    };
    artifact.classfile_bytes[code_offset_in_class + code_offset
        ..code_offset_in_class + code_offset + replacement.len()]
        .copy_from_slice(replacement);
}

fn mutate_fieldref_owner(
    artifacts: &mut JvmTastyBatchArtifacts,
    field_ref: ConstantPoolIndex,
    owner: ConstantPoolIndex,
) {
    let artifact = artifacts
        .classfiles
        .iter_mut()
        .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
        .unwrap();
    let (class_index, name_and_type_index, constant_pool_end) = {
        let mut reader = Reader::new(&artifact.classfile_bytes);
        let class = ClassFile::decode(&mut reader).unwrap();
        let ConstantPoolEntry::Fieldref {
            class_index,
            name_and_type_index,
        } = class.constant_pool.get(field_ref).unwrap()
        else {
            panic!("initializer references CONSTANT_Fieldref");
        };
        let mut reader = Reader::new(&artifact.classfile_bytes);
        reader.read_bytes(8).unwrap();
        ConstantPool::decode(&mut reader).unwrap();
        (*class_index, *name_and_type_index, reader.position())
    };
    let encoding = [
        9,
        (class_index.0 >> 8) as u8,
        class_index.0 as u8,
        (name_and_type_index.0 >> 8) as u8,
        name_and_type_index.0 as u8,
    ];
    let positions = artifact.classfile_bytes[..constant_pool_end]
        .windows(encoding.len())
        .enumerate()
        .filter_map(|(index, bytes)| (bytes == encoding).then_some(index))
        .collect::<Vec<_>>();
    let [entry_offset] = positions.as_slice() else {
        panic!("initializer Fieldref constant pool entry occurs exactly once");
    };
    artifact.classfile_bytes[*entry_offset + 1..*entry_offset + 3]
        .copy_from_slice(&owner.0.to_be_bytes());
}

fn mutate_fieldref_descriptor(
    artifacts: &mut JvmTastyBatchArtifacts,
    field_ref: ConstantPoolIndex,
    descriptor: &str,
) {
    let artifact = artifacts
        .classfiles
        .iter_mut()
        .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
        .unwrap();
    let (name_index, descriptor_index, constant_pool_end, constant_pool_count) = {
        let mut reader = Reader::new(&artifact.classfile_bytes);
        let class = ClassFile::decode(&mut reader).unwrap();
        let ConstantPoolEntry::Fieldref {
            name_and_type_index,
            ..
        } = class.constant_pool.get(field_ref).unwrap()
        else {
            panic!("initializer references CONSTANT_Fieldref");
        };
        let ConstantPoolEntry::NameAndType {
            name_index,
            descriptor_index,
        } = class.constant_pool.get(*name_and_type_index).unwrap()
        else {
            panic!("initializer Fieldref points to CONSTANT_NameAndType");
        };
        let mut reader = Reader::new(&artifact.classfile_bytes);
        let header = reader.read_bytes(10).unwrap();
        let count = u16::from_be_bytes([header[8], header[9]]);
        let mut reader = Reader::new(&artifact.classfile_bytes);
        reader.read_bytes(8).unwrap();
        ConstantPool::decode(&mut reader).unwrap();
        (*name_index, *descriptor_index, reader.position(), count)
    };
    assert!(descriptor.is_ascii());
    let descriptor_bytes = descriptor.as_bytes();
    let encoded_utf8 = [
        vec![
            1,
            (descriptor_bytes.len() >> 8) as u8,
            descriptor_bytes.len() as u8,
        ],
        descriptor_bytes.to_vec(),
    ]
    .concat();
    artifact
        .classfile_bytes
        .splice(constant_pool_end..constant_pool_end, encoded_utf8);
    let new_constant_pool_end = constant_pool_end + descriptor_bytes.len() + 3;
    let new_count = constant_pool_count + 1;
    artifact.classfile_bytes[8..10].copy_from_slice(&new_count.to_be_bytes());

    let name_and_type = [
        12,
        (name_index.0 >> 8) as u8,
        name_index.0 as u8,
        (descriptor_index.0 >> 8) as u8,
        descriptor_index.0 as u8,
    ];
    let positions = artifact.classfile_bytes[..new_constant_pool_end]
        .windows(name_and_type.len())
        .enumerate()
        .filter_map(|(index, bytes)| (bytes == name_and_type).then_some(index))
        .collect::<Vec<_>>();
    let [entry_offset] = positions.as_slice() else {
        panic!("initializer NameAndType constant pool entry occurs exactly once");
    };
    let new_descriptor_index = ConstantPoolIndex(constant_pool_count);
    artifact.classfile_bytes[*entry_offset + 3..*entry_offset + 5]
        .copy_from_slice(&new_descriptor_index.0.to_be_bytes());
}

fn mutate_declared_field_descriptor(artifacts: &mut JvmTastyBatchArtifacts, descriptor: &str) {
    let artifact = artifacts
        .classfiles
        .iter_mut()
        .find(|artifact| artifact.classfile_path == "example/CounterOwner.class")
        .unwrap();
    let (descriptor_index, original, constant_pool_count) = {
        let mut reader = Reader::new(&artifact.classfile_bytes);
        let class = ClassFile::decode(&mut reader).unwrap();
        let [field] = class.fields.as_slice() else {
            panic!("CounterOwner has exactly one declared field");
        };
        (
            field.descriptor_index,
            class
                .constant_pool
                .utf8(field.descriptor_index)
                .unwrap()
                .to_owned(),
            {
                let mut reader = Reader::new(&artifact.classfile_bytes);
                let header = reader.read_bytes(10).unwrap();
                u16::from_be_bytes([header[8], header[9]])
            },
        )
    };
    assert!(descriptor.is_ascii());
    assert_eq!(descriptor.len(), original.len());

    let bytes = &mut artifact.classfile_bytes;
    let mut cursor = 10usize;
    let mut index = 1u16;
    let mut replaced = false;
    while index < constant_pool_count {
        let tag = bytes[cursor];
        cursor += 1;
        match tag {
            1 => {
                let length = usize::from(u16::from_be_bytes([bytes[cursor], bytes[cursor + 1]]));
                cursor += 2;
                if index == descriptor_index.0 {
                    assert_eq!(&bytes[cursor..cursor + length], original.as_bytes());
                    bytes[cursor..cursor + length].copy_from_slice(descriptor.as_bytes());
                    replaced = true;
                }
                cursor += length;
            }
            3 | 4 | 9 | 10 | 11 | 12 | 17 | 18 => cursor += 4,
            5 | 6 => {
                cursor += 8;
                index += 1;
            }
            7 | 8 | 16 | 19 | 20 => cursor += 2,
            15 => cursor += 3,
            other => panic!("unexpected constant-pool tag {other}"),
        }
        index += 1;
    }
    assert!(replaced, "declared inner descriptor UTF8 was replaced");
}

#[test]
fn factory_batch_contract_rejects_wrong_result_abi_target_and_partial_pairs() {
    with_paired_jvm_tasty_batch_plan(
        COUNTER_FACTORY,
        "tests/fixtures/jvm_tasty_cross_class_factories/CounterFactory.scala",
        SourceId::from_index(1694),
        |source_batch| {
            let plans = source_batch
                .classes
                .iter()
                .map(|class| class.tasty_plan)
                .collect::<Vec<_>>();
            let validated = validate_jvm_tasty_batch(source_batch.jvm_unit, &plans).unwrap();
            assert_eq!(source_batch.constructor_call_proofs.len(), 1);
            let valid = encode_batch_for_contract_test(&source_batch);
            validate_jvm_tasty_batch_artifacts(&validated, valid.clone()).unwrap();

            let mut wrong_result = valid.clone();
            let factory = wrong_result
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/CounterFactory.class")
                .unwrap();
            let mut reader = Reader::new(&factory.classfile_bytes);
            let mut class = ClassFile::decode(&mut reader).unwrap();
            let constructor_descriptor = class
                .methods
                .iter()
                .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "<init>")
                .unwrap()
                .descriptor_index;
            let create_index = class
                .methods
                .iter()
                .position(|method| class.constant_pool.utf8(method.name_index).unwrap() == "create")
                .unwrap();
            class.methods[create_index].descriptor_index = constructor_descriptor;
            factory.classfile_bytes = class.encode().unwrap();
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_result),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "member ABI",
                    ..
                })
            ));

            let mut wrong_allocation_owner = valid.clone();
            let factory = wrong_allocation_owner
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/CounterFactory.class")
                .unwrap();
            let (code_bytes, wrong_owner) = {
                let mut reader = Reader::new(&factory.classfile_bytes);
                let class = ClassFile::decode(&mut reader).unwrap();
                let create = class
                    .methods
                    .iter()
                    .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "create")
                    .unwrap();
                let [Attribute::Code(code)] = create.attributes.as_slice() else {
                    panic!("factory create has one Code attribute");
                };
                (code.code.to_vec(), class.this_class.0)
            };
            let allocation = factory
                .classfile_bytes
                .windows(code_bytes.len())
                .position(|window| window == code_bytes)
                .expect("the factory create instructions appear in the class bytes");
            factory.classfile_bytes[allocation + 1..allocation + 3]
                .copy_from_slice(&wrong_owner.to_be_bytes());
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_allocation_owner),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "cross-class invocation",
                    ..
                })
            ));

            let mut missing_counter = valid.clone();
            missing_counter
                .classfiles
                .retain(|artifact| artifact.classfile_path != "example/Counter.class");
            missing_counter
                .sidecars
                .retain(|artifact| artifact.tasty_path != "example/Counter.tasty");
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, missing_counter),
                Err(JvmTastyContractError::BatchArtifactPaths {
                    reason: "missing expected class-file path",
                    path,
                }) if path == "example/Counter.class"
            ));
        },
    )
    .unwrap();
}

#[test]
fn factory_batch_contract_rejects_missing_dup_wrong_seed_slot_and_constructor_ref() {
    with_paired_jvm_tasty_batch_plan(
        COUNTER_FACTORY,
        "tests/fixtures/jvm_tasty_cross_class_factories/CounterFactory.scala",
        SourceId::from_index(1695),
        |source_batch| {
            let plans = source_batch
                .classes
                .iter()
                .map(|class| class.tasty_plan)
                .collect::<Vec<_>>();
            let validated = validate_jvm_tasty_batch(source_batch.jvm_unit, &plans).unwrap();
            let valid = encode_batch_for_contract_test(&source_batch);
            let factory_bytes = &valid
                .classfiles
                .iter()
                .find(|artifact| artifact.classfile_path == "example/CounterFactory.class")
                .unwrap()
                .classfile_bytes;

            let mut missing_dup = valid.clone();
            replace_factory_code_bytes(&mut missing_dup, "create", 3, &[0x00]);
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, missing_dup),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "cross-class invocation",
                    ..
                })
            ));

            let mut wrong_seed_slot = valid.clone();
            replace_factory_code_bytes(&mut wrong_seed_slot, "create", 4, &[0x1a]);
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_seed_slot),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "cross-class invocation",
                    ..
                })
            ));

            let mut reader = Reader::new(factory_bytes);
            let factory = ClassFile::decode(&mut reader).unwrap();
            let constructor = factory
                .methods
                .iter()
                .find(|method| factory.constant_pool.utf8(method.name_index).unwrap() == "<init>")
                .unwrap();
            let [Attribute::Code(constructor_code)] = constructor.attributes.as_slice() else {
                panic!("Factory constructor has one Code attribute");
            };
            assert_eq!(&constructor_code.code[..2], &[0x2a, 0xb7]);
            let wrong_constructor_ref = [constructor_code.code[2], constructor_code.code[3]];
            let mut wrong_constructor = valid.clone();
            replace_factory_code_bytes(&mut wrong_constructor, "create", 6, &wrong_constructor_ref);
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_constructor),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 1,
                    phase: "cross-class invocation",
                    ..
                })
            ));
        },
    )
    .unwrap();
}

#[test]
fn nested_constructor_batch_contract_rejects_wrong_constructor_reference_and_stack_bound() {
    with_paired_jvm_tasty_batch_plan(
        NESTED_CONSTRUCTOR_BATCH,
        "NestedConstructorCalls.scala",
        SourceId::from_index(18191),
        |source_batch| {
            let plans = source_batch
                .classes
                .iter()
                .map(|class| class.tasty_plan)
                .collect::<Vec<_>>();
            let validated = validate_jvm_tasty_batch(source_batch.jvm_unit, &plans).unwrap();
            let valid = encode_batch_for_contract_test(&source_batch);
            validate_jvm_tasty_batch_artifacts(&validated, valid.clone()).unwrap();

            let factory = valid
                .classfiles
                .iter()
                .find(|artifact| artifact.classfile_path == "example/CounterOwnerFactory.class")
                .unwrap();
            let mut reader = Reader::new(&factory.classfile_bytes);
            let class = ClassFile::decode(&mut reader).unwrap();
            let create = class
                .methods
                .iter()
                .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == "create")
                .unwrap();
            let [Attribute::Code(code)] = create.attributes.as_slice() else {
                panic!("Factory.create has one Code attribute");
            };
            assert_eq!(code.max_stack, 5);
            let nested_constructor_ref = [code.code[10], code.code[11]];
            let outer_constructor_ref = [code.code[13], code.code[14]];
            assert_ne!(nested_constructor_ref, outer_constructor_ref);

            let mut wrong_constructor = valid.clone();
            replace_class_method_code_bytes(
                &mut wrong_constructor,
                "example/CounterOwnerFactory.class",
                "create",
                10,
                &outer_constructor_ref,
            );
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, wrong_constructor),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 2,
                    phase: "cross-class invocation",
                    ..
                })
            ));

            let mut underreported_stack = valid;
            let factory = underreported_stack
                .classfiles
                .iter_mut()
                .find(|artifact| artifact.classfile_path == "example/CounterOwnerFactory.class")
                .unwrap();
            let mut reader = Reader::new(&factory.classfile_bytes);
            let mut class = ClassFile::decode(&mut reader).unwrap();
            let create_index = class
                .methods
                .iter()
                .position(|method| class.constant_pool.utf8(method.name_index).unwrap() == "create")
                .unwrap();
            let [Attribute::Code(code)] = class.methods[create_index].attributes.as_mut_slice()
            else {
                panic!("Factory.create has one Code attribute");
            };
            code.max_stack = 0;
            factory.classfile_bytes = class.encode().unwrap();
            assert!(matches!(
                validate_jvm_tasty_batch_artifacts(&validated, underreported_stack),
                Err(JvmTastyContractError::BatchArtifact {
                    class_index: 2,
                    phase: "cross-class invocation",
                    ..
                })
            ));
        },
    )
    .unwrap();
}

fn replace_factory_code_bytes(
    artifacts: &mut JvmTastyBatchArtifacts,
    method_name: &str,
    code_offset: usize,
    replacement: &[u8],
) {
    replace_class_method_code_bytes(
        artifacts,
        "example/CounterFactory.class",
        method_name,
        code_offset,
        replacement,
    );
}

fn replace_class_method_code_bytes(
    artifacts: &mut JvmTastyBatchArtifacts,
    classfile_path: &str,
    method_name: &str,
    code_offset: usize,
    replacement: &[u8],
) {
    let artifact = artifacts
        .classfiles
        .iter_mut()
        .find(|artifact| artifact.classfile_path == classfile_path)
        .unwrap();
    let mut reader = Reader::new(&artifact.classfile_bytes);
    let class = ClassFile::decode(&mut reader).unwrap();
    let method = class
        .methods
        .iter()
        .find(|method| class.constant_pool.utf8(method.name_index).unwrap() == method_name)
        .unwrap();
    let [Attribute::Code(code)] = method.attributes.as_slice() else {
        panic!("Factory method has one Code attribute");
    };
    let code_bytes = code.code.to_vec();
    drop(class);
    assert!(code_offset + replacement.len() <= code_bytes.len());
    let offsets = artifact
        .classfile_bytes
        .windows(code_bytes.len())
        .enumerate()
        .filter_map(|(offset, bytes)| (bytes == code_bytes).then_some(offset))
        .collect::<Vec<_>>();
    let [offset] = offsets.as_slice() else {
        panic!("Factory method Code bytes occur once in the encoded class");
    };
    artifact.classfile_bytes[*offset + code_offset..*offset + code_offset + replacement.len()]
        .copy_from_slice(replacement);
}

#[test]
fn whole_source_sequence_rejects_joint_truncation_and_joint_reordering() {
    with_paired_jvm_tasty_batch_plan(
        THREE_CLASSES,
        "CounterGauge.scala",
        SourceId::from_index(72),
        |source_batch| {
            let plans = source_batch
                .classes
                .iter()
                .map(|class| class.tasty_plan)
                .collect::<Vec<_>>();
            assert_eq!(plans.len(), 3);

            let truncated_unit = JvmCompilationUnit {
                store: source_batch.jvm_unit.store,
                typed_ast: source_batch.jvm_unit.typed_ast,
                classes: source_batch.jvm_unit.classes[..2].to_vec(),
            };
            assert!(matches!(
                validate_jvm_tasty_batch(&truncated_unit, &plans[..2]),
                Err(JvmTastyContractError::BatchShape(
                    "JVM and TASTy class lists must exactly match source package declarations in order"
                ))
            ));

            let mut reversed_classes = source_batch.jvm_unit.classes.clone();
            reversed_classes.reverse();
            let reversed_unit = JvmCompilationUnit {
                store: source_batch.jvm_unit.store,
                typed_ast: source_batch.jvm_unit.typed_ast,
                classes: reversed_classes,
            };
            let reversed_plans = [plans[2], plans[1], plans[0]];
            assert!(matches!(
                validate_jvm_tasty_batch(&reversed_unit, &reversed_plans),
                Err(JvmTastyContractError::BatchShape(
                    "JVM and TASTy class lists must exactly match source package declarations in order"
                ))
            ));
        },
    )
    .unwrap();
}

#[test]
fn batch_rejects_a_foreign_jvm_store_without_panicking() {
    with_paired_jvm_tasty_batch_plan(
        COUNTER_GAUGE,
        "CounterGauge.scala",
        SourceId::from_index(73),
        |source_batch| {
            let plans = source_batch
                .classes
                .iter()
                .map(|class| class.tasty_plan)
                .collect::<Vec<_>>();
            let foreign_store = SemanticStore::new();
            let foreign_unit = JvmCompilationUnit {
                store: &foreign_store,
                typed_ast: source_batch.jvm_unit.typed_ast,
                classes: source_batch.jvm_unit.classes.clone(),
            };
            assert!(matches!(
                validate_jvm_tasty_batch(&foreign_unit, &plans),
                Err(JvmTastyContractError::DifferentSession("semantic store"))
            ));
        },
    )
    .unwrap();
}

#[test]
fn whole_batch_rejects_wrong_tasty_order_and_duplicate_source_plan() {
    with_paired_jvm_tasty_batch_plan(
        COUNTER_GAUGE,
        "CounterGauge.scala",
        SourceId::from_index(71),
        |source_batch| {
            let plans = source_batch
                .classes
                .iter()
                .map(|class| class.tasty_plan)
                .collect::<Vec<_>>();
            let swapped = [plans[1], plans[0]];
            assert!(matches!(
                validate_jvm_tasty_batch(source_batch.jvm_unit, &swapped),
                Err(JvmTastyContractError::BatchShape(
                    "JVM and TASTy class lists must exactly match source package declarations in order"
                ))
            ));
            let duplicate = [plans[0], plans[0]];
            assert!(matches!(
                validate_jvm_tasty_batch(source_batch.jvm_unit, &duplicate),
                Err(JvmTastyContractError::BatchShape(
                    "JVM and TASTy class lists must exactly match source package declarations in order"
                ))
            ));
        },
    )
    .unwrap();
}

fn encode_batch_for_contract_test(
    source_batch: &dotty::jvm_tasty_plan::PairedJvmTastyBatchPlan<'_>,
) -> JvmTastyBatchArtifacts {
    let entries = source_batch
        .classes
        .iter()
        .map(|class| {
            let pickled = class.tasty_plan.pickle().unwrap();
            let tasty_file = TastyFile::parse_and_validate_scala_3_9(pickled.bytes()).unwrap();
            let link = TastyLinkId::from_bytes(tasty_file.header().uuid);
            let generated = emit_class_with_tasty_link(
                source_batch.jvm_unit,
                class.class,
                class.tasty_plan.plan().definitions,
                link,
            )
            .unwrap();
            (
                JvmTastyClassFileArtifact {
                    classfile_path: class.classfile_path.clone(),
                    classfile_bytes: generated.into_bytes(),
                },
                JvmTastySidecarArtifact {
                    tasty_path: class.tasty_path.clone(),
                    tasty_bytes: pickled.bytes().to_vec(),
                },
            )
        })
        .collect::<Vec<_>>();
    let (classfiles, sidecars) = entries.into_iter().unzip();
    JvmTastyBatchArtifacts {
        classfiles,
        sidecars,
    }
}

#[test]
fn one_session_counter_proves_source_tasty_and_jvm_abi_agreement() {
    with_counter_pair(COUNTER, SourceId::from_index(40), |unit, tasty| {
        let proof = validate_jvm_tasty_class(unit, tasty).unwrap();
        assert_eq!(proof.internal_name(), "example/Counter");
        assert_eq!(proof.tasty_path(), "example/Counter.tasty");
        let metadata = proof.jvm_metadata();
        assert_eq!(
            metadata.constructor().unwrap().descriptor().as_str(),
            "(I)V"
        );
        assert_eq!(metadata.fields().len(), 1);
        assert_eq!(metadata.fields()[0].descriptor(), "I");
        assert!(metadata.fields()[0].access_flags().contains(ACC_PRIVATE));
        assert!(!metadata.fields()[0].access_flags().contains(ACC_FINAL));
        assert_eq!(
            metadata
                .methods()
                .iter()
                .map(|method| (method.name(), method.descriptor().as_str()))
                .collect::<Vec<_>>(),
            [("get", "()I"), ("set", "(I)V")]
        );
    });
}

#[test]
fn unsupported_tasty_method_body_is_rejected_before_pair_proof() {
    let counter_with_loop = "package example\n\nclass Counter(start: Int):\n  private var current: Int = start\n\n  def get(): Int = current\n  def set(value: Int): Unit = while current < value do current = current + 1\n";
    with_counter_pair(
        counter_with_loop,
        SourceId::from_index(46),
        |unit, tasty| {
            assert!(tasty.pickle().is_err());
            assert!(matches!(
                validate_jvm_tasty_class(unit, tasty),
                Err(JvmTastyContractError::TastyPlan(_))
            ));
        },
    );
}

#[test]
fn independent_numeric_arena_ids_do_not_prove_shared_session_provenance() {
    with_counter_pair(COUNTER, SourceId::from_index(41), |first_unit, _| {
        with_counter_pair(COUNTER, SourceId::from_index(41), |_, second_tasty| {
            let result = validate_jvm_tasty_class(first_unit, second_tasty);
            assert!(matches!(
                result,
                Err(JvmTastyContractError::DifferentSession("semantic store"))
            ));
        });
    });
}

#[test]
fn mismatched_typed_initializer_root_is_rejected_before_a_pair_proof() {
    with_counter_pair(COUNTER, SourceId::from_index(42), |unit, tasty| {
        let class_plan = &unit.classes[0];
        let field = class_plan.fields[0];
        let mut changed_classes = unit.classes.clone();
        changed_classes[0].fields[0] = JvmFieldPlan {
            initializer: class_plan.methods[0].body,
            ..field
        };
        let changed = JvmCompilationUnit {
            store: unit.store,
            typed_ast: unit.typed_ast,
            classes: changed_classes,
        };
        let result = validate_jvm_tasty_class(&changed, tasty);
        let error = result.err().expect("mismatched root must fail");
        assert!(
            matches!(error, JvmTastyContractError::JvmPlan(_))
                || matches!(error, JvmTastyContractError::TypedRootMismatch { .. })
        );
    });
}

#[test]
fn missing_jvm_method_is_rejected_by_canonical_identity() {
    with_counter_pair(COUNTER, SourceId::from_index(44), |unit, tasty| {
        let missing = unit.classes[0].methods[0].method;
        let mut classes = unit.classes.clone();
        classes[0].methods.remove(0);
        let changed = JvmCompilationUnit {
            store: unit.store,
            typed_ast: unit.typed_ast,
            classes,
        };
        let result = validate_jvm_tasty_class(&changed, tasty);
        assert!(matches!(
            result,
            Err(JvmTastyContractError::MemberMissing {
                member,
                side: "JVM method plan"
            }) if member == missing
        ));
    });
}

#[test]
fn immutable_primitive_fields_prove_private_final_storage() {
    for (ty, initializer, descriptor) in [
        ("Int", "start", "I"),
        ("Boolean", "true", "Z"),
        ("Long", "9000000000L", "J"),
        ("Float", "-0.0f", "F"),
        ("Double", "4.9e-324", "D"),
    ] {
        let source = format!(
            "package example;class Counter(start: Int) {{private val current: {ty} = {initializer};def get(): {ty} = current}}"
        );
        with_counter_pair(&source, SourceId::from_index(45), |unit, tasty| {
            let proof = validate_jvm_tasty_class(unit, tasty).unwrap();
            let fields = proof.jvm_metadata().fields();
            assert_eq!(fields.len(), 1);
            assert_eq!(fields[0].descriptor(), descriptor);
            assert!(fields[0].access_flags().contains(ACC_PRIVATE));
            assert!(fields[0].access_flags().contains(ACC_FINAL));
        });
    }
}

#[test]
fn same_simple_class_name_keeps_distinct_package_artifact_paths() {
    for (source, expected) in [
        (
            "package left\nclass Counter(start: Int):\n  private var current: Int = start\n  def get(): Int = current\n  def set(value: Int): Unit = current = value\n",
            "left/Counter.tasty",
        ),
        (
            "package right\nclass Counter(start: Int):\n  private var current: Int = start\n  def get(): Int = current\n  def set(value: Int): Unit = current = value\n",
            "right/Counter.tasty",
        ),
    ] {
        with_counter_pair(source, SourceId::from_index(43), |unit, tasty| {
            let proof = validate_jvm_tasty_class(unit, tasty).unwrap();
            assert_eq!(proof.tasty_path(), expected);
        });
    }
}

#[test]
fn stale_classfile_link_uuid_is_rejected_against_validated_tasty_header() {
    let fixture_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/jvm_tasty_interop/scala39/example");
    let class_bytes = std::fs::read(fixture_dir.join("Counter.class")).unwrap();
    let tasty_bytes = std::fs::read(fixture_dir.join("Counter.tasty")).unwrap();
    let mut reader = Reader::new(&class_bytes);
    let class = ClassFile::decode(&mut reader).unwrap();
    validate_classfile_tasty_link(&class, &tasty_bytes).unwrap();

    let mut builder = ClassFileBuilder::new(
        "example/Counter",
        ClassFileVersion {
            major: 61,
            minor: 0,
        },
    )
    .unwrap();
    builder
        .tasty_link(TastyLinkId::from_bytes([0; TastyLinkId::LENGTH]))
        .unwrap();
    let stale_bytes = builder.encode().unwrap();
    let mut stale_reader = Reader::new(&stale_bytes);
    let stale = ClassFile::decode(&mut stale_reader).unwrap();
    assert!(matches!(
        validate_classfile_tasty_link(&stale, &tasty_bytes),
        Err(JvmTastyContractError::StaleTastyLink { .. })
    ));
}

#[test]
fn immutable_local_pair_scala_oracle_links_reject_missing_stale_and_malformed_controls() {
    let fixture_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/jvm_tasty_immutable_reference_local_pair/scala39/primary/example");
    let class_bytes = std::fs::read(fixture_dir.join("PairFactory.class")).unwrap();
    let tasty_bytes = std::fs::read(fixture_dir.join("PairFactory.tasty")).unwrap();
    let mut reader = Reader::new(&class_bytes);
    let class = ClassFile::decode(&mut reader).unwrap();
    validate_classfile_tasty_link(&class, &tasty_bytes).unwrap();

    let missing_builder = ClassFileBuilder::new(
        "example/PairFactory",
        ClassFileVersion {
            major: 65,
            minor: 0,
        },
    )
    .unwrap();
    let missing_bytes = missing_builder.encode().unwrap();
    let mut missing_reader = Reader::new(&missing_bytes);
    let missing = ClassFile::decode(&mut missing_reader).unwrap();
    assert!(matches!(
        validate_classfile_tasty_link(&missing, &tasty_bytes),
        Err(JvmTastyContractError::MissingTastyLink { .. })
    ));

    let mut stale_builder = ClassFileBuilder::new(
        "example/PairFactory",
        ClassFileVersion {
            major: 65,
            minor: 0,
        },
    )
    .unwrap();
    stale_builder
        .tasty_link(TastyLinkId::from_bytes([0; TastyLinkId::LENGTH]))
        .unwrap();
    let stale_bytes = stale_builder.encode().unwrap();
    let mut stale_reader = Reader::new(&stale_bytes);
    let stale = ClassFile::decode(&mut stale_reader).unwrap();
    assert!(matches!(
        validate_classfile_tasty_link(&stale, &tasty_bytes),
        Err(JvmTastyContractError::StaleTastyLink { .. })
    ));
    assert!(matches!(
        validate_classfile_tasty_link(&class, &tasty_bytes[..5]),
        Err(JvmTastyContractError::InvalidTastyFile { .. })
    ));
}

fn with_counter_pair<R>(
    source_text: &str,
    source: SourceId,
    check: impl FnOnce(
        &JvmCompilationUnit<'_>,
        &dotty_tasty_pickler::ValidatedClassStatePlan<'_, '_>,
    ) -> R,
) -> R {
    let mut store = SemanticStore::new();
    let definitions = Definitions::bootstrap(&mut store);
    let scanner = ContextualScanner::new(source_text).unwrap();
    assert!(scanner.diagnostics().is_empty());
    let parsed = parse_compilation_unit(
        SourceText::new(source_text).unwrap(),
        source,
        scanner,
        &mut store.names,
    );
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    let mut packages = Packages::new();
    let index = match name_compilation_unit_with_diagnostics(
        &parsed.ast,
        parsed.root,
        source,
        "Counter.scala",
        SourceParseStatus::Clean,
        &mut store,
        &mut packages,
    )
    .unwrap()
    {
        NamingOutcome::Named { index, diagnostics } if diagnostics.is_empty() => index,
        outcome => panic!("namer rejected Counter: {outcome:?}"),
    };
    let TreeKind::PackageDef(package) = &parsed.ast.get(parsed.root).kind else {
        panic!("expected package")
    };
    let [class_tree] = package.stats.as_slice() else {
        panic!("expected one class")
    };
    let class = index.symbol_at(source, *class_tree).unwrap();
    let TreeKind::TypeDef(class_definition) = &parsed.ast.get(*class_tree).kind else {
        panic!("expected class definition")
    };
    let TreeKind::Template(template) = &parsed.ast.get(class_definition.rhs).kind else {
        panic!("expected template")
    };
    let constructor_tree = template.constructor;
    let constructor = index.symbol_at(source, constructor_tree).unwrap();
    let TreeKind::DefDef(constructor_definition) = &parsed.ast.get(constructor_tree).kind else {
        panic!("expected constructor")
    };
    let constructor_parameters = constructor_definition
        .value_param_clauses
        .iter()
        .map(|clause| {
            clause
                .iter()
                .map(|tree| index.derived_symbol_at(constructor, source, *tree).unwrap())
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let mut typer = SourceTyper::new(
        &parsed.ast,
        source,
        &index,
        &mut store,
        definitions,
        &packages,
    );
    typer.complete_symbol(class).unwrap();
    typer.complete_symbol(constructor).unwrap();
    for parameter in constructor_parameters.iter().flatten().copied() {
        typer.complete_symbol(parameter).unwrap();
    }
    let mut tasty_members = Vec::new();
    let mut jvm_fields = Vec::new();
    let mut jvm_methods = Vec::new();
    for &tree in &template.body {
        match &parsed.ast.get(tree).kind {
            TreeKind::ValDef(definition) => {
                let symbol = index.symbol_at(source, tree).unwrap();
                assert_eq!(typer.store().symbols.get(symbol).kind, SymbolKind::Field);
                typer.complete_symbol(symbol).unwrap();
                let declared_type = match typer.store().symbols.get(symbol).info {
                    dotty_core::SymbolInfo::Complete(ty) => ty,
                    info => panic!("field type incomplete: {info:?}"),
                };
                let rhs = definition.rhs.expect("Counter field initializer");
                let context = typer.field_initializer_context_for(symbol).unwrap();
                let typed_initializer = typer
                    .type_expression_expected(rhs, context, declared_type)
                    .unwrap();
                tasty_members.push(ClassMemberPicklePlan::Field(ClassFieldPicklePlan {
                    symbol,
                    source_tree: tree,
                    typed_initializer,
                    declared_type,
                }));
                jvm_fields.push(JvmFieldPlan {
                    field: symbol,
                    source_visibility: JvmFieldSourceVisibility::PlainPrivate,
                    initializer: Some(typed_initializer),
                });
            }
            TreeKind::DefDef(definition) => {
                let symbol = index.symbol_at(source, tree).unwrap();
                if symbol == constructor {
                    continue;
                }
                typer.complete_symbol(symbol).unwrap();
                let params = definition
                    .value_param_clauses
                    .iter()
                    .flatten()
                    .map(|tree| index.symbol_at(source, *tree).unwrap())
                    .collect::<Vec<_>>();
                let rhs = definition.rhs.expect("method RHS");
                let context = typer.expression_context_for(symbol).unwrap();
                let body = typer.type_expression(rhs, context).unwrap();
                tasty_members.push(ClassMemberPicklePlan::Method {
                    symbol,
                    source_tree: tree,
                });
                jvm_methods.push(JvmMethodPlan {
                    method: symbol,
                    parameters: params,
                    locals: Vec::new(),
                    body: Some(body),
                });
            }
            _ => panic!("unsupported Counter member"),
        }
    }
    let jvm_constructor = JvmPrimaryConstructorPlan::from_source(
        class,
        constructor,
        constructor_parameters.iter().flatten().copied().collect(),
        &parsed.ast,
        &index,
    )
    .unwrap();
    let typed_bindings = |source, tree| typer.source_typed_index().get(source, tree);
    let tasty_input = ClassStatePicklePlan {
        store: typer.store(),
        definitions: &definitions,
        source_ast: &parsed.ast,
        typed_ast: typer.typed_ast(),
        source_index: &index,
        typed_bindings: &typed_bindings,
        source: SourceMetadata {
            id: source,
            name: "Counter.scala".into(),
        },
        class,
        class_tree: *class_tree,
        constructor: PrimaryConstructorInputPlan {
            symbol: constructor,
            source_tree: constructor_tree,
            parameter_clauses: constructor_parameters,
        },
        members: &tasty_members,
    };
    let validated_tasty = tasty_input.validate().unwrap();
    let unit = JvmCompilationUnit {
        store: typer.store(),
        typed_ast: typer.typed_ast(),
        classes: vec![JvmClassPlan {
            class,
            methods: jvm_methods,
            fields: jvm_fields,
            initialization: JvmClassInitializationPlan::PrimaryConstructor(jvm_constructor),
        }],
    };
    check(&unit, &validated_tasty)
}
