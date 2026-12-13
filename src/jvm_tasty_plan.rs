//! One-session planning for the audited JVM/TASTy class-state overlap.
//!
//! The coordinator is deliberately callback-scoped: both producer plans borrow
//! one frontend session, so callers inspect or consume the validated plans
//! while that session is alive. This module never emits bytes or writes files.

use std::error::Error;
use std::fmt;

use dotty_core::ast::{TreeKind, Untyped, VisibilitySyntax};
use dotty_core::{
    Definitions, Packages, SemanticStore, SourceId, SourceText, SourceTypedIndex, SymbolFlags,
    SymbolId, SymbolInfo, SymbolKind, TreeId, Type, TypeId, TypeRefTarget,
};
use dotty_jvm::{
    JvmClassInitializationPlan, JvmClassPlan, JvmCompilationUnit, JvmFieldPlan,
    JvmFieldSourceVisibility, JvmLocalBinding, JvmMethodPlan, JvmPrimaryConstructorPlan,
};
use dotty_jvm_tasty_contract::{JvmTastyContractError, ValidatedJvmTastyClass};
use dotty_lexer::ContextualScanner;
use dotty_namer::{NamingOutcome, SourceParseStatus, name_compilation_unit_with_diagnostics};
use dotty_parser::parse_compilation_unit;
use dotty_tasty_pickler::{
    ClassFieldPicklePlan, ClassMemberPicklePlan, ClassStatePicklePlan,
    ConditionalLocalReferenceSelectionBinding, DirectFormalConstructorCallPairBinding,
    FormalLocalConstructorCallArgumentBinding, FormalLocalConstructorCallArgumentOrigin,
    FormalLocalConstructorCallPairBinding, LocalCounterInitializerBinding,
    LocalReceiverUnitCallBinding, LocalReferenceAliasBinding, LocalValueBinding,
    MutableCounterLocalInitializerBinding, MutableCounterReferenceAssignmentBinding,
    NestedConstructorCallBinding, NestedConstructorCallPairBinding,
    OrderedConstructorCallArgumentBinding, OrderedConstructorCallArgumentOrigin,
    OrderedConstructorCallArgumentPairBinding, PickleError, PlannedCallBinding,
    PrimaryConstructorInputPlan, SourceMetadata, SourceTypedBindings, ValidatedClassStatePlan,
};
use dotty_typer::{SourceTyper, TyperError};

use crate::jvm_tasty_cross_class::{
    CrossClassConstructorCallProofInput, ImmutableLocalConditionalReferenceSelectionProofInput,
    ImmutableLocalInitializerPairProofInput, ValidatedCrossClassConstructorCallProof,
    ValidatedMutableLocalReferenceReassignmentProof,
    validate_cross_class_constructor_call_proofs_with_typer,
    validate_immutable_local_conditional_reference_selection_proof,
};

/// Projects only the exact mutable declaration roots from the validated #2299
/// proof. The borrowed receipt carries no Assign, setter, or paired-producer
/// authorization.
pub fn mutable_local_reference_declaration_binding(
    proof: &ValidatedMutableLocalReferenceReassignmentProof<'_>,
) -> MutableCounterLocalInitializerBinding {
    let source_declarations = proof.source_declarations();
    let typed_declarations = proof.typed_declarations();
    let source_initializers = proof.source_initializers();
    let typed_initializers = proof.typed_initializers();
    MutableCounterLocalInitializerBinding {
        source_id: proof.source_id(),
        owner: proof.owner(),
        method: proof.method(),
        scope: proof.scope(),
        source_block: proof.source_block(),
        typed_block: proof.typed_block(),
        prefix_source_declarations: [source_declarations[0], source_declarations[1]],
        prefix_typed_declarations: [typed_declarations[0], typed_declarations[1]],
        prefix_locals: proof.prefix_locals(),
        source_declaration: source_declarations[2],
        typed_declaration: typed_declarations[2],
        source_initializer: source_initializers[2],
        typed_initializer: typed_initializers[2],
        local: proof.selected(),
        target: proof.initializer_target(),
        local_type: proof.local_type(),
    }
}

/// Projects the exact original assignment roots from the validated #2299
/// proof. This receipt authorizes only the frozen `selected = second` node.
pub fn mutable_local_reference_assignment_binding(
    proof: &ValidatedMutableLocalReferenceReassignmentProof<'_>,
) -> MutableCounterReferenceAssignmentBinding {
    MutableCounterReferenceAssignmentBinding {
        source_id: proof.source_id(),
        owner: proof.owner(),
        method: proof.method(),
        scope: proof.scope(),
        source_block: proof.source_block(),
        typed_block: proof.typed_block(),
        source_assignment: proof.source_assignment(),
        typed_assignment: proof.typed_assignment(),
        source_lhs: proof.source_assignment_lhs(),
        typed_lhs: proof.typed_assignment_lhs(),
        source_rhs: proof.source_assignment_rhs(),
        typed_rhs: proof.typed_assignment_rhs(),
        local: proof.selected(),
        rhs_local: proof.assigned_target(),
        second_local: proof.semantic_originals()[1],
        local_type: proof.local_type(),
    }
}

/// Errors are tagged by the frontend or producer stage that rejected the
/// source. The debug-form payload retains the stage's exact diagnostic data.
#[derive(Debug)]
pub enum PairedPlanError {
    /// Source text could not be represented by the frontend source model.
    SourceText(String),
    /// Scanning failed or produced diagnostics outside the admitted source shape.
    Lexing(String),
    /// Parsing produced diagnostics outside the admitted source shape.
    Parsing(String),
    /// Declaration entry rejected the source batch.
    Naming(String),
    /// The source is outside the explicitly supported paired-planning subset.
    UnsupportedSourceShape(&'static str),
    /// Signature completion or expression typing rejected the source.
    Typer(TyperError),
    /// The JVM backend rejected the canonical compilation plan.
    Jvm(dotty_jvm::JvmCodegenError),
    /// Semantic TASTy plan validation or projection failed.
    Tasty(PickleError),
    /// The JVM and semantic TASTy plans disagree on canonical identities or ABI.
    Contract(JvmTastyContractError),
    /// A batch member was rejected at a specific source declaration and
    /// planning phase. The batch API never returns earlier successful plans.
    BatchClass {
        /// Zero-based class index in the ordered planning batch.
        class_index: usize,
        /// Phase-local declaration location: class-tree arena index during class
        /// planning, or zero-based body-member ordinal during member planning.
        declaration_index: usize,
        /// Compiler or validation phase that rejected this batch.
        phase: &'static str,
        /// Owned diagnostic description retained after the failed planning attempt.
        reason: String,
    },
    /// A source unit cannot be represented by the bounded batch planner.
    BatchShape(&'static str),
    /// A validation failure applies to the complete source batch rather than
    /// to one class plan, so it cannot be attributed to a class receipt.
    BatchUnit {
        /// Compiler or validation phase that rejected this batch.
        phase: &'static str,
        /// Owned diagnostic description retained after the failed planning attempt.
        reason: String,
    },
}

impl fmt::Display for PairedPlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot build paired JVM/TASTy plans: {self:?}")
    }
}

impl Error for PairedPlanError {}

/// Validated, borrowed plans for one class from a single canonical source
/// session. Its references are valid only inside
/// [`with_paired_jvm_tasty_class_plan`]'s callback.
pub struct PairedJvmTastyClassPlan<'session> {
    /// The complete producer input for JVM lowering.
    pub jvm_unit: &'session JvmCompilationUnit<'session>,
    /// The complete producer input for semantic TASTy pickling.
    pub tasty_plan: &'session ValidatedClassStatePlan<'session, 'session>,
    /// Cross-producer proof over the exact borrowed plans above.
    pub compatibility: ValidatedJvmTastyClass<'session, 'session, 'session, 'session>,
    /// Canonical source class symbol.
    pub class: SymbolId,
    /// Canonical source primary-constructor symbol.
    pub constructor: SymbolId,
    /// Frontend source identity for this borrowed session.
    pub source_id: SourceId,
    /// Field and method symbols in source declaration order.
    pub source_member_order: Vec<SymbolId>,
    /// Relative artifact paths intended by the validated plans.
    pub classfile_path: String,
    /// Relative .tasty sidecar path associated with the JVM class.
    pub tasty_path: String,
}

/// One class's receipt within an ordered multi-class planning batch.
///
/// Its proof and TASTy plan are borrowed from the same callback-scoped batch
/// session and are in the same index as [`PairedJvmTastyBatchPlan::jvm_unit`.
pub struct PairedJvmTastyBatchClass<'batch> {
    /// Class-scoped proof validated against the complete shared JVM unit.
    pub compatibility: &'batch ValidatedJvmTastyClass<'batch, 'batch, 'batch, 'batch>,
    /// Complete class-scoped producer input for semantic TASTy pickling.
    pub tasty_plan: &'batch ValidatedClassStatePlan<'batch, 'batch>,
    /// Canonical source class symbol.
    pub class: SymbolId,
    /// Canonical source primary-constructor symbol.
    pub constructor: SymbolId,
    /// Canonical fields and methods in source declaration order.
    pub source_member_order: Vec<SymbolId>,
    /// Relative class-file path intended by the validated plans.
    pub classfile_path: String,
    /// Relative per-class TASTy path established by issue #1652.
    pub tasty_path: String,
}

/// Ordered read-only batch view over one real source frontend session.
pub struct PairedJvmTastyBatchPlan<'batch> {
    /// One complete JVM unit containing every source class in source order.
    pub jvm_unit: &'batch JvmCompilationUnit<'batch>,
    /// One class-scoped TASTy and cross-ABI receipt per source class, ordered
    /// identically to `jvm_unit.classes`.
    pub classes: &'batch [PairedJvmTastyBatchClass<'batch>],
    /// Source identity shared by every class in this compilation unit.
    pub source_id: SourceId,
    /// Canonical source/typed constructor-call proofs, ordered by source class
    /// and method declaration. Detection is structural, not name-based.
    pub constructor_call_proofs: &'batch [ValidatedCrossClassConstructorCallProof<'batch>],
}

struct BatchClassSource {
    tree: TreeId<Untyped>,
    class: SymbolId,
    constructor_tree: TreeId<Untyped>,
    constructor: SymbolId,
    constructor_parameters: Vec<Vec<SymbolId>>,
}

struct BatchSourceTypedBindings<'a> {
    index: &'a SourceTypedIndex,
    planned_classes: Vec<SymbolId>,
    planned_methods: Vec<SymbolId>,
    nested_constructor_calls: Vec<(SourceId, SymbolId, NestedConstructorCallBinding)>,
    nested_constructor_call_pairs: Vec<(SourceId, SymbolId, NestedConstructorCallPairBinding)>,
    direct_formal_constructor_call_pairs:
        Vec<(SourceId, SymbolId, DirectFormalConstructorCallPairBinding)>,
    ordered_constructor_call_argument_pairs: Vec<(
        SourceId,
        SymbolId,
        OrderedConstructorCallArgumentPairBinding,
    )>,
    planned_calls: Vec<(SourceId, SymbolId, PlannedCallBinding)>,
    local_values: Vec<(SourceId, SymbolId, LocalValueBinding)>,
    pattern_values: Vec<(SourceId, SymbolId, LocalValueBinding)>,
    local_counter_initializers: Vec<(SourceId, SymbolId, LocalCounterInitializerBinding)>,
    mutable_counter_local_initializers:
        Vec<(SourceId, SymbolId, MutableCounterLocalInitializerBinding)>,
    mutable_counter_assignments:
        Vec<(SourceId, SymbolId, MutableCounterReferenceAssignmentBinding)>,
    local_reference_aliases: Vec<(SourceId, SymbolId, LocalReferenceAliasBinding)>,
    conditional_local_reference_selections: Vec<(
        SourceId,
        SymbolId,
        ConditionalLocalReferenceSelectionBinding,
    )>,
    local_receiver_unit_calls: Vec<(SourceId, SymbolId, LocalReceiverUnitCallBinding)>,
    local_receiver_unit_call_pairs: Vec<(SourceId, SymbolId, [LocalReceiverUnitCallBinding; 2])>,
    formal_local_constructor_call_pairs:
        Vec<(SourceId, SymbolId, FormalLocalConstructorCallPairBinding)>,
}

impl SourceTypedBindings for BatchSourceTypedBindings<'_> {
    fn typed_at(
        &self,
        source: SourceId,
        tree: TreeId<Untyped>,
    ) -> Option<TreeId<dotty_core::Typed>> {
        self.index.get(source, tree)
    }

    fn planned_class_symbols(&self) -> &[SymbolId] {
        &self.planned_classes
    }

    fn planned_method_symbols(&self) -> &[SymbolId] {
        &self.planned_methods
    }

    fn nested_constructor_call(
        &self,
        source: SourceId,
        method: SymbolId,
    ) -> Option<NestedConstructorCallBinding> {
        self.nested_constructor_calls
            .iter()
            .find_map(|(proof_source, proof_method, binding)| {
                (*proof_source == source && *proof_method == method).then_some(*binding)
            })
    }

    fn nested_constructor_call_pair(
        &self,
        source: SourceId,
        method: SymbolId,
    ) -> Option<NestedConstructorCallPairBinding> {
        self.nested_constructor_call_pairs.iter().find_map(
            |(proof_source, proof_method, bindings)| {
                (*proof_source == source && *proof_method == method).then_some(*bindings)
            },
        )
    }

    fn direct_formal_constructor_call_pair(
        &self,
        source: SourceId,
        method: SymbolId,
    ) -> Option<DirectFormalConstructorCallPairBinding> {
        self.direct_formal_constructor_call_pairs.iter().find_map(
            |(proof_source, proof_method, bindings)| {
                (*proof_source == source && *proof_method == method).then_some(*bindings)
            },
        )
    }

    fn ordered_constructor_call_argument_pair(
        &self,
        source: SourceId,
        method: SymbolId,
    ) -> Option<OrderedConstructorCallArgumentPairBinding> {
        self.ordered_constructor_call_argument_pairs
            .iter()
            .find_map(|(proof_source, proof_method, bindings)| {
                (*proof_source == source && *proof_method == method).then_some(*bindings)
            })
    }

    fn planned_call(&self, source: SourceId, method: SymbolId) -> Option<PlannedCallBinding> {
        self.planned_calls
            .iter()
            .find_map(|(proof_source, proof_method, binding)| {
                (*proof_source == source && *proof_method == method).then_some(*binding)
            })
    }

    fn local_value_bindings(&self, source: SourceId, method: SymbolId) -> Vec<LocalValueBinding> {
        self.local_values
            .iter()
            .filter_map(|(binding_source, binding_method, binding)| {
                (*binding_source == source && *binding_method == method).then_some(*binding)
            })
            .collect()
    }

    fn pattern_value_bindings(&self, source: SourceId, method: SymbolId) -> Vec<LocalValueBinding> {
        self.pattern_values
            .iter()
            .filter_map(|(binding_source, binding_method, binding)| {
                (*binding_source == source && *binding_method == method).then_some(*binding)
            })
            .collect()
    }

    fn local_counter_initializer(
        &self,
        source: SourceId,
        method: SymbolId,
    ) -> Option<LocalCounterInitializerBinding> {
        self.local_counter_initializers
            .iter()
            .find_map(|(proof_source, proof_method, binding)| {
                (*proof_source == source && *proof_method == method).then_some(*binding)
            })
    }

    fn local_counter_initializers(
        &self,
        source: SourceId,
        method: SymbolId,
    ) -> Vec<LocalCounterInitializerBinding> {
        self.local_counter_initializers
            .iter()
            .filter_map(|(proof_source, proof_method, binding)| {
                (*proof_source == source && *proof_method == method).then_some(*binding)
            })
            .collect()
    }

    fn local_reference_alias(
        &self,
        source: SourceId,
        method: SymbolId,
    ) -> Option<LocalReferenceAliasBinding> {
        self.local_reference_aliases
            .iter()
            .find_map(|(proof_source, proof_method, binding)| {
                (*proof_source == source && *proof_method == method).then_some(*binding)
            })
    }

    fn mutable_counter_local_initializer(
        &self,
        source: SourceId,
        method: SymbolId,
    ) -> Option<MutableCounterLocalInitializerBinding> {
        self.mutable_counter_local_initializers.iter().find_map(
            |(binding_source, binding_method, binding)| {
                (*binding_source == source && *binding_method == method).then_some(*binding)
            },
        )
    }

    fn mutable_counter_reference_assignment(
        &self,
        source: SourceId,
        method: SymbolId,
    ) -> Option<MutableCounterReferenceAssignmentBinding> {
        self.mutable_counter_assignments.iter().find_map(
            |(binding_source, binding_method, binding)| {
                (*binding_source == source && *binding_method == method).then_some(*binding)
            },
        )
    }

    fn formal_local_constructor_call_pair(
        &self,
        source: SourceId,
        method: SymbolId,
    ) -> Option<FormalLocalConstructorCallPairBinding> {
        self.formal_local_constructor_call_pairs.iter().find_map(
            |(proof_source, proof_method, binding)| {
                (*proof_source == source && *proof_method == method).then_some(*binding)
            },
        )
    }

    fn local_receiver_unit_call(
        &self,
        source: SourceId,
        method: SymbolId,
    ) -> Option<LocalReceiverUnitCallBinding> {
        self.local_receiver_unit_calls
            .iter()
            .find_map(|(proof_source, proof_method, binding)| {
                (*proof_source == source && *proof_method == method).then_some(*binding)
            })
    }

    fn conditional_local_reference_selection(
        &self,
        source: SourceId,
        method: SymbolId,
    ) -> Option<ConditionalLocalReferenceSelectionBinding> {
        self.conditional_local_reference_selections.iter().find_map(
            |(proof_source, proof_method, binding)| {
                (*proof_source == source && *proof_method == method).then_some(*binding)
            },
        )
    }

    fn local_receiver_unit_call_pair(
        &self,
        source: SourceId,
        method: SymbolId,
    ) -> Option<[LocalReceiverUnitCallBinding; 2]> {
        self.local_receiver_unit_call_pairs.iter().find_map(
            |(proof_source, proof_method, calls)| {
                (*proof_source == source && *proof_method == method).then_some(*calls)
            },
        )
    }
}

struct BatchClassDraft {
    source: BatchClassSource,
    tasty_members: Vec<ClassMemberPicklePlan>,
    jvm_plan: JvmClassPlan,
    source_member_order: Vec<SymbolId>,
}

struct ClassSourceTypedBindings<'a> {
    index: &'a SourceTypedIndex,
    source: SourceId,
    locals: Vec<(SymbolId, LocalValueBinding)>,
    patterns: Vec<(SymbolId, LocalValueBinding)>,
}

impl SourceTypedBindings for ClassSourceTypedBindings<'_> {
    fn typed_at(
        &self,
        source: SourceId,
        tree: TreeId<Untyped>,
    ) -> Option<TreeId<dotty_core::Typed>> {
        self.index.get(source, tree)
    }

    fn local_value_bindings(&self, source: SourceId, method: SymbolId) -> Vec<LocalValueBinding> {
        if source != self.source {
            return Vec::new();
        }
        self.locals
            .iter()
            .filter_map(|(owner, binding)| (*owner == method).then_some(*binding))
            .collect()
    }
    fn pattern_value_bindings(&self, source: SourceId, method: SymbolId) -> Vec<LocalValueBinding> {
        if source != self.source {
            return Vec::new();
        }
        self.patterns
            .iter()
            .filter_map(|(owner, binding)| (*owner == method).then_some(*binding))
            .collect()
    }
}

/// Parse, name and type `source_text` once, construct both producer plans from
/// the resulting canonical identities, validate them independently, and prove
/// their class/member ABI agrees. Supported Int/Boolean/Long/Float/Double locals retain
/// the typer's exact source, typed-declaration, symbol and scope bindings,
/// including inferred declarations. Boolean pattern bindings retain their exact case
/// scopes. Bounded Boolean values and mutable flags compose with existing control
/// flow and local returns; returns inside operands remain unsupported.
/// Same-type Int/Boolean/Unit/Long/Float/Double ascriptions preserve explicit
/// type syntax and evaluate their operand once without runtime conversion.
/// Methods with canonical Unit results use the frontend's expected-Unit adaptation
/// before either plan borrows its exact body root. Primitive discarded statements
/// preserve evaluation order and exceptions without introducing boxed Unit values.
/// Primitive operators and supported primitive-selector matches are accepted
/// only when both producers validate the same roots.
/// Private val/var fields may have explicit Int/Boolean/Long/Float/Double types.
/// Initializers may be matching literals or direct reads of earlier initialized
/// private fields of the same primitive type, using `field` or `this.field`.
/// Copies take a constructor-time snapshot in canonical source member order;
/// self/forward reads and computed initializers remain unsupported.
/// A single plain Int/Boolean/Long/Float/Double constructor input may directly
/// initialize fields of the same canonical type. Existing multi-Int declaration
/// bounds are preserved; new mixed/multiple input forms and accessors are excluded.
/// Reads and mutable-field writes
/// use implicit current `this` or explicit unqualified `this`, preserving
/// field/formal/local identity even when names shadow one another.
/// Ordinary same-class applications support one plain list of
/// Int/Boolean/Long/Float/Double parameters and a result from that set or Unit,
/// with implicit current `this` or explicit unqualified `this`. Function, receiver
/// and argument bindings retain their canonical identities
/// and source order. Unit calls compose with blocks, If/Match, loops and local returns;
/// their JVM result is void, without boxing. General cross-class calls, Unit parameters,
/// new reference call signatures, numeric arithmetic, conversions and returns
/// inside arguments remain outside
/// this subset.
/// Boolean matches may omit a final fallback only when authenticated unguarded cases cover both values and the final case has no guard; guarded cases guarantee no coverage.
/// The callback keeps the borrowed session alive
/// for the entire planning receipt lifetime.
///
/// ```
/// use dotty::{core::SourceId, jvm_tasty_artifacts::emit_paired_jvm_tasty_class};
/// let source = "package example; class State(initial: Double) { \
///     private val seed: Double = initial; private var copied: Double = seed; \
///     def set(value: Double): Unit = copied = value; def get(): Double = copied }";
/// let pair = emit_paired_jvm_tasty_class(source, "State.scala", SourceId::from_index(0))?;
/// assert_eq!(pair.classfile_path(), "example/State.class");
/// assert_eq!(pair.tasty_path(), "example/State.tasty");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn with_paired_jvm_tasty_class_plan<R>(
    source_text: &str,
    source_name: &str,
    source_id: SourceId,
    consume: impl for<'session> FnOnce(PairedJvmTastyClassPlan<'session>) -> R,
) -> Result<R, PairedPlanError> {
    let source = SourceText::new(source_text)
        .map_err(|error| PairedPlanError::SourceText(format!("{error:?}")))?;
    let scanner = ContextualScanner::new(source_text)
        .map_err(|error| PairedPlanError::Lexing(format!("{error:?}")))?;
    if !scanner.diagnostics().is_empty() {
        return Err(PairedPlanError::Lexing(format!(
            "{:?}",
            scanner.diagnostics()
        )));
    }

    let mut store = SemanticStore::new();
    let definitions = Definitions::bootstrap(&mut store);
    let parsed = parse_compilation_unit(source, source_id, scanner, &mut store.names);
    if !parsed.diagnostics.is_empty() {
        return Err(PairedPlanError::Parsing(format!(
            "{:?}",
            parsed.diagnostics
        )));
    }
    let mut packages = Packages::new();
    let index = match name_compilation_unit_with_diagnostics(
        &parsed.ast,
        parsed.root,
        source_id,
        source_name,
        SourceParseStatus::Clean,
        &mut store,
        &mut packages,
    )
    .map_err(|error| PairedPlanError::Naming(format!("{error:?}")))?
    {
        NamingOutcome::Named { index, diagnostics } if diagnostics.is_empty() => index,
        outcome => return Err(PairedPlanError::Naming(format!("{outcome:?}"))),
    };

    let TreeKind::PackageDef(package) = &parsed.ast.get(parsed.root).kind else {
        return Err(PairedPlanError::UnsupportedSourceShape(
            "one package root containing one ordinary class",
        ));
    };
    let [class_tree] = package.stats.as_slice() else {
        return Err(PairedPlanError::UnsupportedSourceShape(
            "exactly one top-level class; multi-class source units are not supported",
        ));
    };
    let class =
        index
            .symbol_at(source_id, *class_tree)
            .ok_or(PairedPlanError::UnsupportedSourceShape(
                "canonical class declaration identity",
            ))?;
    if store.symbols.get(class).kind != SymbolKind::Class {
        return Err(PairedPlanError::UnsupportedSourceShape(
            "one ordinary class declaration",
        ));
    }
    let TreeKind::TypeDef(class_definition) = &parsed.ast.get(*class_tree).kind else {
        return Err(PairedPlanError::UnsupportedSourceShape(
            "ordinary class type definition",
        ));
    };
    let TreeKind::Template(template) = &parsed.ast.get(class_definition.rhs).kind else {
        return Err(PairedPlanError::UnsupportedSourceShape("class template"));
    };
    if !template.parents.is_empty() {
        return Err(PairedPlanError::UnsupportedSourceShape(
            "classes without explicit parent applications",
        ));
    }
    let constructor_tree = template.constructor;
    let constructor = index.symbol_at(source_id, constructor_tree).ok_or(
        PairedPlanError::UnsupportedSourceShape("canonical primary constructor identity"),
    )?;
    let TreeKind::DefDef(constructor_definition) = &parsed.ast.get(constructor_tree).kind else {
        return Err(PairedPlanError::UnsupportedSourceShape(
            "source primary constructor definition",
        ));
    };
    let constructor_parameters = constructor_definition
        .value_param_clauses
        .iter()
        .map(|clause| {
            clause
                .iter()
                .map(|tree| {
                    index
                        .derived_symbol_at(constructor, source_id, *tree)
                        .ok_or(PairedPlanError::UnsupportedSourceShape(
                            "canonical constructor-owned formal identity",
                        ))
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .collect::<Result<Vec<_>, _>>()?;

    let mut typer = SourceTyper::new(
        &parsed.ast,
        source_id,
        &index,
        &mut store,
        definitions,
        &packages,
    );
    typer
        .complete_symbol(class)
        .map_err(PairedPlanError::Typer)?;
    typer
        .complete_symbol(constructor)
        .map_err(PairedPlanError::Typer)?;
    for parameter in constructor_parameters.iter().flatten().copied() {
        typer
            .complete_symbol(parameter)
            .map_err(PairedPlanError::Typer)?;
    }

    let mut pattern_values = Vec::new();
    let mut tasty_members = Vec::with_capacity(template.body.len());
    let mut jvm_fields = Vec::new();
    let mut jvm_methods = Vec::new();
    let mut local_values = Vec::new();
    let mut source_member_order = Vec::with_capacity(template.body.len());
    for &tree in &template.body {
        match &parsed.ast.get(tree).kind {
            TreeKind::ValDef(field_definition) => {
                let field = index.symbol_at(source_id, tree).ok_or(
                    PairedPlanError::UnsupportedSourceShape("canonical source field identity"),
                )?;
                if typer.store().symbols.get(field).kind != SymbolKind::Field
                    || typer.store().symbols.get(field).owner != Some(class)
                {
                    return Err(PairedPlanError::UnsupportedSourceShape(
                        "class-owned source field",
                    ));
                }
                let flags = typer.store().symbols.get(field).flags;
                let mutable = flags == SymbolFlags::MUTABLE
                    && field_definition.metadata.modifiers.as_slice()
                        == [dotty_core::ast::Modifier::Var];
                let immutable = flags.is_empty() && field_definition.metadata.modifiers.is_empty();
                if (!mutable && !immutable)
                    || field_definition.metadata.visibility
                        != Some(VisibilitySyntax::Private { qualifier: None })
                {
                    return Err(PairedPlanError::UnsupportedSourceShape(
                        "unqualified private primitive val/var class-body fields",
                    ));
                }
                typer
                    .complete_symbol(field)
                    .map_err(PairedPlanError::Typer)?;
                let SymbolInfo::Complete(field_type) = typer.store().symbols.get(field).info else {
                    return Err(PairedPlanError::UnsupportedSourceShape(
                        "completed primitive field type",
                    ));
                };
                if immutable && !primitive_field_type(&definitions, field_type) {
                    return Err(PairedPlanError::UnsupportedSourceShape(
                        "single-class immutable fields require a canonical primitive type",
                    ));
                }
                let rhs = field_definition
                    .rhs
                    .ok_or(PairedPlanError::UnsupportedSourceShape(
                        "field initializer expression",
                    ))?;
                let context = typer
                    .field_initializer_context_for(field)
                    .map_err(PairedPlanError::Typer)?;
                let typed_initializer = typer
                    .type_expression_expected(rhs, context, field_type)
                    .map_err(PairedPlanError::Typer)?;
                if typer.source_typed_index().get(source_id, rhs) != Some(typed_initializer) {
                    return Err(PairedPlanError::UnsupportedSourceShape(
                        "canonical source-to-typed field initializer binding",
                    ));
                }
                tasty_members.push(ClassMemberPicklePlan::Field(ClassFieldPicklePlan {
                    symbol: field,
                    source_tree: tree,
                    typed_initializer,
                    declared_type: field_type,
                }));
                jvm_fields.push(JvmFieldPlan {
                    field,
                    source_visibility: JvmFieldSourceVisibility::PlainPrivate,
                    initializer: Some(typed_initializer),
                });
                source_member_order.push(field);
            }
            TreeKind::DefDef(method_definition) if tree != constructor_tree => {
                let method = index.symbol_at(source_id, tree).ok_or(
                    PairedPlanError::UnsupportedSourceShape("canonical source method identity"),
                )?;
                typer
                    .complete_symbol(method)
                    .map_err(PairedPlanError::Typer)?;
                let parameters = method_definition
                    .value_param_clauses
                    .iter()
                    .flatten()
                    .map(|parameter_tree| {
                        index.symbol_at(source_id, *parameter_tree).ok_or(
                            PairedPlanError::UnsupportedSourceShape(
                                "canonical source method formal identity",
                            ),
                        )
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                let rhs = method_definition
                    .rhs
                    .ok_or(PairedPlanError::UnsupportedSourceShape(
                        "concrete method body",
                    ))?;
                let context = typer
                    .expression_context_for(method)
                    .map_err(PairedPlanError::Typer)?;
                let body = if has_unit_method_result(typer.store(), method, &definitions) {
                    typer.type_expression_expected(rhs, context, definitions.unit)
                } else {
                    typer.type_expression(rhs, context)
                }
                .map_err(PairedPlanError::Typer)?;
                if typer.source_typed_index().get(source_id, rhs) != Some(body) {
                    return Err(PairedPlanError::UnsupportedSourceShape(
                        "canonical source-to-typed method body binding",
                    ));
                }
                tasty_members.push(ClassMemberPicklePlan::Method {
                    symbol: method,
                    source_tree: tree,
                });
                let mut locals = Vec::new();
                for (source_tree, _) in parsed.ast.iter() {
                    let Some(binding) = typer.typed_local_binding_at(source_id, source_tree) else {
                        continue;
                    };
                    let symbol = typer.store().symbols.get(binding.symbol());
                    if symbol.owner != Some(method) {
                        continue;
                    }
                    locals.push(JvmLocalBinding::ordinary(
                        binding.declaration(),
                        binding.symbol(),
                        symbol.flags.contains(SymbolFlags::MUTABLE),
                    ));
                    local_values.push((
                        method,
                        LocalValueBinding {
                            source_tree,
                            symbol: binding.symbol(),
                            typed_declaration: binding.declaration(),
                            scope: binding.scope(),
                        },
                    ));
                }
                for (source_case, node) in parsed.ast.iter() {
                    let TreeKind::CaseDef(case) = &node.kind else {
                        continue;
                    };
                    let Some(binding) = typer.typed_pattern_binding_at(source_id, case.pattern)
                    else {
                        continue;
                    };
                    if typer.store().symbols.get(binding.symbol()).owner != Some(method) {
                        continue;
                    }
                    let typed_case = typer
                        .source_typed_index()
                        .get(source_id, source_case)
                        .ok_or(PairedPlanError::UnsupportedSourceShape(
                            "canonical pattern case binding",
                        ))?;
                    pattern_values.push((
                        method,
                        LocalValueBinding {
                            source_tree: case.pattern,
                            symbol: binding.symbol(),
                            typed_declaration: binding.declaration(),
                            scope: binding.scope(),
                        },
                    ));
                    locals.push(JvmLocalBinding::pattern(
                        binding.declaration(),
                        binding.symbol(),
                        binding.scope(),
                        typed_case,
                    ));
                }
                locals.sort_unstable_by_key(|local| local.declaration.index());
                jvm_methods.push(JvmMethodPlan {
                    method,
                    parameters,
                    locals,
                    body: Some(body),
                });
                source_member_order.push(method);
            }
            _ => {
                return Err(PairedPlanError::UnsupportedSourceShape(
                    "class body containing only initialized fields and concrete methods",
                ));
            }
        }
    }

    let constructor_plan = JvmPrimaryConstructorPlan::from_source(
        class,
        constructor,
        constructor_parameters.iter().flatten().copied().collect(),
        &parsed.ast,
        &index,
    )
    .map_err(PairedPlanError::Jvm)?;
    let class_plan = JvmClassPlan {
        class,
        fields: jvm_fields,
        methods: jvm_methods,
        initialization: JvmClassInitializationPlan::PrimaryConstructor(constructor_plan),
    };

    let typed_bindings = ClassSourceTypedBindings {
        index: typer.source_typed_index(),
        source: source_id,
        locals: local_values,
        patterns: pattern_values,
    };
    let tasty_input = ClassStatePicklePlan {
        store: typer.store(),
        definitions: &definitions,
        source_ast: &parsed.ast,
        typed_ast: typer.typed_ast(),
        source_index: &index,
        typed_bindings: &typed_bindings,
        source: SourceMetadata {
            id: source_id,
            name: source_name.to_owned(),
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
    let validated_tasty = tasty_input.validate().map_err(PairedPlanError::Tasty)?;
    let jvm_unit = JvmCompilationUnit {
        store: typer.store(),
        typed_ast: typer.typed_ast(),
        classes: vec![class_plan],
    };
    let compatibility =
        dotty_jvm_tasty_contract::validate_jvm_tasty_class(&jvm_unit, &validated_tasty)
            .map_err(PairedPlanError::Contract)?;
    let classfile_path = format!("{}.class", compatibility.internal_name());
    let tasty_path = compatibility.tasty_path().to_owned();
    let plan = PairedJvmTastyClassPlan {
        jvm_unit: &jvm_unit,
        tasty_plan: &validated_tasty,
        compatibility,
        class,
        constructor,
        source_id,
        source_member_order,
        classfile_path,
        tasty_path,
    };
    Ok(consume(plan))
}

/// Parse, name and type a bounded multi-class source unit exactly once, then
/// build one complete JVM unit and one validated TASTy/ABI proof per class.
///
/// The callback-scoped view preserves source declaration order and borrows
/// the same semantic store, source index, typed arena and source-to-typed
/// bindings for every class. This API only plans; it does not encode or
/// publish artifacts. As in the one-class API, canonical Unit method results
/// apply the frontend's expected-Unit adaptation before binding either output root.
/// Unary constructors support Int/Boolean/Long/Float/Double inputs and direct
/// forwarding factories `def make(value: T): Input = new Input(value)` for a
/// planned class in the same package. Caller and constructor formal identities
/// remain distinct. New literal/computed/local operands, multiple primitive
/// arguments, default/contextual/accessor inputs and nested helper extensions
/// remain outside this bounded constructor slice.
///
/// Direct no-argument sibling calls support canonical Int/Boolean/Long/Float/
/// Double/Unit results, through the sole reference formal or a private immutable
/// unary constructor-injected reference field. Existing parentheses and unused
/// primitive field-caller formals are supported. This does not introduce nested
/// sibling calls, new receiver forms or result adaptation.
///
/// A direct sibling call may take one or two Int/Boolean/Long/Float/Double
/// arguments, each an exact primitive literal, direct caller formal, private
/// current-this primitive field read, or a tree of canonical Int +, -, *, /, % and &
/// over Int literal/formal/field leaves, or Boolean !, &, |, ^, && and || trees over
/// Boolean literal/formal/field leaves. Int <, <=, >, >=, ==, != and Boolean
/// ==, != may compose with these trees, with a primitive or Unit result. Short-circuit
/// operators skip their RHS when required and retain argument/exception order.
/// Int bitwise conjunction instead evaluates both operands, including after a
/// zero left value, using its canonical Int identity separately from Boolean &.
/// Masks compose in comparisons and conditions of all primitive If arguments.
/// If arguments, including nested conditions/branches, produce one of the five
/// exact primitive categories using those bounded operand trees. Branch types
/// retain the canonical callee category without widening, boxing or local returns.
/// Explicit unqualified primitive ascriptions compose with those argument trees,
/// including nested wrappers and If conditions/branches. The source/typed wrapper,
/// TypeTree and canonical callee category are authenticated; TASTy retains TYPED
/// while JVM instructions, result width and stack usage remain unchanged.
/// Int/Long/Float/Double match arguments admit ordered exact same-family numeric literal or nested literal-alternative cases with optional
/// Boolean guards and a final unguarded plain wildcard. A false guard continues
/// at the next case; a selected body skips all remaining cases. Repeated literals
/// and nested bounded matches retain source identity and ordering. Alternative
/// hits share one guard/body, and a false guard skips the entire case. The existing
/// node/depth/output limits bound case lists. Long selector temporaries occupy
/// two local slots, use lstore/lload and compare all 64 bits with lcmp. Float/Double
/// selectors use one/two slots, fstore/fload or dstore/dload and fcmpl/dcmpl.
/// Finite literal patterns retain raw bits in validation/TASTy; runtime equality
/// equates signed zeros and never matches NaN to a literal. The wildcard accepts
/// NaN and infinities. Floating operators, conversions and non-finite patterns
/// remain excluded. Boolean argument matches retain
/// their exhaustive unguarded literal contract. A final unguarded same-family typed wildcard (`_: Int`,
/// `_: Boolean`, `_: Long`, `_: Float`, `_: Double`) may replace the plain fallback,
/// including as the only case. The selector still evaluates/stores once, with no
/// runtime type test, cast, boxing or conversion. TASTy preserves original pattern
/// TYPED and exact type-tree/wildcard bindings. Guarded same-family typed wildcards
/// may precede the final case and mix with literal/alternative prefixes. False
/// guards continue at the next case; selected bodies skip all remaining guards.
/// Guard-only prefixes have no literal comparison or selector reload. Ordered
/// Boolean cases count only unguarded literals towards coverage. Plain wildcard
/// prefixes `case _ if condition => body` also work for the five primitive selector
/// families, preserving canonical pattern types and source bindings. Their guards
/// promise no coverage and add no selector reload or literal comparison.
/// Boolean literal alternatives also work, preserving nested groups, duplicates,
/// optional guards and genuine source bindings. Hits enter one shared guard/body;
/// false guards skip the whole case. Only unguarded literals count towards coverage.
/// A final unguarded alternative may close proved Boolean coverage, including as
/// a single exhaustive case. The selector still evaluates/stores once; proved
/// closing alternatives add no pattern comparisons or match-branch frames. Numeric
/// alternatives retain their final-fallback rule.
/// A single unguarded plain wildcard also works for the five primitive selector
/// families. Its original IDENT pattern, canonical type and genuine bindings are
/// authenticated; no TYPED wrapper or binder is manufactured. The selector still
/// evaluates/stores once, preserving exceptions and argument order even when
/// unused. The match adds no test, conversion or branch frame; its children keep
/// their own control flow/frames. Guarded sole cases remain excluded.
/// Parentheses around supported primitive patterns are transparent, including
/// nested literal and plain wildcard wrappers. Every source wrapper retains its
/// genuine binding to the canonical typed pattern and consumes depth/item budget.
/// TASTy keeps the underlying pattern; no JVM instruction, temporary or frame is
/// introduced. Existing typed/alternative wrappers retain their rules, including
/// guards, source order and exhaustiveness.
/// Empty-statements block values also work, including nested genuine wrappers
/// around existing primitive operands. Preserve original BLOCK/result edges and
/// exact source/typed bindings; the wrapper adds no instruction, temporary or
/// frame. Its child retains evaluation order, exceptions, stack/local bounds and
/// control flow. Every wrapper consumes node/depth budget, including in TASTy
/// projection. Statements, declarations, assignments, returns and new nested calls
/// remain excluded. Empty source blocks elided by expected-Boolean completion
/// also work in supported conditions, guards and Boolean operands. Authenticate
/// each wrapper's binding/span and charge source depth/items before following its
/// result to the same canonical typed root. Preserve any genuine typed BLOCK;
/// no additional typed or TASTy block is manufactured. JVM code/frames stay equal
/// to the corresponding unwrapped condition.
/// Empty numeric source blocks elided by expected-value completion also work
/// around existing Int/Long/Float/Double leaves, including nested primitive
/// ascriptions in bounded sibling-call operands. Authenticate each wrapper and
/// consume source depth/items before validating the canonical expression once.
/// Preserve genuine typed BLOCKs; aliases add no typed/TASTy node, JVM
/// instruction, local or frame. Statements and new computed-operand shapes
/// retain their restrictions.
/// Canonical unqualified Int/Boolean/Long/Float/Double/Unit ascriptions also work
/// around the whole result of an existing zero/one/two-argument sibling call.
/// Preserve every original TYPED/TypeTree and the same Apply/receiver/argument
/// identities. Only the method's genuine TYPED result edges are followed;
/// Blocks, branches, locals, returns and arguments gain no new call positions.
/// Wrappers consume depth/items in validation and the encoded-code audit;
/// code, bounds and frames stay unchanged. Unit requires a void callee and
/// adds no result adaptation. Other type syntax/receiver/operand restrictions
/// remain in force.
/// Binders, unguarded wildcard prefixes, typed/wildcard alternatives, guarded final
/// cases and qualified/aliased types remain excluded;
/// other patterns and selector families retain their restrictions.
/// Preserve
/// actual order and distinct source/typed
/// leaves, including repeated uses of one formal. A reference receiver permits
/// zero through one primitive caller formal for unary calls, and zero through
/// two for binary calls, in any source order. Field receivers retain existing
/// unused primitive formals. Whole-call parentheses and parentheses around or
/// within computed Int/Boolean arguments are transparent. Nested source parentheses
/// around literal, caller-formal and current-this field arguments also work for
/// all five primitive families. Authenticate each wrapper's binding/source identity
/// and consume source depth/items before validating the original leaf once;
/// retain canonical types, literal bits and field/formal identity. No typed/TASTy
/// wrapper or extra JVM instruction, local or frame is introduced.
/// Local operands, other computed expressions,
/// conversions, new nested call
/// positions and result adaptation remain excluded.
/// Injected receiver fields may coexist with literal-initialized primitive fields;
/// their exact source initialization order and constructor alias are preserved.
/// Other companion initializer shapes remain unsupported for that receiver.
/// Every literal value,
/// singleton type and original source/typed binding is authenticated.
///
/// Ordinary initialized Int/Boolean/Long/Float/Double `val` and `var` locals
/// use the original typer's exact declarations, symbols and lexical scopes in
/// both producer plans. Their existing single-class primitive expressions,
/// assignments, control flow, local returns and expected-Unit adaptation are
/// supported in a batch as well. Existing primitive `match` binders also retain
/// their exact source pattern, typed Bind, lexical scope and original typed
/// CaseDef, including supported guards and nested matches. Synthetic children
/// of implicit typed patterns gain no fabricated source mappings. This does not
/// add pattern syntax, reference-local flows or primitive constructor operands.
pub fn with_paired_jvm_tasty_batch_plan<R>(
    source_text: &str,
    source_name: &str,
    source_id: SourceId,
    consume: impl for<'batch> FnOnce(PairedJvmTastyBatchPlan<'batch>) -> R,
) -> Result<R, PairedPlanError> {
    const MAX_BATCH_CLASSES: usize = 32;

    let source = SourceText::new(source_text)
        .map_err(|error| PairedPlanError::SourceText(format!("{error:?}")))?;
    let scanner = ContextualScanner::new(source_text)
        .map_err(|error| PairedPlanError::Lexing(format!("{error:?}")))?;
    if !scanner.diagnostics().is_empty() {
        return Err(PairedPlanError::Lexing(format!(
            "{:?}",
            scanner.diagnostics()
        )));
    }

    let mut store = SemanticStore::new();
    let definitions = Definitions::bootstrap(&mut store);
    let parsed = parse_compilation_unit(source, source_id, scanner, &mut store.names);
    if !parsed.diagnostics.is_empty() {
        return Err(PairedPlanError::Parsing(format!(
            "{:?}",
            parsed.diagnostics
        )));
    }
    let mut packages = Packages::new();
    let index = match name_compilation_unit_with_diagnostics(
        &parsed.ast,
        parsed.root,
        source_id,
        source_name,
        SourceParseStatus::Clean,
        &mut store,
        &mut packages,
    )
    .map_err(|error| PairedPlanError::Naming(format!("{error:?}")))?
    {
        NamingOutcome::Named { index, diagnostics } if diagnostics.is_empty() => index,
        outcome => return Err(PairedPlanError::Naming(format!("{outcome:?}"))),
    };

    let TreeKind::PackageDef(package) = &parsed.ast.get(parsed.root).kind else {
        return Err(PairedPlanError::BatchShape("one package root"));
    };
    if package.stats.len() < 2 {
        return Err(PairedPlanError::BatchShape(
            "at least two ordinary top-level classes",
        ));
    }
    if package.stats.len() > MAX_BATCH_CLASSES {
        return Err(PairedPlanError::BatchShape(
            "at most 32 ordinary top-level classes per planning batch",
        ));
    }

    let mut source_classes = Vec::with_capacity(package.stats.len());
    let mut package_owner = None;
    let mut seen_classes = std::collections::HashSet::with_capacity(package.stats.len());
    for (class_index, &tree) in package.stats.iter().enumerate() {
        let fail = |phase, reason: String| PairedPlanError::BatchClass {
            class_index,
            declaration_index: tree.index() as usize,
            phase,
            reason,
        };
        let TreeKind::TypeDef(class_definition) = &parsed.ast.get(tree).kind else {
            return Err(fail(
                "source collection",
                "top-level siblings must all be ordinary classes".to_owned(),
            ));
        };
        let class = index.symbol_at(source_id, tree).ok_or_else(|| {
            fail(
                "source collection",
                "missing canonical source class identity".to_owned(),
            )
        })?;
        let class_symbol = store.symbols.get(class);
        if class_symbol.kind != SymbolKind::Class {
            return Err(fail(
                "source collection",
                "top-level declaration is not an ordinary class".to_owned(),
            ));
        }
        if !seen_classes.insert(class) {
            return Err(fail(
                "source collection",
                "duplicate canonical class identity".to_owned(),
            ));
        }
        if index.definition_of(class)
            != Some(dotty_core::SourceDefinition::Canonical {
                source: source_id,
                tree,
            })
        {
            return Err(fail(
                "source collection",
                "class identity is not bound to this source declaration".to_owned(),
            ));
        }
        let owner = class_symbol.owner.ok_or_else(|| {
            fail(
                "source collection",
                "class has no canonical package owner".to_owned(),
            )
        })?;
        if store.symbols.get(owner).kind != SymbolKind::Package {
            return Err(fail(
                "source collection",
                "class owner is not a package".to_owned(),
            ));
        }
        if package_owner.is_some_and(|expected| expected != owner) {
            return Err(fail(
                "source collection",
                "classes do not have the exact same package owner".to_owned(),
            ));
        }
        package_owner = Some(owner);

        let TreeKind::Template(template) = &parsed.ast.get(class_definition.rhs).kind else {
            return Err(fail(
                "source collection",
                "class declaration must have an ordinary template".to_owned(),
            ));
        };
        if !template.parents.is_empty() || template.self_val.is_some() {
            return Err(fail(
                "source collection",
                "classes with explicit parents or self types are unsupported".to_owned(),
            ));
        }
        let constructor_tree = template.constructor;
        let constructor = index
            .symbol_at(source_id, constructor_tree)
            .ok_or_else(|| {
                fail(
                    "source collection",
                    "missing canonical primary-constructor identity".to_owned(),
                )
            })?;
        let TreeKind::DefDef(constructor_definition) = &parsed.ast.get(constructor_tree).kind
        else {
            return Err(fail(
                "source collection",
                "primary constructor must be a source definition".to_owned(),
            ));
        };
        if !constructor_definition.type_params.is_empty() {
            return Err(fail(
                "source collection",
                "generic primary constructors are unsupported".to_owned(),
            ));
        }
        let constructor_parameters = constructor_definition
            .value_param_clauses
            .iter()
            .map(|clause| {
                clause
                    .iter()
                    .map(|parameter_tree| {
                        index
                            .derived_symbol_at(constructor, source_id, *parameter_tree)
                            .ok_or_else(|| {
                                fail(
                                    "source collection",
                                    "missing canonical constructor-owned formal identity"
                                        .to_owned(),
                                )
                            })
                    })
                    .collect::<Result<Vec<_>, _>>()
            })
            .collect::<Result<Vec<_>, _>>()?;
        source_classes.push(BatchClassSource {
            tree,
            class,
            constructor_tree,
            constructor,
            constructor_parameters,
        });
    }

    let mut typer = SourceTyper::new(
        &parsed.ast,
        source_id,
        &index,
        &mut store,
        definitions,
        &packages,
    );
    for (class_index, source_class) in source_classes.iter().enumerate() {
        let declaration_index = source_class.tree.index() as usize;
        typer
            .complete_symbol(source_class.class)
            .map_err(|error| PairedPlanError::BatchClass {
                class_index,
                declaration_index,
                phase: "class typing",
                reason: format!("{error:?}"),
            })?;
        typer
            .complete_symbol(source_class.constructor)
            .map_err(|error| PairedPlanError::BatchClass {
                class_index,
                declaration_index,
                phase: "constructor typing",
                reason: format!("{error:?}"),
            })?;
        for parameter in source_class
            .constructor_parameters
            .iter()
            .flatten()
            .copied()
        {
            typer
                .complete_symbol(parameter)
                .map_err(|error| PairedPlanError::BatchClass {
                    class_index,
                    declaration_index,
                    phase: "constructor formal typing",
                    reason: format!("{error:?}"),
                })?;
        }
        let TreeKind::TypeDef(class_definition) = &parsed.ast.get(source_class.tree).kind else {
            return Err(PairedPlanError::UnsupportedSourceShape(
                "source class declaration for constructor parameters",
            ));
        };
        let TreeKind::Template(template) = &parsed.ast.get(class_definition.rhs).kind else {
            return Err(PairedPlanError::UnsupportedSourceShape(
                "source class template for constructor parameters",
            ));
        };
        let TreeKind::DefDef(constructor) = &parsed.ast.get(template.constructor).kind else {
            return Err(PairedPlanError::UnsupportedSourceShape(
                "source primary constructor declaration",
            ));
        };
        for parameter_tree in constructor.value_param_clauses.iter().flatten().copied() {
            // Ordinary private-local constructor inputs have a separate
            // class-owned source identity whose signature may not otherwise
            // be requested by a field or method. Complete only that
            // counterpart for the ordered proof; accessor fields retain
            // their existing JVM validation boundary.
            let ordinary_formal = matches!(
                parsed.ast.try_get(parameter_tree).map(|node| &node.kind),
                Some(TreeKind::ValDef(definition))
                    if definition.metadata.modifiers.as_slice()
                        == [dotty_core::ast::Modifier::ParamAccessor,
                            dotty_core::ast::Modifier::PrivateLocal]
            );
            if !ordinary_formal {
                continue;
            }
            let parameter = index.symbol_at(source_id, parameter_tree).ok_or(
                PairedPlanError::UnsupportedSourceShape(
                    "canonical class-owned constructor parameter identity",
                ),
            )?;
            typer
                .complete_symbol(parameter)
                .map_err(|error| PairedPlanError::BatchClass {
                    class_index,
                    declaration_index,
                    phase: "constructor template formal typing",
                    reason: format!("{error:?}"),
                })?;
        }
    }

    let planned_class_symbols = source_classes
        .iter()
        .map(|source_class| source_class.class)
        .collect::<Vec<_>>();
    let mut drafts = Vec::with_capacity(source_classes.len());
    let mut primitive_local_values = Vec::new();
    let mut pattern_values = Vec::new();
    for (class_index, source_class) in source_classes.into_iter().enumerate() {
        let TreeKind::TypeDef(class_definition) = &parsed.ast.get(source_class.tree).kind else {
            return Err(PairedPlanError::BatchClass {
                class_index,
                declaration_index: source_class.tree.index() as usize,
                phase: "member planning",
                reason: "class tree changed during planning".to_owned(),
            });
        };
        let TreeKind::Template(template) = &parsed.ast.get(class_definition.rhs).kind else {
            return Err(PairedPlanError::BatchClass {
                class_index,
                declaration_index: source_class.tree.index() as usize,
                phase: "member planning",
                reason: "class template is missing".to_owned(),
            });
        };
        let mut tasty_members = Vec::with_capacity(template.body.len());
        let mut jvm_fields = Vec::new();
        let mut jvm_methods = Vec::new();
        let mut source_member_order = Vec::with_capacity(template.body.len());
        for (member_index, &tree) in template.body.iter().enumerate() {
            let fail = |phase, reason: String| PairedPlanError::BatchClass {
                class_index,
                declaration_index: member_index,
                phase,
                reason,
            };
            match &parsed.ast.get(tree).kind {
                TreeKind::ValDef(field_definition) => {
                    let field = index.symbol_at(source_id, tree).ok_or_else(|| {
                        fail(
                            "member planning",
                            "missing canonical source field identity".to_owned(),
                        )
                    })?;
                    if typer.store().symbols.get(field).kind != SymbolKind::Field
                        || typer.store().symbols.get(field).owner != Some(source_class.class)
                    {
                        return Err(fail(
                            "member planning",
                            "field is not owned by its declaring class".to_owned(),
                        ));
                    }
                    let field_flags = typer.store().symbols.get(field).flags;
                    let private = field_definition.metadata.visibility
                        == Some(VisibilitySyntax::Private { qualifier: None });
                    let mutable_private = private
                        && field_flags == SymbolFlags::MUTABLE
                        && field_definition.metadata.modifiers.as_slice()
                            == [dotty_core::ast::Modifier::Var];
                    let immutable_private = private
                        && field_flags.is_empty()
                        && field_definition.metadata.modifiers.is_empty()
                        && field_definition.rhs.is_some();
                    if !mutable_private && !immutable_private {
                        return Err(fail(
                            "member planning",
                            "only unqualified private primitive val/var fields and initialized private immutable same-batch reference fields are supported".to_owned(),
                        ));
                    }
                    if immutable_private {
                        typer.complete_symbol(field).map_err(|error| {
                            PairedPlanError::BatchClass {
                                class_index,
                                declaration_index: member_index,
                                phase: "field typing",
                                reason: format!("{error:?}"),
                            }
                        })?;
                        let SymbolInfo::Complete(field_type) =
                            typer.store().symbols.get(field).info
                        else {
                            return Err(fail(
                                "field typing",
                                "field type did not complete".to_owned(),
                            ));
                        };
                        let field_type_is_planned_sibling = matches!(typer.store().types.try_get(field_type),
                                Some(Type::TypeRef {
                                    prefix,
                                    target: TypeRefTarget::Symbol(target),
                                }) if *target != source_class.class
                                    && planned_class_symbols.contains(target)
                                    && typer.store().symbols.get(*target).owner
                                        == typer.store().symbols.get(source_class.class).owner
                                    && matches!(typer.store().types.try_get(*prefix),
                                        Some(Type::TypeRef {
                                            prefix: package_prefix,
                                            target: TypeRefTarget::Symbol(package),
                                        }) if *package_prefix == definitions.no_prefix
                                            && Some(*package)
                                                == typer.store().symbols.get(*target).owner));
                        if !field_type_is_planned_sibling
                            && !primitive_field_type(&definitions, field_type)
                        {
                            return Err(fail(
                                "member planning",
                                "private immutable fields require a canonical primitive type or same-batch class TypeRef"
                                    .to_owned(),
                            ));
                        }
                    }
                    typer
                        .complete_symbol(field)
                        .map_err(|error| PairedPlanError::BatchClass {
                            class_index,
                            declaration_index: member_index,
                            phase: "field typing",
                            reason: format!("{error:?}"),
                        })?;
                    let SymbolInfo::Complete(field_type) = typer.store().symbols.get(field).info
                    else {
                        return Err(fail(
                            "field typing",
                            "field type did not complete".to_owned(),
                        ));
                    };
                    let rhs = field_definition.rhs.ok_or_else(|| {
                        fail("field typing", "field initializer is missing".to_owned())
                    })?;
                    let context = typer
                        .field_initializer_context_for(field)
                        .map_err(|error| PairedPlanError::BatchClass {
                            class_index,
                            declaration_index: member_index,
                            phase: "field typing",
                            reason: format!("{error:?}"),
                        })?;
                    let typed_initializer = typer
                        .type_expression_expected(rhs, context, field_type)
                        .map_err(|error| PairedPlanError::BatchClass {
                            class_index,
                            declaration_index: member_index,
                            phase: "field initializer typing",
                            reason: format!("{error:?}"),
                        })?;
                    if typer.source_typed_index().get(source_id, rhs) != Some(typed_initializer) {
                        return Err(fail(
                            "field initializer typing",
                            "source-to-typed initializer binding is not canonical".to_owned(),
                        ));
                    }
                    tasty_members.push(ClassMemberPicklePlan::Field(ClassFieldPicklePlan {
                        symbol: field,
                        source_tree: tree,
                        typed_initializer,
                        declared_type: field_type,
                    }));
                    jvm_fields.push(JvmFieldPlan {
                        field,
                        source_visibility: JvmFieldSourceVisibility::PlainPrivate,
                        initializer: Some(typed_initializer),
                    });
                    source_member_order.push(field);
                }
                TreeKind::DefDef(method_definition) if tree != source_class.constructor_tree => {
                    if !method_definition.type_params.is_empty() {
                        return Err(fail(
                            "member planning",
                            "generic methods are unsupported".to_owned(),
                        ));
                    }
                    let method = index.symbol_at(source_id, tree).ok_or_else(|| {
                        fail(
                            "member planning",
                            "missing canonical source method identity".to_owned(),
                        )
                    })?;
                    if typer.store().symbols.get(method).kind != SymbolKind::Method
                        || typer.store().symbols.get(method).owner != Some(source_class.class)
                    {
                        return Err(fail(
                            "member planning",
                            "method is not owned by its declaring class".to_owned(),
                        ));
                    }
                    typer
                        .complete_symbol(method)
                        .map_err(|error| PairedPlanError::BatchClass {
                            class_index,
                            declaration_index: member_index,
                            phase: "method typing",
                            reason: format!("{error:?}"),
                        })?;
                    let parameters = method_definition
                        .value_param_clauses
                        .iter()
                        .flatten()
                        .map(|parameter_tree| {
                            index.symbol_at(source_id, *parameter_tree).ok_or_else(|| {
                                fail(
                                    "method planning",
                                    "missing canonical method formal identity".to_owned(),
                                )
                            })
                        })
                        .collect::<Result<Vec<_>, _>>()?;
                    let rhs = method_definition.rhs.ok_or_else(|| {
                        fail(
                            "method typing",
                            "concrete method body is missing".to_owned(),
                        )
                    })?;
                    let context = typer.expression_context_for(method).map_err(|error| {
                        PairedPlanError::BatchClass {
                            class_index,
                            declaration_index: member_index,
                            phase: "method typing",
                            reason: format!("{error:?}"),
                        }
                    })?;
                    let body = (if has_unit_method_result(typer.store(), method, &definitions) {
                        typer.type_expression_expected(rhs, context, definitions.unit)
                    } else {
                        typer.type_expression(rhs, context)
                    })
                    .map_err(|error| PairedPlanError::BatchClass {
                        class_index,
                        declaration_index: member_index,
                        phase: "method body typing",
                        reason: format!("{error:?}"),
                    })?;
                    if typer.source_typed_index().get(source_id, rhs) != Some(body) {
                        return Err(fail(
                            "method body typing",
                            "source-to-typed method body binding is not canonical".to_owned(),
                        ));
                    }
                    tasty_members.push(ClassMemberPicklePlan::Method {
                        symbol: method,
                        source_tree: tree,
                    });
                    // Project only original immutable ValDefs in bounded
                    // constructor-result Blocks. The cross-class contract
                    // authenticates the ordered Counter.set statements and
                    // local initializer receipts before acceptance.
                    let mut locals = match &parsed.ast.get(rhs).kind {
                        TreeKind::Block(block)
                            if (1..=2).contains(&block.stats.len())
                                && block.stats.iter().all(|declaration| {
                                    matches!(
                                        parsed.ast.try_get(*declaration).map(|node| &node.kind),
                                        Some(TreeKind::ValDef(_))
                                    )
                                })
                                || ((3..=4).contains(&block.stats.len())
                                    && block.stats[..2].iter().all(|declaration| {
                                        matches!(
                                            parsed.ast.try_get(*declaration).map(|node| &node.kind),
                                            Some(TreeKind::ValDef(_))
                                        )
                                    })
                                    && block.stats[2..].iter().all(|stat| {
                                        matches!(
                                            parsed.ast.try_get(*stat).map(|node| &node.kind),
                                            Some(TreeKind::Apply(_))
                                        )
                                    }))
                                || (block.stats.len() == 4
                                    && block.stats[..3].iter().all(|declaration| {
                                        matches!(
                                            parsed.ast.try_get(*declaration).map(|node| &node.kind),
                                            Some(TreeKind::ValDef(_))
                                        )
                                    })
                                    && matches!(
                                        parsed.ast.try_get(block.stats[3]).map(|node| &node.kind),
                                        Some(TreeKind::Apply(_))
                                    ))
                                || (block.stats.len() == 4
                                    && block.stats[..3].iter().all(|declaration| {
                                        matches!(
                                            parsed.ast.try_get(*declaration).map(|node| &node.kind),
                                            Some(TreeKind::ValDef(_))
                                        )
                                    })
                                    && matches!(
                                        parsed.ast.try_get(block.stats[3]).map(|node| &node.kind),
                                        Some(TreeKind::Assign(_))
                                    ))
                                || (block.stats.len() == 5
                                    && block.stats[..3].iter().all(|declaration| {
                                        matches!(
                                            parsed.ast.try_get(*declaration).map(|node| &node.kind),
                                            Some(TreeKind::ValDef(_))
                                        )
                                    })
                                    && (block.stats[3..].iter().all(|stat| {
                                        matches!(
                                            parsed.ast.try_get(*stat).map(|node| &node.kind),
                                            Some(TreeKind::Apply(_))
                                        )
                                    }) || (matches!(
                                        parsed.ast.try_get(block.stats[3]).map(|node| &node.kind),
                                        Some(TreeKind::Assign(_))
                                    ) && matches!(
                                        parsed.ast.try_get(block.stats[4]).map(|node| &node.kind),
                                        Some(TreeKind::Apply(_))
                                    )))) =>
                        {
                            let final_constructor_uses_local = matches!(
                                parsed.ast.try_get(block.expr).map(|node| &node.kind),
                                Some(TreeKind::Apply(application))
                                    if (application.args.len() == 1 || application.args.len() == 2)
                                        && application.args.iter().any(|argument| matches!(
                                            parsed.ast.try_get(*argument).map(|node| &node.kind),
                                            Some(TreeKind::Ident(_))
                                        ))
                            );
                            if !final_constructor_uses_local {
                                Vec::new()
                            } else {
                                let mutable_rebinding = block.stats.len() == 5
                                    && block.stats[..3].iter().all(|stat| {
                                        matches!(
                                            parsed.ast.try_get(*stat).map(|node| &node.kind),
                                            Some(TreeKind::ValDef(_))
                                        )
                                    })
                                    && matches!(
                                        parsed.ast.try_get(block.stats[3]).map(|node| &node.kind),
                                        Some(TreeKind::Assign(_))
                                    )
                                    && matches!(
                                        parsed.ast.try_get(block.stats[4]).map(|node| &node.kind),
                                        Some(TreeKind::Apply(_))
                                    )
                                    && typer
                                        .typed_local_binding_at(source_id, block.stats[2])
                                        .is_some_and(|binding| {
                                            typer.store().symbols.get(binding.symbol()).flags
                                                == dotty_core::SymbolFlags::MUTABLE
                                        });
                                let local_count = if mutable_rebinding
                                    || (block.stats.len() == 4
                                        && block.stats[..3].iter().all(|stat| {
                                            matches!(
                                                parsed.ast.try_get(*stat).map(|node| &node.kind),
                                                Some(TreeKind::ValDef(_))
                                            )
                                        })
                                        && matches!(
                                            parsed
                                                .ast
                                                .try_get(block.stats[3])
                                                .map(|node| &node.kind),
                                            Some(TreeKind::Apply(_))
                                        ))
                                    || (block.stats.len() == 5
                                        && matches!(
                                            parsed
                                                .ast
                                                .try_get(block.stats[2])
                                                .map(|node| &node.kind),
                                            Some(TreeKind::ValDef(_))
                                        )
                                        && block.stats[3..].iter().all(|stat| {
                                            matches!(
                                                parsed.ast.try_get(*stat).map(|node| &node.kind),
                                                Some(TreeKind::Apply(_))
                                            )
                                        })) {
                                    3
                                } else if block.stats.len() >= 3 {
                                    2
                                } else {
                                    block.stats.len()
                                };
                                block
                                    .stats
                                    .iter()
                                    .take(local_count)
                                    .enumerate()
                                    .filter_map(|(local_index, declaration)| {
                                        typer
                                            .typed_local_binding_at(source_id, *declaration)
                                            .filter(|binding| {
                                                let flags = typer
                                                    .store()
                                                    .symbols
                                                    .get(binding.symbol())
                                                    .flags;
                                                flags.is_empty()
                                                    || (mutable_rebinding
                                                        && local_index == 2
                                                        && flags
                                                            == dotty_core::SymbolFlags::MUTABLE)
                                            })
                                            .map(|binding| {
                                                JvmLocalBinding::ordinary(
                                                    binding.declaration(),
                                                    binding.symbol(),
                                                    typer
                                                        .store()
                                                        .symbols
                                                        .get(binding.symbol())
                                                        .flags
                                                        == dotty_core::SymbolFlags::MUTABLE,
                                                )
                                            })
                                    })
                                    .collect()
                            }
                        }
                        _ => Vec::new(),
                    };
                    // Ordinary primitive locals use the same canonical typer
                    // bindings as the one-class coordinator. Reference locals
                    // still require the bounded constructor receipts above.
                    for (source_tree, _) in parsed.ast.iter() {
                        let Some(binding) = typer.typed_local_binding_at(source_id, source_tree)
                        else {
                            continue;
                        };
                        let symbol = typer.store().symbols.get(binding.symbol());
                        let SymbolInfo::Complete(ty) = symbol.info else {
                            continue;
                        };
                        if symbol.owner != Some(method)
                            || !([
                                definitions.int,
                                definitions.boolean,
                                definitions.long,
                                definitions.float,
                                definitions.double,
                            ]
                            .contains(&ty)
                                || matches!(
                                    typer.store().types.try_get(ty),
                                    Some(Type::Constant(
                                        dotty_core::Constant::Int(_)
                                            | dotty_core::Constant::Boolean(_)
                                            | dotty_core::Constant::Long(_)
                                            | dotty_core::Constant::FloatBits(_)
                                            | dotty_core::Constant::DoubleBits(_)
                                    ))
                                ))
                        {
                            continue;
                        }
                        if !locals.iter().any(|local| local.symbol == binding.symbol()) {
                            locals.push(JvmLocalBinding::ordinary(
                                binding.declaration(),
                                binding.symbol(),
                                symbol.flags.contains(SymbolFlags::MUTABLE),
                            ));
                        }
                        primitive_local_values.push((
                            source_id,
                            method,
                            LocalValueBinding {
                                source_tree,
                                symbol: binding.symbol(),
                                typed_declaration: binding.declaration(),
                                scope: binding.scope(),
                            },
                        ));
                    }
                    // Retain the original case and binder evidence exactly as
                    // in the one-class coordinator. Producer validation keeps
                    // the accepted selector/pattern families bounded.
                    for (source_case, node) in parsed.ast.iter() {
                        let TreeKind::CaseDef(case) = &node.kind else {
                            continue;
                        };
                        let Some(binding) = typer.typed_pattern_binding_at(source_id, case.pattern)
                        else {
                            continue;
                        };
                        if typer.store().symbols.get(binding.symbol()).owner != Some(method) {
                            continue;
                        }
                        let typed_case = typer
                            .source_typed_index()
                            .get(source_id, source_case)
                            .ok_or_else(|| {
                                fail(
                                    "pattern planning",
                                    "missing canonical typed case identity".to_owned(),
                                )
                            })?;
                        pattern_values.push((
                            source_id,
                            method,
                            LocalValueBinding {
                                source_tree: case.pattern,
                                symbol: binding.symbol(),
                                typed_declaration: binding.declaration(),
                                scope: binding.scope(),
                            },
                        ));
                        locals.push(JvmLocalBinding::pattern(
                            binding.declaration(),
                            binding.symbol(),
                            binding.scope(),
                            typed_case,
                        ));
                    }
                    locals.sort_unstable_by_key(|local| local.declaration.index());
                    jvm_methods.push(JvmMethodPlan {
                        method,
                        parameters,
                        locals,
                        body: Some(body),
                    });
                    source_member_order.push(method);
                }
                _ => {
                    return Err(fail(
                        "member planning",
                        "class bodies must contain only supported fields and concrete methods"
                            .to_owned(),
                    ));
                }
            }
        }

        let constructor_plan = JvmPrimaryConstructorPlan::from_source(
            source_class.class,
            source_class.constructor,
            source_class
                .constructor_parameters
                .iter()
                .flatten()
                .copied()
                .collect(),
            &parsed.ast,
            &index,
        )
        .map_err(|error| PairedPlanError::BatchClass {
            class_index,
            declaration_index: source_class.tree.index() as usize,
            phase: "constructor planning",
            reason: format!("{error:?}"),
        })?;
        let class = source_class.class;
        drafts.push(BatchClassDraft {
            source: source_class,
            tasty_members,
            jvm_plan: JvmClassPlan {
                class,
                fields: jvm_fields,
                methods: jvm_methods,
                initialization: JvmClassInitializationPlan::PrimaryConstructor(constructor_plan),
            },
            source_member_order,
        });
    }

    let jvm_unit = JvmCompilationUnit {
        store: typer.store(),
        typed_ast: typer.typed_ast(),
        classes: drafts.iter().map(|draft| draft.jvm_plan.clone()).collect(),
    };
    let metadata = jvm_unit
        .metadata(&definitions)
        .map_err(|error| PairedPlanError::BatchUnit {
            phase: "complete JVM unit validation",
            reason: format!("{error:?}"),
        })?;
    for (class_index, draft) in drafts.iter().enumerate() {
        let Some(constructor_metadata) = metadata[class_index].constructor() else {
            return Err(PairedPlanError::BatchClass {
                class_index,
                declaration_index: draft.source.tree.index() as usize,
                phase: "ordered constructor formal proof",
                reason: "primary constructor metadata is absent".to_owned(),
            });
        };
        let ordinary_source_formals = match parsed.ast.try_get(draft.source.constructor_tree) {
            Some(node) => match &node.kind {
                TreeKind::DefDef(definition) => match definition.value_param_clauses.as_slice() {
                    [parameters] if parameters.len() == 2 => {
                        let ordinary_parameters = parameters.iter().all(|parameter| {
                            matches!(
                                parsed.ast.try_get(*parameter).map(|node| &node.kind),
                                Some(TreeKind::ValDef(definition))
                                    if definition.metadata.modifiers.as_slice()
                                        == [dotty_core::ast::Modifier::ParamAccessor,
                                            dotty_core::ast::Modifier::PrivateLocal]
                            )
                        });
                        let direct_types = parameters
                            .iter()
                            .map(|parameter| {
                                match parsed.ast.try_get(*parameter).map(|node| &node.kind) {
                                    Some(TreeKind::ValDef(definition)) => match parsed
                                        .ast
                                        .try_get(definition.tpt)
                                        .map(|node| &node.kind)
                                    {
                                        Some(TreeKind::Ident(identifier)) => Some(identifier.name),
                                        _ => None,
                                    },
                                    _ => None,
                                }
                            })
                            .collect::<Vec<_>>();
                        ordinary_parameters
                            && direct_types.len() == constructor_metadata.parameters().len()
                            && direct_types
                                .iter()
                                .zip(constructor_metadata.parameters())
                                .all(|(source_type, parameter)| {
                                    match (source_type, parameter.ty()) {
                                        (
                                            Some(source_type),
                                            dotty_jvm::JvmType::Reference(target),
                                        ) => typer.store().symbols.get(target).name == *source_type,
                                        _ => false,
                                    }
                                })
                    }
                    _ => false,
                },
                _ => false,
            },
            None => false,
        };
        let is_two_formal_reference_candidate = ordinary_source_formals
            && constructor_metadata.parameters().len() == 2
            && constructor_metadata
                .parameters()
                .iter()
                .any(|parameter| matches!(parameter.ty(), dotty_jvm::JvmType::Reference(_)));
        if is_two_formal_reference_candidate {
            let JvmClassInitializationPlan::PrimaryConstructor(constructor_plan) =
                &draft.jvm_plan.initialization
            else {
                return Err(PairedPlanError::BatchClass {
                    class_index,
                    declaration_index: draft.source.tree.index() as usize,
                    phase: "ordered constructor formal proof",
                    reason: "class does not have a primary constructor plan".to_owned(),
                });
            };
            constructor_plan
                .prove_ordered_reference_formals(
                    &parsed.ast,
                    &index,
                    typer.store(),
                    &definitions,
                    constructor_metadata,
                )
                .map_err(|error| PairedPlanError::BatchClass {
                    class_index,
                    declaration_index: draft.source.tree.index() as usize,
                    phase: "ordered constructor formal proof",
                    reason: format!("{error:?}"),
                })?;
        }
    }
    // Collect the proof-only conditional selection receipt independently of
    // the historical paired candidate-method validator. It can travel through
    // the same borrowed typed-binding carrier when a later producer contract
    // admits the body. In this increment the four-formal candidate remains
    // rejected below, before any batch callback or artifact is returned.
    let mut conditional_local_reference_selections = Vec::new();
    for draft in &drafts {
        let TreeKind::TypeDef(class_definition) = &parsed.ast.get(draft.source.tree).kind else {
            continue;
        };
        let TreeKind::Template(template) = &parsed.ast.get(class_definition.rhs).kind else {
            continue;
        };
        for &method_tree in &template.body {
            let TreeKind::DefDef(method_definition) = &parsed.ast.get(method_tree).kind else {
                continue;
            };
            let Some(rhs) = method_definition.rhs else {
                continue;
            };
            let TreeKind::Block(block) = &parsed.ast.get(rhs).kind else {
                continue;
            };
            if block.stats.len() != 4
                || !block.stats[..3].iter().all(|stat| {
                    matches!(
                        parsed.ast.try_get(*stat).map(|node| &node.kind),
                        Some(TreeKind::ValDef(_))
                    )
                })
            {
                continue;
            }
            let Some(method) = index.symbol_at(source_id, method_tree) else {
                continue;
            };
            let receipt = validate_immutable_local_conditional_reference_selection_proof(
                ImmutableLocalConditionalReferenceSelectionProofInput {
                    initializers: ImmutableLocalInitializerPairProofInput {
                        source_id,
                        method_tree,
                        store: typer.store(),
                        definitions: &definitions,
                        source_ast: &parsed.ast,
                        typed_ast: typer.typed_ast(),
                        source_index: &index,
                        source_typed_index: typer.source_typed_index(),
                        local_bindings: [
                            typer.typed_local_binding_at(source_id, block.stats[0]),
                            typer.typed_local_binding_at(source_id, block.stats[1]),
                        ],
                        jvm_unit: &jvm_unit,
                    },
                    selected_binding: typer.typed_local_binding_at(source_id, block.stats[2]),
                },
            );
            if let Ok(receipt) = receipt {
                let binding = receipt.binding();
                conditional_local_reference_selections.push((source_id, method, binding));
            }
        }
    }
    let constructor_call_proofs = validate_cross_class_constructor_call_proofs_with_typer(
        CrossClassConstructorCallProofInput {
            source_id,
            source_root: parsed.root,
            store: typer.store(),
            definitions: &definitions,
            source_ast: &parsed.ast,
            typed_ast: typer.typed_ast(),
            source_index: &index,
            source_typed_index: typer.source_typed_index(),
            jvm_unit: &jvm_unit,
        },
        &typer,
    )
    .map_err(|error| PairedPlanError::BatchUnit {
        phase: "cross-class constructor-call identity proof",
        reason: format!("{error:?}"),
    })?;
    let planned_classes = drafts
        .iter()
        .map(|draft| draft.source.class)
        .collect::<Vec<_>>();
    let planned_methods = drafts
        .iter()
        .flat_map(|draft| draft.tasty_members.iter())
        .filter_map(|member| match member {
            ClassMemberPicklePlan::Method { symbol, .. } => Some(*symbol),
            ClassMemberPicklePlan::Field(_) => None,
        })
        .collect::<Vec<_>>();
    let typed_bindings = BatchSourceTypedBindings {
        index: typer.source_typed_index(),
        planned_classes,
        planned_methods,
        nested_constructor_calls: constructor_call_proofs
            .iter()
            .filter_map(|proof| {
                proof.nested_argument().map(|nested| {
                    (
                        proof.source_id(),
                        proof.method(),
                        NestedConstructorCallBinding {
                            source_apply: proof.source_argument(),
                            typed_apply: proof.typed_argument(),
                            source_select: nested.source_select(),
                            source_new: nested.source_new(),
                            source_argument: nested.source_argument(),
                            typed_select: nested.typed_select(),
                            typed_new: nested.typed_new(),
                            typed_argument: nested.typed_argument(),
                            class: nested.class(),
                            constructor: nested.constructor(),
                            formal: nested.formal(),
                            formal_type: nested.formal_type(),
                            result_type: nested.result_type(),
                        },
                    )
                })
            })
            .collect(),
        nested_constructor_call_pairs: constructor_call_proofs
            .iter()
            .filter_map(|proof| {
                proof.nested_argument_pair().map(|pair| {
                    let calls = pair.map(|nested| NestedConstructorCallBinding {
                        source_apply: nested.source_outer_argument(),
                        typed_apply: nested.typed_outer_argument(),
                        source_select: nested.source_select(),
                        source_new: nested.source_new(),
                        source_argument: nested.source_argument(),
                        typed_select: nested.typed_select(),
                        typed_new: nested.typed_new(),
                        typed_argument: nested.typed_argument(),
                        class: nested.class(),
                        constructor: nested.constructor(),
                        formal: nested.formal(),
                        formal_type: nested.formal_type(),
                        result_type: nested.result_type(),
                    });
                    (
                        proof.source_id(),
                        proof.method(),
                        NestedConstructorCallPairBinding {
                            calls,
                            argument_formals: pair.map(|nested| nested.argument_formal()),
                        },
                    )
                })
            })
            .collect(),
        direct_formal_constructor_call_pairs: constructor_call_proofs
            .iter()
            .filter_map(|proof| {
                proof.ordered_argument_pair().and_then(|pair| {
                    let arguments = pair.arguments();
                    Some((
                        proof.source_id(),
                        proof.method(),
                        DirectFormalConstructorCallPairBinding {
                            source_method_formals: pair.source_method_formals(),
                            method_formals: pair.method_formals(),
                            source_arguments: [
                                arguments[0].source_argument(),
                                arguments[1].source_argument(),
                            ],
                            typed_arguments: [
                                arguments[0].typed_argument(),
                                arguments[1].typed_argument(),
                            ],
                            argument_formals: [
                                arguments[0].formal()?.formal(),
                                arguments[1].formal()?.formal(),
                            ],
                        },
                    ))
                })
            })
            .collect(),
        ordered_constructor_call_argument_pairs: constructor_call_proofs
            .iter()
            .filter_map(|proof| {
                if proof.argument_proof().kind()
                    != crate::jvm_tasty_cross_class::ConstructorArgumentProofKind::FormalNestedPair {
                    return None;
                }
                let pair = proof.argument_proof().ordered_pair()?;
                let arguments = pair.arguments();
                let map_argument = |argument: crate::jvm_tasty_cross_class::OrderedConstructorArgumentProofView| {
                    let source_argument = argument.source_argument();
                    let typed_argument = argument.typed_argument();
                    let origin = if let Some(formal) = argument.formal() {
                        OrderedConstructorCallArgumentOrigin::Formal {
                            formal: formal.formal(),
                            formal_type: formal.formal_type(),
                            result_type: formal.result_type(),
                        }
                    } else {
                        let nested = argument.nested_new()?;
                        OrderedConstructorCallArgumentOrigin::NestedNew {
                            call: NestedConstructorCallBinding {
                                source_apply: nested.source_outer_argument(),
                                typed_apply: nested.typed_outer_argument(),
                                source_select: nested.source_select(),
                                source_new: nested.source_new(),
                                source_argument: nested.source_argument(),
                                typed_select: nested.typed_select(),
                                typed_new: nested.typed_new(),
                                typed_argument: nested.typed_argument(),
                                class: nested.class(),
                                constructor: nested.constructor(),
                                formal: nested.formal(),
                                formal_type: nested.formal_type(),
                                result_type: nested.result_type(),
                            },
                            argument_formal: nested.argument_formal(),
                        }
                    };
                    Some(OrderedConstructorCallArgumentBinding {
                        source_argument,
                        typed_argument,
                        origin,
                    })
                };
                Some((
                    proof.source_id(),
                    proof.method(),
                    OrderedConstructorCallArgumentPairBinding {
                        source_method_formals: pair.source_method_formals(),
                        method_formals: pair.method_formals(),
                        arguments: [
                            map_argument(arguments[0])?,
                            map_argument(arguments[1])?,
                        ],
                    },
                ))
            })
            .collect(),
        planned_calls: constructor_call_proofs
            .iter()
            .filter_map(|proof| {
                proof
                    .argument_proof()
                    .planned_call()
                    .or_else(|| {
                        proof
                            .argument_proof()
                            .local_val()
                            .map(|local| local.initializer_call())
                    })
                    .map(|call| {
                        (
                            proof.source_id(),
                            proof.method(),
                            PlannedCallBinding {
                                source_apply: call.source_apply(),
                                typed_apply: call.typed_apply(),
                                source_function: call.source_function(),
                                typed_function: call.typed_function(),
                                source_argument: call.source_argument(),
                                typed_argument: call.typed_argument(),
                                source_receiver: call.source_receiver(),
                                typed_receiver: call.typed_receiver(),
                                helper_source_tree: call.helper_source_tree(),
                                helper_source_rhs: call.helper_source_rhs(),
                                helper_typed_rhs: call.helper_typed_rhs(),
                                owner: call.owner(),
                                method: call.method(),
                                caller_formal: call.formal(),
                                helper_formal: call.helper_formal(),
                                formal_type: call.formal_type(),
                                result_type: call.result_type(),
                            },
                        )
                    })
            })
            .collect(),
        pattern_values,
        local_values: primitive_local_values.into_iter().chain(constructor_call_proofs
            .iter()
            .flat_map(|proof| {
                let mut locals = if let Some(local) = proof.argument_proof().local_val() {
                    vec![(local.source_declaration(), local.symbol(), local.typed_declaration(), local.scope())]
                } else {
                    proof
                        .argument_proof()
                        .ordered_pair()
                        .map(|pair| {
                            pair.local_initializers()
                                .map(|locals| locals.into_iter().map(|local| {
                                    (local.source_declaration(), local.symbol(), local.typed_declaration(), local.scope())
                                }).collect())
                                .unwrap_or_else(|| pair.arguments().into_iter().filter_map(|argument| argument.local_val()).map(|local| {
                                    (local.source_declaration(), local.symbol(), local.typed_declaration(), local.scope())
                                }).collect())
                        })
                        .unwrap_or_default()
                };
                if let Some(alias) = proof.local_reference_alias() {
                    locals.push((
                        alias.source_declaration,
                        alias.local,
                        alias.typed_declaration,
                        alias.scope,
                    ));
                }
                if let Some(selection) = proof.conditional_local_reference_selection() {
                    locals.push((
                        selection.source_declaration,
                        selection.selected,
                        selection.typed_declaration,
                        selection.scope,
                    ));
                }
                if let Some(mutable) = proof.mutable_local_reference_reassignment() {
                    let declarations = mutable.source_declarations();
                    let typed_declarations = mutable.typed_declarations();
                    locals.push((
                        declarations[2],
                        mutable.selected(),
                        typed_declarations[2],
                        mutable.scope(),
                    ));
                }
                locals.into_iter().map(|local| {
                    (
                        proof.source_id(),
                        proof.method(),
                        LocalValueBinding {
                            source_tree: local.0,
                            symbol: local.1,
                            typed_declaration: local.2,
                            scope: local.3,
                        },
                    )
                })
            })
            ).collect(),
        local_counter_initializers: constructor_call_proofs
            .iter()
            .flat_map(|proof| {
                let Some(pair) = proof.argument_proof().ordered_pair() else {
                    return Vec::new();
                };
                let Some(block_local) = pair.arguments().into_iter().find_map(|argument| argument.local_val()) else {
                    return Vec::new();
                };
                if let Some(receipts) = pair.local_initializers() {
                    receipts.into_iter().filter_map(|local| {
                        let call = NestedConstructorCallBinding {
                            source_apply: local.source_initializer(),
                            typed_apply: local.typed_initializer(),
                            source_select: local.source_select(),
                            source_new: local.source_new(),
                            source_argument: local.source_argument(),
                            typed_select: local.typed_select(),
                            typed_new: local.typed_new(),
                            typed_argument: local.typed_argument(),
                            class: typer.store().symbols.get(local.constructor()).owner?,
                            constructor: local.constructor(),
                            formal: local.constructor_formal(),
                            formal_type: local.constructor_formal_type(),
                            result_type: local.initializer_result_type(),
                        };
                        Some((proof.source_id(), proof.method(), LocalCounterInitializerBinding {
                            source_block: block_local.source_block(),
                            typed_block: block_local.typed_block(),
                            source_declaration: local.source_declaration(),
                            typed_declaration: local.typed_declaration(),
                            source_initializer: local.source_initializer(),
                            typed_initializer: local.typed_initializer(),
                            source_type_tree: local.source_type_tree(),
                            typed_type_tree: local.typed_type_tree(),
                            local: local.symbol(),
                            scope: local.scope(),
                            local_type: local.local_type(),
                            argument_formal: local.seed_formal(),
                            call,
                        }))
                    }).collect()
                } else {
                    pair.arguments().into_iter().filter_map(|argument| {
                        let local = argument.local_val()?;
                        let call = NestedConstructorCallBinding {
                            source_apply: local.source_initializer(),
                            typed_apply: local.typed_initializer(),
                            source_select: local.source_initializer_select(),
                            source_new: local.source_initializer_new(),
                            source_argument: local.source_seed_argument(),
                            typed_select: local.typed_initializer_select(),
                            typed_new: local.typed_initializer_new(),
                            typed_argument: local.typed_seed_argument(),
                            class: typer.store().symbols.get(local.constructor()).owner?,
                            constructor: local.constructor(),
                            formal: local.constructor_formal(),
                            formal_type: local.constructor_formal_type(),
                            result_type: local.initializer_result_type(),
                        };
                        Some((proof.source_id(), proof.method(), LocalCounterInitializerBinding {
                            source_block: local.source_block(),
                            typed_block: local.typed_block(),
                            source_declaration: local.source_declaration(),
                            typed_declaration: local.typed_declaration(),
                            source_initializer: local.source_initializer(),
                            typed_initializer: local.typed_initializer(),
                            source_type_tree: local.source_type_tree(),
                            typed_type_tree: local.typed_type_tree(),
                            local: local.symbol(),
                            scope: local.scope(),
                            local_type: local.local_type(),
                            argument_formal: local.seed_formal(),
                            call,
                        }))
                    }).collect()
                }
            })
            .collect(),
        mutable_counter_local_initializers: constructor_call_proofs
            .iter()
            .filter_map(|proof| {
                proof.mutable_local_reference_reassignment().map(|mutable| {
                    (
                        proof.source_id(),
                        proof.method(),
                        mutable_local_reference_declaration_binding(mutable),
                    )
                })
            })
            .collect(),
        mutable_counter_assignments: constructor_call_proofs
            .iter()
            .filter_map(|proof| {
                proof.mutable_local_reference_reassignment().map(|mutable| {
                    (
                        proof.source_id(),
                        proof.method(),
                        mutable_local_reference_assignment_binding(mutable),
                    )
                })
            })
            .collect(),
        local_reference_aliases: constructor_call_proofs
            .iter()
            .filter_map(|proof| {
                proof.local_reference_alias().map(|binding| {
                    (proof.source_id(), proof.method(), binding)
                })
            })
            .collect(),
        conditional_local_reference_selections,
        local_receiver_unit_calls: constructor_call_proofs
            .iter()
            .filter_map(|proof| {
                let call = proof.local_receiver_unit_call()?;
                Some((
                    proof.source_id(),
                    proof.method(),
                    LocalReceiverUnitCallBinding {
                        source_apply: call.source_apply,
                        typed_apply: call.typed_apply,
                        source_select: call.source_select,
                        typed_select: call.typed_select,
                        source_receiver: call.source_receiver,
                        typed_receiver: call.typed_receiver,
                        source_argument: call.source_argument,
                        typed_argument: call.typed_argument,
                        receiver: call.receiver,
                        receiver_scope: call.receiver_scope,
                        method: call.method,
                        argument_formal: call.argument_formal,
                    },
                ))
            })
            .collect(),
        local_receiver_unit_call_pairs: constructor_call_proofs
            .iter()
            .filter_map(|proof| {
                let calls = proof.local_receiver_unit_calls()?.calls;
                Some((
                    proof.source_id(),
                    proof.method(),
                    calls.map(|call| LocalReceiverUnitCallBinding {
                        source_apply: call.source_apply,
                        typed_apply: call.typed_apply,
                        source_select: call.source_select,
                        typed_select: call.typed_select,
                        source_receiver: call.source_receiver,
                        typed_receiver: call.typed_receiver,
                        source_argument: call.source_argument,
                        typed_argument: call.typed_argument,
                        receiver: call.receiver,
                        receiver_scope: call.receiver_scope,
                        method: call.method,
                        argument_formal: call.argument_formal,
                    }),
                ))
            })
            .collect(),
        formal_local_constructor_call_pairs: constructor_call_proofs
            .iter()
            .filter_map(|proof| {
                if !matches!(
                    proof.argument_proof().kind(),
                    crate::jvm_tasty_cross_class::ConstructorArgumentProofKind::FormalLocalPair
                        | crate::jvm_tasty_cross_class::ConstructorArgumentProofKind::LocalValPair
                )
                {
                    return None;
                }
                let pair = proof.argument_proof().ordered_pair()?;
                let arguments = pair.arguments();
                let map_argument = |argument: crate::jvm_tasty_cross_class::OrderedConstructorArgumentProofView| {
                    let origin = if let Some(formal) = argument.formal() {
                        FormalLocalConstructorCallArgumentOrigin::Formal {
                            formal: formal.formal(),
                            formal_type: formal.formal_type(),
                            result_type: formal.result_type(),
                        }
                    } else {
                        let local = argument.local_val()?;
                        FormalLocalConstructorCallArgumentOrigin::LocalValue {
                            symbol: local.symbol(),
                            result_type: local.result_type(),
                        }
                    };
                    Some(FormalLocalConstructorCallArgumentBinding {
                        source_argument: argument.source_argument(),
                        typed_argument: argument.typed_argument(),
                        origin,
                    })
                };
                Some((proof.source_id(), proof.method(), FormalLocalConstructorCallPairBinding {
                    source_method_formals: pair.source_method_formals(),
                    method_formals: pair.method_formals(),
                    arguments: [map_argument(arguments[0])?, map_argument(arguments[1])?],
                }))
            })
            .collect(),
    };
    let tasty_inputs = drafts
        .iter()
        .map(|draft| ClassStatePicklePlan {
            store: typer.store(),
            definitions: &definitions,
            source_ast: &parsed.ast,
            typed_ast: typer.typed_ast(),
            source_index: &index,
            typed_bindings: &typed_bindings,
            source: SourceMetadata {
                id: source_id,
                name: source_name.to_owned(),
            },
            class: draft.source.class,
            class_tree: draft.source.tree,
            constructor: PrimaryConstructorInputPlan {
                symbol: draft.source.constructor,
                source_tree: draft.source.constructor_tree,
                parameter_clauses: draft.source.constructor_parameters.clone(),
            },
            members: &draft.tasty_members,
        })
        .collect::<Vec<_>>();
    let validated_tasty = tasty_inputs
        .iter()
        .enumerate()
        .map(|(class_index, plan)| {
            plan.validate()
                .map_err(|error| PairedPlanError::BatchClass {
                    class_index,
                    declaration_index: drafts[class_index].source.tree.index() as usize,
                    phase: "TASTy plan validation",
                    reason: format!("{error:?}"),
                })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let compatibility = validated_tasty
        .iter()
        .enumerate()
        .map(|(class_index, plan)| {
            dotty_jvm_tasty_contract::validate_jvm_tasty_class(&jvm_unit, plan).map_err(|error| {
                match error {
                    JvmTastyContractError::JvmPlan(error) => PairedPlanError::BatchUnit {
                        phase: "complete JVM unit validation",
                        reason: format!("{error:?}"),
                    },
                    error => PairedPlanError::BatchClass {
                        class_index,
                        declaration_index: drafts[class_index].source.tree.index() as usize,
                        phase: "JVM/TASTy cross-contract validation",
                        reason: format!("{error:?}"),
                    },
                }
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    for proof in &constructor_call_proofs {
        let factory_tasty_plan = validated_tasty
            .iter()
            .find(|plan| plan.plan().class == proof.caller_class())
            .ok_or_else(|| PairedPlanError::BatchUnit {
                phase: "cross-class constructor-call identity proof",
                reason: "validated TASTy batch omits the proved caller class".to_owned(),
            })?;
        let factory_tasty = factory_tasty_plan.plan();
        let method_source_tree = factory_tasty
            .members
            .iter()
            .find_map(|member| match member {
                ClassMemberPicklePlan::Method {
                    symbol,
                    source_tree,
                } if *symbol == proof.method() => Some(*source_tree),
                _ => None,
            })
            .ok_or_else(|| PairedPlanError::BatchUnit {
                phase: "cross-class constructor-call identity proof",
                reason: "proved method is absent from its TASTy plan".to_owned(),
            })?;
        let TreeKind::DefDef(method_definition) =
            &factory_tasty.source_ast.get(method_source_tree).kind
        else {
            return Err(PairedPlanError::BatchUnit {
                phase: "cross-class constructor-call identity proof",
                reason: "proved method has no source definition".to_owned(),
            });
        };
        let source_rhs = method_definition
            .rhs
            .ok_or_else(|| PairedPlanError::BatchUnit {
                phase: "cross-class constructor-call identity proof",
                reason: "proved method has no source body".to_owned(),
            })?;
        let tasty_typed_rhs = factory_tasty
            .typed_bindings
            .typed_at(source_id, source_rhs)
            .ok_or_else(|| PairedPlanError::BatchUnit {
                phase: "cross-class constructor-call identity proof",
                reason: "proved method body has no TASTy typed binding".to_owned(),
            })?;
        let jvm_method = jvm_unit
            .classes
            .iter()
            .find(|class| class.class == proof.caller_class())
            .and_then(|class| {
                class
                    .methods
                    .iter()
                    .find(|method| method.method == proof.method())
            })
            .ok_or_else(|| PairedPlanError::BatchUnit {
                phase: "cross-class constructor-call identity proof",
                reason: "proved method is absent from the complete JVM unit".to_owned(),
            })?;
        if source_rhs != proof.source_rhs()
            || tasty_typed_rhs != proof.typed_rhs()
            || jvm_method.body != Some(proof.typed_rhs())
        {
            return Err(PairedPlanError::BatchUnit {
                phase: "cross-class constructor-call identity proof",
                reason:
                    "source proof, TASTy plan, and JVM method do not share the exact typed root"
                        .to_owned(),
            });
        }
    }

    let mut classfile_paths = std::collections::HashSet::with_capacity(drafts.len());
    let mut tasty_paths = std::collections::HashSet::with_capacity(drafts.len());
    let classes = drafts
        .iter()
        .enumerate()
        .map(|(class_index, draft)| {
            let proof = &compatibility[class_index];
            let classfile_path = format!("{}.class", proof.internal_name());
            let tasty_path = proof.tasty_path().to_owned();
            if !classfile_paths.insert(classfile_path.clone())
                || !tasty_paths.insert(tasty_path.clone())
            {
                return Err(PairedPlanError::BatchClass {
                    class_index,
                    declaration_index: draft.source.tree.index() as usize,
                    phase: "artifact path validation",
                    reason: "duplicate class-file or TASTy output path".to_owned(),
                });
            }
            Ok(PairedJvmTastyBatchClass {
                compatibility: proof,
                tasty_plan: &validated_tasty[class_index],
                class: draft.source.class,
                constructor: draft.source.constructor,
                source_member_order: draft.source_member_order.clone(),
                classfile_path,
                tasty_path,
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(consume(PairedJvmTastyBatchPlan {
        jvm_unit: &jvm_unit,
        classes: &classes,
        source_id,
        constructor_call_proofs: &constructor_call_proofs,
    }))
}

// Keep expected-Unit adaptation in the frontend assembly, before borrowing the
// canonical typed root for either output plan. Other result contracts are unchanged.
fn has_unit_method_result(
    store: &SemanticStore,
    method: SymbolId,
    definitions: &Definitions,
) -> bool {
    matches!(store.symbols.info(method), SymbolInfo::Complete(ty)
        if *ty == definitions.unit || matches!(store.types.try_get(*ty), Some(Type::Method(m)) if m.result == definitions.unit))
}

// The completed type must be one of this session's exact canonical builtins.
// General reference fields require the separate same-batch identity proof.
fn primitive_field_type(definitions: &Definitions, ty: TypeId) -> bool {
    [
        definitions.int,
        definitions.boolean,
        definitions.long,
        definitions.float,
        definitions.double,
    ]
    .contains(&ty)
}
