//! Provisional signatures for unfinished calls in a disposable editor revision.
mod constructor;
mod controlled;
use constructor::ConstructorCandidate;
pub use constructor::ProvisionalConstructorSignature;
use std::{collections::HashMap, sync::Arc};

use crate::core::{
    AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId, SymbolId, SymbolKind,
    TreeId, TreeKind, TypeId, Untyped,
};
use crate::parser::{CallArgumentList, SourceCallArguments};
use crate::typer::{ExpressionContext, SourceTyper};
use crate::{
    ClassHeaderBindings, ClassHeaderPhase, MemberSignaturePhase, NamedClassSource,
    NamedClassSources, ParsedSource, SourceMemberTarget, SourceSignatureClause,
    SourceSignatureParameter, SourceSymbolInfo, SourceSymbolSignature, SourceType,
    SyntaxDiagnostic,
};

/// A source overload compatible with the written prefix, retaining its exact
/// declaration identity and any known substitution. Even a sole candidate
/// remains provisional until the enclosing method is checked successfully.
#[derive(Debug)]
pub struct CallSignatureCandidate {
    /// Method identity in the original semantic store.
    pub method: SymbolId,
    /// Source declaration and its written name.
    pub target: SourceMemberTarget,
    /// Unquoted semantic method name.
    pub name: Box<str>,
    /// Initial callable after receiver adaptation and any known method type
    /// substitution, before consuming value clauses, in this disposable session.
    pub ty: TypeId,
    /// Original declaration signature, before receiver or method substitution.
    /// Even a monomorphic method can differ from `ty` through class parameters.
    pub declaration_ty: TypeId,
    /// Declaration signature after adapting the receiver's class arguments,
    /// before substituting the method's own type parameters. For a generic
    /// method this is the exact binder authenticated by known type arguments.
    /// All IDs belong to this disposable semantic revision, not another analysis.
    pub receiver_ty: TypeId,
    /// Known type arguments in binder order, copied from checked evidence or
    /// the typer's provisional explicit candidate preparation.
    /// Empty for a monomorphic method. No argument is inferred from an unfinished
    /// clause; inference must already have succeeded in a completed prefix.
    pub type_arguments: Box<[SourceType]>,
    /// How the known type arguments were obtained. `None` for a monomorphic
    /// method, `Some` only with a complete authenticated substitution.
    pub type_argument_origin: Option<crate::core::TypeArgumentOrigin>,
    /// All value clauses in declaration order, retaining kinds and empty lists.
    pub clauses: Box<[SourceSignatureClause]>,
    /// Declared or inferred result of the candidate.
    pub result: SourceType,
}

/// Alternatives at an insertion point, distinct from a committed
/// [`crate::ResolvedCallSignature`].
#[derive(Debug)]
pub struct CallSignatureCandidates<'a> {
    /// Written slot after the opening parenthesis or most recent comma. For named
    /// arguments, use each candidate's formal ordinal in [`ActiveCallSignature`].
    pub active_parameter: usize,
    /// Compatible overloads in semantic member lookup order. Always nonempty.
    pub candidates: Vec<ActiveCallSignature<'a>>,
}

/// One viable signature and the formal selected by the cursor in that signature.
#[derive(Debug)]
pub struct ActiveCallSignature<'a> {
    /// Borrowed method declaration from this revision.
    pub signature: &'a CallSignatureCandidate,
    /// Zero-based clause selected by the written argument list.
    pub active_clause: usize,
    /// Ordered formal types and names of the active clause.
    pub parameters: &'a [SourceSignatureParameter],
    /// Clause-local formal ordinal, or `None` inside an empty clause.
    pub active_parameter: Option<usize>,
}

impl std::ops::Deref for ActiveCallSignature<'_> {
    type Target = CallSignatureCandidate;
    fn deref(&self) -> &Self::Target {
        self.signature
    }
}

#[derive(Debug)]
struct CandidatePrefix {
    signature: Arc<CallSignatureCandidate>,
    clause: usize,
    prefix: PrefixMatch,
    checked: Option<Box<[usize]>>,
}

#[derive(Debug)]
struct PrefixMatch {
    compatible: usize,
    // Empty for positional lists, whose mapping is the identity.
    named_slots: Vec<SlotHint>,
}

#[derive(Debug)]
struct SlotHint {
    before: Option<usize>,
    bound: Option<usize>,
}

#[derive(Debug)]
struct FileCandidates {
    syntax: Arc<SourceCallArguments>,
    // Recovered applications keep compatible prefixes; completed subapplications
    // keep the exact operand correspondence from their disposable typed session.
    constructors: HashMap<TreeId<Untyped>, ConstructorCandidate>,
    matches: HashMap<TreeId<Untyped>, Vec<CandidatePrefix>>,
}

// Rejected legacy contexts contribute no candidates; interruption must escape
// instead of being mistaken for that ordinary empty-view outcome.
fn recovered_sources<'a>(
    files: impl IntoIterator<Item = &'a NamedClassSource>,
    store: &SemanticStore,
    control: Option<&dyn crate::AnalysisControl>,
) -> Result<Option<NamedClassSources<'a>>, crate::AnalysisCancelled> {
    let result = match control {
        Some(control) => NamedClassSources::new_controlled(files, store, control),
        None => NamedClassSources::new(files, store).map_err(crate::AnalysisError::Failed),
    };
    match result {
        Ok(sources) => Ok(Some(sources)),
        Err(crate::AnalysisError::Cancelled(error)) => Err(error),
        Err(crate::AnalysisError::Failed(_)) => Ok(None),
    }
}

/// Arena-independent candidate information for a single editor revision.
/// No provisional application is added to the compiler's checked call index.
#[derive(Debug, Default)]
pub struct IncompleteCallIndex {
    files: HashMap<SourceId, FileCandidates>,
}

impl IncompleteCallIndex {
    /// Finishes a disposable session after checking its clean source providers.
    /// Pass syntax-error files with their original filenames, bound in the same
    /// interner. File IDs must be unique and disjoint from the clean providers.
    /// Retain syntax diagnostics for publication before passing the parses here.
    ///
    /// Recovered naming and signature preparation use the consumed store and
    /// packages. Only owned candidate data escapes. Unavailable declarations,
    /// rejected contexts and unsupported calls contribute no candidates.
    /// Provider signatures must already be completed or classified. Providers may
    /// include admitted recovered sources; those files are never named again.
    /// Accessible source methods
    /// with known value clauses and supported owned parameter/result types are
    /// supported for unqualified calls and explicit receivers. Generic methods
    /// require explicit type arguments or inference in a completed earlier clause.
    /// Explicit arguments can prepare several overload candidates; written value
    /// prefixes filter them without selecting a checked callee. The full
    /// substituted signature and its original binder are retained.
    /// The written
    /// arguments and any receiver are typed in their lexical
    /// context, including inside the initializer of an ordinary local `val` or
    /// `var`. Earlier statements in each enclosing block are typed in order.
    /// Unsupported scopes or ill-typed preceding statements suppress candidates.
    /// Filtering uses value-type conformance and permits empty clauses without a formal at the active
    /// slot. The probe uses source declarations and types available in this
    /// session and performs no external classpath loading.
    pub fn build<'a>(
        providers: &NamedClassSources<'_>,
        unfinished: impl IntoIterator<Item = (&'a str, ParsedSource<SyntaxDiagnostic>)>,
        store: SemanticStore,
        defs: Definitions,
        packages: Packages,
    ) -> Self {
        Self::build_with_control(providers, unfinished, store, defs, packages, None)
            .expect("an uncontrolled candidate build cannot be cancelled")
    }

    /// Builds the same provisional views as [`Self::build`] with cooperative
    /// control during recovered-file preparation, signature phases and typing
    /// probes and requested provider navigation. Complete navigation data may
    /// remain cached in borrowed source files after interruption. Recovered
    /// naming checks inside its transaction, and recovered-file
    /// declaration collections use controlled indexing. Legacy recovered class
    /// projection also observes control. Individual naming/projection helpers
    /// and iterator callbacks finish between checks.
    /// No scan or parse runs here.
    ///
    /// Consumes the same-session disposable store/packages on every outcome.
    /// Interruption drops all in-progress views and returns no partial index;
    /// keep checked indexes separately and retry in a fresh semantic session.
    /// Cancellation is operational control, never an empty candidate success.
    pub fn build_controlled<'a>(
        providers: &NamedClassSources<'_>,
        unfinished: impl IntoIterator<Item = (&'a str, ParsedSource<SyntaxDiagnostic>)>,
        store: SemanticStore,
        defs: Definitions,
        packages: Packages,
        control: Arc<dyn crate::AnalysisControl>,
    ) -> Result<Self, crate::AnalysisCancelled> {
        Self::build_with_control(providers, unfinished, store, defs, packages, Some(control))
    }

    fn build_with_control<'a>(
        providers: &NamedClassSources<'_>,
        unfinished: impl IntoIterator<Item = (&'a str, ParsedSource<SyntaxDiagnostic>)>,
        mut store: SemanticStore,
        defs: Definitions,
        mut packages: Packages,
        control: crate::analysis_control::Control,
    ) -> Result<Self, crate::AnalysisCancelled> {
        crate::analysis_control::check(control.as_deref())?;
        let mut files = Vec::new();
        for (filename, parsed) in unfinished {
            crate::analysis_control::check(control.as_deref())?;
            if parsed.diagnostics.is_empty()
                || parsed
                    .syntax
                    .call_arguments
                    .unfinished_lists()
                    .next()
                    .is_none()
            {
                continue;
            }
            let status = crate::namer::SourceParseStatus::Recovered;
            let named = match &control {
                Some(control) => match parsed.name_with_status_controlled(
                    filename,
                    &mut store,
                    &mut packages,
                    status,
                    control.as_ref(),
                ) {
                    Ok(named) => Ok(named),
                    Err(crate::AnalysisError::Cancelled(error)) => return Err(error),
                    Err(crate::AnalysisError::Failed(error)) => Err(error),
                },
                None => parsed.name_with_status(filename, &mut store, &mut packages, status),
            };
            if let Ok(named) = named {
                let projected = match &control {
                    None => named.project_classes(&store).ok(),
                    Some(control) => {
                        match named.project_classes_controlled(&store, control.as_ref()) {
                            Ok(projected) => Some(projected),
                            Err(crate::ClassProjectionError {
                                error: crate::AnalysisError::Cancelled(error),
                                ..
                            }) => return Err(error),
                            Err(_) => None,
                        }
                    }
                };
                if let Some(projected) = projected {
                    files.push(projected.file);
                }
            }
        }
        let index = Self::default();
        if files.is_empty() {
            return Self::capture(
                providers,
                providers
                    .files()
                    .filter(|f| !f.recovered_bodies().is_empty()),
                store,
                defs,
                packages,
                control,
            );
        }
        let Some(recovered) = recovered_sources(&files, &store, control.as_deref())? else {
            return Ok(index);
        };
        let mut arena = AstArena::new();
        let mut bindings = ClassHeaderBindings::default();
        let mut headers = if control.is_some() {
            ClassHeaderPhase::begin(
                &recovered,
                &mut store,
                defs,
                &packages,
                &mut arena,
                &mut bindings,
            )
        } else {
            ClassHeaderPhase::prepare(
                &recovered,
                &mut store,
                defs,
                &packages,
                &mut arena,
                &mut bindings,
            )
        };
        if let Some(control) = &control {
            headers.prepare_constructors_controlled(NoResolver, control.clone())?;
            headers.complete_all_controlled(control.clone())?;
        } else {
            headers.complete_all();
        }
        let ready = headers.finish().ready;
        if let Ok(selection) = recovered.member_signatures(ready, &store) {
            let mut members = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
            if let Some(control) = &control {
                members.complete_all_controlled(NoResolver, control.clone())?;
            } else {
                members.complete_all(NoResolver);
            }
        }
        let Some(all) =
            recovered_sources(providers.files().chain(&files), &store, control.as_deref())?
        else {
            return Ok(index);
        };
        let legacy: std::collections::HashSet<_> =
            files.iter().map(NamedClassSource::source).collect();
        Self::capture(
            &all,
            all.files().filter(|file| {
                legacy.contains(&file.source()) || !file.recovered_bodies().is_empty()
            }),
            store,
            defs,
            packages,
            control,
        )
    }

    /// Captures provisional call views from already named recovered sources in
    /// this exact session. Run header/member classification and body checking
    /// first, then build the checked member index before consuming the store here.
    /// No source is parsed or named again. Only files with recorded recovered
    /// method bodies are inspected. Unavailable signatures/contexts contribute
    /// no candidates. Original syntax findings remain the caller's reports.
    /// All symbol/tree IDs must belong to these unmodified sources and stores.
    /// Owned views can outlive them; no provisional mapping becomes committed.
    pub fn from_named_sources(
        sources: &NamedClassSources<'_>,
        store: SemanticStore,
        defs: Definitions,
        packages: Packages,
    ) -> Self {
        Self::capture(
            sources,
            sources
                .files()
                .filter(|file| !file.recovered_bodies().is_empty()),
            store,
            defs,
            packages,
            None,
        )
        .expect("an uncontrolled candidate capture cannot be cancelled")
    }

    /// Captures already named recovered calls with [`Self::build_controlled`]'s
    /// owned/disposable-session cancellation contract. Polls between files and
    /// unfinished lists and inside lexical-prefix/operand typing. Uses the exact
    /// original sources without naming them again; semantic rejection continues
    /// to omit candidates, while cancellation returns `Err`.
    pub fn from_named_sources_controlled(
        sources: &NamedClassSources<'_>,
        store: SemanticStore,
        defs: Definitions,
        packages: Packages,
        control: Arc<dyn crate::AnalysisControl>,
    ) -> Result<Self, crate::AnalysisCancelled> {
        Self::capture(
            sources,
            sources.files().filter(|f| !f.recovered_bodies().is_empty()),
            store,
            defs,
            packages,
            Some(control),
        )
    }

    fn capture<'a>(
        all: &NamedClassSources<'_>,
        files: impl IntoIterator<Item = &'a NamedClassSource>,
        mut store: SemanticStore,
        defs: Definitions,
        packages: Packages,
        control: crate::analysis_control::Control,
    ) -> Result<Self, crate::AnalysisCancelled> {
        crate::analysis_control::check(control.as_deref())?;
        let navigation = controlled::Navigation::new(control.as_deref());
        let mut index = Self::default();
        for file in files {
            crate::analysis_control::check(control.as_deref())?;
            let syntax = &file.named().syntax().call_arguments;
            // Both iterators are in source order. Use the callee token to
            // locate a method even when the closing parenthesis is missing.
            // The typer checks ancestry using the actual application tree.
            let mut methods = file
                .classes()
                .iter()
                .flat_map(|c| c.methods())
                .filter_map(|m| Some((file.ast().get(m.tree).position?.span().range(), m.symbol)))
                .peekable();
            let typer = SourceTyper::new(
                file.ast(),
                file.source(),
                file.index(),
                &mut store,
                defs,
                &packages,
            );
            let mut typer = controlled::ProbeTyper::new(typer, &control);
            let parent_owners: HashMap<_, _> = file
                .classes()
                .iter()
                .filter_map(|class| {
                    let [parent] = class.parents.as_slice() else {
                        return None;
                    };
                    Some((*parent, class.symbol))
                })
                .collect();
            let mut constructors = HashMap::new();
            let mut matches = HashMap::new();
            for list in syntax.unfinished_lists() {
                crate::analysis_control::check(control.as_deref())?;
                if list.constructor.is_some() && !list.regular {
                    continue;
                }
                let Some(tree) = list.unfinished else {
                    continue;
                };
                let allocation = match list.constructor {
                    Some(crate::parser::ConstructorSyntax::Allocation(name)) => Some(name),
                    Some(crate::parser::ConstructorSyntax::DirectParent(_)) => {
                        if let Some(&child) = parent_owners.get(&tree)
                            && let Ok(Some(Some(candidate))) =
                                typer.inspect_parent_arguments(child, tree, |probe, context| {
                                    ConstructorCandidate::capture(
                                        file,
                                        list,
                                        all,
                                        probe,
                                        context,
                                        crate::SourceConstructorUse::DirectParent { child },
                                    )
                                })
                        {
                            constructors.insert(tree, candidate);
                        }
                        continue;
                    }
                    None => None,
                };
                let owner_offset = allocation
                    .or(list.callee)
                    .map_or(list.range.start(), |name| name.start());
                while methods
                    .peek()
                    .is_some_and(|(range, _)| range.end() <= owner_offset)
                {
                    methods.next();
                }
                let Some(&(range, owner)) = methods.peek() else {
                    continue;
                };
                if !range.contains(owner_offset) {
                    continue;
                }
                if allocation.is_some() {
                    if let Ok(Some(Some(candidate))) =
                        typer.inspect_method_expression(owner, tree, |probe, context| {
                            ConstructorCandidate::capture(
                                file,
                                list,
                                all,
                                probe,
                                context,
                                crate::SourceConstructorUse::Allocation,
                            )
                        })
                    {
                        constructors.insert(tree, candidate);
                    }
                    continue;
                }
                if let Ok(Some((found, completed))) =
                    typer.inspect_method_expression(owner, tree, |probe, context| {
                        let found = if matches!(&file.ast().get(tree).kind,
                            TreeKind::Apply(call) if matches!(file.ast().get(call.function).kind, TreeKind::Apply(_))) {
                            progressed_candidates(file, tree, list, all, &navigation, probe, context)
                        } else {
                            prefix_candidates(file, tree, list, all, &navigation, probe, context)
                        };
                        if navigation.check().is_err() { return (None, Vec::new()); }
                        let mut signatures = HashMap::new();
                        if let Some(found) = &found
                            && found.len() == 1
                            && let Some(chain) = crate::core::ast::SourceApplicationChain::capture(file.ast(), file.source(), tree)
                        {
                            signatures.insert(chain.applications()[0], Arc::clone(&found[0].signature));
                        }
                        let completed = completed_candidates(file, all, &navigation, probe, &mut signatures);
                        (found, completed)
                    })
                {
                    for (application, candidate) in completed {
                        matches.entry(application).or_insert_with(|| vec![candidate]);
                    }
                    if let Some(found) = found { matches.insert(tree, found); }
                }
            }
            navigation.check()?;
            index.files.insert(
                file.source(),
                FileCandidates {
                    syntax: Arc::clone(syntax),
                    constructors,
                    matches,
                },
            );
        }
        navigation.check()?;
        Ok(index)
    }

    /// Looks up the source primary constructor at a UTF-8 insertion point after
    /// an unfinished `new C(` inside a method or a direct `extends C(` header.
    /// Parent operands are inspected in the uninitialized child constructor context.
    /// Requires a public constructor with
    /// a single required parameter list and supported structural types in this revision.
    /// Generic allocations require explicit owner arguments and positional operands;
    /// parameters and instance retain the typer's concrete substitution. Raw generic
    /// construction does not infer from unfinished operands. No candidate certifies
    /// the unfinished application or creates committed navigation.
    /// Completed operands constrain the prefix up to the cursor. Named labels
    /// select their declared ordinal, including before a value has been entered.
    pub fn primary_constructor_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<ProvisionalConstructorSignature<'_>> {
        let file = self.files.get(&source)?;
        let list = file.syntax.unfinished_at(offset)?;
        let candidate = file.constructors.get(&list.application)?;
        let cursor = PrefixCursor::new(list, offset)?;
        Some(candidate.at(cursor.formal(&candidate.prefix, candidate.parameters.len())?))
    }

    /// Returns the innermost supported list's alternatives in this recovered revision.
    /// Unfinished lists use only complete operands ending at or before the UTF-8
    /// insertion offset. Completed subapplications typed during inspection use
    /// their exact committed operand correspondence, including earlier clauses
    /// and nested calls. Their enclosing method remains provisional. Failed or
    /// ambiguous completed prefixes and exhausted arity yield `None`. Once the
    /// file parses cleanly, use [`crate::ResolvedMemberIndex::call_signature_at`].
    /// A unique non-polymorphic by-name candidate compares operands with each
    /// formal's result type. Repeated candidates, named by-name arguments and
    /// overload sets containing non-strict modes are outside this query. A
    /// generic prefix with by-name clauses requires actual checked instantiation
    /// evidence from an earlier completed application. Completed operands use
    /// the typer's expected-type adaptation, preserving literal singleton values
    /// when a candidate requires them; no inference is repeated by the client.
    pub fn at(&self, source: SourceId, offset: u32) -> Option<CallSignatureCandidates<'_>> {
        let file = self.files.get(&source)?;
        let list = file
            .syntax
            .unfinished_at(offset)
            .or_else(|| file.syntax.at(offset))?;
        let cursor = PrefixCursor::new(list, offset)?;
        let candidates: Vec<_> = file
            .matches
            .get(&list.application)?
            .iter()
            .filter_map(|c| {
                let parameters = &c.signature.clauses.get(c.clause)?.parameters;
                let formal = if let Some(mapping) = &c.checked {
                    if list.arguments.is_empty() {
                        None
                    } else {
                        Some(*mapping.get(list.argument_index(offset)?)?)
                    }
                } else {
                    cursor.parameter(&c.prefix, parameters.len())?
                };
                Some(ActiveCallSignature {
                    signature: &c.signature,
                    active_clause: c.clause,
                    parameters,
                    active_parameter: formal,
                })
            })
            .collect();
        (!candidates.is_empty()).then_some(CallSignatureCandidates {
            active_parameter: cursor.slot,
            candidates,
        })
    }
}

struct PrefixCursor {
    slot: usize,
    written: usize,
    before_operand: bool,
    empty: bool,
}

impl PrefixCursor {
    fn new(list: &CallArgumentList, offset: u32) -> Option<Self> {
        let active_parameter = list.slot_at(offset)?;
        let written = list
            .arguments
            .partition_point(|range| range.end() <= offset);
        let before_operand = list
            .named_arguments
            .binary_search_by_key(&active_parameter, |label| label.written)
            .ok()
            .map_or_else(
                || {
                    list.arguments
                        .get(active_parameter)
                        .is_none_or(|arg| offset < arg.start())
                },
                |i| offset < list.named_arguments[i].label.start(),
            );
        Some(Self {
            slot: active_parameter,
            written,
            before_operand,
            empty: list.arguments.is_empty() && list.named_arguments.is_empty(),
        })
    }

    fn parameter(&self, prefix: &PrefixMatch, parameter_count: usize) -> Option<Option<usize>> {
        if parameter_count == 0
            && self.empty
            && self.slot == 0
            && self.written == 0
            && prefix.named_slots.is_empty()
        {
            return Some(None);
        }
        self.formal(prefix, parameter_count).map(Some)
    }

    fn formal(&self, prefix: &PrefixMatch, parameter_count: usize) -> Option<usize> {
        if self.written > prefix.compatible {
            return None;
        }
        if prefix.named_slots.is_empty() {
            return (self.slot < parameter_count).then_some(self.slot);
        }
        let hint = prefix.named_slots.get(self.slot)?;
        if self.before_operand {
            hint.before
        } else {
            hint.bound
        }
    }
}

fn value_type(
    typer: &mut SourceTyper<'_>,
    tree: TreeId<Untyped>,
    context: ExpressionContext,
) -> Option<TypeId> {
    let typed = typer.type_expression(tree, context).ok()?;
    typer
        .widen_expression_type(typer.typed_ast().get(typed).ty)
        .ok()
}

fn prefix_candidates(
    file: &NamedClassSource,
    tree: TreeId<Untyped>,
    list: &CallArgumentList,
    all: &NamedClassSources<'_>,
    navigation: &controlled::Navigation<'_>,
    typer: &mut SourceTyper<'_>,
    context: ExpressionContext,
) -> Option<Vec<CandidatePrefix>> {
    list.callee?;
    let TreeKind::Apply(app) = &file.ast().get(tree).kind else {
        return None;
    };
    if matches!(file.ast().get(app.function).kind, TreeKind::TypeApply(_)) {
        return explicit_candidates(file, tree, list, all, navigation, typer, context);
    }
    let methods = match &file.ast().get(app.function).kind {
        TreeKind::Ident(_) => {
            let bucket = typer
                .lookup_identifier_candidates(app.function, context)
                .ok()?;
            // A value in the winning scope can shadow every class overload.
            if bucket
                .iter()
                .any(|&id| typer.store().symbols.get(id).kind != SymbolKind::Method)
            {
                return None;
            }
            bucket
                .into_iter()
                .map(|symbol| (symbol, None))
                .collect::<Vec<_>>()
        }
        TreeKind::Select(select) => {
            let receiver = value_type(typer, select.qualifier, context)?;
            typer
                .lookup_members(receiver, select.name)
                .ok()?
                .into_iter()
                .map(|member| (member.symbol, Some(member)))
                .collect()
        }
        _ => return None,
    };
    let methods: Vec<_> = methods
        .into_iter()
        .filter(|(method, _)| {
            typer
                .is_member_accessible_at(*method, app.function, context)
                .unwrap_or(false)
        })
        .collect();
    let overloaded = methods.len() > 1;
    let prefix = written_types(typer, context, file, list, &app.args);
    let mut found = Vec::new();
    for (method, member) in methods {
        navigation.check().ok()?;
        let receiver_ty = match member {
            Some(member) => match typer.member_type_on(&member) {
                Ok(ty) => Some(ty),
                Err(_) => continue,
            },
            None => None,
        };
        let callable = receiver_ty.or_else(|| match typer.store().symbols.info(method) {
            crate::core::SymbolInfo::Complete(ty) => Some(*ty),
            _ => None,
        });
        if overloaded && callable.is_none_or(|ty| has_non_strict_formal(typer.store(), ty)) {
            return None;
        }
        let Some(signature) =
            candidate_signature(method, receiver_ty, None, all, navigation, typer.store())
        else {
            continue;
        };
        let Some(clause) = signature.clauses.first() else {
            continue;
        };
        if !clause_accepts(list, clause.kind) {
            continue;
        }
        if !list.named_arguments.is_empty() && signature_has_by_name(&signature) {
            continue;
        }
        let prefix = PrefixMatch::new(list, &clause.parameters, &prefix, typer);
        found.push(CandidatePrefix {
            signature,
            clause: 0,
            prefix,
            checked: None,
        });
    }
    Some(found)
}

fn signature_has_by_name(signature: &CallSignatureCandidate) -> bool {
    signature
        .clauses
        .iter()
        .flat_map(|c| c.parameters.iter())
        .any(|p| matches!(p.ty.kind, crate::SourceTypeKind::ByName { .. }))
}

// A non-strict overload cannot be discarded merely because its owned view is
// unavailable. Keep the whole provisional set unsupported, as the normal typer
// does for these modes. Unknown or oversized signatures also fail closed.
fn has_non_strict_formal(store: &SemanticStore, mut ty: TypeId) -> bool {
    for _ in 0..64 {
        match store.types.try_get(ty) {
            Some(crate::core::Type::Poly(poly)) => ty = poly.result,
            Some(crate::core::Type::Method(method)) => {
                if method.params.iter().any(|p| {
                    p.erased
                        || p.varargs
                        || matches!(
                            store.types.try_get(p.ty),
                            Some(crate::core::Type::ByName { .. })
                        )
                }) {
                    return true;
                }
                ty = method.result;
            }
            Some(_) => return false,
            None => return true,
        }
    }
    true
}

enum CandidateSubstitution<'a> {
    Checked(&'a crate::core::MethodInstantiation),
    Explicit(&'a crate::typer::ExplicitTypeApplicationCandidate),
}

fn candidate_signature(
    method: SymbolId,
    receiver_ty: Option<TypeId>,
    instantiation: Option<&crate::core::MethodInstantiation>,
    all: &NamedClassSources<'_>,
    navigation: &controlled::Navigation<'_>,
    store: &SemanticStore,
) -> Option<Arc<CallSignatureCandidate>> {
    capture_candidate_signature(
        method,
        receiver_ty,
        instantiation.map(CandidateSubstitution::Checked),
        all,
        navigation,
        store,
    )
}

fn capture_candidate_signature(
    method: SymbolId,
    receiver_ty: Option<TypeId>,
    instantiation: Option<CandidateSubstitution<'_>>,
    all: &NamedClassSources<'_>,
    navigation: &controlled::Navigation<'_>,
    store: &SemanticStore,
) -> Option<Arc<CallSignatureCandidate>> {
    let (provider, _) = all.declaration(method)?;
    let target = navigation
        .get(provider)?
        .target(provider.source(), method)?;
    let crate::core::SymbolInfo::Complete(declaration_ty) = *store.symbols.info(method) else {
        return None;
    };
    let receiver_ty = receiver_ty.unwrap_or(declaration_ty);
    let SourceSymbolInfo {
        name,
        signature:
            SourceSymbolSignature::Method {
                ty,
                type_parameters,
                clauses,
                result,
            },
    } = SourceSymbolInfo::capture_type(store, method, receiver_ty)?
    else {
        return None;
    };
    // Retaining a declaration with a repeated formal does not certify
    // sequence adaptation or an unfinished repeated application.
    if clauses
        .iter()
        .flat_map(|c| c.parameters.iter())
        .any(|p| p.varargs)
    {
        return None;
    }
    if !type_parameters.is_empty()
        && clauses
            .iter()
            .flat_map(|c| c.parameters.iter())
            .any(|p| matches!(p.ty.kind, crate::SourceTypeKind::ByName { .. }))
        && !matches!(&instantiation, Some(CandidateSubstitution::Checked(_)))
    {
        return None;
    }
    let substitution = match instantiation {
        Some(CandidateSubstitution::Checked(e)) => {
            Some((e.binder, e.callable, e.arguments.as_ref(), e.origin))
        }
        Some(CandidateSubstitution::Explicit(e)) => Some((
            e.receiver_type,
            *e.callable.as_ref().ok()?,
            e.arguments.as_ref(),
            crate::core::TypeArgumentOrigin::Explicit,
        )),
        None => None,
    };
    let (ty, clauses, result, type_arguments, type_argument_origin) = match substitution {
        Some((binder, callable, arguments, origin))
            if binder == ty
                && !type_parameters.is_empty()
                && type_parameters.len() == arguments.len() =>
        {
            let (clauses, result) =
                crate::source_symbol_info::capture_clauses(store, method, callable)?;
            let arguments = arguments
                .iter()
                .map(|&ty| SourceType::capture(store, ty).ok())
                .collect::<Option<Box<[_]>>>()?;
            (callable, clauses, result, arguments, Some(origin))
        }
        None if type_parameters.is_empty() => (ty, clauses, result, Box::default(), None),
        _ => return None,
    };
    Some(Arc::new(CallSignatureCandidate {
        method,
        target,
        name,
        ty,
        declaration_ty,
        receiver_ty,
        type_arguments,
        type_argument_origin,
        clauses,
        result,
    }))
}

fn explicit_candidates(
    file: &NamedClassSource,
    tree: TreeId<Untyped>,
    list: &CallArgumentList,
    all: &NamedClassSources<'_>,
    navigation: &controlled::Navigation<'_>,
    typer: &mut SourceTyper<'_>,
    context: ExpressionContext,
) -> Option<Vec<CandidatePrefix>> {
    let TreeKind::Apply(app) = &file.ast().get(tree).kind else {
        return None;
    };
    let candidates = typer
        .explicit_type_application_candidates(app.function, context)
        .ok()?;
    let viable: Vec<_> = candidates.iter().filter(|c| c.callable.is_ok()).collect();
    if viable.len() > 1
        && viable
            .iter()
            .any(|c| has_non_strict_formal(typer.store(), c.receiver_type))
    {
        return None;
    }
    let types = written_types(typer, context, file, list, &app.args);
    let mut found = Vec::new();
    for candidate in &candidates {
        navigation.check().ok()?;
        let Some(signature) = capture_candidate_signature(
            candidate.method,
            Some(candidate.receiver_type),
            Some(CandidateSubstitution::Explicit(candidate)),
            all,
            navigation,
            typer.store(),
        ) else {
            continue;
        };
        let Some(clause) = signature.clauses.first() else {
            continue;
        };
        if !clause_accepts(list, clause.kind) {
            continue;
        }
        let prefix = PrefixMatch::new(list, &clause.parameters, &types, typer);
        found.push(CandidatePrefix {
            signature,
            clause: 0,
            prefix,
            checked: None,
        });
    }
    Some(found)
}

fn progressed_candidates(
    file: &NamedClassSource,
    tree: TreeId<Untyped>,
    list: &CallArgumentList,
    all: &NamedClassSources<'_>,
    navigation: &controlled::Navigation<'_>,
    typer: &mut SourceTyper<'_>,
    context: ExpressionContext,
) -> Option<Vec<CandidatePrefix>> {
    let chain = crate::core::ast::SourceApplicationChain::capture(file.ast(), file.source(), tree)?;
    let clause = chain.applications().len().checked_sub(1)?;
    let previous = *chain.applications().get(clause.checked_sub(1)?)?;
    let function = typer.type_application_function(tree, context).ok()?;
    let remaining = typer
        .widen_expression_type(typer.typed_ast().get(function).ty)
        .ok()?;
    let checked = crate::source_call_bindings::checked_application_with_bindings(
        previous,
        file.source(),
        file.ast(),
        typer.typed_ast(),
        crate::source_call_bindings::CallBindings::live(typer),
        typer.store(),
    )?;
    let signature = candidate_signature(
        checked.method,
        Some(checked.instantiation.map_or(checked.callable, |e| e.binder)),
        checked.instantiation,
        all,
        navigation,
        typer.store(),
    )?;
    let current = signature.clauses.get(clause)?;
    if current.ty != remaining || !clause_accepts(list, current.kind) {
        return None;
    }
    // Named later lists remain outside the normal typer's supported subset.
    if !list.named_arguments.is_empty() {
        return None;
    }
    let prefix = written_types(
        typer,
        context,
        file,
        list,
        match &file.ast().get(tree).kind {
            TreeKind::Apply(call) => &call.args,
            _ => return None,
        },
    );
    let prefix = PrefixMatch::new(list, &current.parameters, &prefix, typer);
    Some(vec![CandidatePrefix {
        signature,
        clause,
        prefix,
        checked: None,
    }])
}

fn completed_candidates(
    file: &NamedClassSource,
    all: &NamedClassSources<'_>,
    navigation: &controlled::Navigation<'_>,
    typer: &SourceTyper<'_>,
    signatures: &mut HashMap<TreeId<Untyped>, Arc<CallSignatureCandidate>>,
) -> Vec<(TreeId<Untyped>, CandidatePrefix)> {
    let mut found = Vec::new();
    for list in file
        .named()
        .syntax()
        .call_arguments
        .iter()
        .filter(|list| list.unfinished.is_none() && list.constructor.is_none())
    {
        if navigation.check().is_err() {
            break;
        }
        let Some(checked) = crate::source_call_bindings::checked_application_with_bindings(
            list.application,
            file.source(),
            file.ast(),
            typer.typed_ast(),
            crate::source_call_bindings::CallBindings::live(typer),
            typer.store(),
        ) else {
            continue;
        };
        let signature = if let Some(signature) = signatures.get(&checked.first) {
            Arc::clone(signature)
        } else {
            let Some(signature) = candidate_signature(
                checked.method,
                Some(checked.instantiation.map_or(checked.callable, |e| e.binder)),
                checked.instantiation,
                all,
                navigation,
                typer.store(),
            ) else {
                continue;
            };
            signatures.insert(checked.first, Arc::clone(&signature));
            signature
        };
        let Some(clause) = signature.clauses.get(checked.clause) else {
            continue;
        };
        let mapping = if let Some(binding) = checked.binding {
            binding.written_to_formal.clone()
        } else {
            (0..list.arguments.len()).collect()
        };
        if mapping
            .iter()
            .any(|&formal| formal >= clause.parameters.len())
        {
            continue;
        }
        found.push((
            list.application,
            CandidatePrefix {
                signature,
                clause: checked.clause,
                prefix: PrefixMatch {
                    compatible: list.arguments.len(),
                    named_slots: Vec::new(),
                },
                checked: Some(mapping),
            },
        ));
    }
    found
}

fn written_types(
    typer: &mut SourceTyper<'_>,
    context: ExpressionContext,
    file: &NamedClassSource,
    list: &CallArgumentList,
    args: &[TreeId<Untyped>],
) -> Vec<TypeId> {
    args.iter()
        .take(list.arguments.len())
        .map_while(|&arg| {
            let value = match &file.ast().get(arg).kind {
                TreeKind::NamedArg(named) => named.arg,
                _ => arg,
            };
            let typed = typer.type_expression(value, context).ok()?;
            Some(typer.typed_ast().get(typed).ty)
        })
        .collect()
}

impl PrefixMatch {
    fn new(
        list: &CallArgumentList,
        parameters: &[SourceSignatureParameter],
        prefix: &[TypeId],
        typer: &mut SourceTyper<'_>,
    ) -> Self {
        let named_slots = if list.named_arguments.is_empty() {
            Vec::new()
        } else {
            candidate_slots(list, parameters)
        };
        let compatible = prefix
            .iter()
            .enumerate()
            .take_while(|(written, arg)| {
                let formal = if list.named_arguments.is_empty() {
                    Some(*written)
                } else {
                    named_slots.get(*written).and_then(|hint| hint.bound)
                };
                formal.and_then(|i| parameters.get(i)).is_some_and(|p| {
                    let expected = match &p.ty.kind {
                        crate::SourceTypeKind::ByName { result } => result.ty,
                        _ => p.ty.ty,
                    };
                    typer
                        .expression_type_for_expected(**arg, expected)
                        .ok()
                        .is_some_and(|actual| typer.conforms(actual, expected).unwrap_or(false))
                })
            })
            .count();
        Self {
            compatible,
            named_slots,
        }
    }
}

fn candidate_slots(
    list: &CallArgumentList,
    parameters: &[SourceSignatureParameter],
) -> Vec<SlotHint> {
    let ordinals: HashMap<_, _> = parameters
        .iter()
        .enumerate()
        .map(|(i, p)| (&*p.name, i))
        .collect();
    let mut order = crate::typer::ArgumentSlots::new(parameters.len());
    let mut labels = list.named_arguments.iter().peekable();
    let mut hints = Vec::new();
    for written in 0..=list.arguments.len() {
        let before = order.next_unfilled();
        let bound = if let Some(label) = labels.next_if(|a| a.written == written) {
            ordinals
                .get(&*label.name)
                .and_then(|ordinal| order.bind(Some(*ordinal)).ok())
        } else if written == list.arguments.len() {
            before
        } else {
            order.bind(None).ok()
        };
        hints.push(SlotHint { before, bound });
        if bound.is_none() {
            break;
        }
    }
    hints
}

fn clause_accepts(list: &CallArgumentList, kind: crate::core::MethodKind) -> bool {
    use crate::core::MethodKind;
    if list.regular {
        matches!(kind, MethodKind::Plain | MethodKind::Implicit)
    } else {
        matches!(kind, MethodKind::Contextual | MethodKind::Implicit)
    }
}
