//! Preparing an individual bound source for ordinary-class analysis.
#[cfg(test)]
mod cancellation_tests;
use crate::core::{Packages, SemanticStore, SourceId, SourceSpan, Span};
use crate::namer::{NamerDiagnostic, NamerError};
use crate::source_declarations::{DeclarationDiagnostic, DeclarationError};
use crate::{
    NameSourceError, NamedClassSource, NamedSource, ParsedSource, SourceDiagnostic,
    SyntaxDiagnostic,
};

/// An owned finding from syntax, naming or ordinary-class projection. Clients
/// can inspect the original payload without rendering it. Byte ranges refer
/// to the original document version and IDs belong to the original session.
#[derive(Debug)]
pub enum PreparationDiagnostic {
    /// A lexer or parser issue from the bound parse.
    Syntax(SyntaxDiagnostic),
    /// A confirmed source issue from the namer.
    Naming(NamerDiagnostic),
    /// Naming could not finish because of a structural failure.
    NamerFailure {
        /// Source of the attempted naming transaction.
        source: SourceId,
        /// Original namer error, including variants without a source location.
        error: NamerError,
    },
    /// A declaration outside the projected subset, or an invalid binding.
    Declaration(DeclarationDiagnostic),
}

impl PreparationDiagnostic {
    /// Original file even when a diagnostic has no source range.
    pub fn source(&self) -> SourceId {
        match self {
            Self::Syntax(d) => d.location().source(),
            Self::Naming(d) => d.source(),
            Self::NamerFailure { source, .. } => *source,
            Self::Declaration(d) => d.error.source_id(),
        }
    }

    /// Original UTF-8 byte span, if supplied by the phase.
    pub fn location(&self) -> Option<SourceSpan> {
        match self {
            Self::Syntax(d) => Some(d.location()),
            Self::Naming(d) => Some(SourceSpan::new(d.source(), Span::without_point(d.span()))),
            Self::NamerFailure { .. } => None,
            Self::Declaration(d) => d.location,
        }
    }

    /// Stable machine-readable code. Structural naming failures have no code.
    pub fn code(&self) -> Option<&'static str> {
        Some(match self {
            Self::Syntax(SyntaxDiagnostic::Lexer { diagnostic, .. }) => diagnostic.issue().code(),
            Self::Syntax(SyntaxDiagnostic::Parser(d)) => d.issue().code(),
            Self::Naming(d) => d.code(),
            Self::NamerFailure { .. } => return None,
            Self::Declaration(d) => match d.error {
                DeclarationError::Unsupported { .. } => "declaration.unsupported",
                DeclarationError::InvalidBinding { .. } => "declaration.invalid_binding",
            },
        })
    }

    /// Renders the default message at publication time without consulting the session.
    pub fn render(&self) -> SourceDiagnostic {
        match self {
            Self::Syntax(d) => d.render(),
            Self::Naming(d) => SourceDiagnostic::from_namer(d),
            Self::NamerFailure { error, .. } => SourceDiagnostic::error(error.to_string(), None),
            Self::Declaration(d) => {
                let message = match d.error {
                    DeclarationError::Unsupported { .. } => {
                        "Unsupported declaration in the ordinary-class view"
                    }
                    DeclarationError::InvalidBinding { .. } => {
                        "Inconsistent source declaration binding"
                    }
                };
                SourceDiagnostic {
                    code: self.code(),
                    ..SourceDiagnostic::error(message.into(), d.location)
                }
            }
        }
    }
}

/// Outcome of preparing one bound file. A prepared file may have zero classes
/// or report omitted siblings. A rejected file supplies no class view.
#[derive(Debug)]
#[must_use = "inspect preparation diagnostics before proceeding"]
pub enum ClassPreparation {
    /// Naming and projection produced a view suitable for [`crate::NamedClassSources`].
    Prepared {
        /// Original named file with structurally projected ordinary classes in
        /// source order. Inspect recovered bodies before semantic checking.
        file: NamedClassSource,
        /// Original syntax findings for explicit recovery mode, followed by
        /// committed naming diagnostics and projection rejections.
        diagnostics: Vec<PreparationDiagnostic>,
    },
    /// Syntax, naming or a fatal projection error prevented preparation.
    Rejected {
        /// Original file ID, independent of diagnostic positions.
        source: SourceId,
        /// Findings from the failed phase and any preceding naming diagnostics.
        diagnostics: Vec<PreparationDiagnostic>,
    },
}

impl ParsedSource<SyntaxDiagnostic> {
    /// Prepares bounded recovered calls with the naming cancellation contract
    /// of [`Self::prepare_classes_controlled`]. Recovery classification checks
    /// control before naming, leaving the store unchanged on interruption.
    /// Post-commit class projection/recovery-record construction runs to
    /// completion between checks. Original syntax findings remain typed and in
    /// phase order on normal rejection; interruption returns no findings/view.
    pub fn prepare_classes_recovering_calls_controlled(
        self,
        filename: &str,
        store: &mut SemanticStore,
        packages: &mut Packages,
        control: &dyn crate::AnalysisControl,
    ) -> Result<ClassPreparation, crate::AnalysisCancelled> {
        self.prepare_recovering_with_control(filename, store, packages, Some(control))
    }

    /// Prepares clean input normally, or explicitly admits bounded unfinished
    /// calls in intact method bodies. All original syntax reports are returned
    /// before naming/projection reports. Recovered bodies are identified by
    /// canonical declarations in `NamedClassSource::recovered_bodies`.
    /// Unattributed findings retain the strict syntax rejection, before naming.
    /// Naming failures roll back; successful projection retains naming state.
    /// This does not certify bodies or permit emitting an incomplete class.
    pub fn prepare_classes_recovering_calls(
        self,
        filename: &str,
        store: &mut SemanticStore,
        packages: &mut Packages,
    ) -> ClassPreparation {
        self.prepare_recovering_with_control(filename, store, packages, None)
            .expect("ordinary preparation cannot be cancelled")
    }

    fn prepare_recovering_with_control(
        self,
        filename: &str,
        store: &mut SemanticStore,
        packages: &mut Packages,
        control: Option<&dyn crate::AnalysisControl>,
    ) -> Result<ClassPreparation, crate::AnalysisCancelled> {
        crate::analysis_control::check(control)?;
        if self.diagnostics.is_empty() {
            return self.prepare_with_control(filename, store, packages, control);
        }
        let recovery = match control {
            Some(control) => self.call_body_recovery_controlled(control)?,
            None => self.call_body_recovery(),
        };
        let Some(recovery) = recovery else {
            return self.prepare_with_control(filename, store, packages, control);
        };
        let source = self.syntax.call_names.source();
        let mut findings: Vec<_> = self
            .diagnostics
            .iter()
            .cloned()
            .map(PreparationDiagnostic::Syntax)
            .collect();
        let syntax = self.syntax.diagnostics.clone();
        let status = crate::namer::SourceParseStatus::Recovered;
        let named = match control {
            Some(control) => {
                self.name_with_status_controlled(filename, store, packages, status, control)
            }
            None => self
                .name_with_status(filename, store, packages, status)
                .map_err(crate::AnalysisError::Failed),
        };
        match named {
            Ok(named) => {
                let mut prepared = ClassPreparation::from_named(named, store);
                match &mut prepared {
                    ClassPreparation::Prepared { file, diagnostics } => {
                        for body in recovery {
                            let declaration = file
                                .classes()
                                .iter()
                                .flat_map(|c| c.methods())
                                .find(|d| d.tree == body.method);
                            if let Some(declaration) = declaration {
                                file.record_recovered_body(crate::RecoveredMethodBody {
                                    declaration,
                                    applications: body.applications.into_boxed_slice(),
                                    diagnostics: body
                                        .diagnostics
                                        .into_iter()
                                        .map(|i| SyntaxDiagnostic::Parser(syntax[i].clone()))
                                        .collect(),
                                });
                            }
                        }
                        findings.append(diagnostics);
                        *diagnostics = findings;
                    }
                    ClassPreparation::Rejected { diagnostics, .. } => {
                        findings.append(diagnostics);
                        *diagnostics = findings;
                    }
                }
                Ok(prepared)
            }
            Err(crate::AnalysisError::Cancelled(error)) => Err(error),
            Err(crate::AnalysisError::Failed(error)) => {
                match error {
                    NameSourceError::Rejected(issues) => {
                        findings.extend(issues.into_iter().map(PreparationDiagnostic::Naming))
                    }
                    NameSourceError::Namer { source, error } => {
                        findings.push(PreparationDiagnostic::NamerFailure { source, error })
                    }
                    NameSourceError::Syntax(parsed) => findings.extend(
                        parsed
                            .diagnostics
                            .into_iter()
                            .map(PreparationDiagnostic::Syntax),
                    ),
                }
                Ok(ClassPreparation::Rejected {
                    source,
                    diagnostics: findings,
                })
            }
        }
    }

    /// Names this already bound parse and projects ordinary classes in the same
    /// store. Supply the original filename and naming session's packages.
    /// Syntax issues skip naming; a rejected naming transaction rolls back.
    /// Projection leaves successful naming state intact, including omitted
    /// declarations. A structural projection failure returns no partial view.
    ///
    /// The result owns its typed diagnostics and never formats messages.
    /// Use [`Self::name`] directly when a caller needs the recovered syntax
    /// tree after rejection.
    pub fn prepare_classes(
        self,
        filename: &str,
        store: &mut SemanticStore,
        packages: &mut Packages,
    ) -> ClassPreparation {
        self.prepare_with_control(filename, store, packages, None)
            .expect("ordinary preparation cannot be cancelled")
    }

    /// Names and projects this bound file with cooperative control during the
    /// naming transaction. Cancellation restores only this naming transaction;
    /// earlier units and interned names remain. Reparse/rebind with a fresh
    /// control to retry in the same session. Syntax/naming/projection failures
    /// retain the original typed [`ClassPreparation`] findings.
    /// Successful naming commits at its final checkpoint. Subsequent read-only
    /// projection completes without another check or rollback, including on
    /// projection rejection. A cancellation requested after that commit may
    /// therefore return success; clients must still guard revision publication.
    /// Individual naming helpers finish between checkpoints; this is not a
    /// preemption or latency guarantee. Supply the original filename, and the
    /// same store/packages whose names were used for binding.
    pub fn prepare_classes_controlled(
        self,
        filename: &str,
        store: &mut SemanticStore,
        packages: &mut Packages,
        control: &dyn crate::AnalysisControl,
    ) -> Result<ClassPreparation, crate::AnalysisCancelled> {
        self.prepare_with_control(filename, store, packages, Some(control))
    }

    fn prepare_with_control(
        self,
        filename: &str,
        store: &mut SemanticStore,
        packages: &mut Packages,
        control: Option<&dyn crate::AnalysisControl>,
    ) -> Result<ClassPreparation, crate::AnalysisCancelled> {
        let source = self.syntax.call_names.source();
        let named = match control {
            Some(control) => self.name_controlled(filename, store, packages, control),
            None => self
                .name(filename, store, packages)
                .map_err(crate::AnalysisError::Failed),
        };
        let diagnostics = match named {
            Ok(file) => return Ok(ClassPreparation::from_named(file, store)),
            Err(crate::AnalysisError::Cancelled(error)) => return Err(error),
            Err(crate::AnalysisError::Failed(NameSourceError::Syntax(parsed))) => parsed
                .diagnostics
                .into_iter()
                .map(PreparationDiagnostic::Syntax)
                .collect(),
            Err(crate::AnalysisError::Failed(NameSourceError::Rejected(issues))) => issues
                .into_iter()
                .map(PreparationDiagnostic::Naming)
                .collect(),
            Err(crate::AnalysisError::Failed(NameSourceError::Namer { source, error })) => {
                vec![PreparationDiagnostic::NamerFailure { source, error }]
            }
        };
        Ok(ClassPreparation::Rejected {
            source,
            diagnostics,
        })
    }
}

impl ClassPreparation {
    /// Moves out the optional view and all diagnostics in phase order. A
    /// prepared file, including an empty one, yields `Some`. Match
    /// [`Self::Rejected`] directly to keep its explicit file ID.
    pub fn into_parts(self) -> (Option<NamedClassSource>, Vec<PreparationDiagnostic>) {
        match self {
            Self::Prepared { file, diagnostics } => (Some(file), diagnostics),
            Self::Rejected { diagnostics, .. } => (None, diagnostics),
        }
    }

    /// Projects an already committed named file with cooperative control, then
    /// assembles the same typed findings as ordinary source preparation. Unsupported
    /// siblings are reported alongside supported classes; a structural rejection
    /// yields [`Self::Rejected`]. Cancellation returns the complete original named
    /// unit in [`crate::ClassProjectionError::named`], with [`crate::AnalysisCancelled`]
    /// as its `error`, and no partial preparation result or diagnostics.
    ///
    /// Retry the retained unit in this same unchanged naming session with a fresh
    /// control. Naming has already committed and is never rerun or rolled back.
    /// Checks occur during class projection and recovery-record selection;
    /// diagnostic copying and final report
    /// assembly finish between checks. IDs and source spans keep their original
    /// session/revision obligations, and callers must guard publication by version.
    pub fn from_named_controlled(
        named: NamedSource,
        store: &SemanticStore,
        control: &dyn crate::AnalysisControl,
    ) -> Result<Self, crate::ClassProjectionError<crate::AnalysisCancelled>> {
        match named.project_classes_controlled(store, control) {
            Ok(projection) => Ok(Self::from_projection(Ok(projection))),
            Err(crate::ClassProjectionError {
                error: crate::AnalysisError::Failed(error),
                named,
            }) => Ok(Self::from_projection(Err(crate::ClassProjectionError {
                error,
                named,
            }))),
            Err(crate::ClassProjectionError {
                error: crate::AnalysisError::Cancelled(error),
                named,
            }) => Err(crate::ClassProjectionError { error, named }),
        }
    }

    pub(crate) fn from_named(named: NamedSource, store: &SemanticStore) -> Self {
        Self::from_projection(named.project_classes(store))
    }

    fn from_projection(
        projection: Result<crate::ClassProjection, crate::ClassProjectionError>,
    ) -> Self {
        let named = match &projection {
            Ok(projection) => projection.file.named(),
            Err(failure) => &failure.named,
        };
        let source = named.source();
        let mut diagnostics: Vec<_> = named
            .syntax_diagnostics()
            .iter()
            .cloned()
            .map(PreparationDiagnostic::Syntax)
            .chain(
                named
                    .diagnostics()
                    .iter()
                    .cloned()
                    .map(PreparationDiagnostic::Naming),
            )
            .collect();
        match projection {
            Ok(projection) => {
                diagnostics.extend(
                    projection
                        .rejections
                        .into_iter()
                        .map(PreparationDiagnostic::Declaration),
                );
                Self::Prepared {
                    file: projection.file,
                    diagnostics,
                }
            }
            Err(failure) => {
                diagnostics.push(PreparationDiagnostic::Declaration(
                    failure.error.diagnostic(&failure.named.syntax().ast),
                ));
                Self::Rejected {
                    source,
                    diagnostics,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
