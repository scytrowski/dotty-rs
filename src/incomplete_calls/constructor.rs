//! Declaration evidence for an unfinished primary constructor application.
use super::*;
use crate::{SourceConstructorParameter, SourceConstructorUse};

/// Signature of an eligible source primary constructor in an unfinished list.
/// IDs refer to one disposable naming revision. This candidate does not establish
/// a checked call or a valid class header.
#[derive(Debug)]
pub struct ProvisionalConstructorSignature<'a> {
    /// Whether the source allocates a class or initializes its direct parent.
    pub usage: SourceConstructorUse,
    /// Constructor owned by the class designated by `instance` or its applied type constructor.
    pub constructor: SymbolId,
    /// Exact substituted callable in this disposable session.
    pub ty: crate::core::TypeId,
    /// Original constructor declaration binder in the same session.
    pub declaration_ty: crate::core::TypeId,
    /// Known owner arguments, copied without inferring from unfinished operands.
    pub type_arguments: &'a [SourceType],
    /// Explicit arguments for generic candidates; absent for monomorphic constructors.
    pub type_argument_origin: Option<crate::core::TypeArgumentOrigin>,
    /// Concrete result type and canonical source class, including explicit type arguments.
    pub instance: &'a SourceType,
    /// Strict formals in declaration order.
    pub parameters: &'a [SourceSignatureParameter],
    /// Canonical class declarations, field roles and runtime formals in the same order.
    pub declarations: &'a [SourceConstructorParameter],
    /// Formal ordinal corresponding to the insertion position.
    pub active_parameter: usize,
}

#[derive(Debug)]
pub(super) struct ConstructorCandidate {
    usage: SourceConstructorUse,
    pub(super) prefix: PrefixMatch,
    constructor: SymbolId,
    ty: crate::core::TypeId,
    declaration_ty: crate::core::TypeId,
    type_arguments: Box<[SourceType]>,
    type_argument_origin: Option<crate::core::TypeArgumentOrigin>,
    instance: SourceType,
    pub(super) parameters: Box<[SourceSignatureParameter]>,
    declarations: Box<[SourceConstructorParameter]>,
}

impl ConstructorCandidate {
    pub(super) fn at(&self, active_parameter: usize) -> ProvisionalConstructorSignature<'_> {
        ProvisionalConstructorSignature {
            usage: self.usage,
            constructor: self.constructor,
            ty: self.ty,
            declaration_ty: self.declaration_ty,
            type_arguments: &self.type_arguments,
            type_argument_origin: self.type_argument_origin,
            instance: &self.instance,
            parameters: &self.parameters,
            declarations: &self.declarations,
            active_parameter,
        }
    }

    pub(super) fn capture(
        file: &NamedClassSource,
        list: &CallArgumentList,
        sources: &NamedClassSources<'_>,
        typer: &mut SourceTyper<'_>,
        context: ExpressionContext,
        usage: SourceConstructorUse,
    ) -> Option<Self> {
        let TreeKind::Apply(app) = &file.ast().get(list.application).kind else {
            return None;
        };
        let TreeKind::Select(select) = &file.ast().get(app.function).kind else {
            return None;
        };
        let qualifier = typer.type_expression(select.qualifier, context).ok()?;
        let candidates = typer
            .constructors_of(typer.typed_ast().get(qualifier).ty)
            .ok()?;
        let [candidate] = candidates.as_slice() else {
            return None;
        };
        let mut callable = candidate.callable;
        let mut type_arguments = Box::default();
        let mut type_argument_origin = None;
        if matches!(
            typer.store().types.try_get(candidate.callable),
            Some(crate::core::Type::Poly(_))
        ) {
            if !list.positional {
                return None;
            }
            // Reuse the typer's exact constructor substitution. Do not substitute
            // declaration parameters or class parameters independently here.
            let function = typer
                .type_application_function(list.application, context)
                .ok()?;
            let evidence = typer
                .source_typed_index()
                .constructor_instantiation(function)?;
            if evidence.constructor != candidate.symbol || evidence.binder != candidate.callable {
                return None;
            }
            callable = evidence.callable;
            type_arguments = evidence
                .arguments
                .iter()
                .map(|&ty| SourceType::capture(typer.store(), ty).ok())
                .collect::<Option<_>>()?;
            type_argument_origin = Some(evidence.origin);
        }
        let store = typer.store();
        let (provider, class) = sources.class(candidate.owner)?;
        if let SourceConstructorUse::DirectParent { child } = usage
            && (child == class.symbol
                || store
                    .symbols
                    .get(class.symbol)
                    .flags
                    .contains(crate::core::SymbolFlags::FINAL))
        {
            return None;
        }
        if class.constructor != candidate.symbol
            || store.symbols.get(candidate.symbol).visibility != crate::core::Visibility::Public
        {
            return None;
        }
        store.symbols.required_primary_clause(candidate.symbol)?;
        let SourceSymbolSignature::Method {
            clauses,
            result: instance,
            ..
        } = SourceSymbolInfo::capture_type(store, candidate.symbol, callable)?.signature
        else {
            return None;
        };
        let Ok([clause]) = <[_; 1]>::try_from(clauses.into_vec()) else {
            return None;
        };
        if clause.kind != crate::core::MethodKind::Plain {
            return None;
        }
        let parameters = clause.parameters;
        let declarations =
            crate::source_parameters::constructor_declarations(provider, class, store)?;
        if parameters.is_empty()
            || parameters.len() != declarations.len()
            || match &instance.kind {
                crate::SourceTypeKind::Named(named) => named.symbol != class.symbol,
                crate::SourceTypeKind::Applied { constructor, .. } => {
                    constructor.as_named()?.symbol != class.symbol
                }
                _ => true,
            }
        {
            return None;
        }
        let written = written_types(typer, context, file, list, &app.args);
        let prefix = PrefixMatch::new(list, &parameters, &written, typer);
        Some(Self {
            prefix,
            usage,
            constructor: candidate.symbol,
            ty: callable,
            declaration_ty: candidate.callable,
            type_arguments,
            type_argument_origin,
            instance,
            parameters,
            declarations,
        })
    }
}
