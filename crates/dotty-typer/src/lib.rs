//! Source signature completion and bounded expression/method typing.
//!
//! The typer consumes a parsed and named untyped source tree. It does not
//! parse source, allocate declaration symbols, or load classpath entries.
//! [`SourceTyper::type_expression`] builds typed AST nodes for literals, term
//! identifiers, `this`, unique member selections, plain method applications,
//! typed `New` nodes, explicit positional type applications for a unique
//! polymorphic callee or a checked overload application, source type ascriptions, assignments to mutable
//! references, ordinary `if` expressions with a bounded branch join,
//! condition-bearing `while` expressions, and local `return` expressions in
//! methods with explicit result types.
//! Constructor candidates can be discovered from an instance type with
//! [`SourceTyper::constructors_of`]; this does not apply arguments or select an
//! overload.
//! [`SourceTyper::type_expression_expected`] checks
//! the adapted value type against a semantic expected type, retaining exact
//! constants when a literal singleton or union alternative requires them.
//! [`SourceTyper::expression_type_for_expected`] exposes the same type selection
//! for already-typed expressions without constructing adaptation trees.
//! [`SourceTyper::type_method_definition`] types a canonical named member
//! definition, including its signature, parameter declarations, and body.
//! Failed typing transactions roll back semantic changes and typed roots;
//! callers retain one-session source/typed bindings for backend planning.
//! Type arguments are projected in the expression's lexical context and
//! represented by typed `TypeTree` nodes carrying their semantic `TypeId`;
//! each source type-argument root maps to that node in `SourceTypedIndex`,
//! while nested type syntax is retained in its projected semantic type.
//! Unsupported expression forms return typed errors. Semantic type trees and
//! source-to-typed mappings are cached by source tree identity.
//!
//! Qualified type references use `ThisType` for an enclosing class prefix and
//! the canonical package `TypeRef` (with `no_prefix`) for package prefixes.
//! Call [`SourceTyper::with_resolver`] to supply semantic symbols outside the
//! entered source/session state; the default resolver is `NoResolver`.
//!
//! Type-name lookup checks lexical scopes from the innermost context outward.
//! Current-unit package definitions precede explicit imports, which precede
//! wildcard imports and package definitions from other source units. Imports
//! at the same lexical depth have equal precedence: distinct matching symbols
//! are ambiguous, while repeated bindings of the same symbol are accepted.
//! Import contexts are position-aware; a declaration sees only imports
//! preceding it in its source context chain.

#![deny(missing_docs)]
#![doc = include_str!("guide.md")]

mod argument_slots;
mod source_type_index;
mod source_typed_index;
pub use argument_slots::{ArgumentSlotError, ArgumentSlots};
mod typer;
mod types;

pub use source_type_index::SourceTypeIndex;
pub use source_typed_index::{ConflictingTypedTree, SourceTypedIndex};
pub use typer::{
    ConstructorCandidate, ControlledSourceTyper, ExplicitTypeApplicationCandidate,
    ExpressionContext, ExpressionScopeId, FieldInitializerContextIssue, MAX_MEMBER_LOOKUP_DEPTH,
    MAX_SOURCE_FUNCTION_ARITY, MAX_TYPE_RELATION_DEPTH, MAX_TYPE_RELATION_VIEWS,
    MAX_UNION_RELATION_COMPARISONS, MemberCandidate, MemberLookupError, NamedArgumentRejection,
    OverloadRejection, PatternKind, SignatureCompletion, SourceFunctionFamily, SourceFunctionKind,
    SourceFunctionPurity, SourceTyper, TypeArgumentBoundSide, TypeComparisonTypes,
    TypeMismatchTypes, TypeRelationError, TypedLocalBinding, TypedSourceOutput, TyperDiagnostic,
    TyperError, TyperWarning,
};
pub use types::{
    MAX_TYPE_NORMALIZATION_DEPTH, SymbolInfoState, TypeNormalizeError, TypeNormalizer,
};
