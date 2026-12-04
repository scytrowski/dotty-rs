//! Shared semantic foundation for the Dotty frontend and backend.
//!
//! `dotty-core` represents symbols, types, and syntax/typed trees as one
//! model shared by the source parser, the classfile loader, the TASTy
//! unpickler, and the namer/typer, instead of each of them inventing its own.
//! It knows nothing about the concrete lexer implementation, JVM classfiles,
//! TASTy's wire format, or type inference — see `docs/dotty-core-design.md`
//! for the full design and the boundary with those crates.
//!
//! The source frontend, TASTy adapters, classpath loader, and bounded JVM
//! backend consume this shared model. Start with [`SemanticStore`], bootstrap
//! [`Definitions`] once, and retain canonical source/typed bindings when
//! handing trees to later phases. IDs are arena-relative: callers must not mix
//! same-slot IDs from independently allocated sessions. Unsupported semantics
//! remain the responsibility of the consuming phase, not this foundational crate.

#![deny(missing_docs)]
#![doc = include_str!("guide.md")]

mod analysis_control;
pub mod ast;
pub use analysis_control::{AnalysisCancelled, AnalysisControl, AnalysisError, CancellationToken};
mod context_closure;
mod source_literal;
mod source_type;
pub use source_literal::SourceLiteral;
pub use source_type::{
    SourceNamedType, SourceType, SourceTypeError, SourceTypeKind, SourceTypeParameter,
};
pub mod definitions;
pub mod diagnostics;
pub mod ids;
pub mod names;
pub mod packages;
pub mod resolution;
pub mod source;
pub mod source_semantics;
pub mod source_typed_index;
pub mod store;
pub mod symbols;
pub mod token;
pub mod types;

/// Shared compiler foundation: source text, diagnostics, parser-facing token
/// contracts, identity, names, the type and symbol/scope model, and
/// phase-indexed syntax/typed trees.
pub mod core {
    pub use super::ast;
    pub use super::ast::*;
    pub use super::definitions;
    pub use super::definitions::*;
    pub use super::diagnostics;
    pub use super::diagnostics::*;
    pub use super::ids;
    pub use super::ids::*;
    pub use super::names;
    pub use super::names::*;
    pub use super::packages;
    pub use super::packages::*;
    pub use super::resolution;
    pub use super::resolution::*;
    pub use super::source;
    pub use super::source::*;
    pub use super::source_semantics::*;
    pub use super::source_typed_index::*;
    pub use super::store;
    pub use super::store::*;
    pub use super::symbols;
    pub use super::symbols::*;
    pub use super::token;
    pub use super::token::*;
    pub use super::types;
    pub use super::types::*;
    pub use super::{
        AnalysisCancelled, AnalysisControl, AnalysisError, CancellationToken, SourceLiteral,
        SourceNamedType, SourceType, SourceTypeError, SourceTypeKind, SourceTypeParameter,
    };
}

pub use ast::{AstArena, AstPhase, Modifiers, Tree, TreeKind, Typed, TypedAstBuilder, Untyped};
pub use context_closure::{CheckedUnaryContextClosure, checked_unary_context_closure};
pub use definitions::{
    BooleanPrimitiveOperatorRegistrationError, BooleanPrimitiveOperatorSymbols, Definitions,
    IntPrimitiveOperatorInfoState, IntPrimitiveOperatorRegistrationError,
    IntPrimitiveOperatorSymbols,
};
pub use diagnostics::{Diagnostic, DiagnosticSeverity};
pub use ids::{
    AnnotationId, ClassfileOriginId, CompletionId, NameId, ScopeId, SourceId, SymbolId,
    TastyOriginId, TreeId, TypeId,
};
pub use names::{Name, NameInterner, Namespace, TermName, TypeName};
pub use packages::{EnteredPackage, Packages};
pub use resolution::{
    MemberRequest, MemberSelector, MemberSpace, NoResolver, ResolutionError, ResolverCheckpoint,
    SymbolResolver,
};
pub use source::{
    LineIndex, SourceSpan, SourceText, SourceTextError, Span, SpanError, TextRange, TextRangeError,
    is_line_break_char,
};
pub use source_semantics::{
    GeneratedCaseClassMethod, GeneratedCaseClassMethodRole, SourceContext, SourceContextId,
    SourceDefinition, SourceExportSite, SourceSemanticIndex, SourceSemanticIndexError,
};
pub use source_typed_index::{
    ConflictingTypedTree, ConstructorInstantiation, DefaultedArgument, MemberReferenceType,
    MethodInstantiation, NamedCallBinding, SourceTypedIndex, TypeArgumentOrigin,
};
pub use store::{
    DefaultGetterError, SemanticStore, SourceClassParametersError, SourceConstructorError,
    SourcePrimaryConstructor, StoreCheckpoint,
};
pub use symbols::{
    OriginTable, Scope, ScopeArena, Symbol, SymbolFlags, SymbolInfo, SymbolKind, SymbolLinks,
    SymbolOrigin, SymbolTable, Visibility, source_modifier_flag,
};
pub use token::{
    HardKeyword, Punctuation, ScannerEvent, Token, TokenKind, TokenSource, TokenValue,
};
pub use types::{
    Annotation, AnnotationArena, AnnotationArgument, AnnotationArguments, AnnotationValue,
    ClassInfo, ClassTypeParameter, Constant, ErrorType, InstantiatedTypeLambda, MatchType,
    MethodKind, MethodParam, MethodParamSpec, MethodType, PolyType, ReservedTypeId, TermRefTarget,
    Type, TypeArena, TypeLambda, TypeParam, TypeParamSpec, TypeRebindError, TypeRefTarget,
    Variance, close_over_this, instantiate_type_lambda, method_type_from_symbols,
    poly_type_from_symbols, rebind_type_lambda, substitute_type_symbols, type_lambda_from_symbols,
};
