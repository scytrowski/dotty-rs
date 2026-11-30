//! Semantic validation and bounded TASTy production for Scala 3.9.0.
//!
//! The base [`ValidatedPicklePlan`] validates a public, ordinary top-level class in one explicit
//! package, its default constructor and bounded primitive method expressions.
//! Ordinary same-class applications support one plain clause of
//! Int/Boolean/Long/Float/Double parameters and a result from that set or Unit,
//! including an explicit empty clause.
//! Calls retain the exact planned method, parameter order and current-this receiver;
//! cross-class calls require separate bounded proofs.
//! [`EncodingContext`] projects names, types and canonical references into owned
//! wire fragments. [`ValidatedPicklePlan::declaration_skeleton`] assembles a
//! structurally validated, explicitly incomplete declaration document.
//! [`ValidatedPicklePlan::pickle`] includes the supported actual typed RHS in an owned
//! file. Independent Scala interoperability is checked by the pinned oracle.
//! See `docs/tasty-pickler-design.md` and `docs/tasty-pickler-oracle.md`.
//!
//! All IDs, indices and arenas must originate in one compilation session. Core
//! IDs are arena-relative, so validation detects out-of-range/stale references
//! and inconsistent relationships, but cannot authenticate a foreign same-slot
//! ID or a dishonest source-to-typed binding provider. Callers must preserve that
//! session invariant. Validation only borrows semantic data and publishes no files.
//!
//! [`ClassStatePicklePlan`] validates source-ordered private primitive fields,
//! their typed initializers, bounded primary-constructor inputs and ordinary
//! methods. Private Long/Float/Double val/var fields require explicit types and
//! directly matching literal initializers or direct copies of earlier initialized
//! private primitive fields of the same type through `field` or `this.field`.
//! Exact unary constructor parameters of the same primitive type may also
//! initialize fields. Self/forward and computed initializers remain unsupported.
//! Primitive reads/writes retain canonical
//! implicit or explicit current-this receivers and field/local/formal identities. It also exposes read-only proofs for a private immutable reference
//! field whose canonical target is a public class in the same source batch;
//! that proof retains the pending initializer roots but does not authorize
//! their serialization. [`ValidatedClassStatePlan::pickle`] emits only the
//! supported primitive class-state subset. The separate [`PicklePlan`] method-only path
//! also supports one plain Int constructor clause or one Boolean/Long/Float/Double input,
//! retaining the class-template and constructor-owned parameter identities.

#![deny(missing_docs)]
#![doc = include_str!("guide.md")]

mod artifact_name;
mod class_state_output;
mod error;
mod expression;
mod output;
mod plan;
mod projection;
mod skeleton;

/// Hard ceiling for native recursive expression traversals.
pub(crate) const MAX_EXPRESSION_DEPTH: usize = 256;

pub(crate) const fn bounded_expression_depth(configured: usize) -> usize {
    if configured < MAX_EXPRESSION_DEPTH {
        configured
    } else {
        MAX_EXPRESSION_DEPTH
    }
}

pub use error::{
    Builtin, LimitKind, PickleError, ReferenceError, SourceRole, TypeRole, UnsupportedFeature,
};
pub use plan::{
    ClassFieldPicklePlan, ClassMemberPicklePlan, ClassStatePicklePlan,
    ConditionalLocalReferenceSelectionBinding, ConditionalMutableReferenceAssignmentBinding,
    DefaultConstructorPlan, DirectFormalConstructorCallPairBinding,
    DistinctReferenceMethodParameter, DistinctReferenceMethodSignature,
    FormalLocalConstructorCallArgumentBinding, FormalLocalConstructorCallArgumentOrigin,
    FormalLocalConstructorCallPairBinding, LocalCounterInitializerBinding,
    LocalReceiverUnitCallBinding, LocalReferenceAliasBinding, LocalValueBinding, MethodPicklePlan,
    MutableCounterLocalInitializerBinding, MutableCounterReferenceAssignmentBinding,
    NestedConstructorCallBinding, NestedConstructorCallPairBinding,
    OrderedConstructorCallArgumentBinding, OrderedConstructorCallArgumentOrigin,
    OrderedConstructorCallArgumentPairBinding, PicklePlan, PlannedCallBinding,
    PrimaryConstructorInputPlan, SourceMetadata, SourceTypedBindings, ValidatedClassStatePlan,
    ValidatedMutableCounterDeclarationFragment, ValidatedMutableCounterReferenceAssignmentFragment,
    ValidatedPicklePlan, ValidatedSameBatchReferenceField, ValidationLimits,
};
pub use projection::{
    EncodingContext, ProjectedFragment, ProjectedMethodSignature, ProjectionLimits,
};
pub use skeleton::{
    DeclarationSkeleton, MutableCounterDeclarationFragment,
    MutableCounterReferenceAssignmentFragment, OmittedMethodBody, SkeletonDeclaration,
};

pub use output::{PickleLimits, PickledTasty};
