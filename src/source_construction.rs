//! Navigation from a source constructor invocation to its selected primary constructor.
use crate::core::{
    AstArena, SemanticStore, SourceSpan, SourceTypedIndex, SymbolId, TermRefTarget, TreeId,
    TreeKind, Type, TypeRefTarget, Typed, Untyped,
};
use crate::{NamedClassSource, SourceMemberTarget};

/// How an ordinary source primary constructor is invoked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceConstructorUse {
    /// A written allocation in a checked class body.
    Allocation,
    /// Initialization of the immediate superclass in a checked class header.
    DirectParent {
        /// Class whose constructor forwards the arguments.
        child: SymbolId,
    },
}

/// A committed constructor invocation of an indexed ordinary class. Identities and
/// byte ranges belong to the original naming and typing revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedSourceConstruction {
    /// Source context of the invocation.
    pub usage: SourceConstructorUse,
    /// Canonical class declaring the invoked constructor.
    pub class: SymbolId,
    /// Primary constructor selected by the typed application.
    pub constructor: SymbolId,
    /// Written class-name token at the invocation site.
    pub origin: SourceSpan,
    /// Source declaration and name of the constructed class.
    pub target: SourceMemberTarget,
}

/// Arguments of a checked source constructor invocation with one required primary clause.
/// Both declaration and use identities belong to the indexed revision.
#[derive(Debug)]
pub struct ResolvedConstructionArguments {
    /// Invocation site and selected primary constructor.
    pub construction: ResolvedSourceConstruction,
    /// Completed generic substitution for this invocation; absent for a monomorphic constructor.
    pub instantiation: Option<ResolvedConstructionInstantiation>,
    /// Supplied arguments in source order, paired with constructor-owned formals
    /// and their class-owned source declarations.
    pub written: Box<[crate::ResolvedWrittenArgument<crate::SourceConstructorParameter>]>,
}

/// Checked constructor signature at a cursor in a completed argument list.
/// All references borrow the same retained revision.
#[derive(Debug)]
pub struct ResolvedConstructionSignature<'a> {
    /// Written invocation and canonical identities.
    pub construction: ResolvedSourceConstruction,
    /// Original binder and concrete types for this generic invocation.
    pub instantiation: Option<&'a ResolvedConstructionInstantiation>,
    /// Constructed source class, including its semantic name.
    pub instance: &'a crate::SourceType,
    /// Strict formal parameters in declaration order.
    pub parameters: &'a [crate::SourceSignatureParameter],
    /// Source declarations in the same order as `parameters`, with field roles and formal IDs.
    pub declarations: &'a [crate::SourceConstructorParameter],
    /// Formal ordinal of the written operand at the cursor, or none for an empty list.
    pub active_parameter: Option<usize>,
}

/// Owned concrete signature of a checked generic primary constructor use.
/// Declaration symbols remain unchanged; each use keeps its own substituted
/// parameter and result types. Names and structural types survive arena release.
/// IDs and ranges belong only to the original semantic session and revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedConstructionInstantiation {
    /// Exact invocation and canonical class and constructor identities.
    pub construction: ResolvedSourceConstruction,
    /// Original constructor Poly binder.
    pub binder: crate::core::TypeId,
    /// Exact substituted callable used by the typer.
    pub callable: crate::core::TypeId,
    /// Whether arguments were supplied explicitly or inferred from complete operands.
    pub origin: crate::core::TypeArgumentOrigin,
    /// Completed type arguments in declaration order.
    pub type_arguments: Box<[crate::SourceType]>,
    /// Required formals after substitution, in declaration order.
    pub parameters: Box<[crate::SourceSignatureParameter]>,
    /// Exact allocation instance type, including concrete type arguments.
    pub instance: crate::SourceType,
}

impl ResolvedConstructionInstantiation {
    fn capture(
        construction: ResolvedSourceConstruction,
        evidence: &crate::core::ConstructorInstantiation,
        store: &SemanticStore,
    ) -> Option<Self> {
        if evidence.arguments.len() > 256 {
            return None;
        }
        let type_arguments = evidence
            .arguments
            .iter()
            .map(|&ty| crate::SourceType::capture(store, ty).ok())
            .collect::<Option<_>>()?;
        let (clauses, _) = crate::source_symbol_info::capture_clauses(
            store,
            construction.constructor,
            evidence.callable,
        )?;
        let [clause] = <[_; 1]>::try_from(clauses.into_vec()).ok()?;
        if clause.kind != crate::core::MethodKind::Plain {
            return None;
        }
        Some(Self {
            construction,
            binder: evidence.binder,
            callable: evidence.callable,
            origin: evidence.origin,
            type_arguments,
            parameters: clause.parameters,
            instance: crate::SourceType::capture(store, evidence.instance).ok()?,
        })
    }
}

impl ResolvedConstructionArguments {
    pub(crate) fn capture(
        construction: ResolvedSourceConstruction,
        file: &NamedClassSource,
        root: TreeId<Untyped>,
        bindings: &SourceTypedIndex,
        formals: &[crate::SourceConstructorParameter],
        store: &SemanticStore,
        evidence: Option<&crate::core::ConstructorInstantiation>,
    ) -> Option<(u32, Self)> {
        let constructor = store.symbols.get(construction.constructor);
        if store
            .symbols
            .required_primary_clause(construction.constructor)
            .is_none()
            || constructor.visibility != crate::core::Visibility::Public
        {
            return None;
        }
        // The closing token belongs to this list even when the last operand is another call.
        let end = file
            .ast()
            .get(root)
            .position?
            .span()
            .range()
            .end()
            .checked_sub(1)?;
        let list = file.named().syntax().call_arguments.at(end)?;
        if list.application != root || !list.regular || list.arguments.len() != formals.len() {
            return None;
        }
        let instantiation = match evidence {
            Some(evidence) => {
                let view =
                    ResolvedConstructionInstantiation::capture(construction, evidence, store)?;
                if view.parameters.len() != formals.len() {
                    return None;
                }
                Some(view)
            }
            None => None,
        };
        let binding = bindings.named_call(bindings.get(file.source(), root)?);
        let written = crate::source_call_bindings::written_arguments(list, formals, binding)?;
        Some((
            list.range.start(),
            Self {
                construction,
                instantiation,
                written,
            },
        ))
    }
}

pub(crate) fn selected_constructor<'a>(
    file: &NamedClassSource,
    root: TreeId<Untyped>,
    bindings: &'a SourceTypedIndex,
    typed: &AstArena<Typed>,
    store: &SemanticStore,
) -> Option<(
    SymbolId,
    SymbolId,
    Option<&'a crate::core::ConstructorInstantiation>,
)> {
    let mapped = |tree| bindings.get(file.source(), tree);
    let TreeKind::Apply(source_call) = &file.ast().try_get(root)?.kind else {
        return None;
    };
    let root = mapped(root)?;
    let application = typed.try_get(root)?;
    let application = match &application.kind {
        TreeKind::Block(block)
            if bindings.named_call(root)?.function == mapped(source_call.function)? =>
        {
            typed.try_get(block.expr)?
        }
        _ => application,
    };
    let TreeKind::Apply(call) = &application.kind else {
        return None;
    };
    if mapped(source_call.function)? != call.function {
        return None;
    }
    let selection = typed.try_get(call.function)?;
    let TreeKind::Select(source_select) = &file.ast().try_get(source_call.function)?.kind else {
        return None;
    };
    let TreeKind::Select(select) = &selection.kind else {
        return None;
    };
    if mapped(source_select.qualifier)? != select.qualifier {
        return None;
    }
    let receiver = typed.try_get(select.qualifier)?;
    if !matches!(receiver.kind, TreeKind::New(_)) {
        return None;
    }
    let (class, arguments) = class_arguments(application.ty, store)?;
    let (receiver_class, receiver_arguments) = class_arguments(receiver.ty, store)?;
    let Type::TermRef {
        prefix,
        target: TermRefTarget::Symbol(constructor),
    } = store.types.try_get(selection.ty)?
    else {
        return None;
    };
    if class != receiver_class || arguments != receiver_arguments || *prefix != receiver.ty {
        return None;
    }
    let evidence = if arguments.is_empty() {
        None
    } else {
        let evidence = bindings.constructor_instantiation(call.function)?;
        let primary = store.source_primary_constructor(class)?;
        let Type::Poly(poly) = store.types.try_get(evidence.binder)? else {
            return None;
        };
        let Type::Method(method) = store.types.try_get(evidence.callable)? else {
            return None;
        };
        if evidence.constructor != *constructor
            || evidence.allocation != select.qualifier
            || evidence.instance != receiver.ty
            || primary.constructor != *constructor
            || primary.type_parameters.len() != arguments.len()
            || poly.params.len() != arguments.len()
            || evidence.arguments.as_ref() != arguments
            || store.symbols.info(*constructor)
                != &crate::core::SymbolInfo::Complete(evidence.binder)
            || method.result != application.ty
            || method.kind != crate::core::MethodKind::Plain
        {
            return None;
        }
        Some(evidence)
    };
    Some((class, *constructor, evidence))
}

fn class_arguments(
    ty: crate::core::TypeId,
    store: &SemanticStore,
) -> Option<(SymbolId, &[crate::core::TypeId])> {
    let (tycon, args) = match store.types.try_get(ty)? {
        Type::Applied { tycon, args } => (*tycon, args.as_slice()),
        _ => (ty, &[][..]),
    };
    match store.types.try_get(tycon)? {
        Type::TypeRef {
            target: TypeRefTarget::Symbol(class),
            ..
        } => Some((*class, args)),
        _ => None,
    }
}
