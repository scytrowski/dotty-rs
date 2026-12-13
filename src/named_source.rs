//! One session-bound compilation unit after successful source naming.
use crate::core::{Packages, SemanticStore, SourceId, SourceSemanticIndex};
use crate::namer::{
    NamerDiagnostic, NamerError, NamingOutcome, SourceParseStatus,
    name_compilation_unit_with_diagnostics,
};
use crate::parser::ParseResult;
use crate::source_declarations::{
    DeclarationDiagnostic, DeclarationError, SourceClass, read_source_classes,
    read_source_classes_controlled, source_classes, source_classes_controlled,
};
use crate::{ParsedSource, SourceFileCalls, SyntaxDiagnostic};
use std::sync::{Arc, OnceLock};

/// Typed outcome of a file that could not enter naming successfully.
#[derive(Debug)]
pub enum NameSourceError {
    /// Syntax diagnostics prevented naming. Includes the original recovered AST.
    Syntax(Box<ParsedSource<SyntaxDiagnostic>>),
    /// A confirmed source error. Diagnostics are owned and survive namer rollback.
    Rejected(Vec<NamerDiagnostic>),
    /// A structural naming failure, with the originating file ID.
    Namer {
        /// Source of the attempted compilation unit.
        source: SourceId,
        /// Original failure returned by the namer.
        error: NamerError,
    },
}

impl std::fmt::Display for NameSourceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Syntax(parsed) => write!(
                f,
                "source has {} syntax diagnostics",
                parsed.diagnostics.len()
            ),
            Self::Rejected(issues) => write!(
                f,
                "naming rejected source with {} diagnostics",
                issues.len()
            ),
            Self::Namer { error, .. } => error.fmt(f),
        }
    }
}
impl std::error::Error for NameSourceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Namer { error, .. } => Some(error),
            _ => None,
        }
    }
}

/// Failure of opt-in recovered naming, retaining earlier admitted syntax findings.
/// The original naming/admission error remains typed in [`Self::error`].
/// Cancellation is carried separately by [`crate::AnalysisError::Cancelled`].
#[derive(Debug)]
pub struct RecoveredNameSourceError {
    /// Original admission or naming failure. `Syntax` retains the rejected parse.
    pub error: NameSourceError,
    /// Syntax findings admitted before entering naming, in stable byte order.
    /// Empty for clean input and admission rejection; in the latter case the
    /// original reports belong to the parse in [`NameSourceError::Syntax`].
    pub syntax_diagnostics: Vec<SyntaxDiagnostic>,
}
impl std::fmt::Display for RecoveredNameSourceError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(f)
    }
}
impl std::error::Error for RecoveredNameSourceError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

impl ParsedSource<SyntaxDiagnostic> {
    /// Names this bound file with cooperative control and typed failures.
    /// Cancellation returns `AnalysisError::Cancelled` and restores the naming
    /// transaction, preserving earlier units and all interned names. Other
    /// errors are `AnalysisError::Failed` with the original [`NameSourceError`].
    /// This consumes the parse on every outcome; reparse/rebind to retry in the
    /// same session with a fresh control. All IDs, store and packages must belong
    /// to the binding session. The last check precedes naming commit; a later
    /// cancellation does not undo a successful result. Projection is separate.
    /// See [`crate::namer::name_compilation_unit_with_diagnostics_controlled`]
    /// for checkpoint granularity and helpers that complete between checks.
    pub fn name_controlled(
        self,
        filename: &str,
        store: &mut SemanticStore,
        packages: &mut Packages,
        control: &dyn crate::AnalysisControl,
    ) -> Result<NamedSource, crate::AnalysisError<NameSourceError>> {
        control.check().map_err(crate::AnalysisError::Cancelled)?;
        if !self.diagnostics.is_empty() {
            return Err(crate::AnalysisError::Failed(NameSourceError::Syntax(
                Box::new(self),
            )));
        }
        self.name_with_status_controlled(
            filename,
            store,
            packages,
            SourceParseStatus::Clean,
            control,
        )
    }

    /// Names clean input or intact method headers around admitted unfinished calls.
    /// Uses the same bounded provenance rules as
    /// [`Self::supports_call_recovery_controlled`]. Unrelated syntax failures return
    /// [`NameSourceError::Syntax`] with the original parse before naming. Original
    /// typed findings remain available through [`NamedSource::syntax_diagnostics`],
    /// including when naming fails via [`RecoveredNameSourceError`].
    ///
    /// Checks classification and the naming transaction. Cancellation before commit
    /// returns [`crate::AnalysisError::Cancelled`] and preserves earlier units;
    /// naming interruption rolls back this unit. This consumes the parse on every
    /// outcome; reparse/rebind to retry naming in the same session. Once naming
    /// commits, canonical recovery binding and diagnostic copying finish without
    /// further checks before publication. A later cancellation does not undo that
    /// commit. Recovered method bodies are marked unavailable before this returns,
    /// while their intact headers remain usable for signatures. All IDs, store and
    /// packages must belong to the binding session. For retryable post-commit work,
    /// pass the result to [`NamedSource::project_classes_controlled`].
    pub fn name_recovering_calls_controlled(
        self,
        filename: &str,
        store: &mut SemanticStore,
        packages: &mut Packages,
        control: &dyn crate::AnalysisControl,
    ) -> Result<NamedSource, crate::AnalysisError<RecoveredNameSourceError>> {
        if self.diagnostics.is_empty() {
            return self
                .name_controlled(filename, store, packages, control)
                .map_err(|error| match error {
                    crate::AnalysisError::Cancelled(error) => {
                        crate::AnalysisError::Cancelled(error)
                    }
                    crate::AnalysisError::Failed(error) => {
                        crate::AnalysisError::Failed(RecoveredNameSourceError {
                            error,
                            syntax_diagnostics: Vec::new(),
                        })
                    }
                });
        }
        let recovery = self
            .call_body_recovery_controlled(control)
            .map_err(crate::AnalysisError::Cancelled)?;
        let Some(recovery) = recovery else {
            return Err(crate::AnalysisError::Failed(RecoveredNameSourceError {
                error: NameSourceError::Syntax(Box::new(self)),
                syntax_diagnostics: Vec::new(),
            }));
        };
        let Self {
            syntax,
            diagnostics,
        } = self;
        let named = Self {
            syntax,
            diagnostics: Vec::new(),
        }
        .name_with_status_controlled(
            filename,
            store,
            packages,
            SourceParseStatus::Recovered,
            control,
        );
        match named {
            Ok(named) => Ok(named.with_call_recovery(recovery, diagnostics, store)),
            Err(crate::AnalysisError::Cancelled(error)) => {
                Err(crate::AnalysisError::Cancelled(error))
            }
            Err(crate::AnalysisError::Failed(error)) => {
                Err(crate::AnalysisError::Failed(RecoveredNameSourceError {
                    error,
                    syntax_diagnostics: diagnostics,
                }))
            }
        }
    }

    /// Names the intact result of [`crate::DetachedSource::bind`] in the store
    /// whose interner was used for binding. Supply the original file name
    /// including its extension. A file with syntax diagnostics keeps its AST
    /// and never enters naming. Failed naming rolls back its symbol, scope
    /// and package changes. Names interned before this call remain valid.
    pub fn name(
        self,
        filename: &str,
        store: &mut SemanticStore,
        packages: &mut Packages,
    ) -> Result<NamedSource, NameSourceError> {
        if !self.diagnostics.is_empty() {
            return Err(NameSourceError::Syntax(Box::new(self)));
        }
        self.name_with_status(filename, store, packages, SourceParseStatus::Clean)
    }

    pub(crate) fn name_with_status(
        self,
        filename: &str,
        store: &mut SemanticStore,
        packages: &mut Packages,
        status: SourceParseStatus,
    ) -> Result<NamedSource, NameSourceError> {
        let syntax = self.syntax;
        let source = syntax.call_names.source();
        let outcome = name_compilation_unit_with_diagnostics(
            &syntax.ast,
            syntax.root,
            source,
            filename,
            status,
            store,
            packages,
        )
        .map_err(|error| NameSourceError::Namer { source, error })?;
        finish_naming(syntax, outcome)
    }

    pub(crate) fn name_with_status_controlled(
        self,
        filename: &str,
        store: &mut SemanticStore,
        packages: &mut Packages,
        status: SourceParseStatus,
        control: &dyn crate::AnalysisControl,
    ) -> Result<NamedSource, crate::AnalysisError<NameSourceError>> {
        let syntax = self.syntax;
        let source = syntax.call_names.source();
        let outcome = crate::namer::name_compilation_unit_with_diagnostics_controlled(
            &syntax.ast,
            syntax.root,
            source,
            filename,
            status,
            store,
            packages,
            control,
        )
        .map_err(|error| match error {
            crate::AnalysisError::Cancelled(error) => crate::AnalysisError::Cancelled(error),
            crate::AnalysisError::Failed(error) => {
                crate::AnalysisError::Failed(NameSourceError::Namer { source, error })
            }
        })?;
        finish_naming(syntax, outcome).map_err(crate::AnalysisError::Failed)
    }
}

fn finish_naming(
    syntax: ParseResult,
    outcome: NamingOutcome,
) -> Result<NamedSource, NameSourceError> {
    match outcome {
        NamingOutcome::Named { index, diagnostics } => Ok(NamedSource {
            syntax: Arc::new(syntax),
            index,
            diagnostics,
            syntax_diagnostics: Vec::new(),
            recovery: Vec::new(),
        }),
        NamingOutcome::Rejected { diagnostics } => Err(NameSourceError::Rejected(diagnostics)),
    }
}

/// The original parse and the semantic index built from its exact tree and source.
/// Symbol and name IDs belong to the store used to bind and name this file.
/// Staged recovered naming also retains original syntax findings and installs
/// unavailable-body marks before exposing this unit to semantic clients.
#[derive(Debug)]
pub struct NamedSource {
    syntax: Arc<ParseResult>,
    index: Box<SourceSemanticIndex>,
    diagnostics: Vec<NamerDiagnostic>,
    syntax_diagnostics: Vec<SyntaxDiagnostic>,
    recovery: Vec<crate::RecoveredMethodBody>,
}

/// An ordinary-class projection of one named file, in source declaration order.
#[derive(Debug)]
pub struct NamedClassSource {
    named: NamedSource,
    classes: Vec<SourceClass>,
    navigation: OnceLock<Result<Box<SourceFileCalls>, DeclarationError>>,
    pub(crate) recovered_bodies: Vec<crate::RecoveredMethodBody>,
}

impl NamedClassSource {
    /// Method bodies admitted through bounded call recovery, in declaration order.
    /// Their headers remain available for signature work; these bodies must be
    /// skipped during ordinary checking. The parser findings remain authoritative.
    /// Empty for a source prepared through the strict clean-input API.
    pub fn recovered_bodies(&self) -> &[crate::RecoveredMethodBody] {
        &self.recovered_bodies
    }

    pub(crate) fn record_recovered_body(&mut self, body: crate::RecoveredMethodBody) {
        self.named
            .index
            .mark_body_unavailable(body.declaration.symbol);
        self.recovered_bodies.push(body);
    }

    /// Prepares direct-call navigation on first use and reuses the same index on
    /// subsequent queries. Shares the original parsed tokens and AST. Signature
    /// completion and class planning can skip this operation entirely.
    /// Inconsistent bindings or positions yield [`DeclarationError::InvalidBinding`].
    /// Complete successes and failures are cached. Concurrent cold readers may
    /// duplicate preparation before sharing the first complete result.
    pub fn navigation(&self) -> Result<&SourceFileCalls, DeclarationError> {
        let cached = self.navigation.get().unwrap_or_else(|| {
            // Prepare outside OnceLock's initializer: concurrent readers never
            // wait for another reader's complete per-file traversal.
            let prepared =
                SourceFileCalls::from_parse(&self.named.syntax, self.named.index(), self.classes())
                    .map(Box::new);
            self.navigation.get_or_init(|| prepared)
        });
        cached.as_ref().map(Box::as_ref).map_err(|e| *e)
    }

    /// Prepares or reuses [`Self::navigation`] with cooperative checks at entry,
    /// between classes/members on a cold cache, and before returning a cached
    /// result or publishing a newly prepared one. Returns the original typed
    /// validation failure in [`crate::AnalysisError::Failed`].
    ///
    /// Cancellation leaves this attempt's unfinished result unpublished. Retry
    /// on the same unchanged source with a fresh control; no reparsing, naming,
    /// or semantic-store mutation is needed. Complete successes and structural
    /// failures are cached; cancellation is never cached. Previously cached data
    /// remains available, including results published by concurrent readers.
    /// Concurrent cold readers may duplicate preparation and then share the
    /// first published result. Original parsed tokens and AST remain shared.
    /// Individual lookups/allocations and cache publication finish between
    /// checks; no latency bound or stable poll count is promised.
    pub fn navigation_controlled(
        &self,
        control: &dyn crate::AnalysisControl,
    ) -> Result<&SourceFileCalls, crate::AnalysisError<DeclarationError>> {
        use crate::AnalysisError;
        control.check().map_err(AnalysisError::Cancelled)?;
        let cached = if let Some(cached) = self.navigation.get() {
            control.check().map_err(AnalysisError::Cancelled)?;
            cached
        } else {
            let prepared = match SourceFileCalls::from_parse_controlled(
                &self.named.syntax,
                self.named.index(),
                self.classes(),
                control,
            ) {
                Ok(calls) => Ok(Box::new(calls)),
                Err(AnalysisError::Failed(error)) => Err(error),
                Err(AnalysisError::Cancelled(error)) => {
                    return Err(AnalysisError::Cancelled(error));
                }
            };
            control.check().map_err(AnalysisError::Cancelled)?;
            self.navigation.get_or_init(|| prepared)
        };
        cached
            .as_ref()
            .map(Box::as_ref)
            .map_err(|error| AnalysisError::Failed(*error))
    }

    /// File ID used by the typer for the declarations in this view.
    pub fn source(&self) -> SourceId {
        self.named.source()
    }

    /// Original untyped tree arena for this view's class, field and method IDs.
    pub fn ast(&self) -> &crate::core::AstArena<crate::core::Untyped> {
        &self.named.syntax.ast
    }

    /// Semantic bindings corresponding to [`Self::ast`].
    pub fn index(&self) -> &SourceSemanticIndex {
        self.named.index()
    }

    /// Original syntax and naming bindings used to build this projection.
    pub fn named(&self) -> &NamedSource {
        &self.named
    }

    /// Top-level ordinary classes in this unit and their canonical members.
    pub fn classes(&self) -> &[SourceClass] {
        &self.classes
    }
}

/// Complete ordinary classes and the declarations omitted from the same named file.
#[derive(Debug)]
#[must_use = "inspect rejections before treating the file as completely projected"]
pub struct ClassProjection {
    /// Original named file with its supported classes in source order. This can
    /// be empty even when naming has committed declarations to the store.
    pub file: NamedClassSource,
    /// One diagnostic per omitted top-level statement in source order, at its
    /// first unsupported tree. A rejected class contributes no members.
    pub rejections: Vec<DeclarationDiagnostic>,
}

/// A rejected or interrupted class projection, retaining its original named unit.
/// Naming has already committed successfully. The default payload is the original
/// declaration rejection; controlled projections use [`crate::AnalysisError`] to
/// distinguish interruption; [`crate::ClassPreparation::from_named_controlled`]
/// carries [`crate::AnalysisCancelled`] directly. Retry the retained unit in the
/// same naming session.
#[derive(Debug)]
pub struct ClassProjectionError<E = DeclarationError> {
    /// Original typed rejection or operational interruption for this attempt.
    pub error: E,
    /// Complete named file, still usable through its original index and syntax.
    pub named: Box<NamedSource>,
}

impl<E: std::fmt::Display> std::fmt::Display for ClassProjectionError<E> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.error.fmt(f)
    }
}

impl<E: std::error::Error + 'static> std::error::Error for ClassProjectionError<E> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

impl NamedSource {
    fn with_call_recovery(
        mut self,
        recovery: Vec<crate::call_recovery::BodyRecovery>,
        diagnostics: Vec<SyntaxDiagnostic>,
        store: &SemanticStore,
    ) -> Self {
        use crate::core::{SourceDefinition, SymbolKind};
        let source = self.source();
        for body in recovery {
            let Some(symbol) = self.index.symbol_at(source, body.method) else {
                continue;
            };
            if !store.symbols.contains(symbol)
                || store.symbols.get(symbol).kind != SymbolKind::Method
                || self.index.definition_of(symbol)
                    != Some(SourceDefinition::Canonical {
                        source,
                        tree: body.method,
                    })
            {
                continue;
            }
            // Naming has committed; bind only canonical method identities. This
            // local index is not exposed until all availability marks are ready.
            self.index.mark_body_unavailable(symbol);
            self.recovery.push(crate::RecoveredMethodBody {
                declaration: crate::source_declarations::Declaration {
                    symbol,
                    tree: body.method,
                },
                applications: body.applications.into_boxed_slice(),
                diagnostics: body
                    .diagnostics
                    .into_iter()
                    .map(|i| SyntaxDiagnostic::Parser(self.syntax.diagnostics[i].clone()))
                    .collect(),
            });
        }
        self.syntax_diagnostics = diagnostics;
        self
    }

    /// Projects ordinary top-level classes with the same session's store, using
    /// [`source_classes`]. On rejection the error returns this entire named unit.
    /// Projection reads the store and preserves all committed naming state.
    pub fn into_classes(
        self,
        store: &SemanticStore,
    ) -> Result<NamedClassSource, ClassProjectionError> {
        let classes = source_classes(
            &self.syntax.ast,
            self.syntax.root,
            self.source(),
            &self.index,
            store,
        );
        self.with_classes(classes)
    }

    /// Projects [`Self::into_classes`]'s strict subset with cooperative control.
    /// On any failure, including cancellation, returns this entire named unit in
    /// [`ClassProjectionError::named`]. Its `error` is either the original
    /// [`DeclarationError`] in [`crate::AnalysisError::Failed`] or operational
    /// [`crate::AnalysisError::Cancelled`]. No partial class view escapes.
    ///
    /// Retry the retained unit with the same unchanged store and a fresh control,
    /// without parsing, binding or naming again. Naming state is already committed
    /// and is never rolled back here. Checks cover declarations, constructor
    /// clauses/parameters, parents and members, and the final outcome; individual
    /// recovery-record selection is also controlled; copying individual records,
    /// lookups and allocations finish between checks. No latency or poll-count
    /// guarantee is provided. All IDs retain their original session obligations.
    pub fn into_classes_controlled(
        self,
        store: &SemanticStore,
        control: &dyn crate::AnalysisControl,
    ) -> Result<NamedClassSource, ClassProjectionError<crate::AnalysisError<DeclarationError>>>
    {
        let classes = source_classes_controlled(
            &self.syntax.ast,
            self.syntax.root,
            self.source(),
            &self.index,
            store,
            control,
        );
        self.with_classes_controlled(classes, control)
    }

    /// Projects complete ordinary classes and retains one typed rejection for
    /// each unsupported top-level declaration. An unsupported member excludes
    /// its entire enclosing class. Supply the store used for naming.
    ///
    /// A rejected package root or an encountered invalid binding returns the
    /// original named file in [`ClassProjectionError`], without a partial view.
    /// Projection leaves the store and naming index intact, including the symbols
    /// of omitted declarations. Inclusion by itself does not establish that
    /// a class's dependencies can be typed or emitted.
    pub fn project_classes(
        self,
        store: &SemanticStore,
    ) -> Result<ClassProjection, ClassProjectionError> {
        let mut rejections = Vec::new();
        let classes = read_source_classes(
            &self.syntax.ast,
            self.syntax.root,
            self.source(),
            &self.index,
            store,
            |error| {
                rejections.push(error.diagnostic(&self.syntax.ast));
                Ok(())
            },
        );
        Ok(ClassProjection {
            file: self.with_classes(classes)?,
            rejections,
        })
    }

    /// Projects [`Self::project_classes`]'s supported siblings with the same
    /// cancellation, ownership and same-session retry contract as
    /// [`Self::into_classes_controlled`]. A completed projection retains ordered
    /// typed diagnostics for omitted declarations. Interruption drops partial
    /// classes/rejections and returns the original named unit for another attempt.
    /// Admitted recovery records are selected only for canonical methods in included
    /// classes, in original declaration order. Availability marks and original syntax
    /// findings survive interruption with the retained unit.
    /// Invalid bindings still reject the complete projection with their exact
    /// [`DeclarationError`] payload; naming state and its diagnostics stay intact.
    pub fn project_classes_controlled(
        self,
        store: &SemanticStore,
        control: &dyn crate::AnalysisControl,
    ) -> Result<ClassProjection, ClassProjectionError<crate::AnalysisError<DeclarationError>>> {
        let mut rejections = Vec::new();
        let classes = read_source_classes_controlled(
            &self.syntax.ast,
            self.syntax.root,
            self.source(),
            &self.index,
            store,
            |error| {
                rejections.push(error.diagnostic(&self.syntax.ast));
                Ok(())
            },
            control,
        );
        Ok(ClassProjection {
            file: self.with_classes_controlled(classes, control)?,
            rejections,
        })
    }

    fn with_classes<E>(
        self,
        classes: Result<Vec<SourceClass>, E>,
    ) -> Result<NamedClassSource, ClassProjectionError<E>> {
        match classes {
            Ok(classes) => {
                let recovered_bodies = self
                    .selected_recovery(&classes, None)
                    .expect("ordinary recovery selection cannot be cancelled");
                Ok(NamedClassSource {
                    named: self,
                    classes,
                    navigation: OnceLock::new(),
                    recovered_bodies,
                })
            }
            Err(error) => Err(ClassProjectionError {
                error,
                named: Box::new(self),
            }),
        }
    }

    fn with_classes_controlled(
        self,
        classes: Result<Vec<SourceClass>, crate::AnalysisError<DeclarationError>>,
        control: &dyn crate::AnalysisControl,
    ) -> Result<NamedClassSource, ClassProjectionError<crate::AnalysisError<DeclarationError>>>
    {
        let classes = match classes {
            Ok(classes) => classes,
            Err(error) => {
                return Err(ClassProjectionError {
                    error,
                    named: Box::new(self),
                });
            }
        };
        match self.selected_recovery(&classes, Some(control)) {
            Ok(recovered_bodies) => Ok(NamedClassSource {
                named: self,
                classes,
                navigation: OnceLock::new(),
                recovered_bodies,
            }),
            Err(error) => Err(ClassProjectionError {
                error: crate::AnalysisError::Cancelled(error),
                named: Box::new(self),
            }),
        }
    }

    fn selected_recovery(
        &self,
        classes: &[SourceClass],
        control: Option<&dyn crate::AnalysisControl>,
    ) -> Result<Vec<crate::RecoveredMethodBody>, crate::AnalysisCancelled> {
        crate::analysis_control::check(control)?;
        let mut selected = Vec::new();
        // Clean and legacy sources keep their existing cheap projection path.
        if !self.recovery.is_empty() {
            let mut methods = std::collections::HashSet::new();
            for class in classes {
                crate::analysis_control::check(control)?;
                for member in &class.members {
                    crate::analysis_control::check(control)?;
                    if let crate::source_declarations::ClassMember::Method(method) = member {
                        methods.insert((method.symbol, method.tree));
                    }
                }
            }
            for body in &self.recovery {
                crate::analysis_control::check(control)?;
                if methods.contains(&(body.declaration.symbol, body.declaration.tree)) {
                    selected.push(body.clone());
                }
            }
        }
        crate::analysis_control::check(control)?;
        Ok(selected)
    }

    /// Source ID captured by the parser, including for a file without calls.
    pub fn source(&self) -> SourceId {
        self.syntax.call_names.source()
    }

    /// Original arena, root, call-name tokens and effective parser features.
    pub fn syntax(&self) -> &ParseResult {
        &self.syntax
    }

    /// Naming bindings for this file's original tree IDs.
    pub fn index(&self) -> &SourceSemanticIndex {
        &self.index
    }

    /// Original typed syntax findings admitted by
    /// [`ParsedSource::name_recovering_calls_controlled`], in the bound parse's
    /// stable byte order. Empty for strict clean naming. Legacy consuming preparation
    /// returns its syntax findings in [`crate::ClassPreparation`] instead.
    /// Retain these reports
    /// when publishing a partial source; they do not certify its recovered bodies.
    pub fn syntax_diagnostics(&self) -> &[SyntaxDiagnostic] {
        &self.syntax_diagnostics
    }

    /// Diagnostics committed by the namer on success, in emission order.
    pub fn diagnostics(&self) -> &[NamerDiagnostic] {
        &self.diagnostics
    }
}

#[cfg(test)]
mod tests {
    mod navigation_control;
    mod projection_control;
    mod recovered_naming;
    use super::*;
    use crate::core::{Packages, SemanticStore, TreeKind};

    mod projection;

    #[test]
    fn definition_query_preserves_a_malformed_file_index_error() {
        let mut store = SemanticStore::new();
        let source = SourceId::from_index(3);
        let mut file = crate::parse_source(source, "class A; class B", Default::default())
            .unwrap()
            .bind(&mut store.names)
            .name("Both.scala", &mut store, &mut Packages::new())
            .unwrap()
            .into_classes(&store)
            .unwrap();
        file.classes.reverse();
        let sources = crate::NamedClassSources::new([&file], &store).unwrap();
        assert_eq!(
            sources.definition_at(source, 0, &Default::default(), &Default::default(), &store),
            Err(DeclarationError::InvalidBinding {
                source,
                tree: file.classes[1].tree
            })
        );
        let index = crate::ResolvedCallIndex::build(
            &sources,
            &Default::default(),
            &Default::default(),
            &store,
        );
        let expected = DeclarationError::InvalidBinding {
            source,
            tree: file.classes[1].tree,
        };
        assert_eq!(index.diagnostics(), [expected.diagnostic(file.ast())]);
    }

    #[test]
    fn navigation_is_lazy_and_shares_original_overload_name_tokens() {
        let text = "class A { def take(n: Int): Int = n; def take(b: Boolean): Int = 7 }";
        let mut store = SemanticStore::new();
        let unit = crate::parse_source(SourceId::from_index(2), text, Default::default())
            .unwrap()
            .bind(&mut store.names)
            .name("A.scala", &mut store, &mut Packages::new())
            .unwrap()
            .into_classes(&store)
            .unwrap();
        assert!(unit.navigation.get().is_none());
        let calls = unit.navigation().unwrap();
        assert!(std::ptr::eq(calls, unit.navigation().unwrap()));
        assert!(std::ptr::eq(
            calls.call_names(),
            &unit.named().syntax().call_names
        ));
        for (m, offset) in unit.classes()[0]
            .methods()
            .zip([text.find("take").unwrap(), text.rfind("take").unwrap()])
        {
            let span = calls.call_names().method_name(m.tree).unwrap();
            assert_eq!(span.start() as usize, offset);
            assert_eq!(span.end() as usize, offset + 4);
        }
    }

    #[test]
    fn trait_rejection_returns_the_named_file_and_exact_declaration_site() {
        let mut store = SemanticStore::new();
        let mut packages = Packages::new();
        let source = SourceId::from_index(9);
        let name = |store: &mut SemanticStore, packages: &mut Packages, source, text: &str| {
            crate::parse_source(source, text, Default::default())
                .unwrap()
                .bind(&mut store.names)
                .name("Api.scala", store, packages)
                .unwrap()
        };
        let text = "package demo\ntrait T";
        let unit = name(&mut store, &mut packages, source, text);
        let checkpoint = store.checkpoint();
        let failure = unit.into_classes(&store).unwrap_err();
        let DeclarationError::Unsupported { tree, source: id } = failure.error else {
            panic!("expected unsupported trait")
        };
        assert_eq!(id, source);
        let named = failure.named;
        let symbol = named.index().symbol_at(source, tree).unwrap();
        assert_eq!(
            store.symbols.get(symbol).kind,
            crate::core::SymbolKind::Trait
        );
        assert_eq!(store.checkpoint(), checkpoint);
        let span = failure.error.location(&named.syntax().ast).unwrap();
        let range = span.span().range();
        assert_eq!(
            &text[range.start() as usize..range.end() as usize],
            "trait T"
        );
        let mut other = name(
            &mut store,
            &mut packages,
            SourceId::from_index(10),
            "package demo\nclass U",
        );
        assert_eq!(failure.error.location(&other.syntax().ast), None);
        other.index = Box::default();
        assert!(matches!(
            other.into_classes(&store).unwrap_err().error,
            DeclarationError::InvalidBinding { .. }
        ));
    }
    #[test]
    fn syntax_and_naming_rejections_preserve_their_payloads_and_session() {
        let mut store = SemanticStore::new();
        let mut packages = Packages::new();
        let source = SourceId::from_index(9);
        let broken = "package demo\nclass Outer { private[Missing] val hidden: Int 1 }";
        let fixed_syntax = broken.replace("Int 1", "Int = 1");
        for (text, site) in [(broken, "1"), (&fixed_syntax, "Missing")] {
            let parsed = crate::parse_source(source, text, Default::default())
                .unwrap()
                .bind(&mut store.names);
            let checkpoint = store.checkpoint();
            let span = match parsed
                .name("Outer.scala", &mut store, &mut packages)
                .unwrap_err()
            {
                NameSourceError::Syntax(recovered) => {
                    assert!(matches!(
                        recovered.syntax.ast.get(recovered.syntax.root).kind,
                        TreeKind::PackageDef(_)
                    ));
                    let [SyntaxDiagnostic::Parser(d)] = recovered.diagnostics.as_slice() else {
                        panic!("expected parser issue")
                    };
                    assert_eq!(d.issue().code(), "parser.declaration.expected_value_equals");
                    recovered.diagnostics[0].location()
                }
                NameSourceError::Rejected(issues) => {
                    let [d] = issues.as_slice() else {
                        panic!("expected naming issue")
                    };
                    assert!(
                        matches!(d.issue(), crate::namer::NamerIssue::InvalidVisibilityQualifier { qualifier, .. } if qualifier == "Missing")
                    );
                    crate::SourceDiagnostic::from_namer(d).location.unwrap()
                }
                other => panic!("{other:?}"),
            };
            let r = span.span().range();
            assert_eq!(span.source(), source);
            assert_eq!(&text[r.start() as usize..r.end() as usize], site);
            assert_eq!(store.checkpoint(), checkpoint);
            assert!(packages.get(&["demo"]).is_none());
        }
        let valid = fixed_syntax.replace("[Missing]", "");
        let unit = crate::parse_source(source, &valid, Default::default())
            .unwrap()
            .bind(&mut store.names)
            .name("Outer.scala", &mut store, &mut packages)
            .unwrap();
        assert!(unit.diagnostics().is_empty());
        assert!(packages.get(&["demo"]).is_some());
    }

    #[test]
    fn structural_namer_failures_keep_the_typed_error() {
        let mut store = SemanticStore::new();
        let source = SourceId::from_index(3);
        let mut parsed = crate::parse_source(source, "class A", Default::default())
            .unwrap()
            .bind(&mut store.names);
        let tree = parsed
            .syntax
            .ast
            .iter()
            .find(|(_, n)| matches!(n.kind, TreeKind::TypeDef(_)))
            .unwrap()
            .0;
        parsed.syntax.root = tree;
        assert!(
            matches!(parsed.name("A.scala",&mut store,&mut Packages::new()),
            Err(NameSourceError::Namer {source:id, error:NamerError::RootIsNotPackage{tree_index}}) if id == source && tree_index == tree.index())
        );
    }
    #[test]
    fn same_slot_fields_retain_their_source_class_and_symbol() {
        let mut store = SemanticStore::new();
        let mut packages = Packages::new();
        let mut fields = Vec::new();
        for (i, name) in [(3, "A"), (7, "B")] {
            let source = SourceId::from_index(i);
            let unit = crate::parse_source(
                source,
                &format!("class {name} {{ val seed = 1 }}"),
                Default::default(),
            )
            .unwrap()
            .bind(&mut store.names)
            .name(&format!("{name}.scala"), &mut store, &mut packages)
            .unwrap();
            assert_eq!(unit.source(), source);
            let (tree, _) = unit
                .syntax()
                .ast
                .iter()
                .find(|(_, n)| matches!(n.kind, TreeKind::ValDef(_)))
                .unwrap();
            let symbol = unit.index().symbol_at(unit.source(), tree).unwrap();
            let class = store.symbols.owner(symbol).unwrap();
            assert_eq!(
                store.names.resolve(store.symbols.get(class).name.text()),
                name
            );
            assert_eq!(store.symbols.get(symbol).position.unwrap().source(), source);
            fields.push((tree, symbol));
        }
        assert_eq!(fields[0].0, fields[1].0);
        assert_ne!(fields[0].1, fields[1].1);
    }
}
