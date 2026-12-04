//! Compilation-unit naming entry point and traversal seam.

use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fmt;

use dotty_core::ast::given_name::{
    UnsupportedGivenNameTree, extract_given_type_name, given_type_tree_kind,
};
use dotty_core::ast::{
    ExtensionMethods, Modifier, Modifiers, Select, UntypedNode, VisibilitySyntax,
};
use dotty_core::{
    AstArena, GeneratedCaseClassMethodRole, Packages, Scope, ScopeId, SemanticStore, SourceContext,
    SourceContextId, SourceDefinition, SourceExportSite, SourceId, SourceSemanticIndex,
    SourceSemanticIndexError, SourceSpan, StoreCheckpoint, Symbol, SymbolFlags, SymbolId,
    SymbolInfo, SymbolKind, SymbolLinks, SymbolOrigin, TreeId, TreeKind, TypeName, Untyped,
    Visibility,
};

use crate::{NamerDiagnostic, NamerIssue, VisibilityAccess};

/// Internal structural error encountered while indexing a source tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NamerError {
    /// Internal propagation of operational cancellation. Controlled entry points
    /// return `AnalysisError::Cancelled` instead of exposing this as a source or
    /// structural failure. Ordinary entry points never generate this variant.
    AnalysisCancelled,
    /// A compilation-unit root must be a package definition.
    RootIsNotPackage {
        /// Zero-based index of the relevant tree in the original untyped source arena.
        tree_index: u32,
    },
    /// A definition tree was assigned more than one semantic symbol.
    DuplicateSourceTreeSymbol {
        /// Source buffer identity in the current compilation session.
        source: SourceId,
        /// Zero-based index of the relevant tree in the original untyped source arena.
        tree_index: u32,
    },
    /// A source tree was assigned more than one derived symbol for one owner.
    DuplicateDerivedSourceTreeSymbol {
        /// Semantic owner of the declaration; ownership is distinct from lookup scope.
        owner: SymbolId,
        /// Source buffer identity in the current compilation session.
        source: SourceId,
        /// Zero-based index of the relevant tree in the original untyped source arena.
        tree_index: u32,
    },
    /// Generated case-class method provenance could not be registered.
    GeneratedCaseClassMethodIndex {
        /// Underlying typed failure; inspect it for the more specific cause.
        error: SourceSemanticIndexError,
    },
    /// A semantic symbol was assigned conflicting canonical/derived source definitions.
    ConflictingSourceProvenance {
        /// Declaration identity involved in the operation, relative to the caller’s symbol table.
        symbol: SymbolId,
        /// Previously recorded value retained by the failed operation.
        existing: SourceDefinition,
        /// New value rejected because it conflicts with the existing entry.
        attempted: SourceDefinition,
    },
    /// An extension method was assigned prefix-clause metadata more than once.
    DuplicateExtensionPrefixClauses {
        /// Method declaration identity being inspected in the supplied session.
        method: SymbolId,
    },
    /// An export source tree was registered more than once.
    DuplicateSourceExportSite {
        /// Source buffer identity in the current compilation session.
        source: SourceId,
        /// Zero-based index of the relevant tree in the original untyped source arena.
        tree_index: u32,
    },
    /// A semantic owner was assigned more than one declaration scope.
    DuplicateDeclarationScope {
        /// Declaration identity involved in the operation, relative to the caller’s symbol table.
        symbol: SymbolId,
    },
    /// The file and package disagree with an existing wrapper registration.
    ConflictingSourcePackageWrapper {
        /// Source buffer identity in the current compilation session.
        source: SourceId,
        /// Package identity or path associated with this declaration.
        package: SymbolId,
    },
    /// A declaration symbol was assigned two different source contexts.
    DuplicateDeclarationContext {
        /// Declaration identity involved in the operation, relative to the caller’s symbol table.
        symbol: SymbolId,
        /// Previously recorded value retained by the failed operation.
        existing: SourceContextId,
        /// New value rejected because it conflicts with the existing entry.
        attempted: SourceContextId,
    },
    /// A source field was assigned more than one initializer context.
    DuplicateFieldInitializerContext {
        /// Field declaration identity being inspected in the supplied session.
        field: SymbolId,
    },
    /// A tree did not have the shape required by a naming routine.
    MalformedAstShape {
        /// Zero-based index of the relevant tree in the original untyped source arena.
        tree_index: u32,
        /// Required textual value used by this validation rule.
        expected: &'static str,
    },
    /// A case class uses a constructor shape not supported by generated apply synthesis.
    UnsupportedCaseClassCompanionShape {
        /// Zero-based index of the relevant tree in the original untyped source arena.
        tree_index: u32,
        /// Detailed reason for rejecting this input or dependency.
        reason: &'static str,
    },
    /// A qualified source visibility does not name an enclosing access boundary.
    InvalidVisibilityQualifier {
        /// Zero-based index of the relevant tree in the original untyped source arena.
        tree_index: u32,
        /// Optional source location; absent for nodes without source provenance.
        position: Option<SourceSpan>,
        /// Qualifier of the selected member or reference.
        qualifier: dotty_core::Name,
        /// Whether this access restriction is protected rather than private.
        protected: bool,
    },
    /// An anonymous given's type could not be reduced to a stable source name.
    UnsupportedGivenNameShape {
        /// Zero-based index of the relevant tree in the original untyped source arena.
        tree_index: u32,
        /// Optional source location; absent for nodes without source provenance.
        position: Option<SourceSpan>,
        /// Zero-based index of the relevant tree in the original untyped source arena.
        unsupported_tree_index: u32,
        /// Category outside the supported implementation subset.
        unsupported_kind: &'static str,
    },
    /// A structural anonymous given has no parent type from which to invent a name.
    AnonymousGivenWithoutParents {
        /// Zero-based index of the relevant tree in the original untyped source arena.
        tree_index: u32,
        /// Optional source location; absent for nodes without source provenance.
        position: Option<SourceSpan>,
    },
}

impl fmt::Display for NamerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AnalysisCancelled => dotty_core::AnalysisCancelled.fmt(f),
            Self::RootIsNotPackage { tree_index } => {
                write!(
                    f,
                    "compilation-unit root tree {tree_index} is not a PackageDef"
                )
            }
            Self::DuplicateSourceTreeSymbol { source, tree_index } => write!(
                f,
                "source {} tree {tree_index} already has a semantic symbol",
                source.index()
            ),
            Self::DuplicateDerivedSourceTreeSymbol {
                owner,
                source,
                tree_index,
            } => write!(
                f,
                "source {} tree {tree_index} already has a derived semantic symbol for owner {}",
                source.index(),
                owner.index()
            ),
            Self::GeneratedCaseClassMethodIndex { error } => write!(
                f,
                "generated case-class method provenance is inconsistent: {error}"
            ),
            Self::ConflictingSourceProvenance {
                symbol,
                existing,
                attempted,
            } => write!(
                f,
                "symbol {} already has source provenance {:?}, cannot assign {:?}",
                symbol.index(),
                existing,
                attempted
            ),
            Self::DuplicateExtensionPrefixClauses { method } => write!(
                f,
                "method symbol {} already has extension prefix clauses",
                method.index()
            ),
            Self::DuplicateSourceExportSite { source, tree_index } => write!(
                f,
                "source {} tree {tree_index} already has an export site",
                source.index()
            ),
            Self::DuplicateDeclarationScope { symbol } => {
                write!(
                    f,
                    "symbol {} already has a declaration scope",
                    symbol.index()
                )
            }
            Self::ConflictingSourcePackageWrapper { source, package } => write!(
                f,
                "conflicting wrapper registration for source {} and package {}",
                source.index(),
                package.index()
            ),
            Self::DuplicateDeclarationContext {
                symbol,
                existing,
                attempted,
            } => write!(
                f,
                "symbol {} already has source context {}, cannot assign context {}",
                symbol.index(),
                existing.index(),
                attempted.index()
            ),
            Self::DuplicateFieldInitializerContext { field } => write!(
                f,
                "field {} already has an initializer context",
                field.index()
            ),
            Self::MalformedAstShape {
                tree_index,
                expected,
            } => {
                write!(
                    f,
                    "tree {tree_index} does not have expected shape: {expected}"
                )
            }
            Self::UnsupportedCaseClassCompanionShape { tree_index, reason } => write!(
                f,
                "case class tree {tree_index} cannot receive a generated companion: {reason}"
            ),
            Self::InvalidVisibilityQualifier {
                tree_index,
                protected,
                ..
            } => {
                let visibility = if *protected { "protected" } else { "private" };
                write!(
                    f,
                    "tree {tree_index} has an invalid qualified {visibility} visibility"
                )
            }
            Self::UnsupportedGivenNameShape {
                tree_index,
                unsupported_kind,
                ..
            } => write!(
                f,
                "tree {tree_index} has an anonymous given with unsupported {unsupported_kind} name shape"
            ),
            Self::AnonymousGivenWithoutParents { tree_index, .. } => write!(
                f,
                "structural anonymous given tree {tree_index} has no parent types for name invention"
            ),
        }
    }
}

impl Error for NamerError {}

/// Whether the caller's source parser reported recovery diagnostics.
///
/// The namer does not depend on parser diagnostics, so callers must pass
/// [`Recovered`](Self::Recovered) whenever parsing returned any diagnostics,
/// including cases whose recovered AST contains no `ErrorNode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceParseStatus {
    /// Parsing completed without diagnostics.
    Clean,
    /// Parsing reported one or more diagnostics or recovery events.
    Recovered,
}

/// Result of naming through the opt-in diagnostic-aware entry point.
///
/// A rejected unit has source diagnostics but no semantic index. Structural
/// and internal failures are returned separately as [`NamerError`].
#[derive(Debug)]
pub enum NamingOutcome {
    /// Naming completed and produced a usable semantic index.
    Named {
        /// The completed semantic index.
        index: Box<SourceSemanticIndex>,
        /// Source diagnostics observed while naming. Currently empty on
        /// success because unsupported source issues reject the unit.
        diagnostics: Vec<NamerDiagnostic>,
    },
    /// A confirmed source error prevented creation of a usable index.
    Rejected {
        /// Source diagnostics retained after the naming transaction rolled
        /// back.
        diagnostics: Vec<NamerDiagnostic>,
    },
}

impl From<SourceSemanticIndexError> for NamerError {
    fn from(error: SourceSemanticIndexError) -> Self {
        match error {
            SourceSemanticIndexError::DuplicateSourceTreeSymbol { source, tree_index } => {
                Self::DuplicateSourceTreeSymbol { source, tree_index }
            }
            SourceSemanticIndexError::DuplicateDerivedSourceTreeSymbol {
                owner,
                source,
                tree_index,
            } => Self::DuplicateDerivedSourceTreeSymbol {
                owner,
                source,
                tree_index,
            },
            error @ (SourceSemanticIndexError::DuplicateGeneratedCaseClassMethodRole { .. }
            | SourceSemanticIndexError::DuplicateGeneratedCaseClassMethodSymbol {
                ..
            }
            | SourceSemanticIndexError::GeneratedCaseClassMethodClassMismatch { .. }) => {
                Self::GeneratedCaseClassMethodIndex { error }
            }
            SourceSemanticIndexError::ConflictingSourceProvenance {
                symbol,
                existing,
                attempted,
            } => Self::ConflictingSourceProvenance {
                symbol,
                existing,
                attempted,
            },
            SourceSemanticIndexError::DuplicateDeclarationScope { symbol } => {
                Self::DuplicateDeclarationScope { symbol }
            }
            SourceSemanticIndexError::ConflictingSourcePackageWrapper { source, package } => {
                Self::ConflictingSourcePackageWrapper { source, package }
            }
            SourceSemanticIndexError::DuplicateDeclarationContext {
                symbol,
                existing,
                attempted,
            } => Self::DuplicateDeclarationContext {
                symbol,
                existing,
                attempted,
            },
            SourceSemanticIndexError::DuplicateFieldInitializerContext { field } => {
                Self::DuplicateFieldInitializerContext { field }
            }
            SourceSemanticIndexError::DuplicateExtensionPrefixClauses { method } => {
                Self::DuplicateExtensionPrefixClauses { method }
            }
            SourceSemanticIndexError::DuplicateSourceExportSite { source, tree_index } => {
                Self::DuplicateSourceExportSite { source, tree_index }
            }
        }
    }
}

/// Dynamic traversal state for naming declarations.
///
/// This is intentionally local to a naming traversal and is never stored in
/// [`SemanticStore`].
#[derive(Clone, Debug)]
struct NamingContext {
    owner: SymbolId,
    scope: ScopeId,
    package_path: Vec<String>,
    source_context: SourceContextId,
}

#[derive(Clone, Copy)]
struct ContextualStat {
    tree: TreeId<Untyped>,
    source_context: SourceContextId,
}

struct PackageStatPartition {
    top_stats: Vec<ContextualStat>,
    wrapped_stats: Vec<ContextualStat>,
}

#[derive(Clone, Copy)]
struct SymbolSpec {
    kind: SymbolKind,
    flags: SymbolFlags,
    visibility: Visibility,
}

#[derive(Clone, Copy)]
enum GivenNameInput {
    TypeTree(TreeId<Untyped>),
    Template(TreeId<Untyped>),
}

#[derive(Clone, Copy)]
struct SourceModifierMapping {
    flags: SymbolFlags,
    visibility: Visibility,
}

struct PendingCompanion {
    class: SymbolId,
    object: SymbolId,
    scope: ScopeId,
    required_by: Option<TreeId<Untyped>>,
}

/// A declaration identity entered before scanning its nested declarations.
enum EnteredHeader {
    Package {
        tree: TreeId<Untyped>,
        context: NamingContext,
    },
    SourcePackageWrapper {
        stats: Vec<ContextualStat>,
        context: NamingContext,
        package_symbol: SymbolId,
    },
    ClassLike {
        tree: TreeId<Untyped>,
        symbol: SymbolId,
        scope: ScopeId,
        package_path: Vec<String>,
        declaration_context: SourceContextId,
    },
    ModuleClass {
        template: TreeId<Untyped>,
        object_symbol: SymbolId,
        enclosing_scope: ScopeId,
        symbol: SymbolId,
        scope: ScopeId,
        package_path: Vec<String>,
        declaration_context: SourceContextId,
    },
    Method {
        tree: TreeId<Untyped>,
        symbol: SymbolId,
        scope: ScopeId,
        extension_prefix_clauses: Option<Vec<Vec<TreeId<Untyped>>>>,
        declaration_context: SourceContextId,
    },
    SecondaryConstructor {
        tree: TreeId<Untyped>,
        symbol: SymbolId,
        scope: ScopeId,
        declaration_context: SourceContextId,
    },
    Field {
        tree: TreeId<Untyped>,
        symbol: SymbolId,
    },
    TypeAlias {
        tree: TreeId<Untyped>,
        symbol: SymbolId,
    },
}

/// Runs the source naming pass for one parsed compilation unit.
///
/// The pass enters or reuses package symbols and scopes, partitions package
/// declarations, and places supported top-level values, methods, aliases,
/// pattern binders, and extension methods in synthetic source package
/// wrappers. Ordinary classes and objects remain package members. The
/// returned index maps supported source symbol-producing trees to their semantic symbols and
/// scopes; synthetic wrapper identities have no source-tree mapping. These
/// symbols remain incomplete until later compiler phases provide their
/// semantic information.
///
/// If indexing fails, package registrations, allocated store entries, and
/// scope insertions made by this call are rolled back. The input keeps the
/// source ID and file name alongside arena-relative tree IDs. The file name,
/// including its extension, is retained for later top-level wrapper naming.
pub fn name_compilation_unit(
    arena: &AstArena<Untyped>,
    root: TreeId<Untyped>,
    source: SourceId,
    source_file_name: &str,
    store: &mut SemanticStore,
    packages: &mut Packages,
) -> Result<SourceSemanticIndex, NamerError> {
    run_name_compilation_unit(
        arena,
        root,
        source,
        source_file_name,
        SourceParseStatus::Recovered,
        store,
        packages,
        None,
    )
    .map(|(index, _)| index)
    .map_err(|(error, _)| error)
}

/// Runs source naming and classifies verified source failures as diagnostics.
///
/// Unlike [`name_compilation_unit`], this opt-in API distinguishes a rejected
/// source unit from internal structural failures. It never returns a partial
/// index: source rejection and internal errors both roll back the naming
/// transaction.
pub fn name_compilation_unit_with_diagnostics(
    arena: &AstArena<Untyped>,
    root: TreeId<Untyped>,
    source: SourceId,
    source_file_name: &str,
    parse_status: SourceParseStatus,
    store: &mut SemanticStore,
    packages: &mut Packages,
) -> Result<NamingOutcome, NamerError> {
    match run_name_compilation_unit(
        arena,
        root,
        source,
        source_file_name,
        parse_status,
        store,
        packages,
        None,
    ) {
        Ok((index, diagnostics)) => Ok(NamingOutcome::Named {
            index: Box::new(index),
            diagnostics,
        }),
        Err((_error, Some(diagnostic))) => Ok(NamingOutcome::Rejected {
            diagnostics: vec![diagnostic],
        }),
        Err((error, None)) => Err(error),
    }
}

/// Names one unit with cooperative checks and the same typed outcomes as
/// [`name_compilation_unit_with_diagnostics`]. Cancellation is operational
/// `AnalysisError::Cancelled`, never a source diagnostic or partial index.
/// Cancellation and failures roll back this call's allocations, package
/// registrations, insertions into existing scopes and companion links. Earlier
/// successful units remain usable; interned names remain valid and are retained.
/// The caller must exclusively own mutations to the same AST/session/packages
/// while naming and must not retain IDs allocated by a failed call.
/// Checks cover entry, AST validation, declaration/parameter traversal and final
/// commit. Individual package entry, synthesis, shape/comparison and rollback
/// helpers complete between checks; no latency bound or stable poll count is
/// promised. Successful naming commits; projection is a separate operation.
#[allow(clippy::too_many_arguments)]
pub fn name_compilation_unit_with_diagnostics_controlled(
    arena: &AstArena<Untyped>,
    root: TreeId<Untyped>,
    source: SourceId,
    source_file_name: &str,
    parse_status: SourceParseStatus,
    store: &mut SemanticStore,
    packages: &mut Packages,
    control: &dyn dotty_core::AnalysisControl,
) -> Result<NamingOutcome, dotty_core::AnalysisError<NamerError>> {
    match run_name_compilation_unit(
        arena,
        root,
        source,
        source_file_name,
        parse_status,
        store,
        packages,
        Some(control),
    ) {
        Ok((index, diagnostics)) => Ok(NamingOutcome::Named {
            index: Box::new(index),
            diagnostics,
        }),
        Err((NamerError::AnalysisCancelled, _)) => Err(dotty_core::AnalysisError::Cancelled(
            dotty_core::AnalysisCancelled,
        )),
        Err((_, Some(diagnostic))) => Ok(NamingOutcome::Rejected {
            diagnostics: vec![diagnostic],
        }),
        Err((error, None)) => Err(dotty_core::AnalysisError::Failed(error)),
    }
}

#[allow(clippy::too_many_arguments)]
fn run_name_compilation_unit(
    arena: &AstArena<Untyped>,
    root: TreeId<Untyped>,
    source: SourceId,
    source_file_name: &str,
    parse_status: SourceParseStatus,
    store: &mut SemanticStore,
    packages: &mut Packages,
    control: Option<&dyn dotty_core::AnalysisControl>,
) -> Result<(SourceSemanticIndex, Vec<NamerDiagnostic>), (NamerError, Option<NamerDiagnostic>)> {
    check_control(control).map_err(|error| (error, None))?;
    let checkpoint = store.checkpoint();
    let package_mark = packages.mark();
    let mut source_diagnostics_allowed = parse_status == SourceParseStatus::Clean;
    if source_diagnostics_allowed {
        for (_, tree) in arena.iter() {
            check_control(control).map_err(|error| (error, None))?;
            if matches!(tree.kind, TreeKind::PhaseSpecific(UntypedNode::Error(_))) {
                source_diagnostics_allowed = false;
                break;
            }
        }
    }
    let (result, scope_insertions, companion_updates, source_diagnostic) = {
        let mut namer = Namer {
            arena,
            source,
            source_file_name,
            store,
            packages,
            root,
            index: SourceSemanticIndex::new(),
            checkpoint,
            scope_insertions: Vec::new(),
            companion_links: Vec::new(),
            package_private_boundary: None,
            synthetic_enum_module_classes: HashSet::new(),
            wrapped_type_names: HashMap::new(),
            source_diagnostics_allowed,
            source_diagnostic: None,
            control,
            companion_updates: Vec::new(),
        };
        let mut result = namer.index();
        // This is the transaction's final check, including source rejections.
        // No check may happen after a successful result is published.
        if let Err(error) = namer.check() {
            result = Err(error);
        }
        let result = result.map(|()| namer.index);
        (
            result,
            namer.scope_insertions,
            namer.companion_updates,
            namer.source_diagnostic,
        )
    };
    match result {
        Ok(index) => Ok((index, Vec::new())),
        Err(error) => {
            for (symbol, previous) in companion_updates.into_iter().rev() {
                store.symbols.get_mut(symbol).links.companion = previous;
            }
            for (scope, symbol) in scope_insertions.into_iter().rev() {
                store.scopes.get_mut(scope).remove(symbol);
            }
            packages.roll_back_to(store, package_mark);
            store.rollback_to(checkpoint);
            Err((error, source_diagnostic))
        }
    }
}

fn check_control(control: Option<&dyn dotty_core::AnalysisControl>) -> Result<(), NamerError> {
    if let Some(control) = control {
        control.check().map_err(|_| NamerError::AnalysisCancelled)?;
    }
    Ok(())
}

struct Namer<'a> {
    arena: &'a AstArena<Untyped>,
    source: SourceId,
    source_file_name: &'a str,
    store: &'a mut SemanticStore,
    packages: &'a mut Packages,
    root: TreeId<Untyped>,
    index: SourceSemanticIndex,
    checkpoint: StoreCheckpoint,
    scope_insertions: Vec<(ScopeId, SymbolId)>,
    companion_links: Vec<PendingCompanion>,
    package_private_boundary: Option<(SymbolId, SymbolId)>,
    synthetic_enum_module_classes: HashSet<SymbolId>,
    wrapped_type_names: HashMap<Vec<String>, HashSet<TypeName>>,
    source_diagnostics_allowed: bool,
    source_diagnostic: Option<NamerDiagnostic>,
    control: Option<&'a dyn dotty_core::AnalysisControl>,
    companion_updates: Vec<(SymbolId, Option<SymbolId>)>,
}

impl Namer<'_> {
    fn check(&self) -> Result<(), NamerError> {
        check_control(self.control)
    }
    fn record_export_site(
        &mut self,
        tree: TreeId<Untyped>,
        owner: SymbolId,
        context: SourceContextId,
        extension: Option<&ExtensionMethods>,
    ) -> Result<(), NamerError> {
        self.index.record_export_site(SourceExportSite {
            source: self.source,
            tree,
            owner,
            context,
            extension_prefix_clauses: extension.map(|extension| extension.param_clauses.clone()),
        })?;
        Ok(())
    }

    fn index(&mut self) -> Result<(), NamerError> {
        let Some(root) = self.enter_package_header(self.root, &[], true, None)? else {
            return Ok(());
        };
        self.collect_wrapped_type_names()?;
        let mut pending = vec![(root, None)];
        while let Some((header, boundary)) = pending.pop() {
            self.check()?;
            self.package_private_boundary = boundary;
            let children = self.scan_entered_header(header)?;
            // Descendants inherit a wrapper's access boundary. Siblings
            // retain the boundary captured when their headers were queued.
            let child_boundary = self.package_private_boundary;
            pending.extend(
                children
                    .into_iter()
                    .rev()
                    .map(|child| (child, child_boundary)),
            );
        }
        self.link_companions()
    }

    fn partition_package_stats(
        &mut self,
        stats: &[TreeId<Untyped>],
        context: &NamingContext,
    ) -> Result<PackageStatPartition, NamerError> {
        let mut top_stats = Vec::new();
        let mut wrapped_stats = Vec::new();
        let mut active_context = context.source_context;
        for tree in stats {
            self.check()?;
            if matches!(self.arena.get(*tree).kind, TreeKind::Import(_)) {
                active_context = self.context_after_import(active_context, *tree);
                continue;
            }
            let wrapped = match &self.arena.get(*tree).kind {
                TreeKind::PackageDef(_) => false,
                TreeKind::ValDef(_) | TreeKind::DefDef(_) | TreeKind::Export(_) => true,
                TreeKind::TypeDef(definition) => self.is_wrapped_type(definition),
                TreeKind::PhaseSpecific(UntypedNode::ModuleDef(definition)) => {
                    let given_or_implicit =
                        definition.metadata.modifiers.iter().any(|modifier| {
                            matches!(modifier, Modifier::Given | Modifier::Implicit)
                        });
                    given_or_implicit
                        || self
                            .wrapped_type_names
                            .get(&context.package_path)
                            .is_some_and(|names| {
                                names.contains(&TypeName::new(definition.name.as_name().text()))
                            })
                }
                TreeKind::PhaseSpecific(
                    UntypedNode::PatDef(_) | UntypedNode::ExtensionMethods(_),
                ) => true,
                _ => continue,
            };
            let stat = ContextualStat {
                tree: *tree,
                source_context: active_context,
            };
            if wrapped {
                wrapped_stats.push(stat);
            } else {
                top_stats.push(stat);
            }
        }
        Ok(PackageStatPartition {
            top_stats,
            wrapped_stats,
        })
    }

    fn context_after_import(
        &mut self,
        parent: SourceContextId,
        import: TreeId<Untyped>,
    ) -> SourceContextId {
        let previous = *self.index.source_context(parent);
        self.index.alloc_source_context(SourceContext {
            owner: previous.owner,
            lexical_scope: previous.lexical_scope,
            parent: Some(parent),
            import: Some(import),
        })
    }

    fn child_source_context(
        &mut self,
        owner: SymbolId,
        lexical_scope: ScopeId,
        parent: Option<SourceContextId>,
    ) -> SourceContextId {
        self.index.alloc_source_context(SourceContext {
            owner,
            lexical_scope,
            parent,
            import: None,
        })
    }

    fn is_wrapped_type(&self, definition: &dotty_core::ast::TypeDef<Untyped>) -> bool {
        !matches!(self.arena.get(definition.rhs).kind, TreeKind::Template(_))
            || definition
                .metadata
                .modifiers
                .iter()
                .any(|modifier| matches!(modifier, Modifier::Given | Modifier::Implicit))
    }

    /// Collect names once per unit so an object can precede the wrapped type
    /// in a different clause of the same package.
    fn collect_wrapped_type_names(&mut self) -> Result<(), NamerError> {
        let mut pending = vec![(self.root, Vec::new())];
        let mut seen = HashSet::new();
        while let Some((tree, mut path)) = pending.pop() {
            self.check()?;
            if !seen.insert(tree) {
                return Err(NamerError::DuplicateSourceTreeSymbol {
                    source: self.source,
                    tree_index: tree.index(),
                });
            }
            let TreeKind::PackageDef(package) = &self.arena.get(tree).kind else {
                unreachable!("only package headers are collected")
            };
            if tree != self.root || !self.is_empty_package_sentinel(package.name) {
                path.extend(self.flatten_package_name(package.name)?);
            }
            for stat in package.stats.iter().rev() {
                self.check()?;
                match &self.arena.get(*stat).kind {
                    TreeKind::PackageDef(_) => pending.push((*stat, path.clone())),
                    TreeKind::TypeDef(definition) if self.is_wrapped_type(definition) => {
                        self.wrapped_type_names
                            .entry(path.clone())
                            .or_default()
                            .insert(definition.name);
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn enter_source_package_wrapper(
        &mut self,
        package_context: &NamingContext,
        stats: Vec<ContextualStat>,
    ) -> Result<EnteredHeader, NamerError> {
        if let Some(module_class) = self
            .index
            .source_package_wrapper(self.source, package_context.owner)
            && let Some(scope) = self.index.scope_of(module_class)
        {
            return Ok(EnteredHeader::SourcePackageWrapper {
                stats,
                context: NamingContext {
                    owner: module_class,
                    scope,
                    package_path: package_context.package_path.clone(),
                    source_context: package_context.source_context,
                },
                package_symbol: package_context.owner,
            });
        }
        let stem = self
            .source_file_name
            .rsplit_once('.')
            .map_or(self.source_file_name, |(stem, _)| stem);
        let object_text = format!("{stem}$package");
        let module_class_text = format!("{object_text}$");
        let object_name =
            *dotty_core::TermName::new(self.store.names.intern(&object_text)).as_name();
        let module_class_name =
            *TypeName::new(self.store.names.intern(&module_class_text)).as_name();
        let object_symbol = self.store.symbols.alloc(Symbol {
            name: object_name,
            owner: Some(package_context.owner),
            kind: SymbolKind::Object,
            flags: SymbolFlags::EMPTY,
            visibility: Visibility::Public,
            info: SymbolInfo::Missing,
            origin: SymbolOrigin::Synthetic,
            annotations: Vec::new(),
            position: None,
            links: SymbolLinks::default(),
        });
        self.enter_in_scope(package_context.scope, object_name, object_symbol);

        let module_class = self.store.symbols.alloc(Symbol {
            name: module_class_name,
            owner: Some(package_context.owner),
            kind: SymbolKind::ModuleClass,
            flags: SymbolFlags::EMPTY,
            visibility: Visibility::Public,
            info: SymbolInfo::Missing,
            origin: SymbolOrigin::Synthetic,
            annotations: Vec::new(),
            position: None,
            links: SymbolLinks::default(),
        });
        self.enter_in_scope(package_context.scope, module_class_name, module_class);
        let scope = self.store.scopes.alloc(Scope::new(Some(module_class)));
        self.index.record_source_package_wrapper(
            self.source,
            package_context.owner,
            module_class,
            scope,
        )?;

        Ok(EnteredHeader::SourcePackageWrapper {
            stats,
            context: NamingContext {
                owner: module_class,
                scope,
                package_path: package_context.package_path.clone(),
                source_context: package_context.source_context,
            },
            package_symbol: package_context.owner,
        })
    }

    fn scan_source_package_wrapper(
        &mut self,
        stats: &[ContextualStat],
        context: &NamingContext,
        package_symbol: SymbolId,
    ) -> Result<Vec<EnteredHeader>, NamerError> {
        self.package_private_boundary = Some((context.owner, package_symbol));
        let mut headers = Vec::new();
        for stat in stats {
            self.check()?;
            headers.extend(self.enter_wrapped_stat_headers(*stat, context)?);
        }
        Ok(headers)
    }

    fn enter_wrapped_stat_headers(
        &mut self,
        stat: ContextualStat,
        context: &NamingContext,
    ) -> Result<Vec<EnteredHeader>, NamerError> {
        let tree = stat.tree;
        let mut declaration_context = context.clone();
        declaration_context.source_context = stat.source_context;
        match &self.arena.get(tree).kind {
            TreeKind::TypeDef(definition) => {
                if matches!(self.arena.get(definition.rhs).kind, TreeKind::Template(_)) {
                    Ok(self
                        .enter_class_or_trait_header(tree, &declaration_context)?
                        .into_iter()
                        .collect())
                } else {
                    let definition = definition.clone();
                    let spec = self.source_symbol_spec(
                        tree,
                        &definition.metadata,
                        context.owner,
                        SymbolKind::TypeAlias,
                    )?;
                    let symbol = self.enter_symbol(
                        tree,
                        *definition.name.as_name(),
                        context.owner,
                        context.scope,
                        spec,
                    )?;
                    self.index
                        .record_declaration_context(symbol, stat.source_context)?;
                    Ok(vec![EnteredHeader::TypeAlias { tree, symbol }])
                }
            }
            TreeKind::ValDef(definition) => {
                let definition = definition.clone();
                let name = self.normalize_given_name(
                    tree,
                    *definition.name.as_name(),
                    &definition.metadata,
                    GivenNameInput::TypeTree(definition.tpt),
                )?;
                let spec = self.source_symbol_spec(
                    tree,
                    &definition.metadata,
                    context.owner,
                    SymbolKind::Field,
                )?;
                let symbol = self.enter_symbol(tree, name, context.owner, context.scope, spec)?;
                self.index
                    .record_declaration_context(symbol, stat.source_context)?;
                Ok(vec![EnteredHeader::Field { tree, symbol }])
            }
            TreeKind::DefDef(definition) => self
                .enter_method_header(
                    tree,
                    definition,
                    context.owner,
                    context.scope,
                    None,
                    stat.source_context,
                )
                .map(|header| vec![header]),
            TreeKind::PhaseSpecific(UntypedNode::ModuleDef(_)) => Ok(self
                .enter_module_header(tree, &declaration_context)?
                .into_iter()
                .collect()),
            // These raw source forms are assigned to the package wrapper by
            // partitioning. Their lowered declarations are handled by later
            // naming work, so they do not introduce identities here.
            TreeKind::PhaseSpecific(UntypedNode::PatDef(definition)) => self
                .enter_pattern_binding_headers(
                    tree,
                    definition,
                    context.owner,
                    context.scope,
                    stat.source_context,
                ),
            TreeKind::Export(_) => {
                self.record_export_site(tree, context.owner, stat.source_context, None)?;
                Ok(Vec::new())
            }
            TreeKind::PhaseSpecific(UntypedNode::ExtensionMethods(extension)) => self
                .enter_extension_method_headers(
                    extension,
                    context.owner,
                    context.scope,
                    stat.source_context,
                ),
            _ => Ok(Vec::new()),
        }
    }

    fn collect_pattern_bindings(
        &self,
        patterns: &[TreeId<Untyped>],
    ) -> Result<Vec<(TreeId<Untyped>, dotty_core::Name)>, NamerError> {
        enum Task {
            Visit(TreeId<Untyped>),
            Finish(TreeId<Untyped>),
        }

        let mut bindings = Vec::new();
        let mut names = HashSet::new();
        let mut pending = Vec::new();
        for &root in patterns {
            self.check()?;
            // Shared subtrees contribute their bindings once per root. Track
            // the active path separately so a cycle remains an error.
            let mut active = HashSet::new();
            let mut complete = HashSet::new();
            // A direct (possibly typed) identifier in a val/var declaration
            // declares its name even when capitalized or backquoted.
            let direct_ident = match &self.arena.get(root).kind {
                TreeKind::Typed(typed) => typed.expr,
                _ => root,
            };
            pending.push(Task::Visit(root));
            while let Some(task) = pending.pop() {
                self.check()?;
                let tree = match task {
                    Task::Finish(tree) => {
                        active.remove(&tree);
                        complete.insert(tree);
                        continue;
                    }
                    Task::Visit(tree) => tree,
                };
                if complete.contains(&tree) {
                    continue;
                }
                if !active.insert(tree) {
                    return Err(NamerError::MalformedAstShape {
                        tree_index: tree.index(),
                        expected: "acyclic pattern tree",
                    });
                }
                pending.push(Task::Finish(tree));
                match &self.arena.get(tree).kind {
                    TreeKind::Ident(ident) => {
                        let text = self.store.names.resolve(ident.name.text());
                        let binds = if tree == direct_ident {
                            text != "_"
                        } else {
                            !ident.backquoted && dotty_core::names::is_variable_pattern_name(text)
                        };
                        if binds && ident.name.is_term() && names.insert(ident.name) {
                            bindings.push((tree, ident.name));
                        }
                    }
                    TreeKind::Bind(binding) => {
                        if binding.name.is_term()
                            && self.store.names.resolve(binding.name.text()) != "_"
                            && names.insert(binding.name)
                        {
                            bindings.push((tree, binding.name));
                        }
                        pending.push(Task::Visit(binding.body));
                    }
                    TreeKind::NamedArg(arg) => pending.push(Task::Visit(arg.arg)),
                    TreeKind::PhaseSpecific(UntypedNode::InterpolatedString(string)) => {
                        pending.extend(string.parts.iter().rev().copied().map(Task::Visit));
                    }
                    TreeKind::Block(block) if block.stats.is_empty() => {
                        pending.push(Task::Visit(block.expr))
                    }
                    TreeKind::Typed(typed) => pending.push(Task::Visit(typed.expr)),
                    TreeKind::Apply(application) => {
                        pending.extend(application.args.iter().rev().copied().map(Task::Visit));
                    }
                    TreeKind::Alternative(alternative) => {
                        if let Some(first) = alternative.alternatives.first() {
                            pending.push(Task::Visit(*first));
                        }
                    }
                    TreeKind::PhaseSpecific(UntypedNode::Parens(parens)) => {
                        pending.push(Task::Visit(parens.inner))
                    }
                    TreeKind::PhaseSpecific(UntypedNode::Tuple(tuple)) => {
                        pending.extend(tuple.elements.iter().rev().copied().map(Task::Visit));
                    }
                    TreeKind::PhaseSpecific(UntypedNode::InfixOp(infix)) => {
                        pending.push(Task::Visit(infix.right));
                        pending.push(Task::Visit(infix.left));
                    }
                    TreeKind::UnApply(unapply) => {
                        pending.extend(unapply.patterns.iter().rev().copied().map(Task::Visit));
                    }
                    _ => {}
                }
            }
        }
        Ok(bindings)
    }

    fn enter_pattern_binding_headers(
        &mut self,
        patdef_tree: TreeId<Untyped>,
        definition: &dotty_core::ast::PatDef,
        owner: SymbolId,
        scope: ScopeId,
        declaration_context: SourceContextId,
    ) -> Result<Vec<EnteredHeader>, NamerError> {
        if definition.modifiers.modifiers.contains(&Modifier::EnumCase) {
            return Ok(Vec::new());
        }

        let bindings = self.collect_pattern_bindings(&definition.patterns)?;
        if bindings.is_empty() {
            return Ok(Vec::new());
        }

        let spec =
            self.source_symbol_spec(patdef_tree, &definition.modifiers, owner, SymbolKind::Field)?;
        let mut headers = Vec::new();
        for (binding_tree, binding_name) in bindings {
            self.check()?;
            let name = *dotty_core::TermName::new(binding_name.text()).as_name();
            let symbol = self.enter_symbol(binding_tree, name, owner, scope, spec)?;
            self.index
                .record_declaration_context(symbol, declaration_context)?;
            headers.push(EnteredHeader::Field {
                tree: binding_tree,
                symbol,
            });
        }
        Ok(headers)
    }

    fn enter_package_header(
        &mut self,
        tree: TreeId<Untyped>,
        enclosing_package: &[String],
        source_root: bool,
        parent_context: Option<SourceContextId>,
    ) -> Result<Option<EnteredHeader>, NamerError> {
        let TreeKind::PackageDef(package) = &self.arena.get(tree).kind else {
            if tree == self.root {
                return Err(NamerError::RootIsNotPackage {
                    tree_index: tree.index(),
                });
            }
            return Ok(None);
        };

        let package = package.clone();
        let segments = if source_root && self.is_empty_package_sentinel(package.name) {
            Vec::new()
        } else {
            self.flatten_package_name(package.name)?
        };
        let mut package_path = enclosing_package.to_vec();
        package_path.extend(segments);

        let entered =
            self.packages
                .enter(self.store, SymbolOrigin::Source(self.source), &package_path);
        let Some(leaf) = entered.last().copied() else {
            return Err(NamerError::MalformedAstShape {
                tree_index: tree.index(),
                expected: "package registry path result",
            });
        };
        self.index
            .record_package_symbol(self.source, tree, leaf.symbol)?;
        self.index.record_scope(leaf.symbol, leaf.scope)?;

        let source_context = self.child_source_context(leaf.symbol, leaf.scope, parent_context);
        let context = NamingContext {
            owner: leaf.symbol,
            scope: leaf.scope,
            package_path,
            source_context,
        };
        Ok(Some(EnteredHeader::Package { tree, context }))
    }

    fn enter_class_or_trait_header(
        &mut self,
        tree: TreeId<Untyped>,
        owner_context: &NamingContext,
    ) -> Result<Option<EnteredHeader>, NamerError> {
        let TreeKind::TypeDef(definition) = &self.arena.get(tree).kind else {
            return Ok(None);
        };
        let definition = definition.clone();
        let TreeKind::Template(template) = &self.arena.get(definition.rhs).kind else {
            return Ok(None);
        };
        let template = template.clone();
        let TreeKind::DefDef(constructor) = &self.arena.get(template.constructor).kind else {
            return Err(NamerError::MalformedAstShape {
                tree_index: template.constructor.index(),
                expected: "DefDef primary constructor",
            });
        };
        let constructor = constructor.clone();
        for parameter in &constructor.type_params {
            self.check()?;
            let TreeKind::TypeDef(_) = &self.arena.get(*parameter).kind else {
                return Err(NamerError::MalformedAstShape {
                    tree_index: parameter.index(),
                    expected: "TypeDef class type parameter",
                });
            };
        }
        for clause in &constructor.value_param_clauses {
            self.check()?;
            for parameter in clause {
                self.check()?;
                let TreeKind::ValDef(parameter_def) = &self.arena.get(*parameter).kind else {
                    return Err(NamerError::MalformedAstShape {
                        tree_index: parameter.index(),
                        expected: "ValDef constructor value parameter",
                    });
                };
                if !parameter_def
                    .metadata
                    .modifiers
                    .contains(&Modifier::ParamAccessor)
                {
                    return Err(NamerError::MalformedAstShape {
                        tree_index: parameter.index(),
                        expected: "constructor ValDef with ParamAccessor metadata",
                    });
                }
            }
        }

        let name = self.normalize_given_name(
            tree,
            *definition.name.as_name(),
            &definition.metadata,
            GivenNameInput::Template(definition.rhs),
        )?;
        let is_enum = definition.metadata.modifiers.contains(&Modifier::Enum);
        let kind = if is_enum {
            SymbolKind::Class
        } else if definition.metadata.modifiers.contains(&Modifier::Trait) {
            SymbolKind::Trait
        } else {
            SymbolKind::Class
        };
        let mapped = self.map_source_modifiers(tree, &definition.metadata, owner_context.owner)?;
        let flags = if definition.metadata.modifiers.contains(&Modifier::EnumCase) {
            mapped.flags | SymbolFlags::FINAL
        } else {
            mapped.flags
        };
        let symbol = self.store.symbols.alloc(Symbol {
            name,
            owner: Some(owner_context.owner),
            kind,
            flags,
            visibility: mapped.visibility,
            info: SymbolInfo::Missing,
            origin: SymbolOrigin::Source(self.source),
            annotations: Vec::new(),
            position: self.arena.get(tree).position,
            links: SymbolLinks::default(),
        });
        self.enter_in_scope(owner_context.scope, name, symbol);
        self.index.record_symbol(self.source, tree, symbol)?;
        self.index
            .record_declaration_context(symbol, owner_context.source_context)?;

        let scope = self.store.scopes.alloc(Scope::new(Some(symbol)));
        self.index.record_scope(symbol, scope)?;
        if flags.contains(SymbolFlags::GIVEN)
            && kind == SymbolKind::Class
            && (!constructor.type_params.is_empty() || !constructor.value_param_clauses.is_empty())
        {
            let factory = self.enter_derived_symbol(
                tree,
                *dotty_core::TermName::new(name.text()).as_name(),
                owner_context.owner,
                owner_context.scope,
                SymbolSpec {
                    kind: SymbolKind::Method,
                    flags: SymbolFlags::GIVEN | SymbolFlags::FINAL | (flags & SymbolFlags::INLINE),
                    visibility: mapped.visibility,
                },
            )?;
            self.enter_derived_method_parameters(
                factory,
                owner_context.source_context,
                &constructor.type_params,
                constructor.value_param_clauses.iter().flatten().copied(),
                Some(SymbolFlags::GIVEN),
            )?;
        }
        Ok(Some(EnteredHeader::ClassLike {
            tree,
            symbol,
            scope,
            package_path: owner_context.package_path.clone(),
            declaration_context: owner_context.source_context,
        }))
    }

    fn enter_module_header(
        &mut self,
        tree: TreeId<Untyped>,
        owner_context: &NamingContext,
    ) -> Result<Option<EnteredHeader>, NamerError> {
        let TreeKind::PhaseSpecific(UntypedNode::ModuleDef(definition)) =
            &self.arena.get(tree).kind
        else {
            return Ok(None);
        };
        let definition = definition.clone();
        if !matches!(
            self.arena.get(definition.template).kind,
            TreeKind::Template(_)
        ) {
            return Err(NamerError::MalformedAstShape {
                tree_index: definition.template.index(),
                expected: "Template object body",
            });
        }

        let object_name = self.normalize_given_name(
            tree,
            *definition.name.as_name(),
            &definition.metadata,
            GivenNameInput::Template(definition.template),
        )?;
        let module_class_text = format!("{}$", self.store.names.resolve(object_name.text()));
        let module_class_name =
            *TypeName::new(self.store.names.intern(&module_class_text)).as_name();
        let object_spec = self.source_symbol_spec(
            tree,
            &definition.metadata,
            owner_context.owner,
            SymbolKind::Object,
        )?;
        let module_class_spec = self.source_symbol_spec(
            tree,
            &definition.metadata,
            owner_context.owner,
            SymbolKind::ModuleClass,
        )?;

        let object_symbol = self.enter_symbol(
            tree,
            object_name,
            owner_context.owner,
            owner_context.scope,
            object_spec,
        )?;
        self.index
            .record_declaration_context(object_symbol, owner_context.source_context)?;
        let symbol = self.store.symbols.alloc(Symbol {
            name: module_class_name,
            owner: Some(owner_context.owner),
            kind: module_class_spec.kind,
            flags: module_class_spec.flags,
            visibility: module_class_spec.visibility,
            info: SymbolInfo::Missing,
            origin: SymbolOrigin::Source(self.source),
            annotations: Vec::new(),
            position: self.arena.get(tree).position,
            links: SymbolLinks::default(),
        });
        self.index
            .record_derived_symbol(owner_context.owner, self.source, tree, symbol)?;
        self.index
            .record_declaration_context(symbol, owner_context.source_context)?;
        self.enter_in_scope(owner_context.scope, module_class_name, symbol);
        let scope = self.store.scopes.alloc(Scope::new(Some(symbol)));
        self.index.record_scope(symbol, scope)?;

        Ok(Some(EnteredHeader::ModuleClass {
            template: definition.template,
            object_symbol,
            enclosing_scope: owner_context.scope,
            symbol,
            scope,
            package_path: owner_context.package_path.clone(),
            declaration_context: owner_context.source_context,
        }))
    }

    fn scan_entered_header(
        &mut self,
        header: EnteredHeader,
    ) -> Result<Vec<EnteredHeader>, NamerError> {
        let (tree, symbol, scope, package_path, declaration_context) = match header {
            EnteredHeader::Package { tree, context } => {
                let TreeKind::PackageDef(package) = &self.arena.get(tree).kind else {
                    return Ok(Vec::new());
                };
                let stats = package.stats.clone();
                let partition = self.partition_package_stats(&stats, &context)?;
                let mut headers = Vec::new();
                for stat in partition.top_stats {
                    self.check()?;
                    let mut stat_context = context.clone();
                    stat_context.source_context = stat.source_context;
                    match self.arena.get(stat.tree).kind {
                        TreeKind::PackageDef(_) => {
                            if let Some(header) = self.enter_package_header(
                                stat.tree,
                                &context.package_path,
                                false,
                                Some(stat.source_context),
                            )? {
                                headers.push(header);
                            }
                        }
                        TreeKind::TypeDef(_) => {
                            if let Some(header) =
                                self.enter_class_or_trait_header(stat.tree, &stat_context)?
                            {
                                headers.push(header);
                            }
                        }
                        TreeKind::PhaseSpecific(UntypedNode::ModuleDef(_)) => {
                            if let Some(header) =
                                self.enter_module_header(stat.tree, &stat_context)?
                            {
                                headers.push(header);
                            }
                        }
                        _ => {}
                    }
                }
                if !partition.wrapped_stats.is_empty() {
                    headers.push(
                        self.enter_source_package_wrapper(&context, partition.wrapped_stats)?,
                    );
                }
                return Ok(headers);
            }
            EnteredHeader::SourcePackageWrapper {
                stats,
                context,
                package_symbol,
            } => return self.scan_source_package_wrapper(&stats, &context, package_symbol),
            EnteredHeader::ClassLike {
                tree,
                symbol,
                scope,
                package_path,
                declaration_context,
            } => (tree, symbol, scope, package_path, declaration_context),
            EnteredHeader::ModuleClass {
                template,
                object_symbol,
                enclosing_scope,
                symbol,
                scope,
                package_path,
                declaration_context,
            } => {
                let object_name = self.store.symbols.get(object_symbol).name;
                if let Some(class) = self.source_companion_class(object_name, enclosing_scope) {
                    self.companion_links.push(PendingCompanion {
                        class,
                        object: object_symbol,
                        scope: enclosing_scope,
                        required_by: None,
                    });
                }
                return self.scan_template_body(
                    template,
                    symbol,
                    scope,
                    package_path,
                    declaration_context,
                );
            }
            EnteredHeader::Method {
                tree,
                symbol,
                scope,
                extension_prefix_clauses,
                declaration_context,
            } => {
                let method_context =
                    self.child_source_context(symbol, scope, Some(declaration_context));
                if let Some(clauses) = extension_prefix_clauses {
                    self.scan_extension_prefix_parameters(symbol, scope, &clauses, method_context)?;
                }
                self.scan_method_parameters(tree, symbol, scope, method_context)?;
                return Ok(Vec::new());
            }
            EnteredHeader::SecondaryConstructor {
                tree,
                symbol,
                scope,
                declaration_context,
            } => {
                let constructor_context =
                    self.child_source_context(symbol, scope, Some(declaration_context));
                self.scan_constructor_parameters(tree, symbol, scope, constructor_context)?;
                return Ok(Vec::new());
            }
            EnteredHeader::Field { tree, symbol } | EnteredHeader::TypeAlias { tree, symbol } => {
                let _entered_identity = (tree, symbol);
                return Ok(Vec::new());
            }
        };
        let TreeKind::TypeDef(definition) = &self.arena.get(tree).kind else {
            return Ok(Vec::new());
        };
        if definition.metadata.modifiers.contains(&Modifier::Enum) {
            self.ensure_enum_companion(tree, symbol, declaration_context)?;
        } else if definition.metadata.modifiers.contains(&Modifier::Case) {
            let owner = self.store.symbols.get(symbol).owner.unwrap_or(symbol);
            match self.store.symbols.get(owner).kind {
                SymbolKind::Package => {
                    self.ensure_case_class_companion(tree, symbol, declaration_context, true)?;
                }
                SymbolKind::ModuleClass if self.is_source_object_module_class(owner) => {
                    self.ensure_case_class_companion(tree, symbol, declaration_context, false)?;
                }
                _ => {}
            }
        }
        self.scan_template_body(
            definition.rhs,
            symbol,
            scope,
            package_path,
            declaration_context,
        )
    }

    fn source_companion_class(
        &self,
        object_name: dotty_core::Name,
        enclosing_scope: ScopeId,
    ) -> Option<SymbolId> {
        let name = *TypeName::new(object_name.text()).as_name();
        self.unique_companion_candidate(enclosing_scope, name, |entry| {
            matches!(entry.kind, SymbolKind::Class | SymbolKind::Trait)
                || entry.kind == SymbolKind::TypeAlias && entry.flags.contains(SymbolFlags::OPAQUE)
        })
    }

    fn unique_companion_candidate(
        &self,
        scope: ScopeId,
        name: dotty_core::Name,
        matches_kind: impl Fn(&Symbol) -> bool,
    ) -> Option<SymbolId> {
        let mut candidates = self
            .store
            .scopes
            .get(scope)
            .lookup_all(&name)
            .iter()
            .copied()
            .filter(|id| {
                matches_kind(self.store.symbols.get(*id))
                    && self.index.declaration_context_of(*id).is_some()
            });
        let candidate = candidates.next()?;
        candidates.next().is_none().then_some(candidate)
    }

    /// Later clauses can add candidates to a shared package or wrapper scope.
    /// Validate both endpoints before publishing any reciprocal links.
    fn link_companions(&mut self) -> Result<(), NamerError> {
        let mut pairs = Vec::new();
        for link in &self.companion_links {
            self.check()?;
            let name = self.store.symbols.get(link.object).name;
            if self.source_companion_class(name, link.scope) == Some(link.class)
                && self.unique_companion_candidate(link.scope, name, |entry| {
                    entry.kind == SymbolKind::Object
                }) == Some(link.object)
            {
                pairs.push((link.class, link.object));
            } else if let Some(tree) = link.required_by {
                return Err(NamerError::MalformedAstShape {
                    tree_index: tree.index(),
                    expected: "unique required companion pair",
                });
            }
        }
        for (class, object) in pairs {
            self.check()?;
            if self.control.is_some() {
                self.companion_updates
                    .push((class, self.store.symbols.get(class).links.companion));
                self.companion_updates
                    .push((object, self.store.symbols.get(object).links.companion));
            }
            self.store.symbols.get_mut(class).links.companion = Some(object);
            self.store.symbols.get_mut(object).links.companion = Some(class);
        }
        Ok(())
    }

    fn is_source_object_module_class(&self, symbol: SymbolId) -> bool {
        let owner = self.store.symbols.get(symbol);
        if owner.kind != SymbolKind::ModuleClass
            || owner.origin != SymbolOrigin::Source(self.source)
        {
            return false;
        }
        let Some(SourceDefinition::Derived { source, tree }) = self.index.definition_of(symbol)
        else {
            return false;
        };
        source == self.source
            && matches!(
                self.arena.get(tree).kind,
                TreeKind::PhaseSpecific(UntypedNode::ModuleDef(_))
            )
    }

    fn ensure_case_class_companion(
        &mut self,
        tree: TreeId<Untyped>,
        class_symbol: SymbolId,
        declaration_context: SourceContextId,
        top_level: bool,
    ) -> Result<(), NamerError> {
        let TreeKind::TypeDef(definition) = &self.arena.get(tree).kind else {
            return Err(NamerError::MalformedAstShape {
                tree_index: tree.index(),
                expected: "case class TypeDef",
            });
        };
        let TreeKind::Template(template) = &self.arena.get(definition.rhs).kind else {
            return Err(NamerError::MalformedAstShape {
                tree_index: tree.index(),
                expected: "case class Template",
            });
        };
        let TreeKind::DefDef(constructor) = &self.arena.get(template.constructor).kind else {
            return Err(NamerError::MalformedAstShape {
                tree_index: template.constructor.index(),
                expected: "case class primary constructor",
            });
        };
        let unsupported = |reason| NamerError::UnsupportedCaseClassCompanionShape {
            tree_index: tree.index(),
            reason,
        };
        let mut synthesize_apply = true;

        if definition.metadata.modifiers.contains(&Modifier::Abstract) {
            synthesize_apply = false;
        }

        if constructor.metadata.visibility.is_some()
            || !constructor.metadata.modifiers.is_empty()
            || !constructor.metadata.annotations.is_empty()
        {
            synthesize_apply = false;
        }
        let Some(leading_clause) = constructor.value_param_clauses.first().map(Vec::as_slice)
        else {
            return Err(unsupported(
                "a case class must have a primary constructor parameter clause",
            ));
        };
        if top_level && leading_clause.is_empty() {
            synthesize_apply = false;
        }
        if leading_clause.iter().any(|parameter_tree| {
            matches!(
                &self.arena.get(*parameter_tree).kind,
                TreeKind::ValDef(parameter)
                    if parameter.metadata.modifiers.contains(&Modifier::Implicit)
                        || parameter.metadata.modifiers.contains(&Modifier::Given)
            )
        }) {
            if top_level {
                synthesize_apply = false;
            } else {
                return Err(unsupported(
                    "a contextual-only primary constructor is invalid for a case class",
                ));
            }
        }
        let has_witnesses = constructor.context_bound_trees(self.arena).next().is_some();
        let has_second_clause = has_witnesses
            && matches!(
                constructor.value_param_clauses.as_slice(),
                [_, second] if !second.is_empty()
            );
        let value_parameters = if (constructor.value_param_clauses.len() == 1 || has_second_clause)
            && (!top_level || !leading_clause.is_empty())
        {
            leading_clause
        } else {
            synthesize_apply = false;
            &[]
        };
        if template.body.iter().any(|member| {
            matches!(
                &self.arena.get(*member).kind,
                TreeKind::DefDef(method)
                    if self.store.names.resolve(method.name.as_name().text()) == "<init>"
            )
        }) {
            synthesize_apply = false;
        }
        for parameter_tree in &constructor.type_params {
            let TreeKind::TypeDef(parameter) = &self.arena.get(*parameter_tree).kind else {
                return Err(NamerError::MalformedAstShape {
                    tree_index: parameter_tree.index(),
                    expected: "case class type parameter TypeDef",
                });
            };
            if parameter.metadata.visibility.is_some()
                || !parameter.metadata.annotations.is_empty()
                || parameter
                    .metadata
                    .modifiers
                    .iter()
                    .any(|modifier| !matches!(modifier, Modifier::Param | Modifier::PrivateLocal))
            {
                synthesize_apply = false;
            }
            let bounds_tree = match &self.arena.get(parameter.rhs).kind {
                TreeKind::PhaseSpecific(UntypedNode::ContextBounds(bounds)) => bounds.bounds,
                _ => parameter.rhs,
            };
            let Some(TreeKind::TypeBoundsTree(bounds)) =
                self.arena.try_get(bounds_tree).map(|tree| &tree.kind)
            else {
                synthesize_apply = false;
                continue;
            };
            if bounds.low.is_some() || bounds.high.is_some() || bounds.alias.is_some() {
                synthesize_apply = false;
            }
        }
        for (clause_index, clause) in constructor.value_param_clauses.iter().enumerate() {
            let expected_modifiers: &[_] = if clause_index == 0 {
                &[Modifier::ParamAccessor]
            } else {
                &[
                    Modifier::Given,
                    Modifier::ParamAccessor,
                    Modifier::PrivateLocal,
                ]
            };
            for parameter_tree in clause {
                let TreeKind::ValDef(parameter) = &self.arena.get(*parameter_tree).kind else {
                    return Err(NamerError::MalformedAstShape {
                        tree_index: parameter_tree.index(),
                        expected: "case class constructor parameter ValDef",
                    });
                };
                if parameter.rhs.is_some()
                    || parameter.metadata.visibility.is_some()
                    || !parameter.metadata.annotations.is_empty()
                    || parameter.metadata.modifiers != expected_modifiers
                {
                    synthesize_apply = false;
                }
                if matches!(
                    self.arena.get(parameter.tpt).kind,
                    TreeKind::ByNameTypeTree(_)
                ) {
                    if top_level {
                        synthesize_apply = false;
                    } else {
                        return Err(unsupported(
                            "by-name constructor parameters are invalid for case classes",
                        ));
                    }
                }
                if matches!(
                    self.arena.get(parameter.tpt).kind,
                    TreeKind::PhaseSpecific(UntypedNode::PostfixOp(_))
                ) {
                    synthesize_apply = false;
                }
            }
        }
        let owner =
            self.store
                .symbols
                .get(class_symbol)
                .owner
                .ok_or(NamerError::MalformedAstShape {
                    tree_index: tree.index(),
                    expected: if top_level {
                        "top-level case class with a package owner"
                    } else {
                        "nested case class with an object owner"
                    },
                })?;
        let owner_kind = self.store.symbols.get(owner).kind;
        if (top_level && owner_kind != SymbolKind::Package)
            || (!top_level
                && (owner_kind != SymbolKind::ModuleClass
                    || !self.is_source_object_module_class(owner)))
        {
            return Err(NamerError::MalformedAstShape {
                tree_index: tree.index(),
                expected: if top_level {
                    "top-level case class with a package owner"
                } else {
                    "nested case class with an object owner"
                },
            });
        }
        let owner_scope = self
            .index
            .scope_of(owner)
            .ok_or(NamerError::MalformedAstShape {
                tree_index: tree.index(),
                expected: if top_level {
                    "package owner with a declaration scope"
                } else {
                    "enclosing object with a declaration scope"
                },
            })?;
        let class_name = self.store.symbols.get(class_symbol).name;
        let class_type_name = *TypeName::new(class_name.text()).as_name();
        let same_name_classes = self
            .store
            .scopes
            .get(owner_scope)
            .lookup_all(&class_type_name);
        if same_name_classes.len() != 1 || same_name_classes[0] != class_symbol {
            return Err(unsupported("same-name class declaration is ambiguous"));
        }
        let term_name = *dotty_core::TermName::new(class_name.text()).as_name();
        let class_text = self.store.names.resolve(class_name.text()).to_owned();
        let module_class_text = format!("{class_text}$");
        let module_class_name =
            *TypeName::new(self.store.names.intern(&module_class_text)).as_name();
        let term_candidates = self
            .store
            .scopes
            .get(owner_scope)
            .lookup_all(&term_name)
            .to_vec();
        let explicit_objects = term_candidates
            .iter()
            .copied()
            .filter(|candidate| {
                let symbol = self.store.symbols.get(*candidate);
                symbol.kind == SymbolKind::Object
                    && symbol.origin == SymbolOrigin::Source(self.source)
            })
            .collect::<Vec<_>>();

        let companion_module_class = match explicit_objects.as_slice() {
            [object] if term_candidates.len() == 1 => {
                if self.store.symbols.get(*object).owner != Some(owner) {
                    return Err(unsupported(
                        "explicit companion is not owned by the enclosing object",
                    ));
                }
                let object_tree = match self.index.definition_of(*object) {
                    Some(SourceDefinition::Canonical { source, tree }) if source == self.source => {
                        tree
                    }
                    _ => {
                        return Err(unsupported(
                            "explicit companion has no canonical source declaration",
                        ));
                    }
                };
                let Some(module_class) = self
                    .index
                    .derived_symbol_at(owner, self.source, object_tree)
                    .filter(|module_class| {
                        let symbol = self.store.symbols.get(*module_class);
                        symbol.kind == SymbolKind::ModuleClass
                            && symbol.owner == Some(owner)
                            && symbol.origin == SymbolOrigin::Source(self.source)
                            && self.index.definition_of(*module_class)
                                == Some(SourceDefinition::Derived {
                                    source: self.source,
                                    tree: object_tree,
                                })
                            && self
                                .store
                                .scopes
                                .get(owner_scope)
                                .lookup_all(&module_class_name)
                                .contains(module_class)
                    })
                else {
                    return Err(unsupported(
                        "explicit companion has no canonical module class",
                    ));
                };
                self.companion_links.push(PendingCompanion {
                    class: class_symbol,
                    object: *object,
                    scope: owner_scope,
                    required_by: Some(tree),
                });
                module_class
            }
            [] if term_candidates.is_empty()
                && self
                    .store
                    .scopes
                    .get(owner_scope)
                    .lookup_all(&module_class_name)
                    .is_empty() =>
            {
                let visibility = self.store.symbols.get(class_symbol).visibility;
                let object = self.store.symbols.alloc(Symbol {
                    name: term_name,
                    owner: Some(owner),
                    kind: SymbolKind::Object,
                    flags: SymbolFlags::EMPTY,
                    visibility,
                    info: SymbolInfo::Missing,
                    origin: SymbolOrigin::Synthetic,
                    annotations: Vec::new(),
                    position: self.arena.get(tree).position,
                    links: SymbolLinks::default(),
                });
                self.enter_in_scope(owner_scope, term_name, object);
                let module_class = self.store.symbols.alloc(Symbol {
                    name: module_class_name,
                    owner: Some(owner),
                    kind: SymbolKind::ModuleClass,
                    flags: SymbolFlags::EMPTY,
                    visibility,
                    info: SymbolInfo::Missing,
                    origin: SymbolOrigin::Synthetic,
                    annotations: Vec::new(),
                    position: self.arena.get(tree).position,
                    links: SymbolLinks::default(),
                });
                self.enter_in_scope(owner_scope, module_class_name, module_class);
                self.index
                    .record_derived_symbol(owner, self.source, tree, module_class)?;
                let scope = self.store.scopes.alloc(Scope::new(Some(module_class)));
                self.index.record_scope(module_class, scope)?;
                self.index
                    .record_declaration_context(object, declaration_context)?;
                self.index
                    .record_declaration_context(module_class, declaration_context)?;
                self.companion_links.push(PendingCompanion {
                    class: class_symbol,
                    object,
                    scope: owner_scope,
                    required_by: Some(tree),
                });
                module_class
            }
            _ => {
                return Err(unsupported(
                    "same-name declaration is not a unique companion object",
                ));
            }
        };
        let class_clauses = constructor.context_bound_clauses(self.arena, &self.store.names);
        if has_second_clause && class_clauses.len() != 2 {
            // A dependency on a named witness can require its own earlier clause.
            synthesize_apply = false;
        }
        if has_witnesses && class_clauses.first().map(Vec::as_slice) != Some(leading_clause) {
            // A public case accessor cannot expose a path through the private witness.
            synthesize_apply = false;
        }
        if has_witnesses
            && synthesize_apply
            && !template
                .body
                .iter()
                .chain(constructor.value_param_clauses.iter().flatten())
                .any(|&member| {
                    let name = match &self.arena.get(member).kind {
                        TreeKind::DefDef(def) => def.name,
                        TreeKind::ValDef(def) => def.name,
                        TreeKind::PhaseSpecific(UntypedNode::ModuleDef(def)) => def.name,
                        _ => return false,
                    };
                    self.store.names.resolve(name.as_name().text()) == "copy"
                })
        {
            self.enter_case_class_copy(
                tree,
                class_symbol,
                declaration_context,
                constructor,
                &class_clauses,
            )?;
        }
        let product_shape_supported = synthesize_apply && !has_witnesses;
        let explicit_apply_comparison = if (top_level || has_witnesses) && synthesize_apply {
            self.explicit_companion_apply_collides(
                companion_module_class,
                &constructor.type_params,
                &class_clauses,
            )
        } else {
            Some(false)
        };
        let explicit_apply_collision = explicit_apply_comparison == Some(true);
        if explicit_apply_collision || explicit_apply_comparison.is_none() {
            synthesize_apply = false;
        }
        if !synthesize_apply && !explicit_apply_collision {
            let class = self.store.symbols.get_mut(class_symbol);
            class.flags = class.flags | SymbolFlags::CASE_CLASS_APPLY_DEFERRED;
        }
        if synthesize_apply {
            self.enter_case_class_apply(
                tree,
                class_symbol,
                companion_module_class,
                declaration_context,
                constructor,
                &class_clauses,
            )?;
        }
        let synthesize_product_selectors = top_level
            && product_shape_supported
            && constructor.type_params.is_empty()
            && constructor.value_param_clauses.len() == 1
            && (value_parameters.len() == 1
                || self.is_structural_product2_source_shape(
                    tree,
                    class_symbol,
                    template.constructor,
                    value_parameters,
                ));
        let generic_product1_source_shape = top_level
            && product_shape_supported
            && constructor.value_param_clauses.len() == 1
            && self.is_generic_product1_source_shape(
                tree,
                class_symbol,
                template.constructor,
                &constructor.type_params,
                value_parameters,
            );
        let synthesize_unapply = synthesize_product_selectors || generic_product1_source_shape;
        if synthesize_product_selectors || generic_product1_source_shape {
            self.enter_case_class_product_selectors(tree, class_symbol, value_parameters)?;
        }
        if synthesize_unapply {
            let class_name = self.store.symbols.get(class_symbol).name;
            match self.explicit_companion_unapply_collides(companion_module_class, class_name) {
                Some(true) => {}
                Some(false) => {
                    self.enter_case_class_unapply(
                        tree,
                        class_symbol,
                        companion_module_class,
                        declaration_context,
                    )?;
                }
                None => {
                    return Err(unsupported(
                        "explicit companion unapply signature cannot be compared without type completion",
                    ));
                }
            }
        }
        // Keep canonical companion identities for valid but unsupported shapes while
        // omitting a generated apply whose parameter metadata is incomplete. A source
        // application through that absent apply remains an explicit typer error.
        Ok(())
    }

    /// Admit only canonical, source-owned ordinary two-field case classes.
    /// This authenticates declaration provenance and metadata without making
    /// decisions about the fields' declared types.
    fn is_structural_product2_source_shape(
        &self,
        class_tree: TreeId<Untyped>,
        class_symbol: SymbolId,
        constructor_tree: TreeId<Untyped>,
        value_parameters: &[TreeId<Untyped>],
    ) -> bool {
        if value_parameters.len() != 2 {
            return false;
        }
        if self.index.symbol_at(self.source, class_tree) != Some(class_symbol)
            || self.index.definition_of(class_symbol)
                != Some(SourceDefinition::Canonical {
                    source: self.source,
                    tree: class_tree,
                })
            || self.store.symbols.get(class_symbol).kind != SymbolKind::Class
            || !self
                .store
                .symbols
                .get(class_symbol)
                .flags
                .contains(SymbolFlags::CASE)
        {
            return false;
        }
        let Some(TreeKind::TypeDef(definition)) =
            self.arena.try_get(class_tree).map(|node| &node.kind)
        else {
            return false;
        };
        let Some(TreeKind::Template(template)) =
            self.arena.try_get(definition.rhs).map(|node| &node.kind)
        else {
            return false;
        };
        if template.constructor != constructor_tree {
            return false;
        }
        let Some(TreeKind::DefDef(constructor)) =
            self.arena.try_get(constructor_tree).map(|node| &node.kind)
        else {
            return false;
        };
        if !constructor.type_params.is_empty()
            || constructor.value_param_clauses.len() != 1
            || constructor.value_param_clauses[0] != value_parameters
        {
            return false;
        }

        let mut distinct_trees = std::collections::HashSet::new();
        value_parameters.iter().all(|parameter_tree| {
            if !distinct_trees.insert(*parameter_tree) {
                return false;
            }
            let Some(node) = self.arena.try_get(*parameter_tree) else {
                return false;
            };
            let TreeKind::ValDef(parameter) = &node.kind else {
                return false;
            };
            if parameter.rhs.is_some()
                || parameter.metadata.visibility.is_some()
                || !parameter.metadata.annotations.is_empty()
                || parameter.metadata.modifiers != [Modifier::ParamAccessor]
                || matches!(
                    self.arena.try_get(parameter.tpt).map(|node| &node.kind),
                    Some(TreeKind::ByNameTypeTree(_))
                )
                || matches!(self.arena.try_get(parameter.tpt).map(|node| &node.kind),
                    Some(TreeKind::PhaseSpecific(UntypedNode::PostfixOp(operator)))
                        if self.store.names.resolve(operator.op.text()) == "*")
            {
                return false;
            }
            true
        })
    }

    /// Admit the bounded polymorphic Product1 source shape used by Scala's
    /// generated extractors: exactly two unbounded class parameters and one
    /// ordinary field whose direct type reference names either parameter.
    /// This publishes only the generated method identity; it does not infer
    /// its signature or a Product1 selector.
    fn is_generic_product1_source_shape(
        &self,
        class_tree: TreeId<Untyped>,
        class_symbol: SymbolId,
        constructor_tree: TreeId<Untyped>,
        type_parameters: &[TreeId<Untyped>],
        value_parameters: &[TreeId<Untyped>],
    ) -> bool {
        if type_parameters.len() != 2
            || value_parameters.len() != 1
            || self.index.symbol_at(self.source, class_tree) != Some(class_symbol)
            || self.index.definition_of(class_symbol)
                != Some(SourceDefinition::Canonical {
                    source: self.source,
                    tree: class_tree,
                })
            || self.store.symbols.get(class_symbol).kind != SymbolKind::Class
            || !self
                .store
                .symbols
                .get(class_symbol)
                .flags
                .contains(SymbolFlags::CASE)
        {
            return false;
        }
        let Some(TreeKind::TypeDef(definition)) =
            self.arena.try_get(class_tree).map(|node| &node.kind)
        else {
            return false;
        };
        let Some(TreeKind::Template(template)) =
            self.arena.try_get(definition.rhs).map(|node| &node.kind)
        else {
            return false;
        };
        let Some(TreeKind::DefDef(constructor)) =
            self.arena.try_get(constructor_tree).map(|node| &node.kind)
        else {
            return false;
        };
        if template.constructor != constructor_tree
            || constructor.type_params != type_parameters
            || constructor.value_param_clauses.len() != 1
            || constructor.value_param_clauses[0] != value_parameters
            || constructor.source_param_clause_order.is_some()
        {
            return false;
        }

        let mut parameter_names = Vec::with_capacity(type_parameters.len());
        let mut distinct_parameter_trees = std::collections::HashSet::new();
        for parameter_tree in type_parameters {
            if !distinct_parameter_trees.insert(*parameter_tree) {
                return false;
            }
            let Some(TreeKind::TypeDef(parameter)) =
                self.arena.try_get(*parameter_tree).map(|node| &node.kind)
            else {
                return false;
            };
            let Some(TreeKind::TypeBoundsTree(bounds)) =
                self.arena.try_get(parameter.rhs).map(|node| &node.kind)
            else {
                return false;
            };
            if bounds.low.is_some()
                || bounds.high.is_some()
                || bounds.alias.is_some()
                || parameter.metadata.visibility.is_some()
                || !parameter.metadata.annotations.is_empty()
                || parameter.metadata.modifiers != [Modifier::Param, Modifier::PrivateLocal]
            {
                return false;
            }
            let parameter_name = *parameter.name.as_name();
            if parameter_names.contains(&parameter_name) {
                return false;
            }
            parameter_names.push(parameter_name);
        }
        let Some(parameter_tree) = value_parameters.first() else {
            return false;
        };
        let Some(node) = self.arena.try_get(*parameter_tree) else {
            return false;
        };
        let TreeKind::ValDef(parameter) = &node.kind else {
            return false;
        };
        if parameter.rhs.is_some()
            || parameter.metadata.visibility.is_some()
            || !parameter.metadata.annotations.is_empty()
            || parameter.metadata.modifiers != [Modifier::ParamAccessor]
        {
            return false;
        }
        let Some(TreeKind::Ident(field_type)) =
            self.arena.try_get(parameter.tpt).map(|node| &node.kind)
        else {
            return false;
        };
        field_type.name.is_type() && parameter_names.contains(&field_type.name)
    }

    /// Enters source-proven selectors for the bounded case-class product
    /// shapes. Each identity derives from its original constructor parameter
    /// under the class owner, distinct from the canonical field and the
    /// constructor/companion parameter copies.
    fn enter_case_class_product_selectors(
        &mut self,
        class_tree: TreeId<Untyped>,
        class_symbol: SymbolId,
        parameter_trees: &[TreeId<Untyped>],
    ) -> Result<(), NamerError> {
        let TreeKind::TypeDef(definition) = &self.arena.get(class_tree).kind else {
            return Err(NamerError::MalformedAstShape {
                tree_index: class_tree.index(),
                expected: "case class TypeDef",
            });
        };
        let TreeKind::Template(template) = &self.arena.get(definition.rhs).kind else {
            return Err(NamerError::MalformedAstShape {
                tree_index: definition.rhs.index(),
                expected: "case class Template",
            });
        };
        let scope = self
            .index
            .scope_of(class_symbol)
            .ok_or(NamerError::MalformedAstShape {
                tree_index: class_tree.index(),
                expected: "case class with a declaration scope",
            })?;
        for (ordinal, parameter_tree) in parameter_trees.iter().copied().enumerate() {
            let Some(parameter_node) = self.arena.try_get(parameter_tree) else {
                return Err(NamerError::MalformedAstShape {
                    tree_index: parameter_tree.index(),
                    expected: "case class constructor parameter",
                });
            };
            let TreeKind::ValDef(parameter) = &parameter_node.kind else {
                return Err(NamerError::MalformedAstShape {
                    tree_index: parameter_tree.index(),
                    expected: "case class constructor parameter ValDef",
                });
            };
            if self.arena.try_get(parameter.tpt).is_some_and(|node| {
                matches!(
                    &node.kind,
                    TreeKind::PhaseSpecific(UntypedNode::PostfixOp(operator))
                        if self.store.names.resolve(operator.op.text()) == "*"
                )
            }) {
                continue;
            }
            let selector_text = format!("_{}", ordinal + 1);
            if self.store.names.resolve(parameter.name.as_name().text()) == selector_text {
                continue;
            }
            let explicit_collision = template.body.iter().any(|tree| {
                let Some(node) = self.arena.try_get(*tree) else {
                    return false;
                };
                let name = match &node.kind {
                    TreeKind::DefDef(definition)
                        if definition.type_params.is_empty()
                            && definition.value_param_clauses.is_empty() =>
                    {
                        Some(definition.name.as_name())
                    }
                    TreeKind::ValDef(definition) => Some(definition.name.as_name()),
                    _ => None,
                };
                name.is_some_and(|name| self.store.names.resolve(name.text()) == selector_text)
            });
            let selector_name =
                *dotty_core::TermName::new(self.store.names.intern(&selector_text)).as_name();
            if explicit_collision
                || !self
                    .store
                    .scopes
                    .get(scope)
                    .lookup_all(&selector_name)
                    .is_empty()
            {
                continue;
            }
            self.enter_derived_symbol(
                parameter_tree,
                selector_name,
                class_symbol,
                scope,
                SymbolSpec {
                    kind: SymbolKind::Method,
                    flags: SymbolFlags::SYNTHETIC,
                    visibility: Visibility::Public,
                },
            )?;
        }
        Ok(())
    }

    /// Returns whether an explicit companion already has an `apply` whose
    /// parameter signature matches the one derived from this case class. A
    /// same-arity signature using unsupported syntax returns `None`, allowing
    /// the caller to defer generated apply typing instead of guessing.
    fn explicit_companion_apply_collides(
        &self,
        companion_module_class: SymbolId,
        class_type_parameters: &[TreeId<Untyped>],
        class_clauses: &[Vec<TreeId<Untyped>>],
    ) -> Option<bool> {
        let Some(SourceDefinition::Derived { source, tree }) =
            self.index.definition_of(companion_module_class)
        else {
            return Some(false);
        };
        if source != self.source {
            return Some(false);
        }
        let TreeKind::PhaseSpecific(UntypedNode::ModuleDef(module)) = &self.arena.get(tree).kind
        else {
            return Some(false);
        };
        let TreeKind::Template(template) = &self.arena.get(module.template).kind else {
            return Some(false);
        };
        let mut unsupported_comparison = false;
        for member in &template.body {
            let TreeKind::DefDef(method) = &self.arena.get(*member).kind else {
                continue;
            };
            if self.store.names.resolve(method.name.as_name().text()) != "apply"
                || method.type_params.len() != class_type_parameters.len()
            {
                continue;
            }
            let method_clauses = method.context_bound_clauses(self.arena, &self.store.names);
            if !method_clauses
                .iter()
                .map(Vec::len)
                .eq(class_clauses.iter().map(Vec::len))
            {
                continue;
            }
            if class_clauses.len() != 1 || method.value_param_clauses.len() != 1 {
                // Comparing evidence types across declaration scopes needs type completion.
                unsupported_comparison = true;
                continue;
            }
            let comparison = method.value_param_clauses[0]
                .iter()
                .zip(&class_clauses[0])
                .map(|(method_parameter, class_parameter)| {
                    let (TreeKind::ValDef(method_parameter), TreeKind::ValDef(class_parameter)) = (
                        &self.arena.get(*method_parameter).kind,
                        &self.arena.get(*class_parameter).kind,
                    ) else {
                        return None;
                    };
                    match (
                        &self.arena.get(method_parameter.tpt).kind,
                        &self.arena.get(class_parameter.tpt).kind,
                    ) {
                        (TreeKind::Ident(method_type), TreeKind::Ident(class_type)) => {
                            let method_parameter_index = method.type_params.iter().position(|parameter| {
                                matches!(
                                    &self.arena.get(*parameter).kind,
                                    TreeKind::TypeDef(type_parameter)
                                        if type_parameter.name.as_name().text() == method_type.name.text()
                                )
                            });
                            let class_parameter_index = class_type_parameters.iter().position(|parameter| {
                                matches!(
                                    &self.arena.get(*parameter).kind,
                                    TreeKind::TypeDef(type_parameter)
                                        if type_parameter.name.as_name().text() == class_type.name.text()
                                )
                            });
                            match (method_parameter_index, class_parameter_index) {
                                (Some(method_index), Some(class_index)) => {
                                    Some(method_index == class_index)
                                }
                                // Non-parameter identifiers can be aliases or can be
                                // shadowed differently in the two declaration contexts.
                                // Without completing those types here, spelling alone
                                // cannot prove either equivalence or distinction.
                                (None, None) => None,
                                (Some(_), None) | (None, Some(_)) => None,
                            }
                        }
                        _ => None,
                    }
                })
                .try_fold(true, |matches, comparison| {
                    comparison.map(|comparison| matches && comparison)
                });
            match comparison {
                Some(true) => return Some(true),
                Some(false) => {}
                None => unsupported_comparison = true,
            }
        }
        if unsupported_comparison {
            None
        } else {
            Some(false)
        }
    }

    /// Returns whether an explicit source companion has the exact one-argument
    /// `unapply(Class)` shape that replaces the generated extractor. A
    /// differently spelled type identifier is not proof of a distinct type:
    /// it may be an alias, so that signature is deferred instead of publishing
    /// an ambiguous duplicate.
    fn explicit_companion_unapply_collides(
        &self,
        companion_module_class: SymbolId,
        class_name: dotty_core::Name,
    ) -> Option<bool> {
        let Some(SourceDefinition::Derived { source, tree }) =
            self.index.definition_of(companion_module_class)
        else {
            return Some(false);
        };
        if source != self.source {
            return Some(false);
        }
        let TreeKind::PhaseSpecific(UntypedNode::ModuleDef(module)) = &self.arena.get(tree).kind
        else {
            return Some(false);
        };
        let TreeKind::Template(template) = &self.arena.get(module.template).kind else {
            return Some(false);
        };
        let class_name = self.store.names.resolve(class_name.text());
        let has_type_or_import_shadow =
            template
                .body
                .iter()
                .any(|member| match &self.arena.get(*member).kind {
                    TreeKind::Import(_) => true,
                    TreeKind::TypeDef(definition) => {
                        self.store.names.resolve(definition.name.as_name().text()) == class_name
                    }
                    _ => false,
                });
        let mut unsupported_comparison = false;
        for member in &template.body {
            let TreeKind::DefDef(method) = &self.arena.get(*member).kind else {
                continue;
            };
            if self.store.names.resolve(method.name.as_name().text()) != "unapply"
                || method.value_param_clauses.is_empty()
                || method.value_param_clauses[0].len() != 1
            {
                continue;
            }
            if !method.type_params.is_empty() || has_type_or_import_shadow {
                unsupported_comparison = true;
                continue;
            }
            let parameter = method.value_param_clauses[0][0];
            match &self.arena.get(parameter).kind {
                TreeKind::ValDef(parameter) => match &self.arena.get(parameter.tpt).kind {
                    TreeKind::Ident(type_name)
                        if self.store.names.resolve(type_name.name.text()) == class_name =>
                    {
                        return if method.value_param_clauses.len() == 1 {
                            Some(true)
                        } else {
                            None
                        };
                    }
                    // Namer has not established the identity behind this name.
                    // In particular, it may alias the case class from a
                    // package, import, or companion-local declaration.
                    TreeKind::Ident(_) => unsupported_comparison = true,
                    _ => unsupported_comparison = true,
                },
                _ => unsupported_comparison = true,
            }
        }
        if unsupported_comparison {
            None
        } else {
            Some(false)
        }
    }

    fn enter_case_class_apply(
        &mut self,
        class_tree: TreeId<Untyped>,
        class_symbol: SymbolId,
        companion_module_class: SymbolId,
        declaration_context: SourceContextId,
        constructor: &dotty_core::ast::DefDef<Untyped>,
        clauses: &[Vec<TreeId<Untyped>>],
    ) -> Result<(), NamerError> {
        let companion_scope =
            self.index
                .scope_of(companion_module_class)
                .ok_or(NamerError::MalformedAstShape {
                    tree_index: class_tree.index(),
                    expected: "case class companion with a declaration scope",
                })?;
        let apply_name = *dotty_core::TermName::new(self.store.names.intern("apply")).as_name();
        let apply = self.enter_derived_symbol(
            class_tree,
            apply_name,
            companion_module_class,
            companion_scope,
            SymbolSpec {
                kind: SymbolKind::Method,
                flags: SymbolFlags::SYNTHETIC,
                visibility: self.store.symbols.get(class_symbol).visibility,
            },
        )?;
        self.index.record_generated_case_class_method(
            class_symbol,
            GeneratedCaseClassMethodRole::Apply,
            self.source,
            class_tree,
            apply,
        )?;
        self.enter_derived_method_parameters(
            apply,
            declaration_context,
            &constructor.type_params,
            clauses.iter().flatten().copied(),
            Some(self.context_bound_flag(constructor)),
        )
    }

    fn enter_case_class_copy(
        &mut self,
        tree: TreeId<Untyped>,
        class: SymbolId,
        declaration_context: SourceContextId,
        constructor: &dotty_core::ast::DefDef<Untyped>,
        clauses: &[Vec<TreeId<Untyped>>],
    ) -> Result<(), NamerError> {
        let scope = self
            .index
            .scope_of(class)
            .ok_or(NamerError::MalformedAstShape {
                tree_index: tree.index(),
                expected: "case class declaration scope",
            })?;
        let context = self.child_source_context(class, scope, Some(declaration_context));
        let spec = SymbolSpec {
            kind: SymbolKind::Method,
            flags: SymbolFlags::SYNTHETIC,
            visibility: Visibility::Public,
        };
        let name = *dotty_core::TermName::new(self.store.names.intern("copy")).as_name();
        let copy = self.enter_derived_symbol(tree, name, class, scope, spec)?;
        self.index.record_generated_case_class_method(
            class,
            GeneratedCaseClassMethodRole::Copy,
            self.source,
            tree,
            copy,
        )?;
        self.enter_derived_method_parameters(
            copy,
            context,
            &constructor.type_params,
            clauses.iter().flatten().copied(),
            Some(self.context_bound_flag(constructor)),
        )?;
        for (ordinal, &param) in constructor.value_param_clauses[0].iter().enumerate() {
            let name = *dotty_core::TermName::new(
                self.store
                    .names
                    .intern(&format!("copy$default${}", ordinal + 1)),
            )
            .as_name();
            // Generated default getters are selectable by compiler identity only.
            let getter = self.allocate_source_symbol(tree, name, class, spec);
            self.index.record_generated_case_class_method(
                class,
                GeneratedCaseClassMethodRole::CopyDefault(ordinal),
                self.source,
                tree,
                getter,
            )?;
            self.enter_derived_method_parameters(
                getter,
                context,
                &constructor.type_params,
                std::iter::empty(),
                None,
            )?;
            let parameter = self
                .index
                .derived_symbol_at(copy, self.source, param)
                .ok_or(NamerError::MalformedAstShape {
                    tree_index: param.index(),
                    expected: "copy parameter",
                })?;
            self.store
                .record_default_getter(copy, ordinal, parameter, getter)
                .map_err(|_| NamerError::MalformedAstShape {
                    tree_index: param.index(),
                    expected: "unique copy default getter",
                })?;
        }
        Ok(())
    }

    fn enter_derived_method_parameters(
        &mut self,
        factory: SymbolId,
        declaration_context: SourceContextId,
        type_parameters: &[TreeId<Untyped>],
        value_parameters: impl Iterator<Item = TreeId<Untyped>>,
        witness_flag: Option<SymbolFlags>,
    ) -> Result<(), NamerError> {
        let scope = self.store.scopes.alloc(Scope::new(Some(factory)));
        self.index.record_scope(factory, scope)?;
        let context = self.child_source_context(factory, scope, Some(declaration_context));
        self.index.record_declaration_context(factory, context)?;

        for parameter_tree in type_parameters {
            self.check()?;
            let TreeKind::TypeDef(parameter) = &self.arena.get(*parameter_tree).kind else {
                return Err(NamerError::MalformedAstShape {
                    tree_index: parameter_tree.index(),
                    expected: "factory type parameter TypeDef",
                });
            };
            let symbol = self.enter_derived_symbol(
                *parameter_tree,
                *parameter.name.as_name(),
                factory,
                scope,
                SymbolSpec {
                    kind: SymbolKind::TypeParameter,
                    flags: SymbolFlags::EMPTY,
                    visibility: Visibility::Public,
                },
            )?;
            self.index.record_declaration_context(symbol, context)?;
        }
        let mut anonymous = 0;
        for parameter_tree in value_parameters {
            self.check()?;
            let (name, flags) = match (&self.arena.get(parameter_tree).kind, witness_flag) {
                (TreeKind::ValDef(parameter), flags) => (
                    parameter.name,
                    if flags.is_some() {
                        Self::source_flags(&parameter.metadata.modifiers)
                            & (SymbolFlags::GIVEN | SymbolFlags::IMPLICIT | SymbolFlags::ERASED)
                    } else {
                        SymbolFlags::EMPTY
                    },
                ),
                (TreeKind::PhaseSpecific(UntypedNode::ContextBoundTypeTree(bound)), Some(flag)) => {
                    let name = bound.name.unwrap_or_else(|| {
                        anonymous += 1;
                        dotty_core::TermName::new(
                            self.store.names.intern(&format!("evidence${anonymous}")),
                        )
                    });
                    (name, flag)
                }
                _ => {
                    return Err(NamerError::MalformedAstShape {
                        tree_index: parameter_tree.index(),
                        expected: "derived method value parameter or context bound",
                    });
                }
            };
            let symbol = self.enter_derived_symbol(
                parameter_tree,
                *name.as_name(),
                factory,
                scope,
                SymbolSpec {
                    kind: SymbolKind::Parameter,
                    flags,
                    visibility: Visibility::Public,
                },
            )?;
            self.index.record_declaration_context(symbol, context)?;
        }
        Ok(())
    }

    fn enter_case_class_unapply(
        &mut self,
        class_tree: TreeId<Untyped>,
        class_symbol: SymbolId,
        companion_module_class: SymbolId,
        declaration_context: SourceContextId,
    ) -> Result<(), NamerError> {
        let companion_scope =
            self.index
                .scope_of(companion_module_class)
                .ok_or(NamerError::MalformedAstShape {
                    tree_index: class_tree.index(),
                    expected: "case class companion with a declaration scope",
                })?;
        let unapply_name = *dotty_core::TermName::new(self.store.names.intern("unapply")).as_name();
        let unapply = self.allocate_source_symbol(
            class_tree,
            unapply_name,
            companion_module_class,
            SymbolSpec {
                kind: SymbolKind::Method,
                flags: SymbolFlags::SYNTHETIC,
                visibility: self.store.symbols.get(class_symbol).visibility,
            },
        );
        self.enter_in_scope(companion_scope, unapply_name, unapply);
        self.index.record_generated_case_class_method(
            class_symbol,
            GeneratedCaseClassMethodRole::Unapply,
            self.source,
            class_tree,
            unapply,
        )?;
        let unapply_scope = self.store.scopes.alloc(Scope::new(Some(unapply)));
        self.index.record_scope(unapply, unapply_scope)?;
        // Scala's generated extractor takes the case-class instance itself.
        // The class tree is the canonical origin for this synthetic formal;
        // owner-specific derived identity keeps it separate from both the
        // constructor/apply field parameter and the generated method symbol.
        let input_name = *dotty_core::TermName::new(self.store.names.intern("x$1")).as_name();
        let input = self.enter_derived_symbol(
            class_tree,
            input_name,
            unapply,
            unapply_scope,
            SymbolSpec {
                kind: SymbolKind::Parameter,
                flags: SymbolFlags::SYNTHETIC,
                visibility: Visibility::Public,
            },
        )?;
        let unapply_context =
            self.child_source_context(unapply, unapply_scope, Some(declaration_context));
        self.index
            .record_declaration_context(unapply, unapply_context)?;
        self.index
            .record_declaration_context(input, unapply_context)?;
        Ok(())
    }

    fn ensure_enum_companion(
        &mut self,
        tree: TreeId<Untyped>,
        enum_symbol: SymbolId,
        declaration_context: SourceContextId,
    ) -> Result<(), NamerError> {
        let enum_name = self.store.symbols.get(enum_symbol).name;
        let enum_text = self.store.names.resolve(enum_name.text()).to_owned();
        let owner =
            self.store
                .symbols
                .get(enum_symbol)
                .owner
                .ok_or(NamerError::MalformedAstShape {
                    tree_index: tree.index(),
                    expected: "enum class with a semantic owner",
                })?;
        let owner_scope = self
            .index
            .scope_of(owner)
            .ok_or(NamerError::MalformedAstShape {
                tree_index: tree.index(),
                expected: "enum owner with a declaration scope",
            })?;
        let term_name = *dotty_core::TermName::new(enum_name.text()).as_name();
        let explicit_objects = self
            .store
            .scopes
            .get(owner_scope)
            .lookup_all(&term_name)
            .iter()
            .copied()
            .filter(|candidate| {
                let candidate = self.store.symbols.get(*candidate);
                candidate.kind == SymbolKind::Object
                    && candidate.origin == SymbolOrigin::Source(self.source)
            })
            .collect::<Vec<_>>();

        if let [object] = explicit_objects.as_slice() {
            let module_class_text = format!("{enum_text}$");
            let module_class_name =
                *TypeName::new(self.store.names.intern(&module_class_text)).as_name();
            let module_class = match self.index.definition_of(*object) {
                Some(SourceDefinition::Canonical { source, tree }) if source == self.source => {
                    self.index.derived_symbol_at(owner, source, tree)
                }
                _ => None,
            };
            if module_class.is_some_and(|module_class| {
                let symbol = self.store.symbols.get(module_class);
                symbol.kind == SymbolKind::ModuleClass
                    && symbol.owner == Some(owner)
                    && symbol.origin == SymbolOrigin::Source(self.source)
                    && self
                        .store
                        .scopes
                        .get(owner_scope)
                        .lookup_all(&module_class_name)
                        .contains(&module_class)
            }) {
                self.companion_links.push(PendingCompanion {
                    class: enum_symbol,
                    object: *object,
                    scope: owner_scope,
                    required_by: Some(tree),
                });
                return Ok(());
            }
            return Err(NamerError::MalformedAstShape {
                tree_index: tree.index(),
                expected: "explicit enum companion with one module class",
            });
        }
        if !explicit_objects.is_empty() {
            return Err(NamerError::MalformedAstShape {
                tree_index: tree.index(),
                expected: "unique explicit enum companion object",
            });
        }

        let module_class_text = format!("{enum_text}$");
        let module_class_name =
            *TypeName::new(self.store.names.intern(&module_class_text)).as_name();
        let object = self.store.symbols.alloc(Symbol {
            name: term_name,
            owner: Some(owner),
            kind: SymbolKind::Object,
            flags: SymbolFlags::EMPTY,
            visibility: Visibility::Public,
            info: SymbolInfo::Missing,
            origin: SymbolOrigin::Synthetic,
            annotations: Vec::new(),
            position: None,
            links: SymbolLinks::default(),
        });
        self.enter_in_scope(owner_scope, term_name, object);

        let module_class = self.store.symbols.alloc(Symbol {
            name: module_class_name,
            owner: Some(owner),
            kind: SymbolKind::ModuleClass,
            flags: SymbolFlags::EMPTY,
            visibility: Visibility::Public,
            info: SymbolInfo::Missing,
            origin: SymbolOrigin::Synthetic,
            annotations: Vec::new(),
            position: None,
            links: SymbolLinks::default(),
        });
        self.synthetic_enum_module_classes.insert(module_class);
        self.enter_in_scope(owner_scope, module_class_name, module_class);
        let module_scope = self.store.scopes.alloc(Scope::new(Some(module_class)));
        self.index.record_scope(module_class, module_scope)?;
        self.index
            .record_declaration_context(object, declaration_context)?;
        self.index
            .record_declaration_context(module_class, declaration_context)?;
        self.companion_links.push(PendingCompanion {
            class: enum_symbol,
            object,
            scope: owner_scope,
            required_by: Some(tree),
        });
        Ok(())
    }

    fn scan_template_body(
        &mut self,
        template_tree: TreeId<Untyped>,
        symbol: SymbolId,
        scope: ScopeId,
        package_path: Vec<String>,
        declaration_context: SourceContextId,
    ) -> Result<Vec<EnteredHeader>, NamerError> {
        let TreeKind::Template(template) = &self.arena.get(template_tree).kind else {
            return Ok(Vec::new());
        };
        let TreeKind::DefDef(constructor) = &self.arena.get(template.constructor).kind else {
            return Err(NamerError::MalformedAstShape {
                tree_index: template.constructor.index(),
                expected: "DefDef primary constructor",
            });
        };
        let class_source_context =
            self.child_source_context(symbol, scope, Some(declaration_context));
        let class_context = NamingContext {
            owner: symbol,
            scope,
            package_path,
            source_context: class_source_context,
        };
        let constructor = constructor.clone();
        let mut private_local_parameters = Vec::new();
        use dotty_core::ast::ConstructorParameterKind;
        use dotty_core::symbols::RequiredPrimaryClause;
        let mut primary_clause =
            (constructor.value_param_clauses.len() == 1).then_some(RequiredPrimaryClause::Plain);
        let mut class_parameters = Vec::with_capacity(constructor.type_params.len());
        for parameter_tree in &constructor.type_params {
            self.check()?;
            let TreeKind::TypeDef(parameter) = &self.arena.get(*parameter_tree).kind else {
                return Err(NamerError::MalformedAstShape {
                    tree_index: parameter_tree.index(),
                    expected: "TypeDef class type parameter",
                });
            };
            let mut spec = self.source_symbol_spec(
                *parameter_tree,
                &parameter.metadata,
                symbol,
                SymbolKind::TypeParameter,
            )?;
            if parameter
                .metadata
                .modifiers
                .contains(&Modifier::PrivateLocal)
            {
                spec.visibility = Visibility::Private;
            }
            let variance = parameter
                .variance
                .unwrap_or(dotty_core::Variance::Invariant);
            let type_parameter = self.enter_symbol(
                *parameter_tree,
                *parameter.name.as_name(),
                symbol,
                scope,
                spec,
            )?;
            self.index
                .record_declaration_context(type_parameter, class_source_context)?;
            class_parameters.push(dotty_core::ClassTypeParameter {
                symbol: type_parameter,
                variance: Some(variance),
            });
        }
        if matches!(
            self.store.symbols.get(symbol).kind,
            SymbolKind::Class | SymbolKind::Trait
        ) {
            self.store
                .record_source_class_type_parameters(symbol, class_parameters.into_boxed_slice())
                .map_err(|_| NamerError::MalformedAstShape {
                    tree_index: template.constructor.index(),
                    expected: "canonical ordered source class parameters",
                })?;
        }
        for clause in &constructor.value_param_clauses {
            self.check()?;
            for parameter_tree in clause {
                self.check()?;
                let TreeKind::ValDef(parameter) = &self.arena.get(*parameter_tree).kind else {
                    return Err(NamerError::MalformedAstShape {
                        tree_index: parameter_tree.index(),
                        expected: "ValDef constructor value parameter",
                    });
                };
                if !parameter
                    .metadata
                    .modifiers
                    .contains(&Modifier::ParamAccessor)
                {
                    return Err(NamerError::MalformedAstShape {
                        tree_index: parameter_tree.index(),
                        expected: "constructor ValDef with ParamAccessor metadata",
                    });
                }
                primary_clause = primary_clause.and_then(|shape| {
                    match parameter.constructor_parameter_kind(self.arena)? {
                        ConstructorParameterKind::Plain => Some(shape),
                        ConstructorParameterKind::Val | ConstructorParameterKind::Var => {
                            let owner = self.store.symbols.get(symbol);
                            (owner.kind == SymbolKind::Class
                                && owner
                                    .flags
                                    .intersection(
                                        SymbolFlags::CASE | SymbolFlags::ENUM | SymbolFlags::GIVEN,
                                    )
                                    .is_empty())
                            .then_some(RequiredPrimaryClause::WithFields)
                        }
                    }
                });
                let private_local = parameter
                    .metadata
                    .modifiers
                    .contains(&Modifier::PrivateLocal);
                let mut spec = self.source_symbol_spec(
                    *parameter_tree,
                    &parameter.metadata,
                    symbol,
                    if private_local {
                        SymbolKind::Parameter
                    } else {
                        SymbolKind::Field
                    },
                )?;
                if private_local {
                    spec.visibility = Visibility::Private;
                    let parameter_symbol = self.record_unscoped_symbol(
                        *parameter_tree,
                        *parameter.name.as_name(),
                        symbol,
                        spec,
                    )?;
                    private_local_parameters.push(parameter_symbol);
                } else {
                    if self
                        .store
                        .symbols
                        .get(symbol)
                        .flags
                        .contains(SymbolFlags::GIVEN)
                        && spec.flags.contains(SymbolFlags::GIVEN)
                        && spec.visibility == Visibility::Public
                    {
                        spec.visibility = Visibility::Protected;
                    }
                    let field = self.enter_symbol(
                        *parameter_tree,
                        *parameter.name.as_name(),
                        symbol,
                        scope,
                        spec,
                    )?;
                    self.index
                        .record_declaration_context(field, class_source_context)?;
                    if let Some(selector) =
                        self.index
                            .derived_symbol_at(symbol, self.source, *parameter_tree)
                    {
                        self.index
                            .record_declaration_context(selector, class_source_context)?;
                    }
                }
            }
        }
        let constructor_spec = self.source_symbol_spec(
            template.constructor,
            &constructor.metadata,
            symbol,
            SymbolKind::Constructor,
        )?;
        let constructor_symbol = self.enter_symbol(
            template.constructor,
            *constructor.name.as_name(),
            symbol,
            scope,
            constructor_spec,
        )?;
        if let Some(shape) = primary_clause {
            self.store
                .symbols
                .record_required_primary_clause(constructor_symbol, shape);
        }
        self.index
            .record_declaration_context(constructor_symbol, class_source_context)?;
        let constructor_scope = self
            .store
            .scopes
            .alloc(Scope::new(Some(constructor_symbol)));
        self.index
            .record_scope(constructor_symbol, constructor_scope)?;
        let constructor_context = self.child_source_context(
            constructor_symbol,
            constructor_scope,
            Some(class_source_context),
        );
        for parameter in private_local_parameters {
            self.check()?;
            self.index
                .record_declaration_context(parameter, constructor_context)?;
        }

        let mut constructor_type_parameters = Vec::new();
        for parameter_tree in &constructor.type_params {
            self.check()?;
            let TreeKind::TypeDef(parameter) = &self.arena.get(*parameter_tree).kind else {
                return Err(NamerError::MalformedAstShape {
                    tree_index: parameter_tree.index(),
                    expected: "TypeDef class type parameter",
                });
            };
            let spec = self.source_symbol_spec(
                *parameter_tree,
                &parameter.metadata,
                constructor_symbol,
                SymbolKind::TypeParameter,
            )?;
            let parameter = self.enter_derived_symbol(
                *parameter_tree,
                *parameter.name.as_name(),
                constructor_symbol,
                constructor_scope,
                spec,
            )?;
            constructor_type_parameters.push(parameter);
            self.index
                .record_declaration_context(parameter, constructor_context)?;
        }
        if matches!(
            self.store.symbols.get(symbol).kind,
            SymbolKind::Class | SymbolKind::Trait
        ) {
            self.store
                .record_source_primary_constructor(
                    symbol,
                    dotty_core::SourcePrimaryConstructor {
                        constructor: constructor_symbol,
                        type_parameters: constructor_type_parameters.into_boxed_slice(),
                    },
                )
                .map_err(|_| NamerError::MalformedAstShape {
                    tree_index: template.constructor.index(),
                    expected: "canonical ordered source primary constructor",
                })?;
        }
        for clause in &constructor.value_param_clauses {
            self.check()?;
            for parameter_tree in clause {
                self.check()?;
                let TreeKind::ValDef(parameter) = &self.arena.get(*parameter_tree).kind else {
                    return Err(NamerError::MalformedAstShape {
                        tree_index: parameter_tree.index(),
                        expected: "ValDef constructor value parameter",
                    });
                };
                let mapped = self.map_source_modifiers(
                    *parameter_tree,
                    &parameter.metadata,
                    constructor_symbol,
                )?;
                let spec = SymbolSpec {
                    kind: SymbolKind::Parameter,
                    flags: mapped.flags
                        & (SymbolFlags::GIVEN | SymbolFlags::IMPLICIT | SymbolFlags::ERASED),
                    visibility: mapped.visibility,
                };
                let parameter = self.enter_derived_symbol(
                    *parameter_tree,
                    *parameter.name.as_name(),
                    constructor_symbol,
                    constructor_scope,
                    spec,
                )?;
                self.index
                    .record_declaration_context(parameter, constructor_context)?;
            }
        }

        let class = self.store.symbols.get(symbol);
        if class.kind == SymbolKind::Class && !class.flags.contains(SymbolFlags::ENUM) {
            let factory = if class.flags.contains(SymbolFlags::GIVEN)
                && let Some(SourceDefinition::Canonical { tree, .. }) =
                    self.index.definition_of(symbol)
                && let Some(factory) = class
                    .owner
                    .and_then(|owner| self.index.derived_symbol_at(owner, self.source, tree))
            {
                let factory_scope =
                    self.index
                        .scope_of(factory)
                        .ok_or(NamerError::MalformedAstShape {
                            tree_index: tree.index(),
                            expected: "structural given factory scope",
                        })?;
                let factory_context = self.index.declaration_context_of(factory).ok_or(
                    NamerError::MalformedAstShape {
                        tree_index: tree.index(),
                        expected: "structural given factory context",
                    },
                )?;
                Some((factory, factory_scope, factory_context))
            } else {
                None
            };
            let witness_flag = self.context_bound_flag(&constructor);
            let mut anonymous = 0;
            for parameter in &constructor.type_params {
                self.check()?;
                let TreeKind::TypeDef(parameter) = &self.arena.get(*parameter).kind else {
                    continue;
                };
                for (bound, name) in self.context_bound_witnesses(parameter, &mut anonymous)? {
                    self.check()?;
                    let spec = SymbolSpec {
                        kind: SymbolKind::Field,
                        flags: witness_flag,
                        visibility: Visibility::Private,
                    };
                    let field = self.enter_symbol(bound, *name.as_name(), symbol, scope, spec)?;
                    self.index
                        .record_declaration_context(field, class_source_context)?;
                    let ctor = (constructor_symbol, constructor_scope, constructor_context);
                    for (owner, scope, context) in std::iter::once(ctor).chain(factory) {
                        self.check()?;
                        let copy = self.enter_derived_symbol(
                            bound,
                            *name.as_name(),
                            owner,
                            scope,
                            SymbolSpec {
                                kind: SymbolKind::Parameter,
                                flags: witness_flag,
                                visibility: Visibility::Public,
                            },
                        )?;
                        self.index.record_declaration_context(copy, context)?;
                    }
                }
            }
        }
        let mut nested_headers = Vec::new();
        let mut active_source_context = class_source_context;
        let is_enum_class = self
            .store
            .symbols
            .get(symbol)
            .flags
            .contains(SymbolFlags::ENUM);
        for member in &template.body {
            self.check()?;
            if *member == template.constructor {
                continue;
            }
            match &self.arena.get(*member).kind {
                TreeKind::TypeDef(definition)
                    if definition.metadata.modifiers.contains(&Modifier::EnumCase) =>
                {
                    if is_enum_class
                        && let Some(header) = self.enter_enum_case_class_header(
                            *member,
                            symbol,
                            &class_context,
                            active_source_context,
                        )?
                    {
                        nested_headers.push(header);
                    }
                    continue;
                }
                TreeKind::PhaseSpecific(UntypedNode::ModuleDef(definition))
                    if definition.metadata.modifiers.contains(&Modifier::EnumCase) =>
                {
                    if is_enum_class {
                        self.enter_enum_singleton_case(
                            *member,
                            &definition.metadata,
                            symbol,
                            active_source_context,
                        )?;
                    }
                    continue;
                }
                TreeKind::PhaseSpecific(UntypedNode::PatDef(definition))
                    if definition.modifiers.modifiers.contains(&Modifier::EnumCase) =>
                {
                    if is_enum_class {
                        self.enter_enum_case_pattern_definition(
                            *member,
                            definition,
                            symbol,
                            active_source_context,
                        )?;
                    }
                    continue;
                }
                _ => {}
            }
            if matches!(self.arena.get(*member).kind, TreeKind::Import(_)) {
                active_source_context = self.context_after_import(active_source_context, *member);
                continue;
            }
            let mut member_context = class_context.clone();
            member_context.source_context = active_source_context;
            match &self.arena.get(*member).kind {
                TreeKind::Export(_) => {
                    self.record_export_site(*member, symbol, active_source_context, None)?;
                }
                TreeKind::TypeDef(definition) => {
                    let definition = definition.clone();
                    if matches!(self.arena.get(definition.rhs).kind, TreeKind::Template(_)) {
                        if let Some(header) =
                            self.enter_class_or_trait_header(*member, &member_context)?
                        {
                            nested_headers.push(header);
                        }
                    } else {
                        let spec = self.source_symbol_spec(
                            *member,
                            &definition.metadata,
                            symbol,
                            SymbolKind::TypeAlias,
                        )?;
                        let alias = self.enter_symbol(
                            *member,
                            *definition.name.as_name(),
                            symbol,
                            scope,
                            spec,
                        )?;
                        self.index
                            .record_declaration_context(alias, active_source_context)?;
                        nested_headers.push(EnteredHeader::TypeAlias {
                            tree: *member,
                            symbol: alias,
                        });
                    }
                }
                TreeKind::ValDef(definition) => {
                    let definition = definition.clone();
                    let name = self.normalize_given_name(
                        *member,
                        *definition.name.as_name(),
                        &definition.metadata,
                        GivenNameInput::TypeTree(definition.tpt),
                    )?;
                    let spec = self.source_symbol_spec(
                        *member,
                        &definition.metadata,
                        symbol,
                        SymbolKind::Field,
                    )?;
                    let field = self.enter_symbol(*member, name, symbol, scope, spec)?;
                    self.index
                        .record_declaration_context(field, active_source_context)?;
                    // A class-field initializer is evaluated with the
                    // primary-constructor parameters in scope. Preserve the
                    // ordinary declaration context above for field type
                    // completion, and record this distinct context for the
                    // initializer. Its parent retains class members and
                    // imports at the declaration point; the typer supplies
                    // the enclosing class as the semantic expression owner.
                    if self.store.symbols.get(symbol).kind == SymbolKind::Class {
                        let initializer_context = self.child_source_context(
                            constructor_symbol,
                            constructor_scope,
                            Some(active_source_context),
                        );
                        self.index
                            .record_field_initializer_context(field, initializer_context)?;
                    }
                    nested_headers.push(EnteredHeader::Field {
                        tree: *member,
                        symbol: field,
                    });
                }
                TreeKind::PhaseSpecific(UntypedNode::PatDef(definition)) => {
                    let definition = definition.clone();
                    nested_headers.extend(self.enter_pattern_binding_headers(
                        *member,
                        &definition,
                        symbol,
                        scope,
                        active_source_context,
                    )?);
                }
                TreeKind::PhaseSpecific(UntypedNode::ModuleDef(_)) => {
                    if let Some(header) = self.enter_module_header(*member, &member_context)? {
                        nested_headers.push(header);
                    }
                }
                TreeKind::DefDef(definition) => {
                    let definition = definition.clone();
                    let kind =
                        if self.store.names.resolve(definition.name.as_name().text()) == "<init>" {
                            SymbolKind::Constructor
                        } else {
                            SymbolKind::Method
                        };
                    if kind == SymbolKind::Method {
                        nested_headers.push(self.enter_method_header(
                            *member,
                            &definition,
                            symbol,
                            scope,
                            None,
                            active_source_context,
                        )?);
                    } else {
                        nested_headers.push(self.enter_secondary_constructor_header(
                            *member,
                            &definition,
                            symbol,
                            scope,
                            active_source_context,
                        )?);
                    }
                }
                TreeKind::PhaseSpecific(UntypedNode::ExtensionMethods(extension)) => {
                    let extension = extension.clone();
                    nested_headers.extend(self.enter_extension_method_headers(
                        &extension,
                        symbol,
                        scope,
                        active_source_context,
                    )?);
                }
                _ => {}
            }
        }
        Ok(nested_headers)
    }

    fn enter_enum_case_class_header(
        &mut self,
        tree: TreeId<Untyped>,
        enum_symbol: SymbolId,
        enclosing_context: &NamingContext,
        source_context: SourceContextId,
    ) -> Result<Option<EnteredHeader>, NamerError> {
        let module_class =
            self.enum_companion_module_class(enum_symbol)
                .ok_or(NamerError::MalformedAstShape {
                    tree_index: tree.index(),
                    expected: "enum companion module class",
                })?;
        let scope = self
            .index
            .scope_of(module_class)
            .ok_or(NamerError::MalformedAstShape {
                tree_index: tree.index(),
                expected: "enum companion module-class scope",
            })?;
        let owner_context = NamingContext {
            owner: module_class,
            scope,
            package_path: enclosing_context.package_path.clone(),
            source_context,
        };
        self.enter_class_or_trait_header(tree, &owner_context)
    }

    fn enter_enum_singleton_case(
        &mut self,
        tree: TreeId<Untyped>,
        metadata: &Modifiers,
        enum_symbol: SymbolId,
        declaration_context: SourceContextId,
    ) -> Result<(), NamerError> {
        let module_class =
            self.enum_companion_module_class(enum_symbol)
                .ok_or(NamerError::MalformedAstShape {
                    tree_index: tree.index(),
                    expected: "enum companion module class",
                })?;
        let scope = self
            .index
            .scope_of(module_class)
            .ok_or(NamerError::MalformedAstShape {
                tree_index: tree.index(),
                expected: "enum companion module-class scope",
            })?;
        let TreeKind::PhaseSpecific(UntypedNode::ModuleDef(definition)) =
            &self.arena.get(tree).kind
        else {
            return Err(NamerError::MalformedAstShape {
                tree_index: tree.index(),
                expected: "singleton enum case ModuleDef",
            });
        };
        let spec = self.source_symbol_spec(tree, metadata, module_class, SymbolKind::Object)?;
        let case = self.enter_symbol(
            tree,
            *dotty_core::TermName::new(definition.name.as_name().text()).as_name(),
            module_class,
            scope,
            spec,
        )?;
        self.index
            .record_declaration_context(case, declaration_context)?;
        Ok(())
    }

    fn enter_enum_case_pattern_definition(
        &mut self,
        tree: TreeId<Untyped>,
        definition: &dotty_core::ast::PatDef,
        enum_symbol: SymbolId,
        declaration_context: SourceContextId,
    ) -> Result<(), NamerError> {
        let module_class =
            self.enum_companion_module_class(enum_symbol)
                .ok_or(NamerError::MalformedAstShape {
                    tree_index: tree.index(),
                    expected: "enum companion module class",
                })?;
        let scope = self
            .index
            .scope_of(module_class)
            .ok_or(NamerError::MalformedAstShape {
                tree_index: tree.index(),
                expected: "enum companion module-class scope",
            })?;
        let spec = self.source_symbol_spec(
            tree,
            &definition.modifiers,
            module_class,
            SymbolKind::Object,
        )?;
        for pattern in &definition.patterns {
            let TreeKind::Ident(identifier) = &self.arena.get(*pattern).kind else {
                return Err(NamerError::MalformedAstShape {
                    tree_index: pattern.index(),
                    expected: "enum case identifier pattern",
                });
            };
            let case = self.enter_symbol(
                *pattern,
                *dotty_core::TermName::new(identifier.name.text()).as_name(),
                module_class,
                scope,
                spec,
            )?;
            self.index
                .record_declaration_context(case, declaration_context)?;
        }
        Ok(())
    }

    fn enum_companion_module_class(&mut self, enum_symbol: SymbolId) -> Option<SymbolId> {
        let enum_class = self.store.symbols.get(enum_symbol);
        let owner = enum_class.owner?;
        let owner_scope = self.index.scope_of(owner)?;
        let module_class_name = *TypeName::new(self.store.names.intern(&format!(
            "{}$",
            self.store.names.resolve(enum_class.name.text())
        )))
        .as_name();
        let mut candidates = self
            .store
            .scopes
            .get(owner_scope)
            .lookup_all(&module_class_name)
            .iter()
            .copied()
            .filter(|candidate| {
                let symbol = self.store.symbols.get(*candidate);
                symbol.kind == SymbolKind::ModuleClass
                    && symbol.owner == Some(owner)
                    && (symbol.origin == SymbolOrigin::Synthetic
                        || symbol.origin == SymbolOrigin::Source(self.source))
                    && self.index.scope_of(*candidate).is_some()
            });
        let candidate = candidates.next()?;
        candidates.next().is_none().then_some(candidate)
    }

    fn enter_method_header(
        &mut self,
        tree: TreeId<Untyped>,
        definition: &dotty_core::ast::DefDef<Untyped>,
        owner: SymbolId,
        class_scope: ScopeId,
        extension_prefix_clauses: Option<&[Vec<TreeId<Untyped>>]>,
        declaration_context: SourceContextId,
    ) -> Result<EnteredHeader, NamerError> {
        for parameter in &definition.type_params {
            self.check()?;
            let TreeKind::TypeDef(_) = &self.arena.get(*parameter).kind else {
                return Err(NamerError::MalformedAstShape {
                    tree_index: parameter.index(),
                    expected: "TypeDef method type parameter",
                });
            };
        }

        for clause in &definition.value_param_clauses {
            self.check()?;
            for parameter in clause {
                self.check()?;
                let TreeKind::ValDef(parameter_definition) = &self.arena.get(*parameter).kind
                else {
                    return Err(NamerError::MalformedAstShape {
                        tree_index: parameter.index(),
                        expected: "ValDef method value parameter",
                    });
                };
                if parameter_definition
                    .metadata
                    .modifiers
                    .iter()
                    .any(|modifier| {
                        matches!(modifier, Modifier::ParamAccessor | Modifier::PrivateLocal)
                    })
                {
                    return Err(NamerError::MalformedAstShape {
                        tree_index: parameter.index(),
                        expected: "ordinary method ValDef without constructor-role metadata",
                    });
                }
            }
        }

        let name = self.normalize_given_name(
            tree,
            *definition.name.as_name(),
            &definition.metadata,
            GivenNameInput::TypeTree(definition.tpt),
        )?;
        let mut spec =
            self.source_symbol_spec(tree, &definition.metadata, owner, SymbolKind::Method)?;
        if extension_prefix_clauses.is_some() {
            spec.flags = spec.flags | SymbolFlags::EXTENSION;
        }
        let method = self.enter_symbol(tree, name, owner, class_scope, spec)?;
        self.index
            .record_declaration_context(method, declaration_context)?;
        let method_scope = self.store.scopes.alloc(Scope::new(Some(method)));
        self.index.record_scope(method, method_scope)?;
        if let Some(clauses) = extension_prefix_clauses {
            self.index
                .record_extension_prefix_clauses(method, clauses)?;
        }

        if extension_prefix_clauses.is_none() {
            let mut ordinal = 0;
            let mut follows_contextual_clause = false;
            let clauses = definition.context_bound_clauses(self.arena, &self.store.names);
            let ordinary = definition.type_params.is_empty()
                && clauses.len() == 1
                && clauses[0].iter().all(|&tree| {
                    let TreeKind::ValDef(p) = &self.arena.get(tree).kind else {
                        return false;
                    };
                    p.metadata.modifiers.iter().all(|m| *m == Modifier::Param)
                        && !matches!(
                            &self.arena.get(p.tpt).kind,
                            TreeKind::ByNameTypeTree(_)
                                | TreeKind::PhaseSpecific(UntypedNode::PostfixOp(_))
                        )
                });
            for (clause_index, clause) in clauses.iter().enumerate() {
                self.check()?;
                let mut contextual_clause = false;
                for &parameter_tree in clause {
                    self.check()?;
                    ordinal += 1;
                    if matches!(
                        self.arena.get(parameter_tree).kind,
                        TreeKind::PhaseSpecific(UntypedNode::ContextBoundTypeTree(_))
                    ) {
                        contextual_clause = true;
                        continue;
                    }
                    let TreeKind::ValDef(parameter) = &self.arena.get(parameter_tree).kind else {
                        continue;
                    };
                    let contextual_parameter = parameter
                        .metadata
                        .modifiers
                        .iter()
                        .any(|m| matches!(m, Modifier::Given | Modifier::Implicit));
                    contextual_clause |= contextual_parameter;
                    if parameter.rhs.is_none()
                        || !(ordinary || contextual_parameter || follows_contextual_clause)
                    {
                        continue;
                    }
                    let getter_name = format!(
                        "{}$default${ordinal}",
                        self.store.names.resolve(name.text())
                    );
                    let getter_name =
                        dotty_core::TermName::new(self.store.names.intern(&getter_name));
                    let getter = self.enter_derived_symbol(
                        parameter_tree,
                        *getter_name.as_name(),
                        owner,
                        class_scope,
                        SymbolSpec {
                            kind: SymbolKind::Method,
                            flags: SymbolFlags::SYNTHETIC,
                            visibility: self.store.symbols.get(method).visibility,
                        },
                    )?;
                    self.enter_derived_method_parameters(
                        getter,
                        declaration_context,
                        &definition.type_params,
                        clauses[..clause_index].iter().flatten().copied(),
                        Some(self.context_bound_flag(definition)),
                    )?;
                }
                follows_contextual_clause |= contextual_clause;
            }
        }

        Ok(EnteredHeader::Method {
            tree,
            symbol: method,
            scope: method_scope,
            extension_prefix_clauses: extension_prefix_clauses
                .map(<[Vec<TreeId<Untyped>>]>::to_vec),
            declaration_context,
        })
    }

    fn enter_extension_method_headers(
        &mut self,
        extension: &ExtensionMethods,
        owner: SymbolId,
        scope: ScopeId,
        declaration_context: SourceContextId,
    ) -> Result<Vec<EnteredHeader>, NamerError> {
        let mut headers = Vec::new();
        for method in &extension.methods {
            self.check()?;
            match &self.arena.get(*method).kind {
                TreeKind::DefDef(definition) => headers.push(self.enter_method_header(
                    *method,
                    definition,
                    owner,
                    scope,
                    Some(&extension.param_clauses),
                    declaration_context,
                )?),
                TreeKind::Export(_) => {
                    self.record_export_site(*method, owner, declaration_context, Some(extension))?
                }
                _ => {
                    return Err(NamerError::MalformedAstShape {
                        tree_index: method.index(),
                        expected: "DefDef or Export extension method",
                    });
                }
            }
        }
        Ok(headers)
    }

    fn scan_extension_prefix_parameters(
        &mut self,
        method: SymbolId,
        method_scope: ScopeId,
        clauses: &[Vec<TreeId<Untyped>>],
        method_context: SourceContextId,
    ) -> Result<(), NamerError> {
        for clause in clauses {
            self.check()?;
            for parameter_tree in clause {
                self.check()?;
                match &self.arena.get(*parameter_tree).kind {
                    TreeKind::TypeDef(parameter) => {
                        let spec = self.source_symbol_spec(
                            *parameter_tree,
                            &parameter.metadata,
                            method,
                            SymbolKind::TypeParameter,
                        )?;
                        let parameter = self.enter_derived_symbol(
                            *parameter_tree,
                            *parameter.name.as_name(),
                            method,
                            method_scope,
                            spec,
                        )?;
                        self.index
                            .record_declaration_context(parameter, method_context)?;
                    }
                    TreeKind::ValDef(parameter) => {
                        let mapped = self.map_source_modifiers(
                            *parameter_tree,
                            &parameter.metadata,
                            method,
                        )?;
                        let spec = SymbolSpec {
                            kind: SymbolKind::Parameter,
                            flags: mapped.flags
                                & (SymbolFlags::GIVEN
                                    | SymbolFlags::IMPLICIT
                                    | SymbolFlags::ERASED),
                            visibility: mapped.visibility,
                        };
                        let parameter = self.enter_derived_symbol(
                            *parameter_tree,
                            *parameter.name.as_name(),
                            method,
                            method_scope,
                            spec,
                        )?;
                        self.index
                            .record_declaration_context(parameter, method_context)?;
                    }
                    _ => {
                        return Err(NamerError::MalformedAstShape {
                            tree_index: parameter_tree.index(),
                            expected: "TypeDef or ValDef extension prefix parameter",
                        });
                    }
                }
            }
        }
        Ok(())
    }

    fn enter_secondary_constructor_header(
        &mut self,
        tree: TreeId<Untyped>,
        definition: &dotty_core::ast::DefDef<Untyped>,
        owner: SymbolId,
        class_scope: ScopeId,
        declaration_context: SourceContextId,
    ) -> Result<EnteredHeader, NamerError> {
        for clause in &definition.value_param_clauses {
            self.check()?;
            for parameter in clause {
                self.check()?;
                let TreeKind::ValDef(_) = &self.arena.get(*parameter).kind else {
                    return Err(NamerError::MalformedAstShape {
                        tree_index: parameter.index(),
                        expected: "ValDef secondary constructor value parameter",
                    });
                };
            }
        }

        let spec =
            self.source_symbol_spec(tree, &definition.metadata, owner, SymbolKind::Constructor)?;
        let constructor =
            self.enter_symbol(tree, *definition.name.as_name(), owner, class_scope, spec)?;
        self.index
            .record_declaration_context(constructor, declaration_context)?;
        let constructor_scope = self.store.scopes.alloc(Scope::new(Some(constructor)));
        self.index.record_scope(constructor, constructor_scope)?;

        Ok(EnteredHeader::SecondaryConstructor {
            tree,
            symbol: constructor,
            scope: constructor_scope,
            declaration_context,
        })
    }

    fn context_bound_witnesses(
        &mut self,
        parameter: &dotty_core::ast::TypeDef<Untyped>,
        anonymous_witnesses: &mut usize,
    ) -> Result<Vec<(TreeId<Untyped>, dotty_core::TermName)>, NamerError> {
        let mut witnesses = Vec::new();
        let bounds_tree =
            self.arena
                .try_get(parameter.rhs)
                .ok_or(NamerError::MalformedAstShape {
                    tree_index: parameter.rhs.index(),
                    expected: "method type parameter bounds",
                })?;
        if let TreeKind::PhaseSpecific(UntypedNode::ContextBounds(bounds)) = &bounds_tree.kind {
            for &tree in &bounds.context_bounds {
                self.check()?;
                let Some(TreeKind::PhaseSpecific(UntypedNode::ContextBoundTypeTree(bound))) =
                    self.arena.try_get(tree).map(|node| &node.kind)
                else {
                    return Err(NamerError::MalformedAstShape {
                        tree_index: tree.index(),
                        expected: "context bound on method type parameter",
                    });
                };
                if bound.parameter != parameter.name {
                    return Err(NamerError::MalformedAstShape {
                        tree_index: tree.index(),
                        expected: "context bound of its enclosing type parameter",
                    });
                }
                let name = bound.name.unwrap_or_else(|| {
                    *anonymous_witnesses += 1;
                    dotty_core::TermName::new(
                        self.store
                            .names
                            .intern(&format!("evidence${anonymous_witnesses}")),
                    )
                });
                witnesses.push((tree, name));
            }
        }
        Ok(witnesses)
    }

    fn context_bound_flag(&self, definition: &dotty_core::ast::DefDef<Untyped>) -> SymbolFlags {
        definition.value_param_clauses.last().and_then(|clause| clause.first())
            .and_then(|tree| self.arena.try_get(*tree))
            .filter(|node| matches!(&node.kind, TreeKind::ValDef(parameter) if parameter.metadata.modifiers.contains(&Modifier::Implicit)))
            .map_or(SymbolFlags::GIVEN, |_| SymbolFlags::IMPLICIT)
    }

    fn scan_method_parameters(
        &mut self,
        tree: TreeId<Untyped>,
        method: SymbolId,
        method_scope: ScopeId,
        method_context: SourceContextId,
    ) -> Result<(), NamerError> {
        let TreeKind::DefDef(definition) = &self.arena.get(tree).kind else {
            return Ok(());
        };
        let witness_flag = self.context_bound_flag(definition);
        let mut anonymous_witnesses = 0;
        for parameter_tree in &definition.type_params {
            self.check()?;
            let TreeKind::TypeDef(parameter) = &self.arena.get(*parameter_tree).kind else {
                return Err(NamerError::MalformedAstShape {
                    tree_index: parameter_tree.index(),
                    expected: "TypeDef method type parameter",
                });
            };
            let spec = self.source_symbol_spec(
                *parameter_tree,
                &parameter.metadata,
                method,
                SymbolKind::TypeParameter,
            )?;
            let parameter_symbol = self.enter_symbol(
                *parameter_tree,
                *parameter.name.as_name(),
                method,
                method_scope,
                spec,
            )?;
            self.index
                .record_declaration_context(parameter_symbol, method_context)?;
            for (tree, name) in self.context_bound_witnesses(parameter, &mut anonymous_witnesses)? {
                self.check()?;
                let witness = self.enter_symbol(
                    tree,
                    *name.as_name(),
                    method,
                    method_scope,
                    SymbolSpec {
                        kind: SymbolKind::Parameter,
                        flags: witness_flag,
                        visibility: Visibility::Public,
                    },
                )?;
                self.index
                    .record_declaration_context(witness, method_context)?;
            }
        }
        let clauses = definition.context_bound_clauses(self.arena, &self.store.names);
        for (ordinal, parameter_tree) in clauses.iter().flatten().enumerate() {
            self.check()?;
            if matches!(
                self.arena.get(*parameter_tree).kind,
                TreeKind::PhaseSpecific(UntypedNode::ContextBoundTypeTree(_))
            ) {
                continue; // The witness symbol was entered with its type parameter.
            }
            let TreeKind::ValDef(parameter) = &self.arena.get(*parameter_tree).kind else {
                return Err(NamerError::MalformedAstShape {
                    tree_index: parameter_tree.index(),
                    expected: "ValDef method value parameter",
                });
            };
            if parameter.metadata.modifiers.iter().any(|modifier| {
                matches!(modifier, Modifier::ParamAccessor | Modifier::PrivateLocal)
            }) {
                return Err(NamerError::MalformedAstShape {
                    tree_index: parameter_tree.index(),
                    expected: "ordinary method ValDef without constructor-role metadata",
                });
            }
            let spec = self.source_symbol_spec(
                *parameter_tree,
                &parameter.metadata,
                method,
                SymbolKind::Parameter,
            )?;
            let parameter_symbol = self.enter_symbol(
                *parameter_tree,
                *parameter.name.as_name(),
                method,
                method_scope,
                spec,
            )?;
            self.index
                .record_declaration_context(parameter_symbol, method_context)?;
            if parameter.rhs.is_some()
                && let Some(getter) = self.store.symbols.owner(method).and_then(|owner| {
                    self.index
                        .derived_symbol_at(owner, self.source, *parameter_tree)
                })
            {
                self.store
                    .record_default_getter(method, ordinal, parameter_symbol, getter)
                    .map_err(|_| NamerError::MalformedAstShape {
                        tree_index: parameter_tree.index(),
                        expected: "a unique default getter for this parameter",
                    })?;
            }
        }
        Ok(())
    }

    fn scan_constructor_parameters(
        &mut self,
        tree: TreeId<Untyped>,
        constructor: SymbolId,
        constructor_scope: ScopeId,
        constructor_context: SourceContextId,
    ) -> Result<(), NamerError> {
        let TreeKind::DefDef(definition) = &self.arena.get(tree).kind else {
            return Ok(());
        };
        for clause in &definition.value_param_clauses {
            self.check()?;
            for parameter_tree in clause {
                self.check()?;
                let TreeKind::ValDef(parameter) = &self.arena.get(*parameter_tree).kind else {
                    return Err(NamerError::MalformedAstShape {
                        tree_index: parameter_tree.index(),
                        expected: "ValDef secondary constructor value parameter",
                    });
                };
                let spec = self.source_symbol_spec(
                    *parameter_tree,
                    &parameter.metadata,
                    constructor,
                    SymbolKind::Parameter,
                )?;
                let parameter_symbol = self.enter_symbol(
                    *parameter_tree,
                    *parameter.name.as_name(),
                    constructor,
                    constructor_scope,
                    spec,
                )?;
                self.index
                    .record_declaration_context(parameter_symbol, constructor_context)?;
            }
        }
        Ok(())
    }

    fn source_flags(modifiers: &[Modifier]) -> SymbolFlags {
        modifiers
            .iter()
            .fold(SymbolFlags::EMPTY, |flags, modifier| {
                let flag = match modifier {
                    Modifier::Enum => {
                        SymbolFlags::ENUM | SymbolFlags::ABSTRACT | SymbolFlags::SEALED
                    }
                    Modifier::EnumCase => SymbolFlags::ENUM | SymbolFlags::CASE,
                    modifier => dotty_core::source_modifier_flag(*modifier),
                };
                flags | flag
            })
    }

    fn enter_in_scope(&mut self, scope: ScopeId, name: dotty_core::Name, symbol: SymbolId) {
        self.store.scopes.get_mut(scope).enter(name, symbol);
        if self.checkpoint.contains_scope(scope) {
            self.scope_insertions.push((scope, symbol));
        }
    }

    fn enter_symbol(
        &mut self,
        tree: TreeId<Untyped>,
        name: dotty_core::Name,
        owner: SymbolId,
        scope: ScopeId,
        spec: SymbolSpec,
    ) -> Result<SymbolId, NamerError> {
        let symbol = self.record_unscoped_symbol(tree, name, owner, spec)?;
        self.enter_in_scope(scope, name, symbol);
        Ok(symbol)
    }

    fn record_unscoped_symbol(
        &mut self,
        tree: TreeId<Untyped>,
        name: dotty_core::Name,
        owner: SymbolId,
        spec: SymbolSpec,
    ) -> Result<SymbolId, NamerError> {
        self.check()?;
        let symbol = self.allocate_source_symbol(tree, name, owner, spec);
        self.index.record_symbol(self.source, tree, symbol)?;
        Ok(symbol)
    }

    fn allocate_source_symbol(
        &mut self,
        tree: TreeId<Untyped>,
        name: dotty_core::Name,
        owner: SymbolId,
        spec: SymbolSpec,
    ) -> SymbolId {
        self.store.symbols.alloc(Symbol {
            name,
            owner: Some(owner),
            kind: spec.kind,
            flags: spec.flags,
            visibility: spec.visibility,
            info: SymbolInfo::Missing,
            origin: SymbolOrigin::Source(self.source),
            annotations: Vec::new(),
            position: self.arena.get(tree).position,
            links: SymbolLinks::default(),
        })
    }

    fn enter_derived_symbol(
        &mut self,
        tree: TreeId<Untyped>,
        name: dotty_core::Name,
        owner: SymbolId,
        scope: ScopeId,
        spec: SymbolSpec,
    ) -> Result<SymbolId, NamerError> {
        self.check()?;
        let symbol = self.allocate_source_symbol(tree, name, owner, spec);
        self.enter_in_scope(scope, name, symbol);
        self.index
            .record_derived_symbol(owner, self.source, tree, symbol)?;
        Ok(symbol)
    }

    fn is_empty_package_sentinel(&self, name: TreeId<Untyped>) -> bool {
        matches!(
            &self.arena.get(name).kind,
            TreeKind::Ident(ident)
                if !ident.backquoted && self.store.names.resolve(ident.name.text()) == "<empty>"
        )
    }

    fn normalize_given_name(
        &mut self,
        tree: TreeId<Untyped>,
        name: dotty_core::Name,
        metadata: &Modifiers,
        input: GivenNameInput,
    ) -> Result<dotty_core::Name, NamerError> {
        if !metadata.modifiers.contains(&Modifier::Given)
            || !self.store.names.resolve(name.text()).is_empty()
        {
            return Ok(name);
        }

        let suffix = match input {
            GivenNameInput::TypeTree(type_tree) => {
                extract_given_type_name(self.arena, &self.store.names, type_tree, true)
                    .map_err(|unsupported| self.unsupported_given_name_shape(tree, unsupported))?
            }
            GivenNameInput::Template(template_tree) => {
                let TreeKind::Template(template) = &self.arena.get(template_tree).kind else {
                    let unsupported = UnsupportedGivenNameTree {
                        tree: template_tree,
                        kind: given_type_tree_kind(&self.arena.get(template_tree).kind),
                    };
                    return Err(self.unsupported_given_name_shape(tree, unsupported));
                };
                if template.parents.is_empty() {
                    return Err(NamerError::AnonymousGivenWithoutParents {
                        tree_index: tree.index(),
                        position: self.arena.get(tree).position,
                    });
                }
                template
                    .parents
                    .iter()
                    .map(|parent| {
                        extract_given_type_name(self.arena, &self.store.names, *parent, true)
                            .map_err(|unsupported| {
                                self.unsupported_given_name_shape(tree, unsupported)
                            })
                    })
                    .collect::<Result<Vec<_>, _>>()?
                    .join("_")
            }
        };
        if suffix.is_empty() {
            return Err(NamerError::UnsupportedGivenNameShape {
                tree_index: tree.index(),
                position: self.arena.get(tree).position,
                unsupported_tree_index: tree.index(),
                unsupported_kind: "empty extracted type",
            });
        }

        let invented = format!("given_{suffix}");
        let name_id = self.store.names.intern(&invented);
        Ok(dotty_core::Name::new(name_id, name.namespace()))
    }

    fn unsupported_given_name_shape(
        &self,
        definition: TreeId<Untyped>,
        unsupported: UnsupportedGivenNameTree,
    ) -> NamerError {
        NamerError::UnsupportedGivenNameShape {
            tree_index: definition.index(),
            position: self.arena.get(definition).position,
            unsupported_tree_index: unsupported.tree.index(),
            unsupported_kind: unsupported.kind,
        }
    }

    fn source_visibility_for_owner(
        &mut self,
        tree: TreeId<Untyped>,
        metadata: &Modifiers,
        owner: Option<SymbolId>,
    ) -> Result<Visibility, NamerError> {
        let supported_this_qualifier = |qualifier: Option<dotty_core::Name>| {
            qualifier.is_some_and(|name| self.store.names.resolve(name.text()) == "this")
        };
        let owner = self
            .package_private_boundary
            .filter(|(wrapper, _)| Some(*wrapper) == owner)
            .map_or(owner, |(_, package)| Some(package));
        match &metadata.visibility {
            None => Ok(Visibility::Public),
            Some(VisibilitySyntax::Private { qualifier: None }) => Ok(owner
                .filter(|owner| self.store.symbols.get(*owner).kind == SymbolKind::Package)
                .map_or(Visibility::Private, Visibility::PrivateWithin)),
            Some(VisibilitySyntax::Private {
                qualifier: Some(qualifier),
            }) if supported_this_qualifier(Some(*qualifier)) => Ok(Visibility::Private),
            Some(VisibilitySyntax::Protected { qualifier: None }) => Ok(Visibility::Protected),
            Some(VisibilitySyntax::Protected {
                qualifier: Some(qualifier),
            }) if supported_this_qualifier(Some(*qualifier)) => Ok(Visibility::Protected),
            Some(VisibilitySyntax::Private {
                qualifier: Some(qualifier),
            }) => self
                .resolve_visibility_boundary(owner, *qualifier)
                .map(Visibility::PrivateWithin)
                .ok_or_else(|| {
                    self.invalid_visibility_qualifier(
                        tree,
                        *qualifier,
                        false,
                        owner,
                        metadata.visibility_qualifier_range,
                    )
                }),
            Some(VisibilitySyntax::Protected {
                qualifier: Some(qualifier),
            }) => self
                .resolve_visibility_boundary(owner, *qualifier)
                .map(Visibility::ProtectedWithin)
                .ok_or_else(|| {
                    self.invalid_visibility_qualifier(
                        tree,
                        *qualifier,
                        true,
                        owner,
                        metadata.visibility_qualifier_range,
                    )
                }),
        }
    }

    fn invalid_visibility_qualifier(
        &mut self,
        tree: TreeId<Untyped>,
        qualifier: dotty_core::Name,
        protected: bool,
        owner: Option<SymbolId>,
        qualifier_range: Option<dotty_core::TextRange>,
    ) -> NamerError {
        if self.source_diagnostics_allowed
            && self.visibility_owner_chain_is_known(owner)
            && let Some(span) = self
                .arena
                .get(tree)
                .position
                .filter(|span| span.source() == self.source)
        {
            let declaration = span.span().range();
            let span = qualifier_range
                .filter(|r| {
                    !r.is_empty()
                        && declaration.start() <= r.start()
                        && r.end() <= declaration.end()
                })
                .map_or(span, |r| {
                    SourceSpan::new(self.source, dotty_core::Span::without_point(r))
                });
            self.source_diagnostic = Some(NamerDiagnostic::error(
                span,
                NamerIssue::InvalidVisibilityQualifier {
                    access: if protected {
                        VisibilityAccess::Protected
                    } else {
                        VisibilityAccess::Private
                    },
                    qualifier: self.store.names.resolve(qualifier.text()).to_owned(),
                },
            ));
        }
        NamerError::InvalidVisibilityQualifier {
            tree_index: tree.index(),
            position: self.arena.get(tree).position,
            qualifier,
            protected,
        }
    }

    fn is_named_module_class(&self, symbol: SymbolId) -> bool {
        self.store.symbols.get(symbol).origin != SymbolOrigin::Synthetic
            || self.synthetic_enum_module_classes.contains(&symbol)
    }

    /// Keep unresolved qualifiers under unrecognized synthetic owners internal.
    fn visibility_owner_chain_is_known(&self, mut owner: Option<SymbolId>) -> bool {
        while let Some(symbol) = owner {
            let info = self.store.symbols.get(symbol);
            if info.kind == SymbolKind::ModuleClass && !self.is_named_module_class(symbol) {
                return false;
            }
            owner = info.owner;
        }
        true
    }

    /// Finds a qualified visibility boundary by walking semantic owners only.
    fn resolve_visibility_boundary(
        &self,
        mut owner: Option<SymbolId>,
        qualifier: dotty_core::Name,
    ) -> Option<SymbolId> {
        let qualifier = self.store.names.resolve(qualifier.text());
        while let Some(symbol) = owner {
            let current = self.store.symbols.get(symbol);
            let source_name = match current.kind {
                SymbolKind::Package => {
                    let name = self.store.names.resolve(current.name.text());
                    (!name.is_empty()).then_some(name)
                }
                SymbolKind::Class | SymbolKind::Trait => {
                    Some(self.store.names.resolve(current.name.text()))
                }
                SymbolKind::ModuleClass if self.is_named_module_class(symbol) => self
                    .store
                    .names
                    .resolve(current.name.text())
                    .strip_suffix('$'),
                _ => None,
            };
            if source_name == Some(qualifier) {
                return Some(symbol);
            }
            owner = current.owner;
        }
        None
    }

    fn map_source_modifiers(
        &mut self,
        tree: TreeId<Untyped>,
        metadata: &Modifiers,
        owner: SymbolId,
    ) -> Result<SourceModifierMapping, NamerError> {
        Ok(SourceModifierMapping {
            flags: Self::source_flags(&metadata.modifiers),
            visibility: self.source_visibility_for_owner(tree, metadata, Some(owner))?,
        })
    }

    fn source_symbol_spec(
        &mut self,
        tree: TreeId<Untyped>,
        metadata: &Modifiers,
        owner: SymbolId,
        kind: SymbolKind,
    ) -> Result<SymbolSpec, NamerError> {
        let mapped = self.map_source_modifiers(tree, metadata, owner)?;
        Ok(SymbolSpec {
            kind,
            flags: mapped.flags,
            visibility: mapped.visibility,
        })
    }

    fn flatten_package_name(&self, mut tree: TreeId<Untyped>) -> Result<Vec<String>, NamerError> {
        let mut segments = Vec::new();
        let mut seen = HashSet::new();
        loop {
            self.check()?;
            if !seen.insert(tree) {
                return Err(NamerError::MalformedAstShape {
                    tree_index: tree.index(),
                    expected: "acyclic qualified package name",
                });
            }
            match &self.arena.get(tree).kind {
                TreeKind::Ident(ident) => {
                    segments.push(self.store.names.resolve(ident.name.text()).to_owned());
                    segments.reverse();
                    return Ok(segments);
                }
                TreeKind::Select(Select {
                    qualifier, name, ..
                }) => {
                    segments.push(self.store.names.resolve(name.text()).to_owned());
                    tree = *qualifier;
                }
                _ => {
                    return Err(NamerError::MalformedAstShape {
                        tree_index: tree.index(),
                        expected: "Ident or qualified Select package name",
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use dotty_core::ast::{
        DefDef, Export, Ident, Literal, Modifier, Modifiers, PackageDef, Template, TypeDef,
        TypeTree, UntypedTemplateMetadata, ValDef, VisibilitySyntax,
    };
    use dotty_core::{
        AstArena, Packages, SemanticStore, SourceId, SourceSpan, Span, SymbolFlags, SymbolInfo,
        SymbolKind, SymbolOrigin, TextRange, Tree, TreeKind, TypeName, Untyped, Visibility,
    };

    use super::*;

    #[test]
    fn each_source_flag_modifier_maps_to_its_semantic_flag() {
        let cases = [
            (Modifier::Abstract, SymbolFlags::ABSTRACT),
            (Modifier::Final, SymbolFlags::FINAL),
            (Modifier::Sealed, SymbolFlags::SEALED),
            (Modifier::Case, SymbolFlags::CASE),
            (Modifier::Implicit, SymbolFlags::IMPLICIT),
            (Modifier::Given, SymbolFlags::GIVEN),
            (Modifier::Lazy, SymbolFlags::LAZY),
            (Modifier::Var, SymbolFlags::MUTABLE),
            (Modifier::Override, SymbolFlags::OVERRIDE),
            (Modifier::Inline, SymbolFlags::INLINE),
            (Modifier::Transparent, SymbolFlags::TRANSPARENT),
            (Modifier::Opaque, SymbolFlags::OPAQUE),
            (Modifier::Extension, SymbolFlags::EXTENSION),
            (Modifier::Erased, SymbolFlags::ERASED),
        ];

        for (modifier, expected) in cases {
            assert_eq!(Namer::source_flags(&[modifier]), expected, "{modifier:?}");
        }
    }

    #[test]
    fn source_flag_mapping_uses_order_independent_union_semantics() {
        let forward = [Modifier::Abstract, Modifier::Inline, Modifier::Extension];
        let reverse = [Modifier::Extension, Modifier::Inline, Modifier::Abstract];

        assert_eq!(Namer::source_flags(&forward), Namer::source_flags(&reverse));
        assert_eq!(
            Namer::source_flags(&forward),
            SymbolFlags::ABSTRACT | SymbolFlags::INLINE | SymbolFlags::EXTENSION
        );
    }

    #[test]
    fn source_enum_modifier_maps_to_enum_semantics() {
        assert_eq!(
            Namer::source_flags(&[Modifier::Enum]),
            SymbolFlags::ENUM | SymbolFlags::ABSTRACT | SymbolFlags::SEALED
        );
    }

    #[test]
    fn source_enum_case_modifier_maps_to_case_and_enum_flags() {
        assert_eq!(
            Namer::source_flags(&[Modifier::EnumCase]),
            SymbolFlags::CASE | SymbolFlags::ENUM
        );
    }

    #[test]
    fn parser_role_markers_do_not_become_semantic_flags() {
        let role_markers = [
            Modifier::Trait,
            Modifier::ParamAccessor,
            Modifier::Param,
            Modifier::PrivateLocal,
        ];

        for marker in role_markers {
            assert!(Namer::source_flags(&[marker]).is_empty(), "{marker:?}");
        }
    }

    fn ident(
        arena: &mut AstArena<Untyped>,
        store: &mut SemanticStore,
        text: &str,
    ) -> TreeId<Untyped> {
        let name = store.names.intern(text);
        arena.alloc(Tree {
            kind: TreeKind::Ident(Ident {
                name: *dotty_core::TermName::new(name).as_name(),
                backquoted: false,
            }),
            position: None,
            ty: (),
        })
    }

    fn backquoted_ident(
        arena: &mut AstArena<Untyped>,
        store: &mut SemanticStore,
        text: &str,
    ) -> TreeId<Untyped> {
        let name = store.names.intern(text);
        arena.alloc(Tree {
            kind: TreeKind::Ident(Ident {
                name: *dotty_core::TermName::new(name).as_name(),
                backquoted: true,
            }),
            position: None,
            ty: (),
        })
    }

    fn select(
        arena: &mut AstArena<Untyped>,
        qualifier: TreeId<Untyped>,
        store: &mut SemanticStore,
        text: &str,
    ) -> TreeId<Untyped> {
        let name = store.names.intern(text);
        arena.alloc(Tree {
            kind: TreeKind::Select(Select {
                qualifier,
                name: *dotty_core::TermName::new(name).as_name(),
                is_type_projection: false,
                backquoted: false,
            }),
            position: None,
            ty: (),
        })
    }

    fn package(
        arena: &mut AstArena<Untyped>,
        name: TreeId<Untyped>,
        stats: Vec<TreeId<Untyped>>,
    ) -> TreeId<Untyped> {
        arena.alloc(Tree {
            kind: TreeKind::PackageDef(PackageDef { name, stats }),
            position: None,
            ty: (),
        })
    }

    fn type_tree(arena: &mut AstArena<Untyped>) -> TreeId<Untyped> {
        arena.alloc(Tree {
            kind: TreeKind::TypeTree(TypeTree),
            position: None,
            ty: (),
        })
    }

    fn constructor(
        arena: &mut AstArena<Untyped>,
        store: &mut SemanticStore,
        type_params: Vec<TreeId<Untyped>>,
        value_param_clauses: Vec<Vec<TreeId<Untyped>>>,
        position: Option<SourceSpan>,
    ) -> TreeId<Untyped> {
        let tpt = type_tree(arena);
        let name = dotty_core::TermName::new(store.names.intern("<init>"));
        arena.alloc(Tree {
            kind: TreeKind::DefDef(DefDef {
                name,
                type_params,
                value_param_clauses,
                source_param_clause_order: None,
                tpt,
                rhs: None,
                metadata: Modifiers::default(),
            }),
            position,
            ty: (),
        })
    }

    fn method_definition(
        arena: &mut AstArena<Untyped>,
        store: &mut SemanticStore,
        name: &str,
        type_params: Vec<TreeId<Untyped>>,
        value_param_clauses: Vec<Vec<TreeId<Untyped>>>,
        position: Option<SourceSpan>,
    ) -> TreeId<Untyped> {
        let tpt = type_tree(arena);
        let name = dotty_core::TermName::new(store.names.intern(name));
        arena.alloc(Tree {
            kind: TreeKind::DefDef(DefDef {
                name,
                type_params,
                value_param_clauses,
                source_param_clause_order: None,
                tpt,
                rhs: None,
                metadata: Modifiers::default(),
            }),
            position,
            ty: (),
        })
    }

    #[allow(clippy::too_many_arguments)] // Test fixture exposes each AST component explicitly.
    fn class_definition_with_header(
        arena: &mut AstArena<Untyped>,
        store: &mut SemanticStore,
        name: &str,
        modifiers: Vec<Modifier>,
        body: Vec<TreeId<Untyped>>,
        position: Option<SourceSpan>,
        type_params: Vec<TreeId<Untyped>>,
        value_param_clauses: Vec<Vec<TreeId<Untyped>>>,
        constructor_position: Option<SourceSpan>,
    ) -> (TreeId<Untyped>, TreeId<Untyped>) {
        class_definition_with_visibility_header(
            arena,
            store,
            name,
            modifiers,
            None,
            body,
            position,
            type_params,
            value_param_clauses,
            constructor_position,
        )
    }

    fn class_definition_with_visibility(
        arena: &mut AstArena<Untyped>,
        store: &mut SemanticStore,
        name: &str,
        modifiers: Vec<Modifier>,
        visibility: Option<VisibilitySyntax>,
        body: Vec<TreeId<Untyped>>,
        position: Option<SourceSpan>,
    ) -> TreeId<Untyped> {
        class_definition_with_visibility_header(
            arena,
            store,
            name,
            modifiers,
            visibility,
            body,
            position,
            vec![],
            vec![],
            None,
        )
        .0
    }

    #[allow(clippy::too_many_arguments)] // Test fixture exposes each AST component explicitly.
    fn class_definition_with_visibility_header(
        arena: &mut AstArena<Untyped>,
        store: &mut SemanticStore,
        name: &str,
        modifiers: Vec<Modifier>,
        visibility: Option<VisibilitySyntax>,
        body: Vec<TreeId<Untyped>>,
        position: Option<SourceSpan>,
        type_params: Vec<TreeId<Untyped>>,
        value_param_clauses: Vec<Vec<TreeId<Untyped>>>,
        constructor_position: Option<SourceSpan>,
    ) -> (TreeId<Untyped>, TreeId<Untyped>) {
        let constructor = constructor(
            arena,
            store,
            type_params,
            value_param_clauses,
            constructor_position,
        );
        let template = arena.alloc(Tree {
            kind: TreeKind::Template(Template {
                constructor,
                parents: vec![],
                self_val: None,
                body,
                metadata: UntypedTemplateMetadata::default(),
            }),
            position: None,
            ty: (),
        });
        let name_id = store.names.intern(name);
        let definition = arena.alloc(Tree {
            kind: TreeKind::TypeDef(TypeDef {
                name: TypeName::new(name_id),
                rhs: template,
                metadata: Modifiers {
                    visibility,
                    modifiers,
                    ..Modifiers::default()
                },
                variance: None,
            }),
            position,
            ty: (),
        });
        (definition, constructor)
    }

    fn class_definition(
        arena: &mut AstArena<Untyped>,
        store: &mut SemanticStore,
        name: &str,
        modifiers: Vec<Modifier>,
        body: Vec<TreeId<Untyped>>,
        position: Option<SourceSpan>,
    ) -> TreeId<Untyped> {
        class_definition_with_header(
            arena,
            store,
            name,
            modifiers,
            body,
            position,
            vec![],
            vec![],
            None,
        )
        .0
    }

    fn module_definition(
        arena: &mut AstArena<Untyped>,
        store: &mut SemanticStore,
        name: &str,
        modifiers: Vec<Modifier>,
        visibility: Option<VisibilitySyntax>,
        body: Vec<TreeId<Untyped>>,
        position: Option<SourceSpan>,
    ) -> (TreeId<Untyped>, TreeId<Untyped>, TreeId<Untyped>) {
        let constructor = constructor(arena, store, vec![], vec![], None);
        let template = arena.alloc(Tree {
            kind: TreeKind::Template(Template {
                constructor,
                parents: vec![],
                self_val: None,
                body,
                metadata: UntypedTemplateMetadata::default(),
            }),
            position: None,
            ty: (),
        });
        let name_id = store.names.intern(name);
        let module = arena.alloc(Tree {
            kind: TreeKind::PhaseSpecific(UntypedNode::ModuleDef(dotty_core::ast::ModuleDef {
                name: dotty_core::TermName::new(name_id),
                template,
                metadata: Modifiers {
                    visibility,
                    modifiers,
                    ..Modifiers::default()
                },
            })),
            position,
            ty: (),
        });
        (module, template, constructor)
    }

    fn type_parameter(
        arena: &mut AstArena<Untyped>,
        store: &mut SemanticStore,
        name: &str,
        position: Option<SourceSpan>,
    ) -> TreeId<Untyped> {
        let rhs = type_tree(arena);
        let name = TypeName::new(store.names.intern(name));
        arena.alloc(Tree {
            kind: TreeKind::TypeDef(TypeDef {
                name,
                rhs,
                metadata: Modifiers {
                    modifiers: vec![Modifier::Param],
                    ..Modifiers::default()
                },
                variance: None,
            }),
            position,
            ty: (),
        })
    }

    fn value_parameter(
        arena: &mut AstArena<Untyped>,
        store: &mut SemanticStore,
        name: &str,
        modifiers: Vec<Modifier>,
        position: Option<SourceSpan>,
    ) -> TreeId<Untyped> {
        let tpt = type_tree(arena);
        let name = dotty_core::TermName::new(store.names.intern(name));
        arena.alloc(Tree {
            kind: TreeKind::ValDef(ValDef {
                name,
                tpt,
                rhs: None,
                metadata: Modifiers {
                    modifiers,
                    ..Modifiers::default()
                },
            }),
            position,
            ty: (),
        })
    }

    fn package_with_stat(
        arena: &mut AstArena<Untyped>,
        store: &mut SemanticStore,
        segment: &str,
        stats: Vec<TreeId<Untyped>>,
    ) -> TreeId<Untyped> {
        let name = ident(arena, store, segment);
        package(arena, name, stats)
    }

    fn type_symbol(
        store: &mut SemanticStore,
        scope: dotty_core::ScopeId,
        text: &str,
    ) -> Option<SymbolId> {
        let name = TypeName::new(store.names.intern(text));
        store.scopes.get(scope).lookup(name.as_name())
    }

    fn term_symbol(
        store: &mut SemanticStore,
        scope: dotty_core::ScopeId,
        text: &str,
    ) -> Option<SymbolId> {
        let name = dotty_core::TermName::new(store.names.intern(text));
        store.scopes.get(scope).lookup(name.as_name())
    }

    fn name_package(
        arena: &AstArena<Untyped>,
        root: TreeId<Untyped>,
        source: u32,
        store: &mut SemanticStore,
        packages: &mut Packages,
    ) -> Result<SourceSemanticIndex, NamerError> {
        name_compilation_unit(
            arena,
            root,
            SourceId::from_index(source),
            "Example.scala",
            store,
            packages,
        )
    }

    fn type_ident(
        arena: &mut AstArena<Untyped>,
        store: &mut SemanticStore,
        text: &str,
    ) -> TreeId<Untyped> {
        let name = TypeName::new(store.names.intern(text));
        arena.alloc(Tree {
            kind: TreeKind::Ident(Ident {
                name: *name.as_name(),
                backquoted: false,
            }),
            position: None,
            ty: (),
        })
    }

    fn type_tree_name(
        arena: &AstArena<Untyped>,
        store: &SemanticStore,
        tree: TreeId<Untyped>,
        follow_args: bool,
    ) -> Result<String, UnsupportedGivenNameTree> {
        extract_given_type_name(arena, &store.names, tree, follow_args)
    }

    #[test]
    fn given_type_name_extractor_uses_type_identifiers_without_suffixes() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let tree = type_ident(&mut arena, &mut store, "Config");

        assert_eq!(
            type_tree_name(&arena, &store, tree, true).unwrap(),
            "Config"
        );
    }

    #[test]
    fn given_type_name_extractor_marks_term_identifiers_as_types() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let tree = ident(&mut arena, &mut store, "Config");

        assert_eq!(
            type_tree_name(&arena, &store, tree, true).unwrap(),
            "Config_type"
        );
    }

    #[test]
    fn given_type_name_extractor_uses_the_selected_name() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let qualifier = type_ident(&mut arena, &mut store, "config");
        let selected = TypeName::new(store.names.intern("Config"));
        let tree = arena.alloc(Tree {
            kind: TreeKind::Select(Select {
                qualifier,
                name: *selected.as_name(),
                is_type_projection: false,
                backquoted: false,
            }),
            position: None,
            ty: (),
        });

        assert_eq!(
            type_tree_name(&arena, &store, tree, true).unwrap(),
            "Config"
        );
    }

    #[test]
    fn given_type_name_extractor_skips_constructor_selection_names() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let qualifier = type_ident(&mut arena, &mut store, "Config");
        let constructor = dotty_core::TermName::new(store.names.intern("<init>"));
        let tree = arena.alloc(Tree {
            kind: TreeKind::Select(Select {
                qualifier,
                name: *constructor.as_name(),
                is_type_projection: false,
                backquoted: false,
            }),
            position: None,
            ty: (),
        });

        assert_eq!(
            type_tree_name(&arena, &store, tree, true).unwrap(),
            "Config"
        );
    }

    #[test]
    fn given_type_name_extractor_handles_deeply_applied_types() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let mut tree = type_ident(&mut arena, &mut store, "F");
        let argument = type_ident(&mut arena, &mut store, "A");
        for _ in 0..16384 {
            tree = arena.alloc(Tree {
                kind: TreeKind::AppliedTypeTree(dotty_core::ast::AppliedTypeTree {
                    tpt: tree,
                    args: vec![argument],
                }),
                position: None,
                ty: (),
            });
        }

        assert_eq!(
            type_tree_name(&arena, &store, tree, true).unwrap(),
            format!("F{}", "_A".repeat(16384))
        );
        assert_eq!(type_tree_name(&arena, &store, tree, false).unwrap(), "F");
    }

    #[test]
    fn given_type_name_extractor_does_not_expand_nested_argument_parameters() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let outer = type_ident(&mut arena, &mut store, "F");
        let inner = type_ident(&mut arena, &mut store, "G");
        let argument = type_tree(&mut arena);
        let nested = arena.alloc(Tree {
            kind: TreeKind::AppliedTypeTree(dotty_core::ast::AppliedTypeTree {
                tpt: inner,
                args: vec![argument],
            }),
            position: None,
            ty: (),
        });
        let tree = arena.alloc(Tree {
            kind: TreeKind::AppliedTypeTree(dotty_core::ast::AppliedTypeTree {
                tpt: outer,
                args: vec![nested, nested],
            }),
            position: None,
            ty: (),
        });
        assert_eq!(type_tree_name(&arena, &store, tree, true).unwrap(), "F_G_G");
        assert_eq!(type_tree_name(&arena, &store, tree, false).unwrap(), "F");
    }

    #[test]
    fn given_type_name_extractor_rejects_empty_components_after_a_prefix() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let constructor = type_ident(&mut arena, &mut store, "F");
        let argument = type_ident(&mut arena, &mut store, "");
        let tree = arena.alloc(Tree {
            kind: TreeKind::AppliedTypeTree(dotty_core::ast::AppliedTypeTree {
                tpt: constructor,
                args: vec![argument],
            }),
            position: None,
            ty: (),
        });
        assert_eq!(
            type_tree_name(&arena, &store, tree, true).unwrap_err(),
            UnsupportedGivenNameTree {
                tree: argument,
                kind: "Ident"
            }
        );
    }

    #[test]
    fn given_type_name_extractor_includes_applied_type_arguments() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let constructor = type_ident(&mut arena, &mut store, "F");
        let first = type_ident(&mut arena, &mut store, "A");
        let second = type_ident(&mut arena, &mut store, "B");
        let tree = arena.alloc(Tree {
            kind: TreeKind::AppliedTypeTree(dotty_core::ast::AppliedTypeTree {
                tpt: constructor,
                args: vec![first, second],
            }),
            position: None,
            ty: (),
        });

        assert_eq!(type_tree_name(&arena, &store, tree, true).unwrap(), "F_A_B");
    }

    #[test]
    fn given_type_name_extractor_joins_tuple_elements_in_source_order() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let first = type_ident(&mut arena, &mut store, "A");
        let second = type_ident(&mut arena, &mut store, "B");
        let tree = arena.alloc(Tree {
            kind: TreeKind::PhaseSpecific(UntypedNode::Tuple(dotty_core::ast::Tuple {
                elements: vec![first, second],
            })),
            position: None,
            ty: (),
        });

        assert_eq!(type_tree_name(&arena, &store, tree, true).unwrap(), "A_B");
    }

    #[test]
    fn given_type_name_extractor_formats_function_types() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let parameter = type_ident(&mut arena, &mut store, "A");
        let result = type_ident(&mut arena, &mut store, "B");
        let tree = arena.alloc(Tree {
            kind: TreeKind::PhaseSpecific(UntypedNode::Function(dotty_core::ast::Function {
                params: vec![parameter],
                body: result,
            })),
            position: None,
            ty: (),
        });

        assert_eq!(
            type_tree_name(&arena, &store, tree, true).unwrap(),
            "A_to_B"
        );
    }

    #[test]
    fn given_type_name_extractor_formats_function_types_with_modifiers() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let parameter = type_ident(&mut arena, &mut store, "A");
        let result = type_ident(&mut arena, &mut store, "B");
        let tree = arena.alloc(Tree {
            kind: TreeKind::PhaseSpecific(UntypedNode::FunctionWithMods(
                dotty_core::ast::FunctionWithMods {
                    params: vec![parameter],
                    result,
                    modifiers: Modifiers::default(),
                    erased_params: vec![false],
                },
            )),
            position: None,
            ty: (),
        });

        assert_eq!(
            type_tree_name(&arena, &store, tree, true).unwrap(),
            "A_to_B"
        );
    }

    #[test]
    fn given_type_name_extractor_centers_infix_names_on_the_operator() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let left = type_ident(&mut arena, &mut store, "A");
        let right = type_ident(&mut arena, &mut store, "B");
        let operator = dotty_core::Name::new(store.names.intern("op"), dotty_core::Namespace::Term);
        let tree = arena.alloc(Tree {
            kind: TreeKind::PhaseSpecific(UntypedNode::InfixOp(dotty_core::ast::InfixOp {
                left,
                op: operator,
                right,
            })),
            position: None,
            ty: (),
        });

        assert_eq!(
            type_tree_name(&arena, &store, tree, true).unwrap(),
            "op_A_B"
        );
    }

    #[test]
    fn given_type_name_extractor_follows_lambda_type_bodies() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let body = type_ident(&mut arena, &mut store, "Result");
        let tree = arena.alloc(Tree {
            kind: TreeKind::LambdaTypeTree(dotty_core::ast::LambdaTypeTree {
                type_params: vec![],
                body,
            }),
            position: None,
            ty: (),
        });

        assert_eq!(
            type_tree_name(&arena, &store, tree, true).unwrap(),
            "Result"
        );
    }

    #[test]
    fn given_type_name_extractor_includes_context_bound_parameter_names() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let constructor = type_ident(&mut arena, &mut store, "Show");
        let bound = arena.alloc(Tree {
            kind: TreeKind::PhaseSpecific(UntypedNode::ContextBoundTypeTree(
                dotty_core::ast::ContextBoundTypeTree {
                    bound: constructor,
                    parameter: TypeName::new(store.names.intern("A")),
                    name: None,
                },
            )),
            position: None,
            ty: (),
        });

        assert_eq!(
            type_tree_name(&arena, &store, bound, true).unwrap(),
            "Show_A"
        );
    }

    #[test]
    fn given_type_name_extractor_strips_parenthesized_wrappers() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let inner = type_ident(&mut arena, &mut store, "Config");
        let tree = arena.alloc(Tree {
            kind: TreeKind::PhaseSpecific(UntypedNode::Parens(dotty_core::ast::Parens { inner })),
            position: None,
            ty: (),
        });

        assert_eq!(
            type_tree_name(&arena, &store, tree, true).unwrap(),
            "Config"
        );
    }

    #[test]
    fn given_type_name_extractor_rejects_an_empty_tuple_with_its_tree_kind() {
        let store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let tree = arena.alloc(Tree {
            kind: TreeKind::PhaseSpecific(UntypedNode::Tuple(dotty_core::ast::Tuple {
                elements: vec![],
            })),
            position: None,
            ty: (),
        });

        assert_eq!(
            type_tree_name(&arena, &store, tree, true).unwrap_err(),
            UnsupportedGivenNameTree {
                tree,
                kind: "Tuple",
            }
        );
    }

    #[test]
    fn given_type_name_extractor_reports_the_exact_unsupported_tree_kind() {
        let store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let tree = arena.alloc(Tree {
            kind: TreeKind::This(dotty_core::ast::This { qual: None }),
            position: None,
            ty: (),
        });

        assert_eq!(
            type_tree_name(&arena, &store, tree, true).unwrap_err(),
            UnsupportedGivenNameTree { tree, kind: "This" }
        );
    }

    #[test]
    fn unsupported_anonymous_given_type_reports_exact_tree_and_rolls_back() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let source = SourceId::from_index(113);
        let position = Some(SourceSpan::new(
            source,
            Span::without_point(TextRange::new(0, 18).unwrap()),
        ));
        let tpt = type_tree(&mut arena);
        let given = arena.alloc(Tree {
            kind: TreeKind::ValDef(ValDef {
                name: dotty_core::TermName::new(store.names.intern("")),
                tpt,
                rhs: None,
                metadata: Modifiers {
                    modifiers: vec![Modifier::Given],
                    ..Modifiers::default()
                },
            }),
            position,
            ty: (),
        });
        let root = package_with_stat(&mut arena, &mut store, "unsupported", vec![given]);
        let mut packages = Packages::new();

        assert_eq!(
            name_package(&arena, root, 113, &mut store, &mut packages).unwrap_err(),
            NamerError::UnsupportedGivenNameShape {
                tree_index: given.index(),
                position,
                unsupported_tree_index: tpt.index(),
                unsupported_kind: "TypeTree",
            }
        );
        assert!(packages.get(&["unsupported"]).is_none());
    }

    #[test]
    fn anonymous_structural_given_without_parents_has_a_dedicated_error() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let (given, _, _) = module_definition(
            &mut arena,
            &mut store,
            "",
            vec![Modifier::Given],
            None,
            vec![],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "unsupported", vec![given]);
        let mut packages = Packages::new();

        assert_eq!(
            name_package(&arena, root, 114, &mut store, &mut packages).unwrap_err(),
            NamerError::AnonymousGivenWithoutParents {
                tree_index: given.index(),
                position: None,
            }
        );
        assert!(packages.get(&["unsupported"]).is_none());
    }

    #[test]
    fn empty_non_given_recovery_names_are_not_invented() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let tpt = type_ident(&mut arena, &mut store, "Config");
        let recovery_tree = arena.alloc(Tree {
            kind: TreeKind::ValDef(ValDef {
                name: dotty_core::TermName::new(store.names.intern("")),
                tpt,
                rhs: None,
                metadata: Modifiers::default(),
            }),
            position: None,
            ty: (),
        });
        let root = package_with_stat(&mut arena, &mut store, "recovery", vec![recovery_tree]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 116, &mut store, &mut packages).unwrap();
        let symbol = index
            .symbol_at(SourceId::from_index(116), recovery_tree)
            .unwrap();

        assert_eq!(
            store.names.resolve(store.symbols.get(symbol).name.text()),
            ""
        );
    }

    fn entered_class_flags(modifiers: Vec<Modifier>) -> SymbolFlags {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let value_param_clauses = if modifiers.contains(&Modifier::Case) {
            vec![vec![]]
        } else {
            vec![]
        };
        let class = class_definition_with_header(
            &mut arena,
            &mut store,
            "Flagged",
            modifiers,
            vec![],
            None,
            vec![],
            value_param_clauses,
            None,
        )
        .0;
        let root = package_with_stat(&mut arena, &mut store, "flags", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 23, &mut store, &mut packages).unwrap();
        let owner = packages.get(&["flags"]).unwrap();
        let lookup_scope = type_symbol(&mut store, owner.scope, "Example$package$")
            .and_then(|wrapper| index.scope_of(wrapper))
            .unwrap_or(owner.scope);
        let symbol = type_symbol(&mut store, lookup_scope, "Flagged").unwrap();
        store.symbols.get(symbol).flags
    }

    #[test]
    fn non_package_compilation_unit_root_is_rejected() {
        let mut arena = AstArena::<Untyped>::new();
        let root = arena.alloc(Tree {
            kind: TreeKind::Literal(Literal {
                value: dotty_core::Constant::Unit,
            }),
            position: None,
            ty: (),
        });

        assert_eq!(
            name_compilation_unit(
                &arena,
                root,
                SourceId::from_index(1),
                "Bad.scala",
                &mut SemanticStore::new(),
                &mut Packages::new(),
            )
            .unwrap_err(),
            NamerError::RootIsNotPackage { tree_index: 0 }
        );
    }

    #[test]
    fn synthetic_empty_package_uses_root_and_never_creates_an_empty_segment() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let sentinel = ident(&mut arena, &mut store, "<empty>");
        let root = package(&mut arena, sentinel, vec![]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 1, &mut store, &mut packages).unwrap();
        let root_package = packages.get::<&str>(&[]).unwrap();

        assert_eq!(
            index.symbol_at(SourceId::from_index(1), root),
            Some(root_package.symbol)
        );
        assert_eq!(
            index.scope_of(root_package.symbol),
            Some(root_package.scope)
        );
        assert!(packages.get(&["<empty>"]).is_none());
        assert_eq!(
            store.symbols.get(root_package.symbol).origin,
            SymbolOrigin::Source(SourceId::from_index(1))
        );
    }

    #[test]
    fn quoted_empty_package_name_is_a_real_package_segment() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let quoted_name = backquoted_ident(&mut arena, &mut store, "<empty>");
        let root = package(&mut arena, quoted_name, vec![]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 18, &mut store, &mut packages).unwrap();
        let named_package = packages.get(&["<empty>"]).unwrap();

        assert_ne!(named_package, packages.get::<&str>(&[]).unwrap());
        assert_eq!(
            index.symbol_at(SourceId::from_index(18), root),
            Some(named_package.symbol)
        );
        assert_eq!(
            store
                .names
                .resolve(store.symbols.get(named_package.symbol).name.text()),
            "<empty>"
        );
    }

    #[test]
    fn deeply_nested_class_headers_preserve_the_owner_chain() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let mut classes = Vec::new();
        let mut body = Vec::new();
        for _ in 0..2048 {
            let class = class_definition(&mut arena, &mut store, "Nested", vec![], body, None);
            classes.push(class);
            body = vec![class];
        }
        let name = ident(&mut arena, &mut store, "deep");
        let root = package(&mut arena, name, body);
        let mut packages = Packages::new();
        let source = SourceId::from_index(81);

        let index = name_package(&arena, root, 81, &mut store, &mut packages).unwrap();
        let mut owner = index.symbol_at(source, root).unwrap();
        for tree in classes.into_iter().rev() {
            let class = index.symbol_at(source, tree).unwrap();
            assert_eq!(store.symbols.get(class).owner, Some(owner));
            assert_eq!(
                store.scopes.get(index.scope_of(class).unwrap()).owner,
                Some(class)
            );
            owner = class;
        }
    }

    #[test]
    fn deeply_qualified_malformed_package_name_is_rejected_atomically() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let invalid = type_tree(&mut arena);
        let mut name = invalid;
        for _ in 0..16384 {
            name = select(&mut arena, name, &mut store, "segment");
        }
        let root = package(&mut arena, name, vec![]);
        let mut packages = Packages::new();
        let checkpoint = store.checkpoint();
        let mark = packages.mark();

        assert_eq!(
            name_package(&arena, root, 82, &mut store, &mut packages).unwrap_err(),
            NamerError::MalformedAstShape {
                tree_index: invalid.index(),
                expected: "Ident or qualified Select package name",
            }
        );
        assert_eq!(store.checkpoint(), checkpoint);
        assert_eq!(packages.mark(), mark);
    }

    #[test]
    fn cyclic_package_name_rolls_back_and_can_be_retried_after_repair() {
        let mut store = SemanticStore::new();
        let mut packages = Packages::new();
        let mut arena = AstArena::<Untyped>::new();
        let name = ident(&mut arena, &mut store, "existing");
        let original = package(&mut arena, name, vec![]);
        name_package(&arena, original, 83, &mut store, &mut packages).unwrap();
        let existing = packages.get(&["existing"]).unwrap();
        let qualified = select(&mut arena, name, &mut store, "child");
        let TreeKind::Select(selection) = &mut arena.get_mut(qualified).kind else {
            unreachable!()
        };
        selection.qualifier = qualified;
        let root = package(&mut arena, qualified, vec![]);
        let checkpoint = store.checkpoint();
        let mark = packages.mark();

        assert_eq!(
            name_package(&arena, root, 84, &mut store, &mut packages).unwrap_err(),
            NamerError::MalformedAstShape {
                tree_index: qualified.index(),
                expected: "acyclic qualified package name",
            }
        );
        assert_eq!(store.checkpoint(), checkpoint);
        assert_eq!(packages.mark(), mark);
        assert_eq!(packages.get(&["existing"]), Some(existing));
        assert_eq!(
            store.scopes.get(existing.scope).entered_symbols().count(),
            0
        );

        let TreeKind::Select(selection) = &mut arena.get_mut(qualified).kind else {
            unreachable!()
        };
        selection.qualifier = name;
        let index = name_package(&arena, root, 84, &mut store, &mut packages).unwrap();
        let child = packages.get(&["existing", "child"]).unwrap();
        assert_eq!(store.symbols.get(child.symbol).owner, Some(existing.symbol));
        assert_eq!(
            index.symbol_at(SourceId::from_index(84), root),
            Some(child.symbol)
        );
    }

    #[test]
    fn qualified_package_name_enters_each_segment_and_maps_the_leaf() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let foo = ident(&mut arena, &mut store, "foo");
        let bar = select(&mut arena, foo, &mut store, "bar");
        let baz = select(&mut arena, bar, &mut store, "baz");
        let root = package(&mut arena, baz, vec![]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 2, &mut store, &mut packages).unwrap();
        let leaf = packages.get(&["foo", "bar", "baz"]).unwrap();

        assert_eq!(
            index.symbol_at(SourceId::from_index(2), root),
            Some(leaf.symbol)
        );
        assert_eq!(index.scope_of(leaf.symbol), Some(leaf.scope));
        assert!(packages.get(&["foo"]).is_some());
        assert!(packages.get(&["foo", "bar"]).is_some());
    }

    #[test]
    fn nested_package_clauses_are_relative_to_the_enclosing_package() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let foo_name = ident(&mut arena, &mut store, "foo");
        let bar_name = ident(&mut arena, &mut store, "bar");
        let nested = package(&mut arena, bar_name, vec![]);
        let root = package(&mut arena, foo_name, vec![nested]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 3, &mut store, &mut packages).unwrap();
        let foo = packages.get(&["foo"]).unwrap();
        let foo_bar = packages.get(&["foo", "bar"]).unwrap();

        assert_eq!(
            index.symbol_at(SourceId::from_index(3), root),
            Some(foo.symbol)
        );
        assert_eq!(
            index.symbol_at(SourceId::from_index(3), nested),
            Some(foo_bar.symbol)
        );
        assert_eq!(store.symbols.owner(foo_bar.symbol), Some(foo.symbol));
    }

    #[test]
    fn separate_source_units_reuse_the_same_package_symbol_and_scope() {
        let mut store = SemanticStore::new();
        let mut packages = Packages::new();

        let mut first_arena = AstArena::<Untyped>::new();
        let first_name = ident(&mut first_arena, &mut store, "shared");
        let first_root = package(&mut first_arena, first_name, vec![]);
        let first = name_package(&first_arena, first_root, 4, &mut store, &mut packages).unwrap();

        let mut second_arena = AstArena::<Untyped>::new();
        let second_name = ident(&mut second_arena, &mut store, "shared");
        let second_root = package(&mut second_arena, second_name, vec![]);
        let second =
            name_package(&second_arena, second_root, 5, &mut store, &mut packages).unwrap();
        let package = packages.get(&["shared"]).unwrap();

        assert_eq!(
            first.symbol_at(SourceId::from_index(4), first_root),
            Some(package.symbol)
        );
        assert_eq!(
            second.symbol_at(SourceId::from_index(5), second_root),
            Some(package.symbol)
        );
        assert_eq!(first.scope_of(package.symbol), Some(package.scope));
        assert_eq!(second.scope_of(package.symbol), Some(package.scope));
    }

    #[test]
    fn repeated_package_path_in_one_source_reuses_the_registered_scope() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let outer_name = ident(&mut arena, &mut store, "outer");
        let first_inner_name = ident(&mut arena, &mut store, "inner");
        let second_inner_name = ident(&mut arena, &mut store, "inner");
        let first_inner = package(&mut arena, first_inner_name, vec![]);
        let second_inner = package(&mut arena, second_inner_name, vec![]);
        let root = package(&mut arena, outer_name, vec![first_inner, second_inner]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 10, &mut store, &mut packages).unwrap();
        let inner = packages.get(&["outer", "inner"]).unwrap();

        assert_eq!(
            index.symbol_at(SourceId::from_index(10), first_inner),
            Some(inner.symbol)
        );
        assert_eq!(
            index.symbol_at(SourceId::from_index(10), second_inner),
            Some(inner.symbol)
        );
        assert_eq!(index.scope_of(inner.symbol), Some(inner.scope));
    }

    #[test]
    fn package_created_by_another_adapter_keeps_its_existing_origin() {
        let mut store = SemanticStore::new();
        let mut packages = Packages::new();
        let prior_origin = SymbolOrigin::Builtin;
        packages.enter(&mut store, prior_origin, &["existing"]);

        let mut arena = AstArena::<Untyped>::new();
        let name = ident(&mut arena, &mut store, "existing");
        let root = package(&mut arena, name, vec![]);
        let _index = name_package(&arena, root, 6, &mut store, &mut packages).unwrap();
        let package = packages.get(&["existing"]).unwrap();

        assert_eq!(store.symbols.get(package.symbol).origin, prior_origin);
    }

    #[test]
    fn class_in_a_named_package_is_entered_in_the_package_scope() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let class = class_definition(&mut arena, &mut store, "C", vec![], vec![], None);
        let root = package_with_stat(&mut arena, &mut store, "foo", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 11, &mut store, &mut packages).unwrap();
        let owner = packages.get(&["foo"]).unwrap();
        let symbol = type_symbol(&mut store, owner.scope, "C").unwrap();

        assert_eq!(store.symbols.get(symbol).kind, SymbolKind::Class);
        assert_eq!(store.symbols.get(symbol).owner, Some(owner.symbol));
        assert_eq!(
            index.symbol_at(SourceId::from_index(11), class),
            Some(symbol)
        );
    }

    #[test]
    fn private_class_visibility_is_preserved() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let class = class_definition_with_visibility(
            &mut arena,
            &mut store,
            "PrivateClass",
            vec![],
            Some(VisibilitySyntax::Private { qualifier: None }),
            vec![],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "visibility", vec![class]);
        let mut packages = Packages::new();

        name_package(&arena, root, 19, &mut store, &mut packages).unwrap();
        let owner = packages.get(&["visibility"]).unwrap();
        let symbol = type_symbol(&mut store, owner.scope, "PrivateClass").unwrap();

        assert_eq!(
            store.symbols.get(symbol).visibility,
            Visibility::PrivateWithin(owner.symbol)
        );
    }

    #[test]
    fn private_this_class_visibility_is_private_without_a_this_symbol() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let this_name = *dotty_core::TermName::new(store.names.intern("this")).as_name();
        let class = class_definition_with_visibility(
            &mut arena,
            &mut store,
            "ThisPrivateClass",
            vec![],
            Some(VisibilitySyntax::Private {
                qualifier: Some(this_name),
            }),
            vec![],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "visibility", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 75, &mut store, &mut packages).unwrap();
        let package = packages.get(&["visibility"]).unwrap();
        let class_symbol = index.symbol_at(SourceId::from_index(75), class).unwrap();

        assert_eq!(
            store.symbols.get(class_symbol).visibility,
            Visibility::Private
        );
        assert_eq!(
            term_symbol(&mut store, package.scope, "this"),
            None,
            "the special qualifier is not resolved as a scope member"
        );
    }

    #[test]
    fn protected_class_visibility_is_preserved() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let class = class_definition_with_visibility(
            &mut arena,
            &mut store,
            "ProtectedClass",
            vec![],
            Some(VisibilitySyntax::Protected { qualifier: None }),
            vec![],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "visibility", vec![class]);
        let mut packages = Packages::new();

        name_package(&arena, root, 20, &mut store, &mut packages).unwrap();
        let owner = packages.get(&["visibility"]).unwrap();
        let symbol = type_symbol(&mut store, owner.scope, "ProtectedClass").unwrap();

        assert_eq!(store.symbols.get(symbol).visibility, Visibility::Protected);
    }

    #[test]
    fn protected_this_class_visibility_remains_protected() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let this_name = *dotty_core::TermName::new(store.names.intern("this")).as_name();
        let class = class_definition_with_visibility(
            &mut arena,
            &mut store,
            "ThisProtectedClass",
            vec![],
            Some(VisibilitySyntax::Protected {
                qualifier: Some(this_name),
            }),
            vec![],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "visibility", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 84, &mut store, &mut packages).unwrap();
        let symbol = index.symbol_at(SourceId::from_index(84), class).unwrap();

        assert_eq!(store.symbols.get(symbol).visibility, Visibility::Protected);
    }

    #[test]
    fn non_enclosing_qualified_class_visibility_is_rejected() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let source = SourceId::from_index(21);
        let position = Some(SourceSpan::new(
            source,
            Span::without_point(TextRange::new(8, 23).unwrap()),
        ));
        let qualifier_id = store.names.intern("outer");
        let qualifier = *dotty_core::TermName::new(qualifier_id).as_name();
        let class = class_definition_with_visibility(
            &mut arena,
            &mut store,
            "QualifiedPrivate",
            vec![],
            Some(VisibilitySyntax::Private {
                qualifier: Some(qualifier),
            }),
            vec![],
            position,
        );
        let root = package_with_stat(&mut arena, &mut store, "visibility", vec![class]);
        let mut packages = Packages::new();

        assert_eq!(
            name_package(&arena, root, 21, &mut store, &mut packages).unwrap_err(),
            NamerError::InvalidVisibilityQualifier {
                tree_index: class.index(),
                position,
                qualifier,
                protected: false,
            }
        );
        assert!(packages.get(&["visibility"]).is_none());
    }

    #[test]
    fn non_enclosing_qualified_protected_visibility_is_rejected() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let qualifier = *dotty_core::TermName::new(store.names.intern("Owner")).as_name();
        let class = class_definition_with_visibility(
            &mut arena,
            &mut store,
            "QualifiedProtected",
            vec![],
            Some(VisibilitySyntax::Protected {
                qualifier: Some(qualifier),
            }),
            vec![],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "visibility", vec![class]);
        let mut packages = Packages::new();

        assert_eq!(
            name_package(&arena, root, 76, &mut store, &mut packages).unwrap_err(),
            NamerError::InvalidVisibilityQualifier {
                tree_index: class.index(),
                position: None,
                qualifier,
                protected: true,
            }
        );
    }

    #[test]
    fn private_qualified_visibility_resolves_the_enclosing_class() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let qualifier = *TypeName::new(store.names.intern("Outer")).as_name();
        let member = class_definition_with_visibility(
            &mut arena,
            &mut store,
            "Member",
            vec![],
            Some(VisibilitySyntax::Private {
                qualifier: Some(qualifier),
            }),
            vec![],
            None,
        );
        let outer = class_definition(&mut arena, &mut store, "Outer", vec![], vec![member], None);
        let root = package_with_stat(&mut arena, &mut store, "visibility", vec![outer]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 77, &mut store, &mut packages).unwrap();
        let source = SourceId::from_index(77);
        let outer_symbol = index.symbol_at(source, outer).unwrap();
        let member_symbol = index.symbol_at(source, member).unwrap();

        assert_eq!(
            store.symbols.get(member_symbol).visibility,
            Visibility::PrivateWithin(outer_symbol)
        );
    }

    #[test]
    fn private_qualified_visibility_walks_two_owners_outward() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let qualifier = *TypeName::new(store.names.intern("Outer")).as_name();
        let member = class_definition_with_visibility(
            &mut arena,
            &mut store,
            "Member",
            vec![],
            Some(VisibilitySyntax::Private {
                qualifier: Some(qualifier),
            }),
            vec![],
            None,
        );
        let middle = class_definition(&mut arena, &mut store, "Middle", vec![], vec![member], None);
        let outer = class_definition(&mut arena, &mut store, "Outer", vec![], vec![middle], None);
        let root = package_with_stat(&mut arena, &mut store, "visibility", vec![outer]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 78, &mut store, &mut packages).unwrap();
        let source = SourceId::from_index(78);
        let outer_symbol = index.symbol_at(source, outer).unwrap();
        let member_symbol = index.symbol_at(source, member).unwrap();

        assert_eq!(
            store.symbols.get(member_symbol).visibility,
            Visibility::PrivateWithin(outer_symbol)
        );
    }

    #[test]
    fn protected_qualified_visibility_resolves_the_enclosing_class() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let qualifier = *TypeName::new(store.names.intern("Outer")).as_name();
        let member = class_definition_with_visibility(
            &mut arena,
            &mut store,
            "Member",
            vec![],
            Some(VisibilitySyntax::Protected {
                qualifier: Some(qualifier),
            }),
            vec![],
            None,
        );
        let outer = class_definition(&mut arena, &mut store, "Outer", vec![], vec![member], None);
        let root = package_with_stat(&mut arena, &mut store, "visibility", vec![outer]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 79, &mut store, &mut packages).unwrap();
        let source = SourceId::from_index(79);
        let outer_symbol = index.symbol_at(source, outer).unwrap();
        let member_symbol = index.symbol_at(source, member).unwrap();

        assert_eq!(
            store.symbols.get(member_symbol).visibility,
            Visibility::ProtectedWithin(outer_symbol)
        );
    }

    #[test]
    fn qualified_visibility_selects_the_nearest_same_named_owner() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let qualifier = *TypeName::new(store.names.intern("Repeat")).as_name();
        let member = class_definition_with_visibility(
            &mut arena,
            &mut store,
            "Member",
            vec![],
            Some(VisibilitySyntax::Private {
                qualifier: Some(qualifier),
            }),
            vec![],
            None,
        );
        let inner = class_definition(&mut arena, &mut store, "Repeat", vec![], vec![member], None);
        let outer = class_definition(&mut arena, &mut store, "Repeat", vec![], vec![inner], None);
        let root = package_with_stat(&mut arena, &mut store, "visibility", vec![outer]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 80, &mut store, &mut packages).unwrap();
        let source = SourceId::from_index(80);
        let inner_symbol = index.symbol_at(source, inner).unwrap();
        let member_symbol = index.symbol_at(source, member).unwrap();

        assert_eq!(
            store.symbols.get(member_symbol).visibility,
            Visibility::PrivateWithin(inner_symbol)
        );
    }

    #[test]
    fn qualified_visibility_does_not_resolve_a_sibling_class() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let qualifier = *TypeName::new(store.names.intern("Sibling")).as_name();
        let member = class_definition_with_visibility(
            &mut arena,
            &mut store,
            "Member",
            vec![],
            Some(VisibilitySyntax::Private {
                qualifier: Some(qualifier),
            }),
            vec![],
            None,
        );
        let outer = class_definition(&mut arena, &mut store, "Outer", vec![], vec![member], None);
        let sibling = class_definition(&mut arena, &mut store, "Sibling", vec![], vec![], None);
        let root = package_with_stat(&mut arena, &mut store, "visibility", vec![outer, sibling]);
        let mut packages = Packages::new();

        assert_eq!(
            name_package(&arena, root, 81, &mut store, &mut packages).unwrap_err(),
            NamerError::InvalidVisibilityQualifier {
                tree_index: member.index(),
                position: None,
                qualifier,
                protected: false,
            }
        );
    }

    #[test]
    fn qualified_visibility_maps_object_name_to_module_class_boundary() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let qualifier = *TypeName::new(store.names.intern("Obj")).as_name();
        let member = class_definition_with_visibility(
            &mut arena,
            &mut store,
            "Member",
            vec![],
            Some(VisibilitySyntax::Private {
                qualifier: Some(qualifier),
            }),
            vec![],
            None,
        );
        let (object, _, _) = module_definition(
            &mut arena,
            &mut store,
            "Obj",
            vec![],
            None,
            vec![member],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "visibility", vec![object]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 82, &mut store, &mut packages).unwrap();
        let source = SourceId::from_index(82);
        let package = packages.get(&["visibility"]).unwrap();
        let module_class = type_symbol(&mut store, package.scope, "Obj$").unwrap();
        let member_symbol = index.symbol_at(source, member).unwrap();

        assert_eq!(
            store.symbols.get(module_class).kind,
            SymbolKind::ModuleClass
        );
        assert_eq!(
            store.symbols.get(member_symbol).visibility,
            Visibility::PrivateWithin(module_class)
        );
    }

    #[test]
    fn qualified_visibility_rejects_the_synthetic_source_package_wrapper() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let qualifier = *TypeName::new(store.names.intern("Example$package")).as_name();
        let member = class_definition_with_visibility(
            &mut arena,
            &mut store,
            "Member",
            vec![],
            Some(VisibilitySyntax::Private {
                qualifier: Some(qualifier),
            }),
            vec![],
            None,
        );
        let (given, _, _) = module_definition(
            &mut arena,
            &mut store,
            "exampleGiven",
            vec![Modifier::Given],
            None,
            vec![member],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "visibility", vec![given]);
        let mut packages = Packages::new();

        assert_eq!(
            name_package(&arena, root, 86, &mut store, &mut packages).unwrap_err(),
            NamerError::InvalidVisibilityQualifier {
                tree_index: member.index(),
                position: None,
                qualifier,
                protected: false,
            }
        );
    }

    #[test]
    fn qualified_visibility_resolves_an_enclosing_package_segment() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let qualifier = *TypeName::new(store.names.intern("example")).as_name();
        let member = class_definition_with_visibility(
            &mut arena,
            &mut store,
            "Member",
            vec![],
            Some(VisibilitySyntax::Private {
                qualifier: Some(qualifier),
            }),
            vec![],
            None,
        );
        let nested_name = ident(&mut arena, &mut store, "example");
        let nested_package = package(&mut arena, nested_name, vec![member]);
        let root = package_with_stat(&mut arena, &mut store, "com", vec![nested_package]);
        let mut packages = Packages::new();

        name_package(&arena, root, 83, &mut store, &mut packages).unwrap();
        let package = packages.get(&["com", "example"]).unwrap();
        let member_symbol = type_symbol(&mut store, package.scope, "Member").unwrap();

        assert_eq!(
            store.symbols.get(member_symbol).visibility,
            Visibility::PrivateWithin(package.symbol)
        );
    }

    #[test]
    fn qualified_visibility_resolves_an_enclosing_trait() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let qualifier = *TypeName::new(store.names.intern("Boundary")).as_name();
        let member = class_definition_with_visibility(
            &mut arena,
            &mut store,
            "Member",
            vec![],
            Some(VisibilitySyntax::Private {
                qualifier: Some(qualifier),
            }),
            vec![],
            None,
        );
        let boundary = class_definition(
            &mut arena,
            &mut store,
            "Boundary",
            vec![Modifier::Trait],
            vec![member],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "visibility", vec![boundary]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 85, &mut store, &mut packages).unwrap();
        let source = SourceId::from_index(85);
        let boundary_symbol = index.symbol_at(source, boundary).unwrap();
        let member_symbol = index.symbol_at(source, member).unwrap();

        assert_eq!(store.symbols.get(boundary_symbol).kind, SymbolKind::Trait);
        assert_eq!(
            store.symbols.get(member_symbol).visibility,
            Visibility::PrivateWithin(boundary_symbol)
        );
    }

    #[test]
    fn trait_marker_selects_trait_kind() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let trait_tree = class_definition(
            &mut arena,
            &mut store,
            "Showable",
            vec![Modifier::Trait],
            vec![],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "traits", vec![trait_tree]);
        let mut packages = Packages::new();

        name_package(&arena, root, 12, &mut store, &mut packages).unwrap();
        let owner = packages.get(&["traits"]).unwrap();
        let symbol = type_symbol(&mut store, owner.scope, "Showable").unwrap();

        assert_eq!(store.symbols.get(symbol).kind, SymbolKind::Trait);
    }

    #[test]
    fn case_class_remains_class_kind() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let class = class_definition_with_header(
            &mut arena,
            &mut store,
            "Point",
            vec![Modifier::Case],
            vec![],
            None,
            vec![],
            vec![vec![]],
            None,
        )
        .0;
        let root = package_with_stat(&mut arena, &mut store, "geometry", vec![class]);
        let mut packages = Packages::new();

        name_package(&arena, root, 13, &mut store, &mut packages).unwrap();
        let owner = packages.get(&["geometry"]).unwrap();
        let symbol = type_symbol(&mut store, owner.scope, "Point").unwrap();

        assert_eq!(store.symbols.get(symbol).kind, SymbolKind::Class);
    }

    #[test]
    fn final_class_sets_the_final_symbol_flag() {
        assert_eq!(
            entered_class_flags(vec![Modifier::Final]),
            SymbolFlags::FINAL
        );
    }

    #[test]
    fn sealed_class_sets_the_sealed_symbol_flag() {
        assert_eq!(
            entered_class_flags(vec![Modifier::Sealed]),
            SymbolFlags::SEALED
        );
    }

    #[test]
    fn abstract_class_sets_the_abstract_symbol_flag() {
        assert_eq!(
            entered_class_flags(vec![Modifier::Abstract]),
            SymbolFlags::ABSTRACT
        );
    }

    #[test]
    fn case_class_sets_the_case_symbol_flag() {
        assert!(entered_class_flags(vec![Modifier::Case]).contains(SymbolFlags::CASE));
    }

    #[test]
    fn implicit_class_sets_the_implicit_symbol_flag() {
        assert_eq!(
            entered_class_flags(vec![Modifier::Implicit]),
            SymbolFlags::IMPLICIT
        );
    }

    #[test]
    fn nested_class_and_trait_are_owned_by_the_enclosing_class() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let nested_class = class_definition(&mut arena, &mut store, "Nested", vec![], vec![], None);
        let nested_trait = class_definition(
            &mut arena,
            &mut store,
            "NestedTrait",
            vec![Modifier::Trait],
            vec![],
            None,
        );
        let outer = class_definition(
            &mut arena,
            &mut store,
            "Outer",
            vec![],
            vec![nested_class, nested_trait],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "nesting", vec![outer]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 14, &mut store, &mut packages).unwrap();
        let package_owner = packages.get(&["nesting"]).unwrap();
        let outer_symbol = type_symbol(&mut store, package_owner.scope, "Outer").unwrap();
        let outer_scope = index.scope_of(outer_symbol).unwrap();
        let nested_symbol = type_symbol(&mut store, outer_scope, "Nested").unwrap();
        let nested_trait_symbol = type_symbol(&mut store, outer_scope, "NestedTrait").unwrap();

        assert_eq!(store.symbols.get(nested_symbol).owner, Some(outer_symbol));
        assert_eq!(
            store.symbols.get(nested_trait_symbol).owner,
            Some(outer_symbol)
        );
        assert_eq!(
            store.symbols.get(nested_trait_symbol).kind,
            SymbolKind::Trait
        );
        assert_eq!(
            index.symbol_at(SourceId::from_index(14), nested_class),
            Some(nested_symbol)
        );
        assert_eq!(
            index.symbol_at(SourceId::from_index(14), nested_trait),
            Some(nested_trait_symbol)
        );
    }

    #[test]
    fn nested_object_creates_object_and_module_class_identities() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let position = Some(SourceSpan::new(
            SourceId::from_index(77),
            Span::without_point(TextRange::new(10, 28).unwrap()),
        ));
        let (object, _, _) = module_definition(
            &mut arena,
            &mut store,
            "Foo",
            vec![Modifier::Final],
            None,
            vec![],
            position,
        );
        let class = class_definition(&mut arena, &mut store, "Outer", vec![], vec![object], None);
        let root = package_with_stat(&mut arena, &mut store, "objects", vec![class]);
        let mut packages = Packages::new();

        let source = SourceId::from_index(77);
        let index = name_package(&arena, root, 77, &mut store, &mut packages).unwrap();
        let package = packages.get(&["objects"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "Outer").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let object_symbol = index.symbol_at(source, object).unwrap();
        let module_class = type_symbol(&mut store, class_scope, "Foo$").unwrap();
        let object_name = dotty_core::TermName::new(store.names.intern("Foo"));

        assert_eq!(
            term_symbol(&mut store, class_scope, "Foo"),
            Some(object_symbol)
        );
        assert_eq!(store.symbols.get(object_symbol).kind, SymbolKind::Object);
        assert_eq!(
            store.symbols.get(module_class).kind,
            SymbolKind::ModuleClass
        );
        assert_eq!(
            store.symbols.get(object_symbol).name,
            *object_name.as_name()
        );
        assert_eq!(store.symbols.get(object_symbol).owner, Some(class_symbol));
        assert_eq!(store.symbols.get(module_class).owner, Some(class_symbol));
        assert_eq!(
            store.symbols.get(object_symbol).origin,
            SymbolOrigin::Source(source)
        );
        assert_eq!(
            store.symbols.get(module_class).origin,
            SymbolOrigin::Source(source)
        );
        assert_eq!(store.symbols.get(module_class).flags, SymbolFlags::FINAL);
        assert_eq!(store.symbols.get(object_symbol).position, position);
        assert_eq!(store.symbols.get(module_class).position, position);
        assert_eq!(store.symbols.get(object_symbol).info, SymbolInfo::Missing);
        assert_eq!(store.symbols.get(module_class).info, SymbolInfo::Missing);
        assert_eq!(index.scope_of(object_symbol), None);
        assert!(index.scope_of(module_class).is_some());
        assert_eq!(
            store.symbols.get(object_symbol).links.companion,
            None,
            "the object term is not linked to its module class"
        );
        assert_eq!(store.symbols.get(module_class).links.companion, None);
    }

    #[test]
    fn nested_object_links_to_its_unique_source_class_companion() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let class = class_definition(&mut arena, &mut store, "Foo", vec![], vec![], None);
        let (object, _, _) =
            module_definition(&mut arena, &mut store, "Foo", vec![], None, vec![], None);
        let outer = class_definition(
            &mut arena,
            &mut store,
            "Outer",
            vec![],
            vec![class, object],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "companions", vec![outer]);
        let mut packages = Packages::new();

        let source = SourceId::from_index(81);
        let index = name_package(&arena, root, 81, &mut store, &mut packages).unwrap();
        let object_symbol = index.symbol_at(source, object).unwrap();
        let class_symbol = index.symbol_at(source, class).unwrap();
        let outer = store.symbols.get(class_symbol).owner.unwrap();
        let outer_scope = index.scope_of(outer).unwrap();
        let module_class = type_symbol(&mut store, outer_scope, "Foo$").unwrap();

        assert_eq!(
            store.symbols.get(class_symbol).links.companion,
            Some(object_symbol)
        );
        assert_eq!(
            store.symbols.get(object_symbol).links.companion,
            Some(class_symbol)
        );
        assert_eq!(store.symbols.get(module_class).links.companion, None);
    }

    #[test]
    fn nested_object_does_not_link_when_source_class_companion_is_ambiguous() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let first = class_definition(&mut arena, &mut store, "Foo", vec![], vec![], None);
        let second = class_definition(&mut arena, &mut store, "Foo", vec![], vec![], None);
        let (object, _, _) =
            module_definition(&mut arena, &mut store, "Foo", vec![], None, vec![], None);
        let outer = class_definition(
            &mut arena,
            &mut store,
            "Outer",
            vec![],
            vec![first, second, object],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "ambiguouscompanions", vec![outer]);
        let mut packages = Packages::new();

        let source = SourceId::from_index(82);
        let index = name_package(&arena, root, 82, &mut store, &mut packages).unwrap();
        let object_symbol = index.symbol_at(source, object).unwrap();
        let first_symbol = index.symbol_at(source, first).unwrap();
        let second_symbol = index.symbol_at(source, second).unwrap();

        assert_eq!(store.symbols.get(first_symbol).links.companion, None);
        assert_eq!(store.symbols.get(second_symbol).links.companion, None);
        assert_eq!(store.symbols.get(object_symbol).links.companion, None);
    }

    #[test]
    fn nested_object_template_members_belong_to_the_module_class() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let method = method_definition(&mut arena, &mut store, "run", vec![], vec![], None);
        let (object, _, constructor) = module_definition(
            &mut arena,
            &mut store,
            "Worker",
            vec![],
            None,
            vec![method],
            None,
        );
        let class = class_definition(&mut arena, &mut store, "Outer", vec![], vec![object], None);
        let root = package_with_stat(&mut arena, &mut store, "objects", vec![class]);
        let mut packages = Packages::new();

        let source = SourceId::from_index(78);
        let index = name_package(&arena, root, 78, &mut store, &mut packages).unwrap();
        let object_symbol = index.symbol_at(source, object).unwrap();
        let module_class = store
            .symbols
            .get(object_symbol)
            .owner
            .and_then(|outer| {
                let class_scope = index.scope_of(outer)?;
                type_symbol(&mut store, class_scope, "Worker$")
            })
            .unwrap();
        let module_scope = index.scope_of(module_class).unwrap();
        let method_symbol = index.symbol_at(source, method).unwrap();
        let constructor_symbol = index.symbol_at(source, constructor).unwrap();

        assert_eq!(store.symbols.get(method_symbol).owner, Some(module_class));
        assert_eq!(
            store.symbols.get(constructor_symbol).owner,
            Some(module_class)
        );
        assert_eq!(
            term_symbol(&mut store, module_scope, "run"),
            Some(method_symbol)
        );
        assert_eq!(store.scopes.get(module_scope).owner, Some(module_class));
    }

    #[test]
    fn nested_object_headers_precede_object_template_descendants() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let deep = class_definition(&mut arena, &mut store, "Deep", vec![], vec![], None);
        let (object, _, _) =
            module_definition(&mut arena, &mut store, "A", vec![], None, vec![deep], None);
        let sibling = class_definition(&mut arena, &mut store, "B", vec![], vec![], None);
        let outer = class_definition(
            &mut arena,
            &mut store,
            "Outer",
            vec![],
            vec![object, sibling],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "objects", vec![outer]);
        let mut packages = Packages::new();

        let source = SourceId::from_index(79);
        let index = name_package(&arena, root, 79, &mut store, &mut packages).unwrap();
        let object_symbol = index.symbol_at(source, object).unwrap();
        let sibling_symbol = index.symbol_at(source, sibling).unwrap();
        let deep_symbol = index.symbol_at(source, deep).unwrap();
        let outer_symbol = store.symbols.get(object_symbol).owner.unwrap();
        let outer_scope = index.scope_of(outer_symbol).unwrap();
        let module_class = type_symbol(&mut store, outer_scope, "A$").unwrap();

        assert!(object_symbol.index() < sibling_symbol.index());
        assert!(module_class.index() < sibling_symbol.index());
        assert!(sibling_symbol.index() < deep_symbol.index());
    }

    #[test]
    fn ordinary_package_level_objects_are_owned_by_the_package() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let (object, _, _) = module_definition(
            &mut arena,
            &mut store,
            "TopLevel",
            vec![],
            None,
            vec![],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "objects", vec![object]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 80, &mut store, &mut packages).unwrap();
        let package = packages.get(&["objects"]).unwrap();

        let object_symbol = index.symbol_at(SourceId::from_index(80), object).unwrap();
        let module_class = type_symbol(&mut store, package.scope, "TopLevel$").unwrap();
        assert_eq!(
            term_symbol(&mut store, package.scope, "TopLevel"),
            Some(object_symbol)
        );
        assert_eq!(store.symbols.get(object_symbol).owner, Some(package.symbol));
        assert_eq!(store.symbols.get(module_class).owner, Some(package.symbol));
        assert!(index.scope_of(module_class).is_some());
    }

    #[test]
    fn no_source_package_wrapper_is_created_without_wrapped_stats() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let class = class_definition(&mut arena, &mut store, "Direct", vec![], vec![], None);
        let root = package_with_stat(&mut arena, &mut store, "direct", vec![class]);
        let mut packages = Packages::new();

        name_package(&arena, root, 92, &mut store, &mut packages).unwrap();
        let package = packages.get(&["direct"]).unwrap();

        assert_eq!(
            type_symbol(&mut store, package.scope, "Example$package$"),
            None
        );
        assert!(type_symbol(&mut store, package.scope, "Direct").is_some());
    }

    #[test]
    fn top_level_export_stat_causes_source_package_wrapper_creation() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let expr = ident(&mut arena, &mut store, "Api");
        let export = arena.alloc(Tree {
            kind: TreeKind::Export(Export {
                expr,
                selectors: vec![],
            }),
            position: None,
            ty: (),
        });
        let root = package_with_stat(&mut arena, &mut store, "exports", vec![export]);
        let mut packages = Packages::new();

        name_package(&arena, root, 93, &mut store, &mut packages).unwrap();
        let package = packages.get(&["exports"]).unwrap();

        assert!(type_symbol(&mut store, package.scope, "Example$package$").is_some());
    }

    #[test]
    fn given_class_companion_and_given_object_are_wrapped_with_top_level_members() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let class = class_definition(
            &mut arena,
            &mut store,
            "Foo",
            vec![Modifier::Given],
            vec![],
            None,
        );
        let (object, _, _) =
            module_definition(&mut arena, &mut store, "Foo", vec![], None, vec![], None);
        let (given_object, _, _) = module_definition(
            &mut arena,
            &mut store,
            "GivenOnly",
            vec![Modifier::Given],
            None,
            vec![],
            None,
        );
        let root = package_with_stat(
            &mut arena,
            &mut store,
            "givens",
            vec![class, object, given_object],
        );
        let mut packages = Packages::new();

        let source = SourceId::from_index(85);
        let index = name_compilation_unit(
            &arena,
            root,
            source,
            "Givens.scala",
            &mut store,
            &mut packages,
        )
        .unwrap();
        let package = packages.get(&["givens"]).unwrap();
        let wrapper = type_symbol(&mut store, package.scope, "Givens$package$").unwrap();
        let wrapper_scope = index.scope_of(wrapper).unwrap();
        let class_symbol = index.symbol_at(source, class).unwrap();
        let object_symbol = index.symbol_at(source, object).unwrap();
        let given_object_symbol = index.symbol_at(source, given_object).unwrap();
        let given_module_class = type_symbol(&mut store, wrapper_scope, "GivenOnly$").unwrap();

        assert_eq!(store.symbols.get(class_symbol).owner, Some(wrapper));
        assert_eq!(store.symbols.get(object_symbol).owner, Some(wrapper));
        assert_eq!(store.symbols.get(given_object_symbol).owner, Some(wrapper));
        assert_eq!(store.symbols.get(given_module_class).owner, Some(wrapper));
        assert_eq!(
            store.symbols.get(class_symbol).links.companion,
            Some(object_symbol)
        );
        assert_eq!(
            store.symbols.get(object_symbol).links.companion,
            Some(class_symbol)
        );
        assert!(
            store
                .symbols
                .get(class_symbol)
                .flags
                .contains(SymbolFlags::GIVEN)
        );
        assert!(
            store
                .symbols
                .get(given_object_symbol)
                .flags
                .contains(SymbolFlags::GIVEN)
        );
        assert_eq!(type_symbol(&mut store, package.scope, "Foo"), None);
        assert_eq!(term_symbol(&mut store, package.scope, "GivenOnly"), None);
    }

    #[test]
    fn top_level_method_is_owned_by_source_named_synthetic_wrapper() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let method = method_definition(&mut arena, &mut store, "f", vec![], vec![], None);
        let root = package_with_stat(&mut arena, &mut store, "wrapped", vec![method]);
        let mut packages = Packages::new();

        let source = SourceId::from_index(83);
        let index =
            name_compilation_unit(&arena, root, source, "Foo.scala", &mut store, &mut packages)
                .unwrap();
        let package = packages.get(&["wrapped"]).unwrap();
        let wrapper = term_symbol(&mut store, package.scope, "Foo$package").unwrap();
        let wrapper_class = type_symbol(&mut store, package.scope, "Foo$package$").unwrap();
        let wrapper_scope = index.scope_of(wrapper_class).unwrap();
        let method_symbol = index.symbol_at(source, method).unwrap();

        assert_eq!(store.symbols.get(wrapper).kind, SymbolKind::Object);
        assert_eq!(
            store.symbols.get(wrapper_class).kind,
            SymbolKind::ModuleClass
        );
        assert_eq!(store.symbols.get(wrapper).owner, Some(package.symbol));
        assert_eq!(store.symbols.get(wrapper_class).owner, Some(package.symbol));
        assert_eq!(store.symbols.get(wrapper).origin, SymbolOrigin::Synthetic);
        assert_eq!(
            store.symbols.get(wrapper_class).origin,
            SymbolOrigin::Synthetic
        );
        assert_eq!(store.symbols.get(wrapper).position, None);
        assert_eq!(store.symbols.get(wrapper_class).position, None);
        assert_eq!(store.symbols.get(method_symbol).owner, Some(wrapper_class));
        assert_eq!(
            store.symbols.get(method_symbol).origin,
            SymbolOrigin::Source(source)
        );
        assert_eq!(term_symbol(&mut store, package.scope, "f"), None);
        assert_eq!(
            term_symbol(&mut store, wrapper_scope, "f"),
            Some(method_symbol)
        );
    }

    #[test]
    fn private_top_level_method_keeps_the_package_as_its_access_boundary() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let method = method_definition(&mut arena, &mut store, "secret", vec![], vec![], None);
        let TreeKind::DefDef(definition) = &mut arena.get_mut(method).kind else {
            unreachable!();
        };
        definition.metadata.visibility = Some(VisibilitySyntax::Private { qualifier: None });
        let root = package_with_stat(&mut arena, &mut store, "privatewrapped", vec![method]);
        let mut packages = Packages::new();

        let source = SourceId::from_index(84);
        let index = name_compilation_unit(
            &arena,
            root,
            source,
            "Private.scala",
            &mut store,
            &mut packages,
        )
        .unwrap();
        let package = packages.get(&["privatewrapped"]).unwrap();
        let method_symbol = index.symbol_at(source, method).unwrap();

        assert_eq!(
            store.symbols.get(method_symbol).visibility,
            Visibility::PrivateWithin(package.symbol)
        );
    }

    #[test]
    fn repeated_package_clauses_in_one_source_share_the_source_wrapper() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let first_method = method_definition(&mut arena, &mut store, "first", vec![], vec![], None);
        let second_method =
            method_definition(&mut arena, &mut store, "second", vec![], vec![], None);
        let first_package =
            package_with_stat(&mut arena, &mut store, "repeated", vec![first_method]);
        let second_package =
            package_with_stat(&mut arena, &mut store, "repeated", vec![second_method]);
        let root_name = ident(&mut arena, &mut store, "<empty>");
        let root = package(&mut arena, root_name, vec![first_package, second_package]);
        let mut packages = Packages::new();

        let source = SourceId::from_index(91);
        let index = name_compilation_unit(
            &arena,
            root,
            source,
            "Repeated.scala",
            &mut store,
            &mut packages,
        )
        .unwrap();
        let package = packages.get(&["repeated"]).unwrap();
        let wrapper = type_symbol(&mut store, package.scope, "Repeated$package$").unwrap();
        let first = index.symbol_at(source, first_method).unwrap();
        let second = index.symbol_at(source, second_method).unwrap();

        assert_eq!(store.symbols.get(first).owner, Some(wrapper));
        assert_eq!(store.symbols.get(second).owner, Some(wrapper));
        assert_eq!(
            store
                .scopes
                .get(package.scope)
                .lookup_all(TypeName::new(store.names.intern("Repeated$package$")).as_name())
                .len(),
            1
        );
    }

    #[test]
    fn repeated_package_clauses_partition_companions_together() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let given_type = class_definition(
            &mut arena,
            &mut store,
            "Shared",
            vec![Modifier::Given],
            vec![],
            None,
        );
        let (companion, _, _) =
            module_definition(&mut arena, &mut store, "Shared", vec![], None, vec![], None);
        let first_package = package_with_stat(&mut arena, &mut store, "repeated", vec![given_type]);
        let second_package = package_with_stat(&mut arena, &mut store, "repeated", vec![companion]);
        let root_name = ident(&mut arena, &mut store, "<empty>");
        let root = package(&mut arena, root_name, vec![first_package, second_package]);
        let mut packages = Packages::new();

        let source = SourceId::from_index(92);
        let index = name_compilation_unit(
            &arena,
            root,
            source,
            "Repeated.scala",
            &mut store,
            &mut packages,
        )
        .unwrap();
        let package = packages.get(&["repeated"]).unwrap();
        let wrapper = type_symbol(&mut store, package.scope, "Repeated$package$").unwrap();
        let given_symbol = index.symbol_at(source, given_type).unwrap();
        let companion_symbol = index.symbol_at(source, companion).unwrap();

        assert_eq!(store.symbols.get(given_symbol).owner, Some(wrapper));
        assert_eq!(store.symbols.get(companion_symbol).owner, Some(wrapper));
        assert_eq!(
            store.symbols.get(given_symbol).links.companion,
            Some(companion_symbol)
        );
        assert_eq!(
            store.symbols.get(companion_symbol).links.companion,
            Some(given_symbol)
        );
    }

    #[test]
    fn class_scope_belongs_to_class_and_symbol_stays_incomplete() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let class = class_definition(&mut arena, &mut store, "Incomplete", vec![], vec![], None);
        let root = package_with_stat(&mut arena, &mut store, "scopecheck", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 15, &mut store, &mut packages).unwrap();
        let package_owner = packages.get(&["scopecheck"]).unwrap();
        let symbol = type_symbol(&mut store, package_owner.scope, "Incomplete").unwrap();
        let scope = index.scope_of(symbol).unwrap();

        assert_eq!(store.scopes.get(scope).owner, Some(symbol));
        assert_eq!(store.symbols.get(symbol).info, SymbolInfo::Missing);
        assert_eq!(store.symbols.get(symbol).flags, SymbolFlags::EMPTY);
        assert_eq!(store.symbols.get(symbol).visibility, Visibility::Public);
        assert_eq!(
            store.symbols.get(symbol).origin,
            SymbolOrigin::Source(SourceId::from_index(15))
        );
    }

    #[test]
    fn class_source_position_is_preserved() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let source = SourceId::from_index(16);
        let range = TextRange::new(20, 35).unwrap();
        let position = Some(SourceSpan::new(source, Span::without_point(range)));
        let class = class_definition(&mut arena, &mut store, "Located", vec![], vec![], position);
        let root = package_with_stat(&mut arena, &mut store, "positions", vec![class]);
        let mut packages = Packages::new();

        name_package(&arena, root, 16, &mut store, &mut packages).unwrap();
        let owner = packages.get(&["positions"]).unwrap();
        let symbol = type_symbol(&mut store, owner.scope, "Located").unwrap();

        assert_eq!(store.symbols.get(symbol).position, position);
    }

    #[test]
    fn enum_template_is_entered_as_a_class_with_implied_enum_flags() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let enumeration = class_definition(
            &mut arena,
            &mut store,
            "Color",
            vec![Modifier::Enum],
            vec![],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "enums", vec![enumeration]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 17, &mut store, &mut packages).unwrap();
        let owner = packages.get(&["enums"]).unwrap();
        let symbol = type_symbol(&mut store, owner.scope, "Color").unwrap();

        assert_eq!(store.symbols.get(symbol).kind, SymbolKind::Class);
        assert!(
            store
                .symbols
                .get(symbol)
                .flags
                .contains(SymbolFlags::ENUM | SymbolFlags::ABSTRACT | SymbolFlags::SEALED)
        );
        assert_eq!(
            index.symbol_at(SourceId::from_index(17), enumeration),
            Some(symbol)
        );
        assert!(index.scope_of(symbol).is_some());
    }

    #[test]
    fn enum_without_a_source_object_gets_a_synthetic_companion_pair() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let enumeration = class_definition(
            &mut arena,
            &mut store,
            "Color",
            vec![Modifier::Enum],
            vec![],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "enums", vec![enumeration]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 18, &mut store, &mut packages).unwrap();
        let package_scope = packages.get(&["enums"]).unwrap().scope;
        let enum_symbol = type_symbol(&mut store, package_scope, "Color").unwrap();
        let object_symbol = term_symbol(&mut store, package_scope, "Color").unwrap();
        let module_class = type_symbol(&mut store, package_scope, "Color$").unwrap();

        assert_eq!(
            store.symbols.get(enum_symbol).links.companion,
            Some(object_symbol)
        );
        assert_eq!(
            store.symbols.get(object_symbol).links.companion,
            Some(enum_symbol)
        );
        assert_eq!(
            store.symbols.get(module_class).kind,
            SymbolKind::ModuleClass
        );
        assert_eq!(
            store.symbols.get(module_class).owner,
            packages.symbol(&["enums"])
        );
        assert_eq!(
            store.symbols.get(object_symbol).origin,
            SymbolOrigin::Synthetic
        );
        assert_eq!(
            store.symbols.get(module_class).origin,
            SymbolOrigin::Synthetic
        );
        assert!(index.scope_of(module_class).is_some());
        assert!(index.declaration_context_of(object_symbol).is_some());
        assert!(index.declaration_context_of(module_class).is_some());
        assert_eq!(
            index.symbol_at(SourceId::from_index(18), enumeration),
            Some(enum_symbol)
        );
    }

    #[test]
    fn failed_enum_body_scan_rolls_back_its_synthetic_companion() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let invalid_parameter = type_parameter(&mut arena, &mut store, "NotAValue", None);
        let malformed_constructor = method_definition(
            &mut arena,
            &mut store,
            "<init>",
            vec![],
            vec![vec![invalid_parameter]],
            None,
        );
        let enumeration = class_definition(
            &mut arena,
            &mut store,
            "BrokenEnum",
            vec![Modifier::Enum],
            vec![malformed_constructor],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "enumrollback", vec![enumeration]);
        let before = store.checkpoint();
        let mut packages = Packages::new();

        assert_eq!(
            name_package(&arena, root, 19, &mut store, &mut packages).unwrap_err(),
            NamerError::MalformedAstShape {
                tree_index: invalid_parameter.index(),
                expected: "ValDef secondary constructor value parameter",
            }
        );
        assert_eq!(store.checkpoint(), before);
        assert!(packages.is_empty());
    }

    #[test]
    fn source_class_parameters_keep_declaration_order_and_variance() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let first = type_parameter(&mut arena, &mut store, "Z", None);
        let second = type_parameter(&mut arena, &mut store, "A", None);
        for (tree, variance) in [
            (first, dotty_core::Variance::Contravariant),
            (second, dotty_core::Variance::Covariant),
        ] {
            let TreeKind::TypeDef(parameter) = &mut arena.get_mut(tree).kind else {
                panic!()
            };
            parameter.variance = Some(variance);
        }
        let (class, _) = class_definition_with_header(
            &mut arena,
            &mut store,
            "Ordered",
            vec![],
            vec![],
            None,
            vec![first, second],
            vec![],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "params", vec![class]);
        let mut packages = Packages::new();
        let index = name_package(&arena, root, 19, &mut store, &mut packages).unwrap();
        let source = SourceId::from_index(19);
        let class = index.symbol_at(source, class).unwrap();
        assert_eq!(
            store.source_class_type_parameters(class),
            Some(
                &[
                    dotty_core::ClassTypeParameter {
                        symbol: index.symbol_at(source, first).unwrap(),
                        variance: Some(dotty_core::Variance::Contravariant)
                    },
                    dotty_core::ClassTypeParameter {
                        symbol: index.symbol_at(source, second).unwrap(),
                        variance: Some(dotty_core::Variance::Covariant)
                    },
                ][..]
            )
        );
        let primary = store.source_primary_constructor(class).unwrap();
        let Some(SourceDefinition::Canonical { tree, .. }) =
            index.definition_of(primary.constructor)
        else {
            panic!("canonical constructor")
        };
        let TreeKind::DefDef(constructor) = &arena.get(tree).kind else {
            panic!("constructor")
        };
        assert_eq!(constructor.type_params, [first, second]);
        assert_eq!(
            primary.type_parameters.as_ref(),
            &[first, second].map(|tree| index
                .derived_symbol_at(primary.constructor, source, tree)
                .unwrap())
        );
        for &parameter in &primary.type_parameters {
            assert_eq!(
                store.symbols.get(parameter).owner,
                Some(primary.constructor)
            );
        }
    }

    #[test]
    fn class_type_parameters_are_owned_and_entered_in_class_scope() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let parameter = type_parameter(&mut arena, &mut store, "A", None);
        let (class, _) = class_definition_with_header(
            &mut arena,
            &mut store,
            "Generic",
            vec![],
            vec![],
            None,
            vec![parameter],
            vec![],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "generics", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 18, &mut store, &mut packages).unwrap();
        let package = packages.get(&["generics"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "Generic").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let parameter_symbol = type_symbol(&mut store, class_scope, "A").unwrap();

        assert_eq!(
            store.source_class_type_parameters(class_symbol),
            Some(
                &[dotty_core::ClassTypeParameter {
                    symbol: parameter_symbol,
                    variance: Some(dotty_core::Variance::Invariant),
                }][..]
            )
        );
        assert_eq!(
            store.symbols.get(parameter_symbol).kind,
            SymbolKind::TypeParameter
        );
        assert_eq!(
            store.symbols.get(parameter_symbol).owner,
            Some(class_symbol)
        );
        assert_eq!(
            index.symbol_at(SourceId::from_index(18), parameter),
            Some(parameter_symbol)
        );
        assert_eq!(
            store.symbols.get(parameter_symbol).info,
            SymbolInfo::Missing
        );
    }

    #[test]
    fn constructor_only_parameter_is_not_in_class_scope() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let parameter = value_parameter(
            &mut arena,
            &mut store,
            "x",
            vec![Modifier::ParamAccessor, Modifier::PrivateLocal],
            None,
        );
        let (class, constructor_tree) = class_definition_with_header(
            &mut arena,
            &mut store,
            "C",
            vec![],
            vec![],
            None,
            vec![],
            vec![vec![parameter]],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "params", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 19, &mut store, &mut packages).unwrap();
        let package = packages.get(&["params"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "C").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let parameter_symbol = index
            .symbol_at(SourceId::from_index(19), parameter)
            .unwrap();
        let constructor_symbol = index
            .symbol_at(SourceId::from_index(19), constructor_tree)
            .unwrap();
        let constructor_scope = index.scope_of(constructor_symbol).unwrap();
        let derived_parameter = index
            .derived_symbol_at(constructor_symbol, SourceId::from_index(19), parameter)
            .unwrap();

        assert_eq!(
            store.symbols.get(parameter_symbol).kind,
            SymbolKind::Parameter
        );
        assert_eq!(
            store.symbols.get(parameter_symbol).owner,
            Some(class_symbol)
        );
        assert_eq!(term_symbol(&mut store, class_scope, "x"), None);
        assert_eq!(
            store.symbols.get(parameter_symbol).visibility,
            Visibility::Private
        );
        assert_eq!(
            store.symbols.get(derived_parameter).owner,
            Some(constructor_symbol)
        );
        assert_eq!(
            index.declaration_context_of(parameter_symbol),
            index.declaration_context_of(derived_parameter),
            "canonical and derived identities retain the established declaration context"
        );
        assert_eq!(
            term_symbol(&mut store, constructor_scope, "x"),
            Some(derived_parameter)
        );
        assert_eq!(
            store.symbols.get(parameter_symbol).info,
            SymbolInfo::Missing
        );
    }

    #[test]
    fn class_field_context_chains_constructor_scope_to_class_scope() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let parameter = value_parameter(
            &mut arena,
            &mut store,
            "arg",
            vec![Modifier::ParamAccessor, Modifier::PrivateLocal],
            None,
        );
        let initializer = arena.alloc(Tree {
            kind: TreeKind::Literal(Literal {
                value: dotty_core::Constant::Unit,
            }),
            position: None,
            ty: (),
        });
        let field_tpt = type_tree(&mut arena);
        let field_name = dotty_core::TermName::new(store.names.intern("copied"));
        let field = arena.alloc(Tree {
            kind: TreeKind::ValDef(ValDef {
                name: field_name,
                tpt: field_tpt,
                rhs: Some(initializer),
                metadata: Modifiers::default(),
            }),
            position: None,
            ty: (),
        });
        let (class, constructor_tree) = class_definition_with_header(
            &mut arena,
            &mut store,
            "C",
            vec![],
            vec![field],
            None,
            vec![],
            vec![vec![parameter]],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "fieldcontexts", vec![class]);
        let source = SourceId::from_index(192);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 192, &mut store, &mut packages).unwrap();
        let class_symbol = index.symbol_at(source, class).unwrap();
        let constructor = index.symbol_at(source, constructor_tree).unwrap();
        let constructor_scope = index.scope_of(constructor).unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let field_symbol = index.symbol_at(source, field).unwrap();
        let declaration_context = index.declaration_context_of(field_symbol).unwrap();
        let field_context =
            index.source_context(index.field_initializer_context_of(field_symbol).unwrap());
        let class_context = index
            .try_source_context(field_context.parent.unwrap())
            .unwrap();

        assert_eq!(field_context.owner, constructor);
        assert_eq!(field_context.lexical_scope, constructor_scope);
        assert_eq!(field_context.parent, Some(declaration_context));
        assert_eq!(
            index.source_context(declaration_context).owner,
            class_symbol
        );
        assert_eq!(
            index.source_context(declaration_context).lexical_scope,
            class_scope
        );
        assert_eq!(class_context.owner, class_symbol);
        assert_eq!(class_context.lexical_scope, class_scope);
        assert_eq!(
            store
                .scopes
                .get(constructor_scope)
                .lookup_all(dotty_core::TermName::new(store.names.intern("arg")).as_name()),
            &[index
                .derived_symbol_at(constructor, source, parameter)
                .unwrap()]
        );
        assert!(field_context.parent.is_some());
    }

    #[test]
    fn mixed_primary_clauses_keep_field_and_formal_owners_separate() {
        let mut arena = AstArena::new();
        let mut store = SemanticStore::new();
        let source = SourceId::from_index(20);
        let mut classes = Vec::new();
        let mut all = Vec::new();
        for name in ["A", "B"] {
            let params = [
                (
                    "seed",
                    vec![Modifier::ParamAccessor, Modifier::PrivateLocal],
                ),
                ("id", vec![Modifier::ParamAccessor]),
                ("count", vec![Modifier::ParamAccessor, Modifier::Var]),
            ]
            .map(|(n, mods)| value_parameter(&mut arena, &mut store, n, mods, None));
            let (class, ctor) = class_definition_with_header(
                &mut arena,
                &mut store,
                name,
                vec![],
                vec![],
                None,
                vec![],
                vec![params.to_vec()],
                None,
            );
            classes.push(class);
            all.push((class, ctor, params));
        }
        let root = package_with_stat(&mut arena, &mut store, "fields", classes);
        let index = name_package(&arena, root, 20, &mut store, &mut Packages::new()).unwrap();
        let mut unique = std::collections::HashSet::new();
        for (class, ctor, params) in all {
            let class = index.symbol_at(source, class).unwrap();
            let ctor = index.symbol_at(source, ctor).unwrap();
            assert_eq!(
                store.symbols.required_primary_clause(ctor),
                Some(dotty_core::symbols::RequiredPrimaryClause::WithFields)
            );
            assert!(!store.symbols.has_plain_primary_clause(ctor));
            for (tree, (kind, mutable)) in params.into_iter().zip([
                (SymbolKind::Parameter, false),
                (SymbolKind::Field, false),
                (SymbolKind::Field, true),
            ]) {
                let decl = index.symbol_at(source, tree).unwrap();
                let formal = index.derived_symbol_at(ctor, source, tree).unwrap();
                assert!(unique.insert(decl) && unique.insert(formal));
                let s = store.symbols.get(decl);
                assert_eq!(
                    (s.kind, s.owner, s.flags.contains(SymbolFlags::MUTABLE)),
                    (kind, Some(class), mutable)
                );
                assert_eq!(store.symbols.owner(formal), Some(ctor));
            }
        }
    }

    #[test]
    fn val_constructor_parameter_is_a_class_field() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let parameter = value_parameter(
            &mut arena,
            &mut store,
            "x",
            vec![Modifier::ParamAccessor],
            None,
        );
        let (class, _) = class_definition_with_header(
            &mut arena,
            &mut store,
            "C",
            vec![],
            vec![],
            None,
            vec![],
            vec![vec![parameter]],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "vals", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 20, &mut store, &mut packages).unwrap();
        let package = packages.get(&["vals"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "C").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let field_symbol = term_symbol(&mut store, class_scope, "x").unwrap();

        assert_eq!(store.symbols.get(field_symbol).kind, SymbolKind::Field);
        assert_eq!(store.symbols.get(field_symbol).owner, Some(class_symbol));
        assert_eq!(store.symbols.get(field_symbol).flags, SymbolFlags::EMPTY);
        assert_eq!(
            index.symbol_at(SourceId::from_index(20), parameter),
            Some(field_symbol)
        );
    }

    #[test]
    fn direct_class_val_is_entered_as_an_incomplete_field() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let source = SourceId::from_index(30);
        let field = value_parameter(&mut arena, &mut store, "member", vec![], None);
        let class = class_definition(&mut arena, &mut store, "C", vec![], vec![field], None);
        let root = package_with_stat(&mut arena, &mut store, "members", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 30, &mut store, &mut packages).unwrap();
        let package = packages.get(&["members"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "C").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let field_symbol = term_symbol(&mut store, class_scope, "member").unwrap();

        assert_eq!(store.symbols.get(field_symbol).kind, SymbolKind::Field);
        assert_eq!(store.symbols.get(field_symbol).owner, Some(class_symbol));
        assert_eq!(store.symbols.get(field_symbol).info, SymbolInfo::Missing);
        assert_eq!(store.symbols.get(field_symbol).flags, SymbolFlags::EMPTY);
        assert_eq!(
            store.symbols.get(field_symbol).visibility,
            Visibility::Public
        );
        assert_eq!(
            store.symbols.get(field_symbol).origin,
            SymbolOrigin::Source(source)
        );
        assert_eq!(index.symbol_at(source, field), Some(field_symbol));
    }

    #[test]
    fn direct_class_val_preserves_var_flag_and_private_visibility() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let field = value_parameter(&mut arena, &mut store, "count", vec![Modifier::Var], None);
        let TreeKind::ValDef(definition) = &mut arena.get_mut(field).kind else {
            unreachable!("value_parameter constructs a ValDef");
        };
        definition.metadata.visibility = Some(VisibilitySyntax::Private { qualifier: None });
        let class = class_definition(&mut arena, &mut store, "C", vec![], vec![field], None);
        let root = package_with_stat(&mut arena, &mut store, "members", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 42, &mut store, &mut packages).unwrap();
        let package = packages.get(&["members"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "C").unwrap();
        let field_symbol = index.symbol_at(SourceId::from_index(42), field).unwrap();

        assert_eq!(store.symbols.get(field_symbol).kind, SymbolKind::Field);
        assert_eq!(store.symbols.get(field_symbol).flags, SymbolFlags::MUTABLE);
        assert_eq!(
            store.symbols.get(field_symbol).visibility,
            Visibility::Private
        );
        assert_eq!(store.symbols.get(field_symbol).owner, Some(class_symbol));
    }

    #[test]
    fn direct_class_lazy_val_preserves_lazy_flag() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let field = value_parameter(&mut arena, &mut store, "cached", vec![Modifier::Lazy], None);
        let class = class_definition(&mut arena, &mut store, "C", vec![], vec![field], None);
        let root = package_with_stat(&mut arena, &mut store, "members", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 43, &mut store, &mut packages).unwrap();
        let field_symbol = index.symbol_at(SourceId::from_index(43), field).unwrap();

        assert_eq!(store.symbols.get(field_symbol).flags, SymbolFlags::LAZY);
    }

    #[test]
    fn direct_class_method_is_owned_mapped_and_has_a_scope() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let source = SourceId::from_index(31);
        let method = method_definition(&mut arena, &mut store, "compute", vec![], vec![], None);
        let class = class_definition(&mut arena, &mut store, "C", vec![], vec![method], None);
        let root = package_with_stat(&mut arena, &mut store, "members", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 31, &mut store, &mut packages).unwrap();
        let package = packages.get(&["members"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "C").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let method_symbol = term_symbol(&mut store, class_scope, "compute").unwrap();
        let method_scope = index.scope_of(method_symbol).unwrap();

        assert_eq!(store.symbols.get(method_symbol).kind, SymbolKind::Method);
        assert_eq!(store.symbols.get(method_symbol).owner, Some(class_symbol));
        assert_eq!(store.symbols.get(method_symbol).info, SymbolInfo::Missing);
        assert_eq!(
            store.symbols.get(method_symbol).origin,
            SymbolOrigin::Source(source)
        );
        assert_eq!(store.scopes.get(method_scope).owner, Some(method_symbol));
        assert_eq!(index.symbol_at(source, method), Some(method_symbol));
    }

    #[test]
    fn direct_member_headers_precede_method_parameters() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let parameter = value_parameter(&mut arena, &mut store, "input", vec![], None);
        let method = method_definition(
            &mut arena,
            &mut store,
            "first",
            vec![],
            vec![vec![parameter]],
            None,
        );
        let field = value_parameter(&mut arena, &mut store, "second", vec![], None);
        let class = class_definition(
            &mut arena,
            &mut store,
            "C",
            vec![],
            vec![method, field],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "headers", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 71, &mut store, &mut packages).unwrap();
        let source = SourceId::from_index(71);
        let method_symbol = index.symbol_at(source, method).unwrap();
        let field_symbol = index.symbol_at(source, field).unwrap();
        let parameter_symbol = index.symbol_at(source, parameter).unwrap();

        assert!(method_symbol.index() < field_symbol.index());
        assert!(field_symbol.index() < parameter_symbol.index());
        assert_eq!(
            store.symbols.get(method_symbol).owner,
            store.symbols.get(field_symbol).owner
        );
        assert_eq!(
            store.symbols.get(parameter_symbol).owner,
            Some(method_symbol)
        );
    }

    #[test]
    fn sibling_nested_class_headers_precede_descendant_class_headers() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let deep = class_definition(&mut arena, &mut store, "Deep", vec![], vec![], None);
        let first = class_definition(&mut arena, &mut store, "First", vec![], vec![deep], None);
        let sibling = class_definition(&mut arena, &mut store, "Sibling", vec![], vec![], None);
        let outer = class_definition(
            &mut arena,
            &mut store,
            "Outer",
            vec![],
            vec![first, sibling],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "nested_headers", vec![outer]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 72, &mut store, &mut packages).unwrap();
        let source = SourceId::from_index(72);
        let first_symbol = index.symbol_at(source, first).unwrap();
        let sibling_symbol = index.symbol_at(source, sibling).unwrap();
        let deep_symbol = index.symbol_at(source, deep).unwrap();

        assert!(first_symbol.index() < sibling_symbol.index());
        assert_eq!(
            store.symbols.get(first_symbol).owner,
            store.symbols.get(sibling_symbol).owner
        );
        assert_eq!(
            store.symbols.get(first_symbol).owner,
            store.symbols.get(sibling_symbol).owner
        );
        assert_eq!(store.symbols.get(deep_symbol).owner, Some(first_symbol));
    }

    #[test]
    fn package_class_headers_precede_class_header_parameters() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let parameter = value_parameter(
            &mut arena,
            &mut store,
            "value",
            vec![Modifier::ParamAccessor],
            None,
        );
        let first = class_definition_with_header(
            &mut arena,
            &mut store,
            "First",
            vec![],
            vec![],
            None,
            vec![],
            vec![vec![parameter]],
            None,
        )
        .0;
        let sibling = class_definition(&mut arena, &mut store, "Sibling", vec![], vec![], None);
        let root = package_with_stat(
            &mut arena,
            &mut store,
            "package_headers",
            vec![first, sibling],
        );
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 73, &mut store, &mut packages).unwrap();
        let source = SourceId::from_index(73);
        let first_symbol = index.symbol_at(source, first).unwrap();
        let sibling_symbol = index.symbol_at(source, sibling).unwrap();
        let parameter_symbol = index.symbol_at(source, parameter).unwrap();

        assert!(first_symbol.index() < sibling_symbol.index());
        assert!(sibling_symbol.index() < parameter_symbol.index());
        assert_eq!(
            store.symbols.get(parameter_symbol).owner,
            Some(first_symbol)
        );
    }

    #[test]
    fn sibling_package_headers_precede_descendant_class_headers() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let deep = class_definition(&mut arena, &mut store, "Deep", vec![], vec![], None);
        let first_class =
            class_definition(&mut arena, &mut store, "First", vec![], vec![deep], None);
        let first_package = package_with_stat(&mut arena, &mut store, "first", vec![first_class]);
        let sibling_class =
            class_definition(&mut arena, &mut store, "Sibling", vec![], vec![], None);
        let sibling_package =
            package_with_stat(&mut arena, &mut store, "sibling", vec![sibling_class]);
        let root = package_with_stat(
            &mut arena,
            &mut store,
            "root",
            vec![first_package, sibling_package],
        );
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 74, &mut store, &mut packages).unwrap();
        let source = SourceId::from_index(74);
        let deep_symbol = index.symbol_at(source, deep).unwrap();
        let sibling_symbol = index.symbol_at(source, sibling_class).unwrap();
        let first_package_symbol = index.symbol_at(source, first_package).unwrap();
        let sibling_package_symbol = index.symbol_at(source, sibling_package).unwrap();

        assert!(first_package_symbol.index() < sibling_package_symbol.index());
        assert!(sibling_package_symbol.index() < deep_symbol.index());
        assert_eq!(
            store.symbols.get(sibling_symbol).owner,
            Some(sibling_package_symbol)
        );
    }

    #[test]
    fn direct_class_method_preserves_visibility_and_modifier_flags() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let method = method_definition(&mut arena, &mut store, "run", vec![], vec![], None);
        let TreeKind::DefDef(definition) = &mut arena.get_mut(method).kind else {
            unreachable!("method_definition constructs a DefDef");
        };
        definition.metadata.modifiers = vec![
            Modifier::Final,
            Modifier::Override,
            Modifier::Inline,
            Modifier::Extension,
        ];
        definition.metadata.visibility = Some(VisibilitySyntax::Private { qualifier: None });
        let class = class_definition(&mut arena, &mut store, "C", vec![], vec![method], None);
        let root = package_with_stat(&mut arena, &mut store, "members", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 44, &mut store, &mut packages).unwrap();
        let method_symbol = index.symbol_at(SourceId::from_index(44), method).unwrap();

        assert_eq!(
            store.symbols.get(method_symbol).flags,
            SymbolFlags::FINAL
                | SymbolFlags::OVERRIDE
                | SymbolFlags::INLINE
                | SymbolFlags::EXTENSION
        );
        assert_eq!(
            store.symbols.get(method_symbol).visibility,
            Visibility::Private
        );
    }

    #[test]
    fn overloaded_class_methods_keep_each_symbol_in_declaration_order() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let first = method_definition(&mut arena, &mut store, "lookup", vec![], vec![], None);
        let second = method_definition(&mut arena, &mut store, "lookup", vec![], vec![], None);
        let class = class_definition(
            &mut arena,
            &mut store,
            "C",
            vec![],
            vec![first, second],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "overloads", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 32, &mut store, &mut packages).unwrap();
        let package = packages.get(&["overloads"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "C").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let name = dotty_core::TermName::new(store.names.intern("lookup"));
        let overloads = store.scopes.get(class_scope).lookup_all(name.as_name());
        let first_symbol = index.symbol_at(SourceId::from_index(32), first).unwrap();
        let second_symbol = index.symbol_at(SourceId::from_index(32), second).unwrap();

        assert_eq!(overloads, &[first_symbol, second_symbol]);
        assert_ne!(first_symbol, second_symbol);
    }

    #[test]
    fn class_type_alias_is_owned_mapped_and_left_incomplete() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let source = SourceId::from_index(38);
        let rhs = type_tree(&mut arena);
        let alias = arena.alloc(Tree {
            kind: TreeKind::TypeDef(TypeDef {
                name: TypeName::new(store.names.intern("Alias")),
                rhs,
                metadata: Modifiers::default(),
                variance: None,
            }),
            position: None,
            ty: (),
        });
        let class = class_definition(&mut arena, &mut store, "C", vec![], vec![alias], None);
        let root = package_with_stat(&mut arena, &mut store, "aliases", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 38, &mut store, &mut packages).unwrap();
        let package = packages.get(&["aliases"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "C").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let alias_symbol = type_symbol(&mut store, class_scope, "Alias").unwrap();

        assert_eq!(store.symbols.get(alias_symbol).kind, SymbolKind::TypeAlias);
        assert_eq!(store.symbols.get(alias_symbol).owner, Some(class_symbol));
        assert_eq!(store.symbols.get(alias_symbol).info, SymbolInfo::Missing);
        assert_eq!(index.symbol_at(source, alias), Some(alias_symbol));
    }

    #[test]
    fn opaque_type_alias_preserves_opaque_flag_and_private_visibility() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let rhs = type_tree(&mut arena);
        let alias = arena.alloc(Tree {
            kind: TreeKind::TypeDef(TypeDef {
                name: TypeName::new(store.names.intern("OpaqueAlias")),
                rhs,
                metadata: Modifiers {
                    visibility: Some(VisibilitySyntax::Private { qualifier: None }),
                    modifiers: vec![Modifier::Opaque],
                    ..Modifiers::default()
                },
                variance: None,
            }),
            position: None,
            ty: (),
        });
        let (object, _, _) = module_definition(
            &mut arena,
            &mut store,
            "OpaqueAlias",
            vec![],
            None,
            vec![],
            None,
        );
        let class = class_definition(
            &mut arena,
            &mut store,
            "C",
            vec![],
            vec![object, alias],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "aliases", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 45, &mut store, &mut packages).unwrap();
        let alias_symbol = index.symbol_at(SourceId::from_index(45), alias).unwrap();

        let object_symbol = index.symbol_at(SourceId::from_index(45), object).unwrap();
        assert_eq!(
            store.symbols.get(alias_symbol).links.companion,
            Some(object_symbol)
        );
        assert_eq!(
            store.symbols.get(object_symbol).links.companion,
            Some(alias_symbol)
        );
        assert_eq!(store.symbols.get(alias_symbol).kind, SymbolKind::TypeAlias);
        assert_eq!(store.symbols.get(alias_symbol).flags, SymbolFlags::OPAQUE);
        assert_eq!(
            store.symbols.get(alias_symbol).visibility,
            Visibility::Private
        );
    }

    #[test]
    fn method_type_and_value_parameters_are_owned_and_scoped() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let source = SourceId::from_index(34);
        let type_parameter = type_parameter(&mut arena, &mut store, "A", None);
        let first_value = value_parameter(&mut arena, &mut store, "x", vec![], None);
        let second_value = value_parameter(&mut arena, &mut store, "y", vec![], None);
        let method = method_definition(
            &mut arena,
            &mut store,
            "convert",
            vec![type_parameter],
            vec![vec![first_value], vec![second_value]],
            None,
        );
        let class = class_definition(&mut arena, &mut store, "C", vec![], vec![method], None);
        let root = package_with_stat(&mut arena, &mut store, "methods", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 34, &mut store, &mut packages).unwrap();
        let package = packages.get(&["methods"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "C").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let method_symbol = term_symbol(&mut store, class_scope, "convert").unwrap();
        let method_scope = index.scope_of(method_symbol).unwrap();
        let type_symbol = type_symbol(&mut store, method_scope, "A").unwrap();
        let x_symbol = term_symbol(&mut store, method_scope, "x").unwrap();
        let y_symbol = term_symbol(&mut store, method_scope, "y").unwrap();

        assert_eq!(
            store.symbols.get(type_symbol).kind,
            SymbolKind::TypeParameter
        );
        assert_eq!(store.symbols.get(type_symbol).owner, Some(method_symbol));
        assert_eq!(store.symbols.get(x_symbol).kind, SymbolKind::Parameter);
        assert_eq!(store.symbols.get(y_symbol).kind, SymbolKind::Parameter);
        assert_eq!(store.symbols.get(type_symbol).info, SymbolInfo::Missing);
        assert_eq!(store.symbols.get(x_symbol).info, SymbolInfo::Missing);
        assert_eq!(store.symbols.get(y_symbol).info, SymbolInfo::Missing);
        assert_eq!(store.symbols.get(x_symbol).owner, Some(method_symbol));
        assert_eq!(store.symbols.get(y_symbol).owner, Some(method_symbol));
        assert_eq!(store.symbols.get(type_symbol).flags, SymbolFlags::EMPTY);
        assert_eq!(store.symbols.get(x_symbol).flags, SymbolFlags::EMPTY);
        assert_eq!(store.symbols.get(y_symbol).flags, SymbolFlags::EMPTY);
        assert_eq!(term_symbol(&mut store, class_scope, "x"), None);
        assert_eq!(term_symbol(&mut store, class_scope, "y"), None);
        assert_eq!(index.symbol_at(source, type_parameter), Some(type_symbol));
        assert_eq!(index.symbol_at(source, first_value), Some(x_symbol));
        assert_eq!(index.symbol_at(source, second_value), Some(y_symbol));
    }

    #[test]
    fn contextual_method_parameter_preserves_implicit_flag() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let parameter = value_parameter(
            &mut arena,
            &mut store,
            "evidence",
            vec![Modifier::Implicit],
            None,
        );
        let method = method_definition(
            &mut arena,
            &mut store,
            "show",
            vec![],
            vec![vec![parameter]],
            None,
        );
        let class = class_definition(&mut arena, &mut store, "C", vec![], vec![method], None);
        let root = package_with_stat(&mut arena, &mut store, "contextual", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 54, &mut store, &mut packages).unwrap();
        let package = packages.get(&["contextual"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "C").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let method_symbol = term_symbol(&mut store, class_scope, "show").unwrap();
        let method_scope = index.scope_of(method_symbol).unwrap();
        let parameter_symbol = term_symbol(&mut store, method_scope, "evidence").unwrap();

        assert_eq!(
            store.symbols.get(parameter_symbol).kind,
            SymbolKind::Parameter
        );
        assert_eq!(
            store.symbols.get(parameter_symbol).flags,
            SymbolFlags::IMPLICIT
        );
    }

    #[test]
    fn erased_method_parameter_preserves_erased_flag() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let parameter = value_parameter(
            &mut arena,
            &mut store,
            "token",
            vec![Modifier::Erased],
            None,
        );
        let method = method_definition(
            &mut arena,
            &mut store,
            "run",
            vec![],
            vec![vec![parameter]],
            None,
        );
        let class = class_definition(&mut arena, &mut store, "C", vec![], vec![method], None);
        let root = package_with_stat(&mut arena, &mut store, "erased", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 55, &mut store, &mut packages).unwrap();
        let package = packages.get(&["erased"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "C").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let method_symbol = term_symbol(&mut store, class_scope, "run").unwrap();
        let method_scope = index.scope_of(method_symbol).unwrap();
        let parameter_symbol = term_symbol(&mut store, method_scope, "token").unwrap();

        assert_eq!(
            store.symbols.get(parameter_symbol).kind,
            SymbolKind::Parameter
        );
        assert_eq!(
            store.symbols.get(parameter_symbol).flags,
            SymbolFlags::ERASED
        );
    }

    #[test]
    fn method_with_a_non_type_type_parameter_is_rejected() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let malformed = ident(&mut arena, &mut store, "A");
        let method = method_definition(
            &mut arena,
            &mut store,
            "convert",
            vec![malformed],
            vec![],
            None,
        );
        let class = class_definition(&mut arena, &mut store, "C", vec![], vec![method], None);
        let root = package_with_stat(&mut arena, &mut store, "methods", vec![class]);
        let mut packages = Packages::new();

        assert_eq!(
            name_package(&arena, root, 35, &mut store, &mut packages).unwrap_err(),
            NamerError::MalformedAstShape {
                tree_index: malformed.index(),
                expected: "TypeDef method type parameter",
            }
        );
    }

    #[test]
    fn method_with_a_non_val_value_parameter_is_rejected() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let malformed = ident(&mut arena, &mut store, "x");
        let method = method_definition(
            &mut arena,
            &mut store,
            "convert",
            vec![],
            vec![vec![malformed]],
            None,
        );
        let class = class_definition(&mut arena, &mut store, "C", vec![], vec![method], None);
        let root = package_with_stat(&mut arena, &mut store, "methods", vec![class]);
        let mut packages = Packages::new();

        assert_eq!(
            name_package(&arena, root, 36, &mut store, &mut packages).unwrap_err(),
            NamerError::MalformedAstShape {
                tree_index: malformed.index(),
                expected: "ValDef method value parameter",
            }
        );
    }

    #[test]
    fn method_constructor_role_marker_is_rejected() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let parameter = value_parameter(
            &mut arena,
            &mut store,
            "x",
            vec![Modifier::ParamAccessor],
            None,
        );
        let method = method_definition(
            &mut arena,
            &mut store,
            "convert",
            vec![],
            vec![vec![parameter]],
            None,
        );
        let class = class_definition(&mut arena, &mut store, "C", vec![], vec![method], None);
        let root = package_with_stat(&mut arena, &mut store, "methods", vec![class]);
        let mut packages = Packages::new();

        assert_eq!(
            name_package(&arena, root, 37, &mut store, &mut packages).unwrap_err(),
            NamerError::MalformedAstShape {
                tree_index: parameter.index(),
                expected: "ordinary method ValDef without constructor-role metadata",
            }
        );
    }

    #[test]
    fn method_private_local_role_marker_is_rejected() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let parameter = value_parameter(
            &mut arena,
            &mut store,
            "x",
            vec![Modifier::PrivateLocal],
            None,
        );
        let method = method_definition(
            &mut arena,
            &mut store,
            "convert",
            vec![],
            vec![vec![parameter]],
            None,
        );
        let class = class_definition(&mut arena, &mut store, "C", vec![], vec![method], None);
        let root = package_with_stat(&mut arena, &mut store, "methods", vec![class]);

        assert_eq!(
            name_package(&arena, root, 40, &mut store, &mut Packages::new()).unwrap_err(),
            NamerError::MalformedAstShape {
                tree_index: parameter.index(),
                expected: "ordinary method ValDef without constructor-role metadata",
            }
        );
    }

    #[test]
    fn primary_constructor_in_template_body_is_not_entered_twice() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let (class, primary) = class_definition_with_header(
            &mut arena,
            &mut store,
            "C",
            vec![],
            vec![],
            None,
            vec![],
            vec![],
            None,
        );
        let TreeKind::TypeDef(definition) = &arena.get(class).kind else {
            unreachable!("class_definition constructs a TypeDef");
        };
        let TreeKind::Template(template) = &mut arena.get_mut(definition.rhs).kind else {
            unreachable!("class_definition constructs a Template");
        };
        template.body.push(primary);
        let root = package_with_stat(&mut arena, &mut store, "constructors", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 33, &mut store, &mut packages).unwrap();
        let package = packages.get(&["constructors"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "C").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let init = dotty_core::TermName::new(store.names.intern("<init>"));

        assert_eq!(
            store
                .scopes
                .get(class_scope)
                .lookup_all(init.as_name())
                .len(),
            1
        );
        assert!(index.symbol_at(SourceId::from_index(33), primary).is_some());
    }

    #[test]
    fn secondary_constructor_member_uses_constructor_kind() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let source = SourceId::from_index(41);
        let secondary = method_definition(&mut arena, &mut store, "<init>", vec![], vec![], None);
        let class = class_definition(&mut arena, &mut store, "C", vec![], vec![secondary], None);
        let root = package_with_stat(&mut arena, &mut store, "constructors", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 41, &mut store, &mut packages).unwrap();
        let package = packages.get(&["constructors"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "C").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let constructor_symbol = index.symbol_at(source, secondary).unwrap();
        let TreeKind::TypeDef(class_definition) = &arena.get(class).kind else {
            unreachable!("class_definition constructs a TypeDef");
        };
        let TreeKind::Template(template) = &arena.get(class_definition.rhs).kind else {
            unreachable!("class_definition constructs a Template");
        };
        let primary_symbol = index.symbol_at(source, template.constructor).unwrap();
        let init = dotty_core::TermName::new(store.names.intern("<init>"));

        assert_eq!(
            store.symbols.get(constructor_symbol).kind,
            SymbolKind::Constructor
        );
        assert_eq!(
            store.symbols.get(constructor_symbol).owner,
            Some(class_symbol)
        );
        assert_eq!(
            store.scopes.get(class_scope).lookup_all(init.as_name()),
            &[primary_symbol, constructor_symbol]
        );
    }

    #[test]
    fn secondary_constructor_parameters_are_owned_and_scoped_by_constructor() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let source = SourceId::from_index(56);
        let parameter = value_parameter(&mut arena, &mut store, "x", vec![], None);
        let secondary = method_definition(
            &mut arena,
            &mut store,
            "<init>",
            vec![],
            vec![vec![parameter]],
            None,
        );
        let class = class_definition(&mut arena, &mut store, "C", vec![], vec![secondary], None);
        let root = package_with_stat(&mut arena, &mut store, "constructors", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 56, &mut store, &mut packages).unwrap();
        let package = packages.get(&["constructors"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "C").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let constructor_symbol = index.symbol_at(source, secondary).unwrap();
        let constructor_scope = index.scope_of(constructor_symbol).unwrap();
        let parameter_symbol = index.symbol_at(source, parameter).unwrap();

        assert_eq!(
            store.symbols.get(constructor_symbol).kind,
            SymbolKind::Constructor
        );
        assert_eq!(
            store.symbols.get(parameter_symbol).kind,
            SymbolKind::Parameter
        );
        assert_eq!(
            store.symbols.get(parameter_symbol).owner,
            Some(constructor_symbol)
        );
        assert_eq!(
            store
                .scopes
                .get(constructor_scope)
                .lookup_all(&store.symbols.get(parameter_symbol).name),
            &[parameter_symbol]
        );
        assert!(
            store
                .scopes
                .get(class_scope)
                .lookup_all(&store.symbols.get(parameter_symbol).name)
                .is_empty()
        );
    }

    #[test]
    fn private_val_constructor_parameter_keeps_private_visibility() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let parameter = value_parameter(
            &mut arena,
            &mut store,
            "secret",
            vec![Modifier::ParamAccessor],
            None,
        );
        let TreeKind::ValDef(definition) = &mut arena.get_mut(parameter).kind else {
            unreachable!("value_parameter constructs a ValDef");
        };
        definition.metadata.visibility = Some(VisibilitySyntax::Private { qualifier: None });
        let (class, _) = class_definition_with_header(
            &mut arena,
            &mut store,
            "C",
            vec![],
            vec![],
            None,
            vec![],
            vec![vec![parameter]],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "vals", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 29, &mut store, &mut packages).unwrap();
        let symbol = index
            .symbol_at(SourceId::from_index(29), parameter)
            .unwrap();

        assert_eq!(store.symbols.get(symbol).kind, SymbolKind::Field);
        assert_eq!(store.symbols.get(symbol).visibility, Visibility::Private);
    }

    #[test]
    fn var_constructor_parameter_is_a_mutable_field() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let parameter = value_parameter(
            &mut arena,
            &mut store,
            "count",
            vec![Modifier::ParamAccessor, Modifier::Var],
            None,
        );
        let (class, _) = class_definition_with_header(
            &mut arena,
            &mut store,
            "Counter",
            vec![],
            vec![],
            None,
            vec![],
            vec![vec![parameter]],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "vars", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 21, &mut store, &mut packages).unwrap();
        let package = packages.get(&["vars"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "Counter").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let field_symbol = term_symbol(&mut store, class_scope, "count").unwrap();

        assert_eq!(store.symbols.get(field_symbol).kind, SymbolKind::Field);
        assert_eq!(store.symbols.get(field_symbol).flags, SymbolFlags::MUTABLE);
    }

    #[test]
    fn case_class_later_private_local_parameter_is_unscoped_and_not_a_field() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let first = value_parameter(
            &mut arena,
            &mut store,
            "x",
            vec![Modifier::ParamAccessor],
            None,
        );
        let later = value_parameter(
            &mut arena,
            &mut store,
            "y",
            vec![Modifier::ParamAccessor, Modifier::PrivateLocal],
            None,
        );
        let (class, constructor_tree) = class_definition_with_header(
            &mut arena,
            &mut store,
            "Pair",
            vec![Modifier::Case],
            vec![],
            None,
            vec![],
            vec![vec![first], vec![later]],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "cases", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 22, &mut store, &mut packages).unwrap();
        let package = packages.get(&["cases"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "Pair").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let constructor_symbol = index
            .symbol_at(SourceId::from_index(22), constructor_tree)
            .unwrap();
        let constructor_scope = index.scope_of(constructor_symbol).unwrap();
        let first_symbol = index.symbol_at(SourceId::from_index(22), first).unwrap();
        let later_symbol = index.symbol_at(SourceId::from_index(22), later).unwrap();
        let later_constructor_symbol = index
            .derived_symbol_at(constructor_symbol, SourceId::from_index(22), later)
            .unwrap();

        assert_eq!(store.symbols.get(first_symbol).kind, SymbolKind::Field);
        assert_eq!(
            term_symbol(&mut store, class_scope, "x"),
            Some(first_symbol)
        );
        assert_eq!(store.symbols.get(later_symbol).kind, SymbolKind::Parameter);
        assert_eq!(
            store.symbols.get(later_symbol).visibility,
            Visibility::Private
        );
        assert_eq!(term_symbol(&mut store, class_scope, "y"), None);
        assert_eq!(
            store.symbols.get(later_constructor_symbol).kind,
            SymbolKind::Parameter
        );
        assert_eq!(
            store.symbols.get(later_constructor_symbol).owner,
            Some(constructor_symbol)
        );
        assert_eq!(
            term_symbol(&mut store, constructor_scope, "y"),
            Some(later_constructor_symbol)
        );
    }

    #[test]
    fn constructor_parameter_source_position_is_preserved() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let source = SourceId::from_index(28);
        let position = Some(SourceSpan::new(
            source,
            Span::without_point(TextRange::new(12, 20).unwrap()),
        ));
        let parameter = value_parameter(
            &mut arena,
            &mut store,
            "located",
            vec![Modifier::ParamAccessor, Modifier::PrivateLocal],
            position,
        );
        let (class, _) = class_definition_with_header(
            &mut arena,
            &mut store,
            "LocatedParameter",
            vec![],
            vec![],
            None,
            vec![],
            vec![vec![parameter]],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "positions", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 28, &mut store, &mut packages).unwrap();
        let parameter_symbol = index.symbol_at(source, parameter).unwrap();

        assert_eq!(store.symbols.get(parameter_symbol).position, position);
    }

    #[test]
    fn multiple_constructor_clauses_keep_every_parameter_identity() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let first = value_parameter(
            &mut arena,
            &mut store,
            "a",
            vec![Modifier::ParamAccessor],
            None,
        );
        let second = value_parameter(
            &mut arena,
            &mut store,
            "b",
            vec![Modifier::ParamAccessor, Modifier::PrivateLocal],
            None,
        );
        let (class, _) = class_definition_with_header(
            &mut arena,
            &mut store,
            "Many",
            vec![],
            vec![],
            None,
            vec![],
            vec![vec![first], vec![second]],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "clauses", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 23, &mut store, &mut packages).unwrap();

        assert!(index.symbol_at(SourceId::from_index(23), first).is_some());
        assert!(index.symbol_at(SourceId::from_index(23), second).is_some());
    }

    #[test]
    fn primary_constructor_is_owned_mapped_and_entered_under_init() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let constructor_position = Some(SourceSpan::new(
            SourceId::from_index(24),
            Span::without_point(TextRange::new(2, 10).unwrap()),
        ));
        let (class, constructor) = class_definition_with_header(
            &mut arena,
            &mut store,
            "WithConstructor",
            vec![],
            vec![],
            None,
            vec![],
            vec![],
            constructor_position,
        );
        let TreeKind::DefDef(definition) = &mut arena.get_mut(constructor).kind else {
            unreachable!("class_definition_with_header constructs a DefDef constructor");
        };
        definition.metadata.modifiers.push(Modifier::Erased);
        let root = package_with_stat(&mut arena, &mut store, "constructors", vec![class]);
        let mut packages = Packages::new();

        let index = name_package(&arena, root, 24, &mut store, &mut packages).unwrap();
        let package = packages.get(&["constructors"]).unwrap();
        let class_symbol = type_symbol(&mut store, package.scope, "WithConstructor").unwrap();
        let class_scope = index.scope_of(class_symbol).unwrap();
        let constructor_symbol = term_symbol(&mut store, class_scope, "<init>").unwrap();

        assert_eq!(
            store.symbols.get(constructor_symbol).kind,
            SymbolKind::Constructor
        );
        assert_eq!(
            store.symbols.get(constructor_symbol).owner,
            Some(class_symbol)
        );
        assert_eq!(
            store.symbols.get(constructor_symbol).position,
            constructor_position
        );
        assert_eq!(
            store.symbols.get(constructor_symbol).info,
            SymbolInfo::Missing
        );
        assert_eq!(
            store.symbols.get(constructor_symbol).flags,
            SymbolFlags::ERASED
        );
        assert_eq!(
            index.symbol_at(SourceId::from_index(24), constructor),
            Some(constructor_symbol)
        );
    }

    #[test]
    fn malformed_primary_constructor_shape_is_rejected() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let invalid_constructor = arena.alloc(Tree {
            kind: TreeKind::Literal(Literal {
                value: dotty_core::Constant::Unit,
            }),
            position: None,
            ty: (),
        });
        let template = arena.alloc(Tree {
            kind: TreeKind::Template(Template {
                constructor: invalid_constructor,
                parents: vec![],
                self_val: None,
                body: vec![],
                metadata: UntypedTemplateMetadata::default(),
            }),
            position: None,
            ty: (),
        });
        let class_name = TypeName::new(store.names.intern("Broken"));
        let class = arena.alloc(Tree {
            kind: TreeKind::TypeDef(TypeDef {
                name: class_name,
                rhs: template,
                metadata: Modifiers::default(),
                variance: None,
            }),
            position: None,
            ty: (),
        });
        let root = package_with_stat(&mut arena, &mut store, "malformed", vec![class]);

        assert_eq!(
            name_package(&arena, root, 25, &mut store, &mut Packages::new()).unwrap_err(),
            NamerError::MalformedAstShape {
                tree_index: invalid_constructor.index(),
                expected: "DefDef primary constructor",
            }
        );
    }

    #[test]
    fn constructor_parameter_without_param_accessor_is_rejected() {
        let mut store = SemanticStore::new();
        let mut arena = AstArena::<Untyped>::new();
        let parameter = value_parameter(&mut arena, &mut store, "uncategorized", vec![], None);
        let (class, _) = class_definition_with_header(
            &mut arena,
            &mut store,
            "MalformedParameter",
            vec![],
            vec![],
            None,
            vec![],
            vec![vec![parameter]],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "malformedparams", vec![class]);

        assert_eq!(
            name_package(&arena, root, 26, &mut store, &mut Packages::new()).unwrap_err(),
            NamerError::MalformedAstShape {
                tree_index: parameter.index(),
                expected: "constructor ValDef with ParamAccessor metadata",
            }
        );
    }

    #[test]
    fn malformed_package_name_shape_is_rejected() {
        let mut arena = AstArena::<Untyped>::new();
        let name = arena.alloc(Tree {
            kind: TreeKind::Literal(Literal {
                value: dotty_core::Constant::Unit,
            }),
            position: None,
            ty: (),
        });
        let root = package(&mut arena, name, vec![]);

        assert_eq!(
            name_package(
                &arena,
                root,
                7,
                &mut SemanticStore::new(),
                &mut Packages::new(),
            )
            .unwrap_err(),
            NamerError::MalformedAstShape {
                tree_index: name.index(),
                expected: "Ident or qualified Select package name",
            }
        );
    }

    #[test]
    fn duplicate_object_tree_leaves_a_reused_package_scope_intact() {
        let mut store = SemanticStore::new();
        let mut packages = Packages::new();
        let mut arena = AstArena::<Untyped>::new();
        let (prior, _, _) =
            module_definition(&mut arena, &mut store, "Shared", vec![], None, vec![], None);
        let first_root = package_with_stat(&mut arena, &mut store, "existing", vec![prior]);
        name_package(&arena, first_root, 1, &mut store, &mut packages).unwrap();
        let scope = packages.get(&["existing"]).unwrap().scope;
        let name = *dotty_core::TermName::new(store.names.intern("Shared")).as_name();
        let previous_entries = store.scopes.get(scope).lookup_all(&name).to_vec();
        let before = store.checkpoint();

        let (object, _, _) =
            module_definition(&mut arena, &mut store, "Shared", vec![], None, vec![], None);
        let root = package_with_stat(&mut arena, &mut store, "existing", vec![object, object]);
        assert_eq!(
            name_package(&arena, root, 2, &mut store, &mut packages).unwrap_err(),
            NamerError::DuplicateSourceTreeSymbol {
                source: SourceId::from_index(2),
                tree_index: object.index()
            }
        );
        assert_eq!(store.checkpoint(), before);
        assert_eq!(store.scopes.get(scope).lookup_all(&name), previous_entries);
        let TreeKind::PackageDef(package) = &mut arena.get_mut(root).kind else {
            unreachable!()
        };
        package.stats.pop();
        let index = name_package(&arena, root, 2, &mut store, &mut packages).unwrap();
        let retried = index.symbol_at(SourceId::from_index(2), object).unwrap();
        assert_eq!(
            store.scopes.get(scope).lookup_all(&name),
            &[previous_entries[0], retried]
        );
    }

    #[test]
    fn failed_indexing_rolls_back_packages_symbols_scopes_and_scope_entries() {
        let mut store = SemanticStore::new();
        let mut packages = Packages::new();
        packages.enter(&mut store, SymbolOrigin::Builtin, &["existing"]);
        let before = store.checkpoint();

        let mut arena = AstArena::<Untyped>::new();
        let class = class_definition(&mut arena, &mut store, "Leaked", vec![], vec![], None);
        let nested_name = ident(&mut arena, &mut store, "created");
        let nested_package = package(&mut arena, nested_name, vec![]);
        let malformed_name = arena.alloc(Tree {
            kind: TreeKind::Literal(Literal {
                value: dotty_core::Constant::Unit,
            }),
            position: None,
            ty: (),
        });
        let malformed_package = package(&mut arena, malformed_name, vec![]);
        let root = package_with_stat(
            &mut arena,
            &mut store,
            "existing",
            vec![class, nested_package, malformed_package],
        );
        let existing = packages.get(&["existing"]).unwrap();

        assert!(matches!(
            name_package(&arena, root, 22, &mut store, &mut packages),
            Err(NamerError::MalformedAstShape { .. })
        ));

        assert_eq!(store.checkpoint(), before);
        assert_eq!(packages.get(&["existing"]).unwrap(), existing);
        assert!(packages.get(&["existing", "created"]).is_none());
        let leaked_name = TypeName::new(store.names.intern("Leaked"));
        assert!(
            store
                .scopes
                .get(existing.scope)
                .lookup_all(leaked_name.as_name())
                .is_empty()
        );
    }

    #[test]
    fn failed_class_member_scan_rolls_back_constructor_parameter_copies() {
        let mut store = SemanticStore::new();
        let mut packages = Packages::new();
        let before = store.checkpoint();

        let mut arena = AstArena::<Untyped>::new();
        let parameter = value_parameter(
            &mut arena,
            &mut store,
            "x",
            vec![Modifier::ParamAccessor, Modifier::PrivateLocal],
            None,
        );
        let malformed_parameter = arena.alloc(Tree {
            kind: TreeKind::Literal(Literal {
                value: dotty_core::Constant::Unit,
            }),
            position: None,
            ty: (),
        });
        let method = method_definition(
            &mut arena,
            &mut store,
            "broken",
            vec![],
            vec![vec![malformed_parameter]],
            None,
        );
        let (class, _) = class_definition_with_header(
            &mut arena,
            &mut store,
            "C",
            vec![],
            vec![method],
            None,
            vec![],
            vec![vec![parameter]],
            None,
        );
        let root = package_with_stat(&mut arena, &mut store, "rollback", vec![class]);
        let source = SourceId::from_index(101);

        assert_eq!(
            name_compilation_unit(
                &arena,
                root,
                source,
                "Rollback.scala",
                &mut store,
                &mut packages,
            )
            .unwrap_err(),
            NamerError::MalformedAstShape {
                tree_index: malformed_parameter.index(),
                expected: "ValDef method value parameter",
            }
        );

        assert_eq!(store.checkpoint(), before);
        assert!(packages.is_empty());
    }

    #[test]
    fn failed_wrapped_stat_indexing_rolls_back_synthetic_wrapper_symbols() {
        let mut store = SemanticStore::new();
        let mut packages = Packages::new();
        packages.enter(&mut store, SymbolOrigin::Builtin, &["existing"]);
        let before = store.checkpoint();

        let mut arena = AstArena::<Untyped>::new();
        let method = method_definition(&mut arena, &mut store, "f", vec![], vec![], None);
        let malformed_class = class_definition(
            &mut arena,
            &mut store,
            "GivenClass",
            vec![Modifier::Given],
            vec![],
            None,
        );
        let TreeKind::TypeDef(definition) = &arena.get(malformed_class).kind else {
            unreachable!();
        };
        let template = definition.rhs;
        let malformed_constructor = arena.alloc(Tree {
            kind: TreeKind::Literal(Literal {
                value: dotty_core::Constant::Unit,
            }),
            position: None,
            ty: (),
        });
        let TreeKind::Template(template) = &mut arena.get_mut(template).kind else {
            unreachable!();
        };
        template.constructor = malformed_constructor;
        let root = package_with_stat(
            &mut arena,
            &mut store,
            "existing",
            vec![method, malformed_class],
        );
        let existing = packages.get(&["existing"]).unwrap();

        assert!(matches!(
            name_compilation_unit(
                &arena,
                root,
                SourceId::from_index(94),
                "Rollback.scala",
                &mut store,
                &mut packages,
            ),
            Err(NamerError::MalformedAstShape {
                expected: "DefDef primary constructor",
                ..
            })
        ));

        assert_eq!(store.checkpoint(), before);
        assert_eq!(packages.get(&["existing"]).unwrap(), existing);
        assert_eq!(
            term_symbol(&mut store, existing.scope, "Rollback$package"),
            None
        );
        assert_eq!(
            type_symbol(&mut store, existing.scope, "Rollback$package$"),
            None
        );
        assert_eq!(term_symbol(&mut store, existing.scope, "f"), None);
    }
}
