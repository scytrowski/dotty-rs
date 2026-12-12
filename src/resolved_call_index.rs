//! Retained declaration and usage sites for source symbols in one revision.
use std::collections::HashMap;

use crate::core::{
    AstArena, SemanticStore, SourceId, SourceSpan, Span, SymbolId, SymbolKind, Typed,
};
use crate::source_declarations::DeclarationDiagnostic;
use crate::source_field_access::TermAccess;
use crate::source_parameters::ParameterDeclaration;
use crate::{
    CheckedClassBodies, NamedClassSources, ResolvedFieldAccess, ResolvedSourceCall,
    SourceMemberTarget, SourceMethodParameter, SourceMethodTarget,
};

#[derive(Debug)]
struct IndexedFile {
    call_arguments: std::sync::Arc<crate::parser::SourceCallArguments>,
    constructor_types: Vec<crate::ResolvedConstructorType>,
    method_types: Vec<crate::ResolvedMethodType>,
    type_references: Vec<crate::ResolvedTypeReference>,
    type_parameter_declarations: Vec<(SymbolId, SourceMemberTarget)>,
    constructions: Vec<crate::ResolvedSourceConstruction>,
    parents: Vec<ResolvedSourceParent>,
    class_declarations: Vec<(SymbolId, SourceMemberTarget)>,
    locals: Vec<(SymbolId, SourceMemberTarget)>,
    local_uses: Vec<(SourceSpan, (usize, crate::ValueAccessKind))>,
    parameters: Vec<ParameterDeclaration>,
    parameter_uses: Vec<(SourceSpan, usize)>,
    argument_labels: Vec<(SourceSpan, ParameterDeclaration)>,
    construction_arguments: HashMap<u32, crate::ResolvedConstructionArguments>,
    construction_lists: HashMap<u32, u32>,
    calls: Vec<ResolvedSourceCall>,
    resolved_arguments: HashMap<u32, crate::ResolvedCallArguments>,
    first_arguments: HashMap<u32, u32>,
    instantiations: HashMap<u32, crate::ResolvedCallInstantiation>,
    member_types: HashMap<u32, crate::ResolvedMemberType>,
    fields: Vec<ResolvedFieldAccess>,
    field_declarations: Vec<(SymbolId, SourceMemberTarget)>,
    method_declarations: Vec<(SymbolId, SourceMethodTarget)>,
}

/// One written direct parent of an ordinary class in the selected sources.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedSourceParent {
    /// Canonical source class whose header was completed in this session.
    pub child: SymbolId,
    /// Canonical source superclass from the completed class information.
    pub parent: SymbolId,
    /// Exact written type name following `extends`, excluding its argument list.
    pub origin: SourceSpan,
    /// Declaration and name token of the superclass in the same revision.
    pub target: SourceMemberTarget,
}

/// Selected declaration and argument-to-parameter correspondence for a checked
/// method call, including receiver and method type substitution. All names and
/// types borrow the retained revision index.
#[derive(Debug)]
pub struct ResolvedCallSignature<'a> {
    /// Exact source overload, its written use, and its declaration.
    pub call: ResolvedSourceCall,
    /// Semantic name of the method.
    pub name: &'a str,
    /// Exact callable type used by the first value application. For generic calls
    /// this is the completed substitution result in the original semantic arena.
    pub ty: crate::core::TypeId,
    /// The completed generic substitution for this use, or `None` for a
    /// monomorphic method. The original declaration remains in `symbol_info_at`.
    pub instantiation: Option<&'a crate::ResolvedCallInstantiation>,
    /// All value clauses of the selected signature after any type substitution.
    pub clauses: &'a [crate::SourceSignatureClause],
    /// Zero-based declaration clause selected by the written argument list.
    pub active_clause: usize,
    /// Formal names and types of the active clause in declaration order.
    pub parameters: &'a [crate::SourceSignatureParameter],
    /// Omitted formals with their canonical getters in declaration order. Empty when all were supplied.
    pub defaulted: &'a [crate::ResolvedDefaultArgument],
    /// Result of the selected signature after any type substitution.
    pub result: &'a crate::SourceType,
    /// Parentheses and argument expression ranges in the calling file.
    pub arguments: &'a crate::parser::CallArgumentList,
    /// Zero-based formal ordinal within the active clause for the written operand at the cursor.
    /// An empty clause has no active parameter.
    pub active_parameter: Option<usize>,
}

/// A supported source symbol at a declaration or committed usage in one revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceSymbolSite {
    /// Canonical identity to pass to [`ResolvedMemberIndex::references_to`].
    pub symbol: SymbolId,
    /// Semantic category: class, method, field, parameter, or local.
    pub kind: SymbolKind,
    /// Declaration range and exact written name token.
    pub target: SourceMemberTarget,
    /// Written use token, or `None` when the query hit the declaration.
    pub usage: Option<SourceSpan>,
}

fn declaration_at(
    declarations: &[(SymbolId, SourceMemberTarget)],
    offset: u32,
) -> Option<(SymbolId, SourceMemberTarget)> {
    let i = declarations.partition_point(|(_, target)| target.name.end() <= offset);
    declarations
        .get(i)
        .copied()
        .filter(|(_, target)| target.name.contains(offset))
}

fn use_at<T: Copy>(uses: &[(SourceSpan, T)], offset: u32) -> Option<(SourceSpan, T)> {
    let i = uses.partition_point(|(span, _)| span.span().range().end() <= offset);
    uses.get(i)
        .copied()
        .filter(|(span, _)| span.span().range().contains(offset))
}

// Each input is already ordered within one file. Keep reference collection linear
// when declarations, parent clauses and allocations occur in interleaved order.
fn merge_sites(
    left: impl Iterator<Item = (SymbolId, SourceSpan)>,
    right: impl Iterator<Item = (SymbolId, SourceSpan)>,
) -> impl Iterator<Item = (SymbolId, SourceSpan)> {
    let mut left = left.peekable();
    let mut right = right.peekable();
    std::iter::from_fn(move || match (left.peek(), right.peek()) {
        (Some((_, a)), Some((_, b))) if b.span().range().start() < a.span().range().start() => {
            right.next()
        }
        (Some(_), _) => left.next(),
        _ => right.next(),
    })
}

/// Index of ordinary source classes, methods, fields, named method and constructor parameters, and ordinary method locals in one session.
/// Parent, method and constructor type names use the corresponding completed signatures.
/// Term uses require committed body or header bindings.
/// The index owns its locations and borrows no arenas. Symbols and byte ranges
/// are meaningful only for the original session and document versions.
#[derive(Debug, Default)]
pub struct ResolvedMemberIndex {
    files: HashMap<SourceId, IndexedFile>,
    references: HashMap<SymbolId, Vec<SourceSpan>>,
    signatures: HashMap<SymbolId, crate::SourceSymbolInfo>,
    constructor_formals: HashMap<SymbolId, Vec<crate::SourceConstructorParameter>>,
    diagnostics: Vec<DeclarationDiagnostic>,
    type_parameters: HashMap<SymbolId, crate::ResolvedTypeParameter>,
}

/// Original name for the revision index used by direct-call clients.
pub type ResolvedCallIndex = ResolvedMemberIndex;

impl ResolvedMemberIndex {
    /// Reads the selected files in input order using their original bodies,
    /// store and typed arena. Skips calls without a committed source target.
    /// An invalid navigation index yields one diagnostic for its file; calls
    /// between other valid files remain available. Performs no further typing.
    pub fn build(
        sources: &NamedClassSources<'_>,
        bodies: &CheckedClassBodies,
        typed_ast: &AstArena<Typed>,
        store: &SemanticStore,
    ) -> Self {
        Self::build_with_headers(
            sources,
            bodies,
            &crate::ClassHeaderBindings::default(),
            typed_ast,
            store,
        )
    }

    /// Includes constructor parameter reads from committed parent arguments as well
    /// as body uses. Supply the headers, bodies, final typed arena and store of
    /// the same session. Blocked and failed header attempts contribute no uses.
    /// References are ordered by input file and written token across both phases.
    pub fn build_with_headers(
        sources: &NamedClassSources<'_>,
        bodies: &CheckedClassBodies,
        headers: &crate::ClassHeaderBindings,
        typed_ast: &AstArena<Typed>,
        store: &SemanticStore,
    ) -> Self {
        Self::build_with_control(sources, bodies, headers, typed_ast, store, None)
            .expect("an uncontrolled index build cannot be cancelled")
    }

    /// Builds the same owned views as [`Self::build`], observing cancellation
    /// between files, declarations and indexed uses, during lazy navigation
    /// preparation, and before publication.
    /// All input stores/arenas must belong to one unmodified session. Inputs
    /// are borrowed read-only; interruption drops the unfinished index, leaves
    /// earlier indexes and semantic inputs intact, and returns no partial views.
    /// Complete per-file navigation data may remain cached for a retry.
    /// Poll counts and latency are not stable guarantees; individual
    /// projection/sorting helpers run to completion. Retry with a fresh control.
    pub fn build_controlled(
        sources: &NamedClassSources<'_>,
        bodies: &CheckedClassBodies,
        typed_ast: &AstArena<Typed>,
        store: &SemanticStore,
        control: &dyn crate::AnalysisControl,
    ) -> Result<Self, crate::AnalysisCancelled> {
        Self::build_with_headers_controlled(
            sources,
            bodies,
            &crate::ClassHeaderBindings::default(),
            typed_ast,
            store,
            control,
        )
    }

    /// Includes committed parent uses with [`Self::build_controlled`]'s
    /// cancellation and read-only input contract. Successful query results,
    /// diagnostics and reference ordering match [`Self::build_with_headers`].
    pub fn build_with_headers_controlled(
        sources: &NamedClassSources<'_>,
        bodies: &CheckedClassBodies,
        headers: &crate::ClassHeaderBindings,
        typed_ast: &AstArena<Typed>,
        store: &SemanticStore,
        control: &dyn crate::AnalysisControl,
    ) -> Result<Self, crate::AnalysisCancelled> {
        Self::build_with_control(sources, bodies, headers, typed_ast, store, Some(control))
    }

    fn build_with_control(
        sources: &NamedClassSources<'_>,
        bodies: &CheckedClassBodies,
        headers: &crate::ClassHeaderBindings,
        typed_ast: &AstArena<Typed>,
        store: &SemanticStore,
        control: Option<&dyn crate::AnalysisControl>,
    ) -> Result<Self, crate::AnalysisCancelled> {
        crate::analysis_control::check(control)?;
        let headers = (!headers.index.is_empty()).then_some(headers);
        let mut index = Self::default();
        let mut targets = HashMap::new();
        let mut method_formals: HashMap<SymbolId, Vec<SourceMethodParameter>> = HashMap::new();
        let mut valid_files = Vec::new();
        for file in sources.files() {
            crate::analysis_control::check(control)?;
            let navigation = match control.map_or_else(
                || file.navigation().map_err(crate::AnalysisError::Failed),
                |control| file.navigation_controlled(control),
            ) {
                Ok(navigation) => navigation,
                Err(crate::AnalysisError::Cancelled(error)) => return Err(error),
                Err(crate::AnalysisError::Failed(error)) => {
                    index.diagnostics.push(error.diagnostic(file.ast()));
                    continue;
                }
            };
            let mut class_declarations = Vec::new();
            let mut field_declarations = Vec::new();
            for class in file.classes() {
                crate::analysis_control::check(control)?;
                if let Some(name) = file.named().syntax().member_names.class_name(class.tree) {
                    // The navigation index has validated this canonical tree and its class range.
                    let declaration = file.ast().get(class.tree).position.unwrap().span().range();
                    if name.start() < declaration.start() || name.end() > declaration.end() {
                        let error = crate::source_declarations::DeclarationError::InvalidBinding {
                            source: file.source(),
                            tree: class.tree,
                        };
                        index.diagnostics.push(error.diagnostic(file.ast()));
                    } else {
                        let target = SourceMemberTarget {
                            source: file.source(),
                            declaration,
                            name,
                        };
                        targets.insert(class.symbol, target);
                        class_declarations.push((class.symbol, target));
                    }
                }
                for field in class
                    .constructor_fields
                    .iter()
                    .copied()
                    .chain(class.fields().map(|f| f.symbol))
                {
                    crate::analysis_control::check(control)?;
                    match crate::source_field_access::field_target(
                        file,
                        navigation,
                        class.symbol,
                        field,
                        store,
                    ) {
                        Ok(Some(target)) => {
                            targets.insert(field, target);
                            field_declarations.push((field, target));
                        }
                        Ok(None) => {}
                        Err(error) => index.diagnostics.push(error.diagnostic(file.ast())),
                    }
                }
            }
            field_declarations.sort_unstable_by_key(|(_, target)| target.name.start());
            let parameters =
                crate::source_parameters::declarations(file, store, &mut index.diagnostics);
            for p in &parameters {
                crate::analysis_control::check(control)?;
                if let ParameterDeclaration::Method(formal) = p {
                    method_formals
                        .entry(formal.method)
                        .or_default()
                        .push(*formal);
                } else if let ParameterDeclaration::Constructor(formal) = p {
                    index
                        .constructor_formals
                        .entry(formal.constructor)
                        .or_default()
                        .push(*formal);
                }
            }
            valid_files.push((
                file,
                navigation,
                class_declarations,
                field_declarations,
                parameters,
            ));
        }
        let mut type_parameters = crate::source_type_parameters::TypeParameters::default();
        for (file, ..) in &valid_files {
            crate::analysis_control::check(control)?;
            type_parameters.record(file, store);
        }
        targets.extend(
            type_parameters
                .targets
                .iter()
                .map(|(&id, &target)| (id, target)),
        );
        for (file, navigation, class_declarations, field_declarations, parameters) in valid_files {
            crate::analysis_control::check(control)?;
            let mut type_references = crate::source_type_references::signature_references(
                file,
                &targets,
                store,
                &type_parameters,
            );
            let mut type_parameter_declarations = type_parameters
                .files
                .get(&file.source())
                .cloned()
                .unwrap_or_default();
            type_parameter_declarations.sort_unstable_by_key(|(_, t)| t.name.start());
            type_references.extend(type_parameters.bounds(file, &targets, store));
            type_references.sort_unstable_by_key(|r| r.origin.span().range().start());
            let mut argument_labels = Vec::new();
            let mut construction_arguments = HashMap::new();
            let mut construction_lists = HashMap::new();
            let mut capture_constructor =
                |root,
                 name,
                 bindings: &crate::core::SourceTypedIndex,
                 usage,
                 expected: Option<SymbolId>| {
                    let (class, constructor, instantiation) =
                        crate::source_construction::selected_constructor(
                            file, root, bindings, typed_ast, store,
                        )?;
                    let (_, declaration) = sources.class(class)?;
                    if declaration.constructor != constructor
                        || expected.is_some_and(|parent| class != parent)
                    {
                        return None;
                    }
                    let construction = crate::ResolvedSourceConstruction {
                        usage,
                        class,
                        constructor,
                        origin: SourceSpan::new(file.source(), Span::without_point(name)),
                        target: *targets.get(&class)?,
                    };
                    if usage == crate::SourceConstructorUse::Allocation
                        && let Some(evidence) = instantiation
                    {
                        type_references.extend(
                            crate::source_type_references::constructor_arguments(
                                file,
                                &targets,
                                store,
                                &type_parameters,
                                root,
                                evidence,
                            ),
                        );
                    }
                    if let Some((start, arguments)) = crate::ResolvedConstructionArguments::capture(
                        construction,
                        file,
                        root,
                        bindings,
                        index
                            .constructor_formals
                            .get(&constructor)
                            .map_or(&[], Vec::as_slice),
                        store,
                        instantiation,
                    ) {
                        argument_labels.extend(arguments.written.iter().filter_map(|arg| {
                            let span =
                                SourceSpan::new(file.source(), Span::without_point(arg.label?));
                            Some((span, ParameterDeclaration::Constructor(arg.parameter)))
                        }));
                        construction_lists
                            .insert(construction.origin.span().range().start(), start);
                        construction_arguments.insert(start, arguments);
                    }
                    Some(construction)
                };
            let parents = file
                .classes()
                .iter()
                .filter_map(|class| {
                    let [root] = class.parents.as_slice() else {
                        return None;
                    };
                    let name = file.named().syntax().member_names.parent_name(*root)?;
                    let parent =
                        crate::source_declarations::direct_source_parent(store, class.symbol)?;
                    let site = ResolvedSourceParent {
                        child: class.symbol,
                        parent,
                        origin: SourceSpan::new(file.source(), Span::without_point(name)),
                        target: *targets.get(&parent)?,
                    };
                    if let Some(headers) = headers {
                        capture_constructor(
                            *root,
                            name,
                            &headers.index,
                            crate::SourceConstructorUse::DirectParent {
                                child: class.symbol,
                            },
                            Some(parent),
                        );
                    }
                    Some(site)
                })
                .collect::<Vec<_>>();
            let constructions = file
                .named()
                .syntax()
                .member_names
                .constructions()
                .iter()
                .filter_map(|&(root, name)| {
                    let owner = navigation.class_at(name.start())?;
                    capture_constructor(
                        root,
                        name,
                        bodies.bindings(owner)?,
                        crate::SourceConstructorUse::Allocation,
                        None,
                    )
                })
                .collect::<Vec<_>>();
            let constructor_types =
                crate::source_signature_types::constructor_types(&type_references);
            let method_types = crate::source_signature_types::method_types(&type_references);
            let parent_sites = parents.iter().map(|s| (s.parent, s.origin));
            let construction_sites = constructions.iter().map(|s| (s.class, s.origin));
            for (class, span) in merge_sites(parent_sites, construction_sites) {
                crate::analysis_control::check(control)?;
                index.references.entry(class).or_default().push(span);
            }
            let mut calls = Vec::new();
            let mut resolved_arguments = HashMap::new();
            let mut first_arguments = HashMap::new();
            let mut instantiations = HashMap::new();
            let mut base_calls = HashMap::new();
            // A target navigation error is reported once when visiting its file.
            for site in sources
                .calls_in_file(file, navigation, bodies, typed_ast, store)
                .flatten()
            {
                crate::analysis_control::check(control)?;
                let call = site.call;
                base_calls.insert(site.tree, call);
                index
                    .references
                    .entry(call.method)
                    .or_default()
                    .push(call.origin);
                calls.push(call);
            }
            for (tree, node) in file.ast().iter() {
                crate::analysis_control::check(control)?;
                if !matches!(node.kind, crate::core::TreeKind::Apply(_)) {
                    continue;
                }
                let Some(span) = node.position.filter(|p| p.source() == file.source()) else {
                    continue;
                };
                let Some(list) = span
                    .span()
                    .range()
                    .end()
                    .checked_sub(1)
                    .and_then(|end| file.named().syntax().call_arguments.at(end))
                    .filter(|list| list.application == tree)
                else {
                    continue;
                };
                let Some(bindings) = navigation
                    .class_at(span.span().range().start())
                    .and_then(|owner| bodies.bindings(owner))
                else {
                    continue;
                };
                let Some(checked) = crate::source_call_bindings::checked_application(
                    tree,
                    file.source(),
                    file.ast(),
                    typed_ast,
                    bindings,
                    store,
                ) else {
                    continue;
                };
                let Some(&call) = base_calls
                    .get(&checked.first)
                    .filter(|call| call.method == checked.method)
                else {
                    continue;
                };
                if checked.clause == 0
                    && let Some(evidence) = checked.instantiation
                    && let Some(view) =
                        crate::ResolvedCallInstantiation::capture(call, evidence, store)
                {
                    type_references.extend(crate::source_type_references::method_arguments(
                        file,
                        &targets,
                        store,
                        &type_parameters,
                        tree,
                        call.method,
                        evidence,
                    ));
                    instantiations.insert(call.origin.span().range().start(), view);
                }
                let Some(arguments) = crate::ResolvedCallArguments::capture(
                    call,
                    checked.callable,
                    checked.clause,
                    list,
                    method_formals.get(&call.method).map_or(&[], Vec::as_slice),
                    checked.binding,
                    store,
                ) else {
                    continue;
                };
                argument_labels.extend(arguments.written.iter().filter_map(|arg| {
                    let span = SourceSpan::new(file.source(), Span::without_point(arg.label?));
                    Some((span, ParameterDeclaration::Method(arg.parameter)))
                }));
                if checked.clause == 0 {
                    first_arguments.insert(call.origin.span().range().start(), list.range.start());
                }
                resolved_arguments.insert(list.range.start(), arguments);
            }
            // An outer call can have labels on both sides of a nested call.
            argument_labels.sort_unstable_by_key(|(span, _)| span.span().range().start());
            let locals = crate::source_locals::declarations(file, navigation, bodies, store);
            type_references.extend(crate::source_type_references::local_references(
                file,
                &targets,
                store,
                &type_parameters,
                bodies,
                typed_ast,
                navigation,
            ));
            let mut local_uses = Vec::new();
            let mut slots: HashMap<_, _> = parameters
                .iter()
                .enumerate()
                .map(|(i, p)| (p.symbol(), i))
                .chain(locals.iter().enumerate().map(|(i, (id, _))| (*id, i)))
                .collect();
            for (slot, declaration) in parameters.iter().enumerate() {
                crate::analysis_control::check(control)?;
                if let ParameterDeclaration::Constructor(p) = declaration {
                    slots.insert(p.formal, slot);
                }
            }
            let mut fields = Vec::new();
            let mut parameter_uses = Vec::new();
            for name in file.named().syntax().member_names.term_names() {
                crate::analysis_control::check(control)?;
                let Some(access) = crate::source_field_access::term_binding(
                    file, navigation, name, bodies, headers, typed_ast, store,
                ) else {
                    continue;
                };
                let origin = SourceSpan::new(file.source(), Span::without_point(name.name));
                match access {
                    TermAccess::Parameter(id) => {
                        let Some(&slot) = slots.get(&id) else {
                            continue;
                        };
                        parameter_uses.push((origin, slot));
                    }
                    TermAccess::Local(id, kind) => {
                        let Some(&slot) = slots.get(&id) else {
                            continue;
                        };
                        local_uses.push((origin, (slot, kind)));
                        index.references.entry(id).or_default().push(origin);
                    }
                    TermAccess::Field(field, kind) => {
                        let Some(&target) = targets.get(&field) else {
                            continue;
                        };
                        fields.push(ResolvedFieldAccess {
                            origin,
                            field,
                            kind,
                            target,
                        });
                    }
                }
            }
            let member_sites: HashMap<_, _> = calls
                .iter()
                .map(|call| (call.origin.span().range().start(), call.method))
                .chain(
                    fields
                        .iter()
                        .map(|field| (field.origin.span().range().start(), field.field)),
                )
                .collect();
            let mut member_types = HashMap::new();
            for name in file.named().syntax().member_names.term_names() {
                crate::analysis_control::check(control)?;
                let Some(&member) = member_sites.get(&name.name.start()) else {
                    continue;
                };
                let Some(bindings) = navigation
                    .class_at(name.name.start())
                    .and_then(|owner| bodies.bindings(owner))
                else {
                    continue;
                };
                let Some(reference) = bindings
                    .get(file.source(), name.tree)
                    .and_then(|id| typed_ast.try_get(id))
                else {
                    continue;
                };
                if !matches!(
                    reference.kind,
                    crate::core::TreeKind::Ident(_) | crate::core::TreeKind::Select(_)
                ) {
                    continue;
                }
                let origin = SourceSpan::new(file.source(), Span::without_point(name.name));
                if let Some(view) =
                    crate::ResolvedMemberType::capture(origin, reference.ty, bindings, store)
                        .filter(|v| v.member == member)
                {
                    member_types.insert(name.name.start(), view);
                }
            }
            let reads = parameter_uses
                .iter()
                .map(|(span, slot)| (parameters[*slot].symbol(), *span));
            let labels = argument_labels.iter().map(|(span, p)| (p.symbol(), *span));
            let accesses = fields.iter().map(|access| (access.field, access.origin));
            for (symbol, span) in merge_sites(merge_sites(reads, accesses), labels) {
                crate::analysis_control::check(control)?;
                index.references.entry(symbol).or_default().push(span);
            }
            let method_declarations = navigation.method_targets();
            let symbols = class_declarations
                .iter()
                .chain(&method_declarations)
                .chain(&field_declarations)
                .chain(&locals)
                .map(|(symbol, _)| (*symbol, *symbol))
                .chain(
                    file.classes()
                        .iter()
                        .filter(|class| {
                            store
                                .symbols
                                .required_primary_clause(class.constructor)
                                .is_some()
                        })
                        .map(|class| (class.constructor, class.constructor)),
                )
                .chain(parameters.iter().filter_map(|p| {
                    let formal = match p {
                        ParameterDeclaration::Constructor(p)
                            if p.kind != crate::ConstructorParameterKind::Plain =>
                        {
                            // A public constructor field has a class-owned
                            // declaration type, distinct from its executable
                            // constructor formal's type-parameter identities.
                            match store.symbols.info(p.parameter) {
                                crate::core::SymbolInfo::Complete(_) => p.parameter,
                                _ => {
                                    let crate::core::SymbolInfo::Complete(ty) =
                                        store.symbols.info(p.constructor)
                                    else {
                                        return None;
                                    };
                                    if matches!(
                                        store.types.try_get(*ty),
                                        Some(crate::core::Type::Poly(_))
                                    ) {
                                        return None;
                                    }
                                    // Preserve the established monomorphic view
                                    // before separate field completion.
                                    p.formal
                                }
                            }
                        }
                        ParameterDeclaration::Constructor(p) => p.formal,
                        ParameterDeclaration::Method(p) => p.parameter,
                    };
                    Some((p.symbol(), formal))
                }));
            index
                .signatures
                .extend(symbols.filter_map(|(symbol, formal)| {
                    Some((symbol, crate::SourceSymbolInfo::capture(store, formal)?))
                }));
            type_references.sort_unstable_by_key(|r| r.origin.span().range().start());
            let mut touched = std::collections::HashSet::new();
            for reference in &type_references {
                crate::analysis_control::check(control)?;
                touched.insert(reference.symbol);
                index
                    .references
                    .entry(reference.symbol)
                    .or_default()
                    .push(reference.origin);
            }
            for symbol in touched {
                crate::analysis_control::check(control)?;
                let sites = index.references.get_mut(&symbol).unwrap();
                // Previous files form a prefix, regardless of their numeric IDs.
                // Sort/deduplicate only this file, not the growing project index.
                let start = sites.partition_point(|span| span.source() != file.source());
                let mut tail = sites.split_off(start);
                tail.sort_unstable_by_key(|span| {
                    (span.span().range().start(), span.span().range().end())
                });
                tail.dedup_by(|a, b| a.span().range() == b.span().range());
                sites.extend(tail);
            }
            index.files.insert(
                file.source(),
                IndexedFile {
                    call_arguments: file.named().syntax().call_arguments.clone(),
                    constructor_types,
                    method_types,
                    type_references,
                    type_parameter_declarations,
                    constructions,
                    construction_arguments,
                    construction_lists,
                    parents,
                    class_declarations,
                    locals,
                    local_uses,
                    parameters,
                    parameter_uses,
                    argument_labels,
                    calls,
                    resolved_arguments,
                    first_arguments,
                    instantiations,
                    member_types,
                    fields,
                    field_declarations,
                    method_declarations,
                },
            );
        }
        index.type_parameters = type_parameters.declarations;
        crate::analysis_control::check(control)?;
        Ok(index)
    }

    /// File indexing and declaration errors in input file order.
    pub fn diagnostics(&self) -> &[DeclarationDiagnostic] {
        &self.diagnostics
    }

    /// Looks up a source type parameter at its declaration or a supported
    /// written type reference. Bounds must have completed successfully; naming
    /// alone can supply a navigation target without a bounds snapshot. This
    /// owned view preserves class/method ownership and the original revision.
    pub fn type_parameter_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<&crate::ResolvedTypeParameter> {
        let symbol = self
            .type_reference_at(source, offset)
            .map(|r| r.symbol)
            .or_else(|| {
                declaration_at(
                    &self.files.get(&source)?.type_parameter_declarations,
                    offset,
                )
                .map(|(id, _)| id)
            })?;
        self.type_parameters.get(&symbol)
    }

    /// Returns typed data for a written type-name token in a completed method
    /// or single ordinary primary-constructor signature, completed class-body field
    /// annotation, committed ordinary method-local annotation, bound, or authenticated
    /// explicit source call type arguments. Inferred arguments have no written
    /// occurrence. Deferred/failed applications supply none. The half-open UTF-8
    /// token range belongs to this revision. Inferred result placeholders,
    /// incomplete signatures and unsupported syntax yield `None`. Unqualified and
    /// package-qualified named/applied types, unions, intersections, parentheses and
    /// ordinary/contextual function components, tuple elements and method-parameter
    /// by-name/repeated annotations are walked with
    /// a 64-level and 256-node limit per annotation, including
    /// structural wrappers and qualifier segments;
    /// malformed or unsupported annotations publish no partial occurrences. A known type
    /// can be returned without a local source target; no typing occurs here.
    /// Qualified types identify only the terminal class/trait token, using the
    /// parser's original name range and the completed type's canonical symbol.
    /// Package qualifiers, dots, aliases and non-package type selections supply no
    /// occurrences. Operators and parentheses have no symbol occurrence. Each
    /// compound operand must match the corresponding completed type structure.
    /// Function and tuple components pair with the selected canonical `scala.FunctionN`,
    /// `scala.ContextFunctionN` or `scala.TupleN` arguments, retaining the containing
    /// role and argument order. Function arities 0–22 and tuple arities 2–22 are
    /// supported. Erased, impure, annotated or otherwise modified function syntax
    /// supplies none. Arrows and implicit constructors have no written occurrence.
    /// By-name components use their checked result type. Repeated method annotations
    /// require the canonical parameter marker and matching method varargs flag;
    /// their components use the method binder's contextual element type. `=>`
    /// and `*` have no symbol occurrence. Unsupported syntax suppresses the
    /// complete annotation. Literal singleton components retain surrounding
    /// named occurrences after exact payload validation, but have no symbol,
    /// definition or reference occurrence of their own.
    /// Field annotations require only a completed canonical signature; local
    /// annotations additionally require the original committed source/typed/local
    /// binding from a successful method. Rolled-back members and locals in field
    /// initializers or local methods contribute none.
    pub fn type_reference_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<&crate::ResolvedTypeReference> {
        let sites = &self.files.get(&source)?.type_references;
        let i = sites.partition_point(|r| r.origin.span().range().end() <= offset);
        sites
            .get(i)
            .filter(|r| r.origin.span().range().contains(offset))
    }

    /// Resolves a UTF-8 byte inside a class-name token written on a primary
    /// constructor parameter, including `val` and `var`. Requires a completed
    /// constructor signature with one plain value list and a class target in
    /// the selected files. Includes package-qualified names, nested applied
    /// arguments, union/intersection operands and function/tuple components. Independent of class headers
    /// and bodies.
    /// Other type shapes and the exclusive end of the token yield `None`.
    pub fn constructor_type_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<&crate::ResolvedConstructorType> {
        let sites = &self.files.get(&source)?.constructor_types;
        let i = sites.partition_point(|s| s.origin.span().range().end() <= offset);
        sites
            .get(i)
            .filter(|s| s.origin.span().range().contains(offset))
    }

    /// Resolves a byte within a simple written class type in a method parameter
    /// or result, including package-qualified names, nested applied arguments and
    /// union/intersection operands and function/tuple components. Requires a completed method signature with authenticated parameter order; generic
    /// methods and multiple value clauses are supported. Both files must be indexed.
    /// Body checking is independent. Inferred results, aliases, non-package or
    /// other unsupported annotations and offsets outside the name yield `None`.
    pub fn method_type_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<&crate::ResolvedMethodType> {
        let sites = &self.files.get(&source)?.method_types;
        let i = sites.partition_point(|s| s.origin.span().range().end() <= offset);
        sites
            .get(i)
            .filter(|s| s.origin.span().range().contains(offset))
    }

    /// Looks up a byte within the unqualified class name of a written `new` in
    /// a checked class body. Returns the selected primary constructor when its
    /// class is in the indexed sources. Missing bindings, unsupported forms and
    /// positions outside the half-open name token yield `None`.
    pub fn construction_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<&crate::ResolvedSourceConstruction> {
        let sites = &self.files.get(&source)?.constructions;
        let i = sites.partition_point(|s| s.origin.span().range().end() <= offset);
        sites
            .get(i)
            .filter(|s| s.origin.span().range().contains(offset))
    }

    /// Looks up the innermost completed argument list at a UTF-8 insertion
    /// position in this revision. Returns the selected source constructor and
    /// arguments only for a checked explicit allocation with one required clause of plain parameters or public fields.
    /// A nested method call, rejected construction or unfinished list yields `None`.
    pub fn construction_arguments_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<&crate::ResolvedConstructionArguments> {
        self.primary_constructor_arguments_at(source, offset)
            .filter(|args| args.construction.usage == crate::SourceConstructorUse::Allocation)
    }

    /// Returns the checked primary constructor arguments at a UTF-8 insertion position
    /// for an explicit allocation or a direct superclass application. Parent applications
    /// require [`Self::build_with_headers`] and the committed bindings from this revision.
    /// The innermost list wins. Arguments are returned in written order.
    pub fn primary_constructor_arguments_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<&crate::ResolvedConstructionArguments> {
        let file = self.files.get(&source)?;
        let list = file.call_arguments.at(offset)?;
        file.construction_arguments.get(&list.range.start())
    }

    /// Returns the signature of the innermost checked explicit allocation at
    /// this UTF-8 insertion position. Supports the same source constructors as
    /// [`Self::construction_arguments_at`], with retained named parameter types.
    /// A cursor after a trailing comma or within an inner method call yields `None`.
    pub fn construction_signature_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<crate::ResolvedConstructionSignature<'_>> {
        self.primary_constructor_signature_at(source, offset)
            .filter(|sig| sig.construction.usage == crate::SourceConstructorUse::Allocation)
    }

    /// Returns the selected primary signature for [`Self::primary_constructor_arguments_at`].
    /// Generic allocations retain the typer's concrete substitution; original
    /// declaration queries keep their original parameter types.
    /// Parameters follow declaration order. The active parameter is the formal ordinal
    /// of the operand at the cursor, including for reordered parent arguments.
    pub fn primary_constructor_signature_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<crate::ResolvedConstructionSignature<'_>> {
        let file = self.files.get(&source)?;
        let list = file.call_arguments.at(offset)?;
        let args = file.construction_arguments.get(&list.range.start())?;
        let crate::SourceSymbolSignature::Method {
            clauses, result, ..
        } = &self
            .signatures
            .get(&args.construction.constructor)?
            .signature
        else {
            return None;
        };
        let [clause] = &**clauses else {
            return None;
        };
        if clause.kind != crate::core::MethodKind::Plain {
            return None;
        }
        let (parameters, instance) = if let Some(view) = &args.instantiation {
            (&*view.parameters, &view.instance)
        } else {
            (&*clause.parameters, result)
        };
        let active_parameter = if args.written.is_empty() {
            None
        } else {
            Some(args.written.get(list.argument_index(offset)?)?.ordinal)
        };
        Some(crate::ResolvedConstructionSignature {
            construction: args.construction,
            instantiation: args.instantiation.as_ref(),
            instance,
            declarations: self
                .constructor_formals
                .get(&args.construction.constructor)
                .map_or(&[], Vec::as_slice),
            parameters,
            active_parameter,
        })
    }

    /// Resolves a UTF-8 byte within the name of a single, unqualified, explicit
    /// source superclass. Both index builders use completed class information,
    /// including for a bare parent without expression bindings. Missing targets,
    /// unfinished headers and positions outside the name yield `None`.
    pub fn parent_at(&self, source: SourceId, offset: u32) -> Option<&ResolvedSourceParent> {
        let parents = &self.files.get(&source)?.parents;
        let i = parents.partition_point(|p| p.origin.span().range().end() <= offset);
        parents
            .get(i)
            .filter(|p| p.origin.span().range().contains(offset))
    }

    /// Returns the completed generic constructor substitution at its written
    /// class-name token. Supports public source primary allocations with one
    /// required plain value list and positional operands. Missing, rejected,
    /// unfinished, unsupported or unauthenticated constructions return `None`.
    /// Captures at most 256 type arguments and parameters, using the limits of
    /// [`crate::SourceType::capture`]. No typing occurs during this query.
    pub fn construction_instantiation_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<&crate::ResolvedConstructionInstantiation> {
        let site = self.construction_at(source, offset)?;
        let file = self.files.get(&source)?;
        let list = file
            .construction_lists
            .get(&site.origin.span().range().start())?;
        file.construction_arguments
            .get(list)?
            .instantiation
            .as_ref()
    }

    /// Returns the typer's completed type substitution at a written source
    /// method name token. The result belongs to this exact use, rather than only
    /// its method symbol. Declaration queries keep their original generic binders.
    /// Requires committed bodies and authenticated callee bindings. Unsupported
    /// type projections, failed or unfinished calls and non-generic methods yield
    /// `None`. Captures at most 256 type arguments, 64 value clauses and 256 total
    /// value parameters, with the per-type limits of [`crate::SourceType::capture`].
    /// The retained data borrows no semantic arenas and this lookup performs no typing.
    pub fn call_instantiation_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<&crate::ResolvedCallInstantiation> {
        let call = self.call_at(source, offset)?;
        self.files
            .get(&source)?
            .instantiations
            .get(&call.origin.span().range().start())
    }

    /// Looks up the innermost complete method argument list at this UTF-8
    /// insertion offset using committed clause bindings. Covers checked
    /// source methods, including completed generic substitutions, with ordinary,
    /// implicit and explicit contextual clauses. Positional non-polymorphic
    /// by-name calls retain their wrappers and written argument bindings; this
    /// does not add thunk lowering or enable repeated applications.
    /// The active parameter is local to `active_clause`; all signature clauses
    /// are retained for presentation. Empty written lists have no active parameter.
    /// Named argument ordinals and omitted getters come from the typer's bindings.
    /// Missing, rejected, unfinished or unsupported calls yield `None`.
    /// Performs no further typing and borrows only the retained revision index.
    pub fn call_signature_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<ResolvedCallSignature<'_>> {
        let file = self.files.get(&source)?;
        let arguments = file.call_arguments.at(offset)?;
        let resolved = file.resolved_arguments.get(&arguments.range.start())?;
        let call = resolved.call;
        let declaration = self.signatures.get(&call.method)?;
        let info = file
            .member_types
            .get(&call.origin.span().range().start())
            .filter(|view| !matches!(view.info.signature, crate::SourceSymbolSignature::Method {ty,..} if ty == view.declaration))
            .map_or(declaration, |view| &view.info);
        let crate::SourceSymbolSignature::Method {
            ty,
            type_parameters,
            clauses,
            result,
        } = &info.signature
        else {
            return None;
        };
        let instantiation = file.instantiations.get(&call.origin.span().range().start());
        let (ty, clauses, result) = if let Some(view) = instantiation {
            (view.callable, &*view.clauses, &view.result)
        } else {
            if !type_parameters.is_empty() {
                return None;
            }
            (*ty, &**clauses, result)
        };
        let clause = clauses.get(resolved.clause)?;
        let parameters = &clause.parameters;
        let active_parameter = if arguments.arguments.is_empty() {
            None
        } else {
            Some(
                resolved
                    .written
                    .get(arguments.argument_index(offset)?)?
                    .ordinal,
            )
        };
        let defaulted = &resolved.defaulted;
        Some(ResolvedCallSignature {
            call,
            name: &info.name,
            ty,
            instantiation,
            clauses,
            active_clause: resolved.clause,
            parameters,
            result,
            arguments,
            active_parameter,
            defaulted,
        })
    }

    /// Returns written argument ranges and canonical formals for the checked
    /// call whose callee token contains this UTF-8 byte offset. Returns the first
    /// written clause; use [`Self::call_clause_arguments_at`] for a later list.
    /// Both files must be indexed in the same revision. Requires a committed
    /// direct source method application. Generic formals keep their declaration identities
    /// while `call_signature_at` supplies their instantiated types. Rejected and unfinished calls yield
    /// `None`. The result borrows the index and does not require the semantic arenas.
    pub fn call_arguments_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<&crate::ResolvedCallArguments> {
        let call = self.call_at(source, offset)?;
        self.files
            .get(&source)?
            .first_arguments
            .get(&call.origin.span().range().start())
            .and_then(|start| self.files.get(&source)?.resolved_arguments.get(start))
    }

    /// Arguments of the innermost complete method argument list at this UTF-8
    /// insertion offset. The returned clause ordinal and parameters come from
    /// committed source-to-typed bindings. Includes explicit contextual lists.
    /// Missing, rejected, unfinished or unsupported applications yield `None`.
    /// The result borrows only this revision's retained index.
    pub fn call_clause_arguments_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<&crate::ResolvedCallArguments> {
        let file = self.files.get(&source)?;
        let list = file.call_arguments.at(offset)?;
        file.resolved_arguments.get(&list.range.start())
    }

    /// Looks up a written callee token by half-open UTF-8 byte offset.
    /// Missing files, unchecked calls and offsets outside a name yield `None`.
    pub fn call_at(&self, source: SourceId, offset: u32) -> Option<&ResolvedSourceCall> {
        let calls = &self.files.get(&source)?.calls;
        let i = calls.partition_point(|c| c.origin.span().range().end() <= offset);
        calls
            .get(i)
            .filter(|c| c.origin.span().range().contains(offset))
    }

    /// Identifies a source method from its written declaration name or a resolved
    /// direct call. Returns the original symbol and its declaration ranges.
    /// Includes named methods without call sites; a position outside both
    /// kinds of half-open name tokens yields `None`.
    pub fn method_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<(SymbolId, SourceMethodTarget)> {
        if let Some(call) = self.call_at(source, offset) {
            return Some((call.method, call.target));
        }
        declaration_at(&self.files.get(&source)?.method_declarations, offset)
    }

    /// Finds a method parameter at its declaration, a committed bare read, or
    /// an exact argument label at a checked call to that overload.
    /// Includes unused declarations and successful members of a partial body.
    /// Covers named parameters across ordinary, implicit and contextual method clauses.
    /// Supply a UTF-8 byte offset from this revision; the token end is exclusive.
    pub fn parameter_at(&self, source: SourceId, offset: u32) -> Option<SourceMethodParameter> {
        match self.parameter_site_at(source, offset)?.1 {
            ParameterDeclaration::Method(p) => Some(p),
            ParameterDeclaration::Constructor(_) => None,
        }
    }

    /// Looks up a required primary constructor parameter at its declaration, a named argument label or a committed read. Parent argument reads require [`Self::build_with_headers`].
    /// Includes unused parameters and field labels in supported clauses. Contextual and
    /// multiple lists, by-name, repeated and defaulted parameters are outside this query.
    pub fn constructor_parameter_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<crate::SourceConstructorParameter> {
        match self.parameter_site_at(source, offset)?.1 {
            ParameterDeclaration::Constructor(p) => Some(p),
            ParameterDeclaration::Method(_) => None,
        }
    }

    fn parameter_site_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<(Option<SourceSpan>, ParameterDeclaration)> {
        if let Some((origin, p)) = self.parameter_use_at(source, offset) {
            Some((Some(origin), p))
        } else {
            Some((None, self.parameter_declaration_at(source, offset)?))
        }
    }

    fn parameter_declaration_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<ParameterDeclaration> {
        let parameters = &self.files.get(&source)?.parameters;
        let i = parameters.partition_point(|p| p.target().name.end() <= offset);
        parameters
            .get(i)
            .copied()
            .filter(|p| p.target().name.contains(offset))
    }

    fn parameter_use_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<(SourceSpan, ParameterDeclaration)> {
        let file = self.files.get(&source)?;
        if let Some((origin, slot)) = use_at(&file.parameter_uses, offset) {
            return Some((origin, file.parameters[slot]));
        }
        use_at(&file.argument_labels, offset)
    }

    /// Gets the committed read or write at a written field name. The
    /// receiver, the dot and the exclusive token end are outside the usage.
    pub fn field_at(&self, source: SourceId, offset: u32) -> Option<&ResolvedFieldAccess> {
        let fields = &self.files.get(&source)?.fields;
        let i = fields.partition_point(|f| f.origin.span().range().end() <= offset);
        fields
            .get(i)
            .filter(|f| f.origin.span().range().contains(offset))
    }

    /// Classifies a committed use of a field, ordinary local, or parameter
    /// at its written name. Direct assignment targets are writes; other supported
    /// value uses are reads. Argument labels, declarations and method calls yield `None`.
    pub fn value_access_at(&self, source: SourceId, offset: u32) -> Option<crate::ValueAccessKind> {
        let file = self.files.get(&source)?;
        if let Some((_, (_, kind))) = use_at(&file.local_uses, offset) {
            return Some(kind);
        }
        self.field_at(source, offset)
            .map(|f| f.kind)
            .or_else(|| use_at(&file.parameter_uses, offset).map(|_| crate::ValueAccessKind::Read))
    }

    /// Source usage and definition ranges at a committed call or field access.
    pub fn definition_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<(SourceSpan, SourceMemberTarget)> {
        self.call_at(source, offset)
            .map(|c| (c.origin, c.target))
            .or_else(|| self.field_at(source, offset).map(|f| (f.origin, f.target)))
    }

    /// Identifies the method or supported field at its declaration name or one of
    /// its committed, explicitly written usages. Includes unused declarations.
    pub fn member_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<(SymbolId, SourceMemberTarget)> {
        if let Some(method) = self.method_at(source, offset) {
            return Some(method);
        }
        if let Some(access) = self.field_at(source, offset) {
            return Some((access.field, access.target));
        }
        declaration_at(&self.files.get(&source)?.field_declarations, offset)
    }

    /// Looks up an ordinary class, method, field, value/type parameter or method local by half-open
    /// UTF-8 byte offset. Parent, method and constructor type names require completed signatures. Local declarations
    /// and term uses require committed bindings from their phase. Other supported declarations are available before body checking.
    /// Unsupported declarations yield `None`. The result can be retained with the index.
    pub fn symbol_at(&self, source: SourceId, offset: u32) -> Option<SourceSymbolSite> {
        let file = self.files.get(&source)?;
        let (symbol, kind, target, usage) = if let Some((id, target)) =
            declaration_at(&file.class_declarations, offset)
        {
            (id, SymbolKind::Class, target, None)
        } else if let Some(reference) = self
            .type_reference_at(source, offset)
            .filter(|r| r.target.is_some())
        {
            (
                reference.symbol,
                reference.kind,
                reference.target.unwrap(),
                Some(reference.origin),
            )
        } else if let Some((id, target)) = declaration_at(&file.type_parameter_declarations, offset)
        {
            (id, SymbolKind::TypeParameter, target, None)
        } else if let Some(site) = self.method_type_at(source, offset) {
            (
                site.class,
                SymbolKind::Class,
                site.target,
                Some(site.origin),
            )
        } else if let Some(site) = self.constructor_type_at(source, offset) {
            (
                site.class,
                SymbolKind::Class,
                site.target,
                Some(site.origin),
            )
        } else if let Some(parent) = self.parent_at(source, offset) {
            (
                parent.parent,
                SymbolKind::Class,
                parent.target,
                Some(parent.origin),
            )
        } else if let Some(site) = self.construction_at(source, offset) {
            (
                site.class,
                SymbolKind::Class,
                site.target,
                Some(site.origin),
            )
        } else if let Some(c) = self.call_at(source, offset) {
            (c.method, SymbolKind::Method, c.target, Some(c.origin))
        } else if let Some(f) = self.field_at(source, offset) {
            (f.field, SymbolKind::Field, f.target, Some(f.origin))
        } else if let Some((origin, (slot, _))) = use_at(&file.local_uses, offset) {
            let (id, target) = file.locals[slot];
            (id, SymbolKind::Local, target, Some(origin))
        } else if let Some((id, target)) = declaration_at(&file.locals, offset) {
            (id, SymbolKind::Local, target, None)
        } else if let Some((origin, p)) = self.parameter_use_at(source, offset) {
            (p.symbol(), p.symbol_kind(), p.target(), Some(origin))
        } else if let Some((id, target)) = declaration_at(&file.method_declarations, offset) {
            (id, SymbolKind::Method, target, None)
        } else if let Some((id, target)) = declaration_at(&file.field_declarations, offset) {
            (id, SymbolKind::Field, target, None)
        } else {
            let p = self.parameter_declaration_at(source, offset)?;
            (p.symbol(), p.symbol_kind(), p.target(), None)
        };
        Some(SourceSymbolSite {
            symbol,
            kind,
            target,
            usage,
        })
    }

    /// Returns the indexed site and its retained declaration information at a half-open
    /// UTF-8 byte offset. All sites of a symbol borrow the same signature. Missing sites,
    /// incomplete value types and types outside the supported subset yield `None`.
    /// Use [`Self::symbol_at`] for navigation independently of signature availability.
    pub fn symbol_info_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<(SourceSymbolSite, &crate::SourceSymbolInfo)> {
        let site = self.symbol_at(source, offset)?;
        Some((site, self.signatures.get(&site.symbol)?))
    }

    /// Returns a field or method's captured type at this committed written use.
    /// Receiver arguments are already substituted; a method's own type parameters
    /// remain in the returned signature. Use `call_instantiation_at` for their
    /// completed substitution and `symbol_info_at` for the original declaration.
    /// This reads only the retained index. Declarations, rejected uses, missing
    /// adaptation evidence and unsupported structural types yield `None`.
    pub fn member_type_at(
        &self,
        source: SourceId,
        offset: u32,
    ) -> Option<&crate::ResolvedMemberType> {
        let site = self.symbol_at(source, offset)?;
        let origin = site.usage?;
        self.files
            .get(&source)?
            .member_types
            .get(&origin.span().range().start())
            .filter(|view| view.member == site.symbol)
    }

    /// Committed uses of this exact symbol, in input file order then
    /// token order. For classes, covers single unqualified explicit parents and committed
    /// simple `new` expressions, as well as supported type references in signatures,
    /// bounds and checked explicit arguments. Builtin type references retain their
    /// real symbol even without a source definition. Each token appears once.
    /// Omits declarations. Unknown and unused symbols yield an
    /// empty slice. Method parameter references include committed reads and written
    /// argument labels at calls to that overload. A constructor field includes its named
    /// argument labels as well as actual field accesses. Omitted arguments have no source
    /// token. Supply a symbol from the original session.
    pub fn references_to(&self, symbol: SymbolId) -> &[SourceSpan] {
        self.references.get(&symbol).map_or(&[], Vec::as_slice)
    }
}
