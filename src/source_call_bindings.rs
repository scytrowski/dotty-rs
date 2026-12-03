//! Declaration identities and written tokens at a committed ordinary call.

use crate::core::{NamedCallBinding, SemanticStore, SymbolId, SymbolInfo, TextRange, Type};
use crate::parser::CallArgumentList;
use crate::{ResolvedSourceCall, SourceMethodParameter};

/// One explicitly supplied argument of a checked source call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedWrittenArgument<P = SourceMethodParameter> {
    /// Canonical source parameter and its declaration ranges.
    pub parameter: P,
    /// Zero-based position within the callable's selected value clause.
    pub ordinal: usize,
    /// Entire argument, including the label and equals sign when present.
    /// UTF-8 byte offsets are relative to the file containing the call.
    pub range: TextRange,
    /// Exact written label token including backticks, absent for a positional argument.
    pub label: Option<TextRange>,
}

/// An omitted formal supplied by a getter in a checked call. It has no
/// written argument or label range in the calling document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ResolvedDefaultArgument {
    /// Source parameter belonging to the selected overload.
    pub parameter: SourceMethodParameter,
    /// Zero-based position within the selected declaration clause.
    pub ordinal: usize,
    /// Canonical symbol of the getter selected by the typer in this session.
    pub getter: SymbolId,
}

/// Arguments of a direct, successfully checked source call in one revision.
/// Includes positional non-polymorphic by-name arguments already accepted by
/// the typer. Their original argument expressions remain unchanged; this view
/// neither synthesizes delayed evaluation nor enables repeated applications.
/// All symbols belong to the originating session. Source ranges remain usable
/// after the semantic arenas are released, with the corresponding source texts.
/// For a supported generic method, these are the original declaration's
/// parameters, including after explicit or inferred instantiation and operand
/// lifting. Pair this view with `ResolvedMemberIndex::call_instantiation_at`
/// for substituted types. Written order and formal ordinals can differ for
/// named arguments; a label names the callee's parameter, not a local variable
/// used as its value.
#[derive(Debug)]
pub struct ResolvedCallArguments {
    /// The selected overload and its written callee token.
    pub call: ResolvedSourceCall,
    /// Zero-based value clause in the selected method declaration.
    pub clause: usize,
    /// Explicit arguments in source evaluation order.
    pub written: Box<[ResolvedWrittenArgument]>,
    /// Omitted arguments in declaration order, with the exact getters used.
    pub defaulted: Box<[ResolvedDefaultArgument]>,
}

impl ResolvedCallArguments {
    pub(crate) fn capture(
        call: ResolvedSourceCall,
        callable: crate::core::TypeId,
        clause_index: usize,
        list: &CallArgumentList,
        formals: &[SourceMethodParameter],
        binding: Option<&NamedCallBinding>,
        store: &SemanticStore,
    ) -> Option<Self> {
        let mut next = callable;
        for _ in 0..clause_index {
            let Type::Method(clause) = store.types.try_get(next)? else {
                return None;
            };
            next = clause.result;
        }
        let Type::Method(method) = store.types.try_get(next)? else {
            return None;
        };
        let formals: Vec<_> = formals
            .iter()
            .copied()
            .filter(|p| p.clause == clause_index)
            .collect();
        let omitted = binding.map_or(&[][..], |b| &*b.defaulted);
        if (clause_index == 0 && list.callee != Some(call.origin.span().range()))
            || method.params.len() != formals.len()
            || method.params.iter().any(|p| p.erased || p.varargs)
            || list.arguments.len() + omitted.len() != formals.len()
        {
            return None;
        }
        let written = written_arguments(list, &formals, binding)?;
        let defaulted = omitted
            .iter()
            .map(|d| {
                Some(ResolvedDefaultArgument {
                    parameter: *formals.get(d.formal)?,
                    ordinal: d.formal,
                    getter: d.getter,
                })
            })
            .collect::<Option<_>>()?;
        Some(Self {
            call,
            clause: clause_index,
            written,
            defaulted,
        })
    }
}

pub(crate) fn written_arguments<P: Copy>(
    list: &CallArgumentList,
    formals: &[P],
    binding: Option<&NamedCallBinding>,
) -> Option<Box<[ResolvedWrittenArgument<P>]>> {
    let mut labels = list.named_arguments.iter().peekable();
    let mut written = Vec::with_capacity(list.arguments.len());
    for (slot, &range) in list.arguments.iter().enumerate() {
        let ordinal = match binding {
            Some(b) => *b.written_to_formal.get(slot)?,
            None if list.named_arguments.is_empty() => slot,
            None => return None,
        };
        let label = labels.next_if(|l| l.written == slot).map(|l| l.label);
        written.push(ResolvedWrittenArgument {
            parameter: *formals.get(ordinal)?,
            ordinal,
            range,
            label,
        });
    }
    Some(written.into_boxed_slice())
}

// A live inspection keeps receiver projections in its rollback-aware type
// cache. Extracted bodies keep the same evidence in SourceTypedIndex instead.
// This borrowed view lets both paths use identical callee authentication.
#[derive(Clone, Copy)]
pub(crate) struct CallBindings<'a> {
    index: &'a crate::core::SourceTypedIndex,
    projections: Option<&'a crate::typer::SourceTypeIndex>,
}

impl<'a> CallBindings<'a> {
    fn retained(index: &'a crate::core::SourceTypedIndex) -> Self {
        Self {
            index,
            projections: None,
        }
    }

    pub(crate) fn live(typer: &'a crate::typer::SourceTyper<'_>) -> Self {
        Self {
            index: typer.source_typed_index(),
            projections: Some(typer.source_type_index()),
        }
    }

    fn member_type(
        self,
        reference: crate::core::TypeId,
        store: &SemanticStore,
    ) -> Option<&'a crate::core::MemberReferenceType> {
        let evidence = self
            .projections
            .and_then(|types| types.member_type(reference))
            .or_else(|| self.index.member_type(reference))?;
        crate::source_member_type::validate_member_type(reference, evidence, store)
    }
}

pub(crate) struct CheckedApplication<'a> {
    pub method: SymbolId,
    pub clause: usize,
    pub callable: crate::core::TypeId,
    pub first: crate::core::TreeId<crate::core::Untyped>,
    pub binding: Option<&'a NamedCallBinding>,
    pub instantiation: Option<&'a crate::core::MethodInstantiation>,
}

// Authenticate every written application against its exact typed callee.
// Only synthesized contextual applications may surround a written application.
// A value's inserted apply selection therefore cannot become a method clause.
pub(crate) fn checked_application<'a>(
    tree: crate::core::TreeId<crate::core::Untyped>,
    source: crate::core::SourceId,
    ast: &crate::core::AstArena<crate::core::Untyped>,
    typed: &crate::core::AstArena<crate::core::Typed>,
    bindings: &'a crate::core::SourceTypedIndex,
    store: &SemanticStore,
) -> Option<CheckedApplication<'a>> {
    checked_application_with_bindings(
        tree,
        source,
        ast,
        typed,
        CallBindings::retained(bindings),
        store,
    )
}

pub(crate) fn checked_application_with_bindings<'a>(
    tree: crate::core::TreeId<crate::core::Untyped>,
    source: crate::core::SourceId,
    ast: &crate::core::AstArena<crate::core::Untyped>,
    typed: &crate::core::AstArena<crate::core::Typed>,
    view: CallBindings<'a>,
    store: &SemanticStore,
) -> Option<CheckedApplication<'a>> {
    let bindings = view.index;
    use crate::core::{MethodKind, TreeKind};
    let chain = crate::core::ast::SourceApplicationChain::capture(ast, source, tree)?;
    let current = chain.function();
    let first = chain.applications()[0];
    let source_callee = bindings.get(source, current)?;
    let callee = bindings
        .named_call(bindings.get(source, first)?)
        .map_or(source_callee, |binding| binding.function);
    let (method, callable, instantiation) =
        checked_callee_with_bindings(current, callee, source, ast, typed, view, store)?;
    let mut next = callable;
    let mut binding = None;
    for (ordinal, &root) in chain.applications().iter().enumerate() {
        let TreeKind::Apply(app) = &ast.get(root).kind else {
            return None;
        };
        let Type::Method(clause) = store.types.try_get(next)? else {
            return None;
        };
        let expected = if ordinal == 0 {
            callee
        } else {
            bindings.get(source, app.function)?
        };
        if ordinal != 0 && typed.try_get(expected)?.ty != next {
            return None;
        }
        let replacement = bindings.get(source, root)?;
        binding = bindings.named_call(replacement);
        if let Some(binding) = binding {
            if binding.function != expected {
                return None;
            }
        } else {
            let mut cursor = replacement;
            let mut matched = false;
            for _ in 0..64 {
                let TreeKind::Apply(checked) = &typed.try_get(cursor)?.kind else {
                    break;
                };
                if checked.function == expected
                    && checked.kind == app.kind
                    && checked.args.len() == clause.params.len()
                {
                    matched = true;
                    break;
                }
                let function_type = typed.try_get(checked.function)?.ty;
                if !matches!(store.types.try_get(function_type),
                    Some(Type::Method(method)) if matches!(method.kind, MethodKind::Contextual | MethodKind::Implicit))
                {
                    break;
                }
                cursor = checked.function;
            }
            if !matched {
                return None;
            }
        }
        next = clause.result;
    }
    Some(CheckedApplication {
        method,
        clause: chain.applications().len() - 1,
        callable,
        first,
        binding,
        instantiation,
    })
}

// Resolve the exact method reference and substitution that produced this callee.
// A source TypeApply is not interchangeable with another call's typed function.
pub(crate) fn checked_callee_with_bindings<'a>(
    source_function: crate::core::TreeId<crate::core::Untyped>,
    function: crate::core::TreeId<crate::core::Typed>,
    source: crate::core::SourceId,
    ast: &crate::core::AstArena<crate::core::Untyped>,
    typed: &crate::core::AstArena<crate::core::Typed>,
    view: CallBindings<'a>,
    store: &SemanticStore,
) -> Option<(
    SymbolId,
    crate::core::TypeId,
    Option<&'a crate::core::MethodInstantiation>,
)> {
    let bindings = view.index;
    use crate::core::{TermRefTarget, TreeKind, TypeArgumentOrigin};
    let source_reference = match &ast.try_get(source_function)?.kind {
        TreeKind::TypeApply(app) => app.function,
        TreeKind::Ident(_) | TreeKind::Select(_) => source_function,
        _ => return None,
    };
    let expected = bindings.get(source, source_function)?;
    let node = typed.try_get(function)?;
    let reference = match &node.kind {
        TreeKind::TypeApply(app) => app.function,
        TreeKind::Ident(_) | TreeKind::Select(_) => function,
        _ => return None,
    };
    if bindings.get(source, source_reference)? != reference {
        return None;
    }
    let reference_node = typed.try_get(reference)?;
    if !matches!(
        reference_node.kind,
        TreeKind::Ident(_) | TreeKind::Select(_)
    ) {
        return None;
    }
    let Type::TermRef {
        target: TermRefTarget::Symbol(method),
        ..
    } = store.types.try_get(reference_node.ty)?
    else {
        return None;
    };
    if !store.symbols.contains(*method)
        || store.symbols.get(*method).kind != crate::core::SymbolKind::Method
    {
        return None;
    }
    let SymbolInfo::Complete(declaration) = *store.symbols.info(*method) else {
        return None;
    };
    let receiver_type = if let Some(view) = view.member_type(reference_node.ty, store) {
        view.ty
    } else {
        // Legacy unadapted evidence is sufficient only when a source owner
        // has no known type parameters. Never invent a concrete generic view.
        if store
            .symbols
            .get(*method)
            .owner
            .and_then(|owner| store.source_class_type_parameters(owner))
            .is_some_and(|p| !p.is_empty())
        {
            return None;
        }
        declaration
    };
    let Some(instantiation) = bindings.method_instantiation(function) else {
        return (function == expected
            && reference == function
            && !matches!(ast.get(source_function).kind, TreeKind::TypeApply(_)))
        .then_some((*method, receiver_type, None));
    };
    let Type::Poly(poly) = store.types.try_get(receiver_type)? else {
        return None;
    };
    if instantiation.function != reference
        || instantiation.binder != receiver_type
        || instantiation.arguments.len() != poly.params.len()
    {
        return None;
    }
    if matches!(ast.get(source_function).kind, TreeKind::TypeApply(_)) {
        if expected != function || instantiation.origin != TypeArgumentOrigin::Explicit {
            return None;
        }
    } else if instantiation.origin != TypeArgumentOrigin::Inferred || expected != reference {
        return None;
    }
    if let TreeKind::TypeApply(app) = &node.kind {
        if node.ty != instantiation.callable
            || app.args.len() != instantiation.arguments.len()
            || app
                .args
                .iter()
                .zip(&instantiation.arguments)
                .any(|(&tree, &ty)| typed.try_get(tree).is_none_or(|arg| arg.ty != ty))
        {
            return None;
        }
    } else if function != reference {
        return None;
    }
    Some((*method, instantiation.callable, Some(instantiation)))
}
