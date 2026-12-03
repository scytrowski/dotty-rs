//! Owned source type occurrences from completed signatures and committed bodies.
use std::collections::HashMap;

use crate::core::{
    AstArena, SemanticStore, SourceId, SourceSpan, Span, SymbolId, SymbolKind, TreeId, TreeKind,
    Type, TypeId, TypeRefTarget, Untyped,
};
use crate::source_declarations::canonical_symbol;
use crate::{NamedClassSource, SourceMemberTarget, SourceType};

/// The written source context containing a type reference. Nested type
/// arguments, tuple elements and function components keep the role of their containing annotation. All IDs belong to
/// the originating semantic session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeReferenceRole {
    /// An explicit annotation of an ordinary local `val` or `var` retained from
    /// a successfully checked class method. Failed members contribute none.
    Local {
        /// Canonical class method owning the local declaration.
        method: SymbolId,
        /// Exact local symbol supplied by the typer's committed binding.
        local: SymbolId,
    },
    /// An explicit annotation of a class-body field with a completed signature.
    /// Its initializer need not have been checked successfully.
    Field {
        /// Canonical class declaring the field.
        class: SymbolId,
        /// Class-owned field whose annotation contains this occurrence.
        field: SymbolId,
    },
    /// A method parameter's explicit type annotation.
    MethodParameter {
        /// Method owning the annotation.
        method: SymbolId,
        /// Canonical method-owned parameter.
        parameter: SymbolId,
    },
    /// An explicitly written method result annotation.
    MethodResult {
        /// Method owning the annotation.
        method: SymbolId,
    },
    /// A primary constructor parameter's annotation.
    ConstructorParameter {
        /// Canonical primary constructor.
        constructor: SymbolId,
        /// Class-owned source parameter or field.
        parameter: SymbolId,
        /// Constructor-owned executable formal for the same declaration.
        formal: SymbolId,
    },
    /// Explicit lower bound of a class or method type parameter.
    LowerBound {
        /// Canonical parameter declaring the bound.
        parameter: SymbolId,
    },
    /// Explicit upper bound of a class or method type parameter.
    UpperBound {
        /// Canonical parameter declaring the bound.
        parameter: SymbolId,
    },
    /// A written argument of an authenticated explicit method type application.
    MethodTypeArgument {
        /// Selected method overload; this does not change the referenced symbol's owner.
        method: SymbolId,
        /// Zero-based argument in the selected method's original binder order.
        ordinal: usize,
    },
    /// A written argument of an authenticated explicit primary allocation.
    ConstructorTypeArgument {
        /// Selected primary constructor.
        constructor: SymbolId,
        /// Zero-based owner type argument.
        ordinal: usize,
    },
    /// Class-name token of an authenticated explicit generic allocation.
    Construction {
        /// Selected primary constructor.
        constructor: SymbolId,
    },
}

/// A written type-name token paired with its completed semantic type. This is
/// an owned projection, not a second type model or a request to perform typing.
/// Names and structural types survive arena release; IDs and byte spans require
/// the original session and source revision. Missing, rejected or unsupported
/// annotations supply no references.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTypeReference {
    /// Canonical declaration designated by this token. A constructor-owned
    /// type-parameter copy targets its original class parameter.
    pub symbol: SymbolId,
    /// Semantic owner of that declaration, if it has one.
    pub owner: Option<SymbolId>,
    /// Exact declaration kind; builtins retain their real symbol and kind.
    pub kind: SymbolKind,
    /// Original UTF-8 token range, including backticks.
    pub origin: SourceSpan,
    /// Source declaration within the selected files, when available. Builtins
    /// can have a type without a local navigation target.
    pub target: Option<SourceMemberTarget>,
    /// Position in the signature, value annotation, bound or checked application.
    pub role: TypeReferenceRole,
    /// Type denoted by this syntax. For an applied constructor token this is
    /// the complete application, while each argument has its own occurrence.
    /// A constructor annotation can retain its executable parameter binder here
    /// while `symbol` identifies the canonical source declaration.
    pub ty: SourceType,
}

pub(crate) fn signature_references(
    file: &NamedClassSource,
    targets: &HashMap<SymbolId, SourceMemberTarget>,
    store: &SemanticStore,
    parameters: &crate::source_type_parameters::TypeParameters,
) -> Vec<ResolvedTypeReference> {
    let mut result = Vec::new();
    for class in file.classes() {
        for field in class.fields() {
            if canonical_symbol(store, file.index(), file.source(), field.tree, class.symbol)
                != Some(field.symbol)
            {
                continue;
            }
            let symbol = store.symbols.get(field.symbol);
            let crate::core::SymbolInfo::Complete(ty) = symbol.info else {
                continue;
            };
            let Some(TreeKind::ValDef(value)) = file.ast().try_get(field.tree).map(|n| &n.kind)
            else {
                continue;
            };
            if symbol.kind != SymbolKind::Field || symbol.name != *value.name.as_name() {
                continue;
            }
            result.extend(
                capture_annotation(
                    file,
                    targets,
                    store,
                    value.tpt,
                    ty,
                    TypeReferenceRole::Field {
                        class: class.symbol,
                        field: field.symbol,
                    },
                    parameters,
                )
                .unwrap_or_default(),
            );
        }
        for declaration in std::iter::once(crate::source_declarations::Declaration {
            symbol: class.constructor,
            tree: match file.index().definition_of(class.constructor) {
                Some(crate::core::SourceDefinition::Canonical { source, tree })
                    if source == file.source() =>
                {
                    tree
                }
                _ => continue,
            },
        })
        .chain(class.methods())
        {
            let Some(signature) = crate::source_signature_types::written_signature(
                file,
                store,
                declaration.symbol,
                declaration.tree,
            ) else {
                continue;
            };
            let constructor = declaration.symbol == class.constructor;
            if constructor
                && (signature.clauses.len() != 1
                    || signature.clauses[0].ty.kind != crate::core::MethodKind::Plain)
            {
                continue;
            }
            for clause in &signature.clauses {
                for (&tree, slot) in clause.parameters.iter().zip(&clause.ty.params) {
                    let Some(TreeKind::ValDef(parameter)) =
                        file.ast().try_get(tree).map(|n| &n.kind)
                    else {
                        continue;
                    };
                    if parameter.name != slot.name {
                        continue;
                    }
                    let Some(symbol) = canonical_symbol(
                        store,
                        file.index(),
                        file.source(),
                        tree,
                        if constructor {
                            class.symbol
                        } else {
                            declaration.symbol
                        },
                    ) else {
                        continue;
                    };
                    if slot.varargs != is_repeated_parameter(store, symbol)
                        || (constructor
                            && (slot.varargs
                                || matches!(
                                    store.types.try_get(slot.ty),
                                    Some(Type::ByName { .. })
                                )))
                    {
                        continue;
                    }
                    let role = if constructor {
                        let Some(formal) =
                            file.index()
                                .derived_symbol_at(class.constructor, file.source(), tree)
                        else {
                            continue;
                        };
                        if !store.symbols.contains(formal)
                            || store.symbols.get(formal).owner != Some(class.constructor)
                            || store.symbols.get(formal).kind != SymbolKind::Parameter
                            || file.index().definition_of(formal)
                                != Some(crate::core::SourceDefinition::Derived {
                                    source: file.source(),
                                    tree,
                                })
                        {
                            continue;
                        }
                        TypeReferenceRole::ConstructorParameter {
                            constructor: class.constructor,
                            parameter: symbol,
                            formal,
                        }
                    } else {
                        TypeReferenceRole::MethodParameter {
                            method: declaration.symbol,
                            parameter: symbol,
                        }
                    };
                    result.extend(
                        capture_annotation(
                            file,
                            targets,
                            store,
                            parameter.tpt,
                            slot.ty,
                            role,
                            parameters,
                        )
                        .unwrap_or_default(),
                    );
                }
            }
            if !constructor {
                result.extend(
                    capture_annotation(
                        file,
                        targets,
                        store,
                        signature.result,
                        signature.result_type,
                        TypeReferenceRole::MethodResult {
                            method: declaration.symbol,
                        },
                        parameters,
                    )
                    .unwrap_or_default(),
                );
            }
        }
    }
    result.sort_unstable_by_key(|r| r.origin.span().range().start());
    result
}

pub(crate) fn capture_annotation(
    file: &NamedClassSource,
    targets: &HashMap<SymbolId, SourceMemberTarget>,
    store: &SemanticStore,
    tree: TreeId<Untyped>,
    ty: TypeId,
    role: TypeReferenceRole,
    parameters: &crate::source_type_parameters::TypeParameters,
) -> Option<Vec<ResolvedTypeReference>> {
    let mut walk = Walk {
        file,
        targets,
        store,
        remaining: 256,
        role,
        parameters,
    };
    let mut result = Vec::new();
    if matches!(role, TypeReferenceRole::MethodParameter { parameter, .. } if is_repeated_parameter(store, parameter))
    {
        // Method binders keep the contextual element type, while parameter
        // symbols keep the marker. In a Poly binder these need not share IDs.
        walk.visit_repeated_parameter(tree, ty, 0, &mut result)?;
    } else {
        walk.visit(tree, ty, None, 0, &mut result)?;
    }
    Some(result)
}

pub(crate) fn local_references(
    file: &NamedClassSource,
    targets: &HashMap<SymbolId, SourceMemberTarget>,
    store: &SemanticStore,
    parameters: &crate::source_type_parameters::TypeParameters,
    bodies: &crate::CheckedClassBodies,
    typed_ast: &crate::core::AstArena<crate::core::Typed>,
    navigation: &crate::SourceFileCalls,
) -> Vec<ResolvedTypeReference> {
    let mut result = Vec::new();
    for class in file.classes() {
        let Some(body) = bodies.get(class.symbol) else {
            continue;
        };
        let Some(bindings) = body.bindings() else {
            continue;
        };
        for binding in body.local_bindings() {
            let (source, tree) = binding.source_declaration();
            if source != file.source()
                || !store.symbols.contains(binding.symbol())
                || bindings.get(source, tree) != Some(binding.declaration())
            {
                continue;
            }
            let symbol = store.symbols.get(binding.symbol());
            let Some(method) = symbol.owner else { continue };
            if symbol.kind != SymbolKind::Local
                || symbol.origin != crate::core::SymbolOrigin::Source(source)
                || navigation.target(source, method).is_none()
                || store.symbols.get(method).owner != Some(class.symbol)
            {
                continue;
            }
            let crate::core::SymbolInfo::Complete(ty) = symbol.info else {
                continue;
            };
            let Some(TreeKind::ValDef(value)) = file.ast().try_get(tree).map(|n| &n.kind) else {
                continue;
            };
            let Some(TreeKind::ValDef(typed)) =
                typed_ast.try_get(binding.declaration()).map(|n| &n.kind)
            else {
                continue;
            };
            if value.name != typed.name
                || symbol.name != *value.name.as_name()
                || typed_ast.try_get(typed.tpt).is_none_or(|n| n.ty != ty)
            {
                continue;
            }
            result.extend(
                capture_annotation(
                    file,
                    targets,
                    store,
                    value.tpt,
                    ty,
                    TypeReferenceRole::Local {
                        method,
                        local: binding.symbol(),
                    },
                    parameters,
                )
                .unwrap_or_default(),
            );
        }
    }
    result
}

struct Walk<'a> {
    file: &'a NamedClassSource,
    targets: &'a HashMap<SymbolId, SourceMemberTarget>,
    store: &'a SemanticStore,
    remaining: usize,
    role: TypeReferenceRole,
    parameters: &'a crate::source_type_parameters::TypeParameters,
}
impl Walk<'_> {
    fn visit(
        &mut self,
        tree: TreeId<Untyped>,
        ty: TypeId,
        display: Option<TypeId>,
        depth: usize,
        out: &mut Vec<ResolvedTypeReference>,
    ) -> Option<()> {
        if depth >= 64 || self.remaining == 0 {
            return None;
        }
        self.remaining -= 1;
        let node = self.file.ast().try_get(tree)?;
        if matches!(node.kind, TreeKind::TypeTree(_)) {
            return Some(());
        }
        let origin = node.position.filter(|p| p.source() == self.file.source())?;
        match (&node.kind, self.store.types.try_get(ty)?) {
            (TreeKind::SingletonTypeTree(singleton), Type::Constant(constant))
                if display.is_none() =>
            {
                // A literal has no declaration symbol. Authenticate its exact
                // decoded payload and original positioned child before keeping
                // surrounding named occurrences; never widen or resolve it.
                if depth + 1 >= 64 || self.remaining == 0 {
                    return None;
                }
                self.remaining -= 1;
                annotation_child_range(self.file.ast(), origin, singleton.reference)?;
                let TreeKind::Literal(literal) =
                    &self.file.ast().try_get(singleton.reference)?.kind
                else {
                    return None;
                };
                (literal.value == *constant
                    && crate::SourceLiteral::capture(self.store, constant).is_some())
                .then_some(())
            }
            (TreeKind::ByNameTypeTree(by_name), Type::ByName { result }) if display.is_none() => {
                annotation_child_range(self.file.ast(), origin, by_name.result)?;
                self.visit(by_name.result, *result, None, depth + 1, out)
            }
            (TreeKind::PhaseSpecific(crate::core::UntypedNode::Parens(parens)), _) => {
                let inner = parens.inner;
                annotation_child_range(self.file.ast(), origin, inner)?;
                // A parenthesized applied constructor still displays the whole
                // application at its written constructor token.
                self.visit(inner, ty, display, depth + 1, out)
            }
            (
                TreeKind::PhaseSpecific(crate::core::UntypedNode::InfixOp(infix)),
                Type::Or { left, right } | Type::And { left, right },
            ) if display.is_none() => {
                if self.remaining < 2
                    || !infix.op.is_type()
                    || !matches!(
                        (
                            self.store.names.try_resolve(infix.op.text()),
                            self.store.types.try_get(ty)?
                        ),
                        (Some("|"), Type::Or { .. }) | (Some("&"), Type::And { .. })
                    )
                {
                    return None;
                }
                let (left_tree, right_tree, left, right) = (infix.left, infix.right, *left, *right);
                let left_range = annotation_child_range(self.file.ast(), origin, left_tree)?;
                let right_range = annotation_child_range(self.file.ast(), origin, right_tree)?;
                if left_range.end() >= right_range.start() {
                    return None;
                }
                self.visit(left_tree, left, None, depth + 1, out)?;
                self.visit(right_tree, right, None, depth + 1, out)
            }
            (
                TreeKind::PhaseSpecific(crate::core::UntypedNode::Function(function)),
                Type::Applied { tycon, args },
            ) if display.is_none()
                && function.params.len() <= crate::typer::MAX_SOURCE_FUNCTION_ARITY
                && args.len() == function.params.len() + 1
                && scala_constructor(self.store, *tycon, "Function", function.params.len()) =>
            {
                let mut children = function.params.clone();
                children.push(function.body);
                let args = args.clone();
                self.visit_desugared(origin, &args, &children, depth, out)
            }
            (
                TreeKind::PhaseSpecific(crate::core::UntypedNode::FunctionWithMods(function)),
                Type::Applied { tycon, args },
            ) if display.is_none()
                && function.params.len() <= crate::typer::MAX_SOURCE_FUNCTION_ARITY
                && args.len() == function.params.len() + 1
                && function.erased_params.len() == function.params.len()
                && function.erased_params.iter().all(|erased| !erased)
                && function.modifiers.visibility.is_none()
                && function.modifiers.annotations.is_empty()
                && function.modifiers.modifiers.as_slice()
                    == [crate::core::ast::Modifier::Given]
                && scala_constructor(
                    self.store,
                    *tycon,
                    "ContextFunction",
                    function.params.len(),
                ) =>
            {
                let mut children = function.params.clone();
                children.push(function.result);
                let args = args.clone();
                self.visit_desugared(origin, &args, &children, depth, out)
            }
            (
                TreeKind::PhaseSpecific(crate::core::UntypedNode::Tuple(tuple)),
                Type::Applied { tycon, args },
            ) if display.is_none()
                && (2..=22).contains(&tuple.elements.len())
                && args.len() == tuple.elements.len()
                && scala_constructor(self.store, *tycon, "Tuple", tuple.elements.len()) =>
            {
                let args = args.clone();
                self.visit_desugared(origin, &args, &tuple.elements, depth, out)
            }
            (
                TreeKind::Select(select),
                Type::TypeRef {
                    prefix,
                    target: TypeRefTarget::Symbol(symbol),
                },
            ) if !select.is_type_projection => {
                if !self.store.symbols.contains(*symbol) {
                    return None;
                }
                let entry = self.store.symbols.get(*symbol);
                let owner = entry
                    .owner
                    .filter(|owner| self.store.symbols.contains(*owner))?;
                let package_prefix = match self.store.types.try_get(*prefix) {
                    Some(Type::NoPrefix) => true,
                    Some(Type::TypeRef {
                        target: TypeRefTarget::Symbol(package),
                        ..
                    }) => *package == owner,
                    _ => false,
                };
                if !matches!(entry.kind, SymbolKind::Class | SymbolKind::Trait)
                    || entry.name != select.name
                    || self.store.symbols.get(owner).kind != SymbolKind::Package
                    || !package_prefix
                {
                    return None;
                }
                let origin = dotted_type_name(
                    self.file.ast(),
                    &self.file.named().syntax().member_names,
                    self.file.source(),
                    tree,
                    depth,
                    &mut self.remaining,
                )?;
                out.push(ResolvedTypeReference {
                    symbol: *symbol,
                    owner: entry.owner,
                    kind: entry.kind,
                    origin,
                    target: self.targets.get(symbol).copied(),
                    role: self.role,
                    ty: SourceType::capture(self.store, display.unwrap_or(ty)).ok()?,
                });
                Some(())
            }
            (
                TreeKind::Ident(ident),
                Type::TypeRef {
                    target: TypeRefTarget::Symbol(symbol),
                    ..
                },
            ) => {
                if !self.store.symbols.contains(*symbol) {
                    return None;
                }
                let entry = self.store.symbols.get(*symbol);
                if !matches!(
                    entry.kind,
                    SymbolKind::Class | SymbolKind::Trait | SymbolKind::TypeParameter
                ) || entry.name != ident.name
                {
                    return None;
                }
                let symbol = self.parameters.canonical(*symbol);
                let entry = self.store.symbols.get(symbol);
                if entry.name != ident.name {
                    return None;
                }
                out.push(ResolvedTypeReference {
                    symbol,
                    owner: entry.owner,
                    kind: entry.kind,
                    origin,
                    target: self.targets.get(&symbol).copied(),
                    role: self.role,
                    ty: SourceType::capture(self.store, display.unwrap_or(ty)).ok()?,
                });
                Some(())
            }
            (TreeKind::Ident(ident), Type::ParamRef { binder, index }) => {
                let symbol = self.parameters.parameter(*binder, *index)?;
                let entry = self.store.symbols.get(symbol);
                if entry.name != ident.name {
                    return None;
                }
                out.push(ResolvedTypeReference {
                    symbol,
                    owner: entry.owner,
                    kind: entry.kind,
                    origin,
                    target: self.targets.get(&symbol).copied(),
                    role: self.role,
                    ty: SourceType::capture(self.store, display.unwrap_or(ty)).ok()?,
                });
                Some(())
            }
            (TreeKind::AppliedTypeTree(applied), Type::Applied { tycon, args })
                if applied.args.len() == args.len() =>
            {
                // The selected constructor keeps the complete applied view;
                // its children are paired in canonical argument order.
                if args.len() >= self.remaining {
                    return None;
                }
                let tycon = *tycon;
                let args = args.clone();
                self.visit(applied.tpt, tycon, Some(ty), depth + 1, out)?;
                for (&tree, ty) in applied.args.iter().zip(args) {
                    self.visit(tree, ty, None, depth + 1, out)?;
                }
                Some(())
            }
            // Inferred results have no written token.
            (TreeKind::TypeTree(_), _) => Some(()),
            _ => None,
        }
    }
    fn visit_repeated_parameter(
        &mut self,
        tree: TreeId<Untyped>,
        element: TypeId,
        depth: usize,
        out: &mut Vec<ResolvedTypeReference>,
    ) -> Option<()> {
        if depth >= 64 || self.remaining == 0 {
            return None;
        }
        self.remaining -= 1;
        let node = self.file.ast().try_get(tree)?;
        let origin = node.position.filter(|p| p.source() == self.file.source())?;
        let TreeKind::PhaseSpecific(crate::core::UntypedNode::PostfixOp(postfix)) = &node.kind
        else {
            return None;
        };
        if !postfix.op.is_type() || self.store.names.try_resolve(postfix.op.text()) != Some("*") {
            return None;
        }
        annotation_child_range(self.file.ast(), origin, postfix.operand)?;
        self.visit(postfix.operand, element, None, depth + 1, out)
    }

    // Function and tuple syntax has no written constructor token. Pair only its
    // original children with the completed application's canonical arguments.
    fn visit_desugared(
        &mut self,
        origin: SourceSpan,
        args: &[TypeId],
        children: &[TreeId<Untyped>],
        depth: usize,
        out: &mut Vec<ResolvedTypeReference>,
    ) -> Option<()> {
        if children.len() != args.len() || children.len() > self.remaining {
            return None;
        }
        let mut previous_end = None;
        for (&child, &ty) in children.iter().zip(args) {
            let range = annotation_child_range(self.file.ast(), origin, child)?;
            if previous_end.is_some_and(|end| end >= range.start()) {
                return None;
            }
            previous_end = Some(range.end());
            let mut tree = child;
            let mut level = depth + 1;
            if let TreeKind::ValDef(parameter) = &self.file.ast().try_get(child)?.kind {
                if level >= 64 || self.remaining == 0 {
                    return None;
                }
                self.remaining -= 1;
                let position = self.file.ast().try_get(child)?.position?;
                annotation_child_range(self.file.ast(), position, parameter.tpt)?;
                tree = parameter.tpt;
                level += 1;
            }
            self.visit(tree, ty, None, level, out)?;
        }
        Some(())
    }
}

fn is_repeated_parameter(store: &SemanticStore, parameter: SymbolId) -> bool {
    store.symbols.contains(parameter)
        && matches!(store.symbols.info(parameter), crate::core::SymbolInfo::Complete(ty)
            if matches!(store.types.try_get(*ty), Some(Type::Repeated { .. })))
}

// Validate the selected semantic constructor's shape; never look up a new
// identity from spelling. The completed annotation supplies the actual symbol.
fn scala_constructor(store: &SemanticStore, tycon: TypeId, family: &str, arity: usize) -> bool {
    let Some(Type::TypeRef {
        prefix,
        target: TypeRefTarget::Symbol(class),
    }) = store.types.try_get(tycon)
    else {
        return false;
    };
    if !store.symbols.contains(*class) {
        return false;
    }
    let entry = store.symbols.get(*class);
    if !matches!(entry.kind, SymbolKind::Class | SymbolKind::Trait)
        || !entry.name.is_type()
        || store.names.try_resolve(entry.name.text()) != Some(format!("{family}{arity}").as_str())
    {
        return false;
    }
    let Some(package) = entry.owner.filter(|p| store.symbols.contains(*p)) else {
        return false;
    };
    let owner = store.symbols.get(package);
    if owner.kind != SymbolKind::Package
        || store.names.try_resolve(owner.name.text()) != Some("scala")
    {
        return false;
    }
    let Some(root) = owner.owner.filter(|p| store.symbols.contains(*p)) else {
        return false;
    };
    let root = store.symbols.get(root);
    if root.kind != SymbolKind::Package
        || root.owner.is_some()
        || store.names.try_resolve(root.name.text()) != Some("")
    {
        return false;
    }
    matches!(store.types.try_get(*prefix), Some(Type::NoPrefix))
        || matches!(store.types.try_get(*prefix), Some(Type::TypeRef { target: TypeRefTarget::Symbol(p), .. }) if *p == package)
}

fn annotation_child_range(
    ast: &AstArena<Untyped>,
    parent: SourceSpan,
    child: TreeId<Untyped>,
) -> Option<crate::core::TextRange> {
    let range = ast
        .try_get(child)?
        .position
        .filter(|p| p.source() == parent.source())?
        .span()
        .range();
    let parent = parent.span().range();
    (!range.is_empty() && parent.start() <= range.start() && range.end() <= parent.end())
        .then_some(range)
}

// Validate the original syntax path and its exact recorded terminal token.
// Package resolution has already happened in the completed semantic type;
// this walk neither compares qualifier spellings nor resolves names again.
fn dotted_type_name(
    ast: &AstArena<Untyped>,
    names: &crate::parser::SourceMemberNames,
    source: SourceId,
    tree: TreeId<Untyped>,
    depth: usize,
    remaining: &mut usize,
) -> Option<SourceSpan> {
    let terminal = names.type_name(tree)?;
    let mut current = tree;
    let mut level = depth;
    loop {
        if level >= 64 {
            return None;
        }
        let node = ast.try_get(current)?;
        let position = node
            .position
            .filter(|p| p.source() == source)?
            .span()
            .range();
        let token = names.type_name(current)?;
        if token.is_empty() || token.start() < position.start() || token.end() > position.end() {
            return None;
        }
        match &node.kind {
            TreeKind::Ident(ident) if ident.name.is_type() && token == position => {
                return Some(SourceSpan::new(source, Span::without_point(terminal)));
            }
            TreeKind::Select(select) if select.name.is_type() && !select.is_type_projection => {
                let qualifier = ast
                    .try_get(select.qualifier)?
                    .position
                    .filter(|p| p.source() == source)?
                    .span()
                    .range();
                if qualifier.start() < position.start() || qualifier.end() >= token.start() {
                    return None;
                }
                *remaining = remaining.checked_sub(1)?;
                current = select.qualifier;
                level += 1;
            }
            _ => return None,
        }
    }
}

pub(crate) fn method_arguments(
    file: &NamedClassSource,
    targets: &HashMap<SymbolId, SourceMemberTarget>,
    store: &SemanticStore,
    parameters: &crate::source_type_parameters::TypeParameters,
    root: TreeId<Untyped>,
    method: SymbolId,
    evidence: &crate::core::MethodInstantiation,
) -> Vec<ResolvedTypeReference> {
    if evidence.origin != crate::core::TypeArgumentOrigin::Explicit {
        return Vec::new();
    }
    let Some(chain) =
        crate::core::ast::SourceApplicationChain::capture(file.ast(), file.source(), root)
    else {
        return Vec::new();
    };
    let Some(TreeKind::TypeApply(application)) =
        file.ast().try_get(chain.function()).map(|n| &n.kind)
    else {
        return Vec::new();
    };
    if application.args.len() != evidence.arguments.len() {
        return Vec::new();
    }
    let mut result = Vec::new();
    for (ordinal, (&tree, &ty)) in application.args.iter().zip(&evidence.arguments).enumerate() {
        let Some(references) = capture_annotation(
            file,
            targets,
            store,
            tree,
            ty,
            TypeReferenceRole::MethodTypeArgument { method, ordinal },
            parameters,
        ) else {
            return Vec::new();
        };
        result.extend(references);
    }
    result
}

pub(crate) fn constructor_arguments(
    file: &NamedClassSource,
    targets: &HashMap<SymbolId, SourceMemberTarget>,
    store: &SemanticStore,
    parameters: &crate::source_type_parameters::TypeParameters,
    root: TreeId<Untyped>,
    evidence: &crate::core::ConstructorInstantiation,
) -> Vec<ResolvedTypeReference> {
    if evidence.origin != crate::core::TypeArgumentOrigin::Explicit {
        return Vec::new();
    }
    let Some(TreeKind::Apply(call)) = file.ast().try_get(root).map(|n| &n.kind) else {
        return Vec::new();
    };
    let Some(TreeKind::Select(select)) = file.ast().try_get(call.function).map(|n| &n.kind) else {
        return Vec::new();
    };
    let Some(TreeKind::New(new)) = file.ast().try_get(select.qualifier).map(|n| &n.kind) else {
        return Vec::new();
    };
    let Some(TreeKind::AppliedTypeTree(application)) = file.ast().try_get(new.tpt).map(|n| &n.kind)
    else {
        return Vec::new();
    };
    if application.args.len() != evidence.arguments.len() {
        return Vec::new();
    }
    let Some(mut references) = capture_annotation(
        file,
        targets,
        store,
        new.tpt,
        evidence.instance,
        TypeReferenceRole::Construction {
            constructor: evidence.constructor,
        },
        parameters,
    ) else {
        return Vec::new();
    };
    let ranges: Option<Vec<_>> = application
        .args
        .iter()
        .map(|&tree| {
            file.ast()
                .try_get(tree)?
                .position
                .filter(|p| p.source() == file.source())
                .map(|p| p.span().range())
        })
        .collect();
    let Some(ranges) = ranges else {
        return Vec::new();
    };
    // Both syntax arguments and captured occurrences are in written order.
    let mut ordinal = 0;
    for reference in &mut references {
        let at = reference.origin.span().range().start();
        while ordinal < ranges.len() && ranges[ordinal].end() <= at {
            ordinal += 1;
        }
        if ranges.get(ordinal).is_some_and(|range| range.contains(at)) {
            reference.role = TypeReferenceRole::ConstructorTypeArgument {
                constructor: evidence.constructor,
                ordinal,
            };
        }
    }

    references
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameter_mode_wrappers_share_budgets_and_require_consistent_repeated_flags() {
        let source = SourceId::from_index(7);
        let mut store = SemanticStore::new();
        let defs = crate::core::Definitions::bootstrap(&mut store);
        let mut packages = crate::core::Packages::new();
        let file = crate::parse_source(source, "class Item; class Ops { def force(x: => Item): Int = 1; def many(xs: Item*): Int = 1 }", Default::default()).unwrap().bind(&mut store.names).name("Ops.scala", &mut store, &mut packages).unwrap().into_classes(&store).unwrap();
        let targets = HashMap::new();
        let parameters = crate::source_type_parameters::TypeParameters::default();
        let mut repeated = None;
        for (ordinal, declaration) in file.classes()[1].methods().enumerate() {
            let TreeKind::DefDef(def) = &file.ast().get(declaration.tree).kind else {
                panic!()
            };
            let param = def.value_param_clauses[0][0];
            let parameter = file.index().symbol_at(source, param).unwrap();
            let TreeKind::ValDef(value) = &file.ast().get(param).kind else {
                panic!()
            };
            let method = crate::typer::SourceTyper::new(
                file.ast(),
                source,
                file.index(),
                &mut store,
                defs,
                &packages,
            )
            .complete_symbol(declaration.symbol)
            .unwrap();
            let Type::Method(info) = store.types.get(method) else {
                panic!()
            };
            let slot = info.params[0];
            let role = TypeReferenceRole::MethodParameter {
                method: declaration.symbol,
                parameter,
            };
            assert_eq!(
                capture_annotation(
                    &file,
                    &targets,
                    &store,
                    value.tpt,
                    slot.ty,
                    role,
                    &parameters
                )
                .unwrap()
                .len(),
                1
            );
            for (remaining, depth, accepted) in
                [(2, 0, true), (1, 0, false), (2, 62, true), (2, 63, false)]
            {
                let mut walk = Walk {
                    file: &file,
                    targets: &targets,
                    store: &store,
                    remaining,
                    role,
                    parameters: &parameters,
                };
                let outcome = if ordinal == 1 {
                    walk.visit_repeated_parameter(value.tpt, slot.ty, depth, &mut Vec::new())
                } else {
                    walk.visit(value.tpt, slot.ty, None, depth, &mut Vec::new())
                };
                assert_eq!(outcome.is_some(), accepted);
            }
            if ordinal == 1 {
                repeated = Some((declaration.symbol, parameter, info.clone()));
            }
        }
        let (method, parameter, mut info) = repeated.unwrap();
        info.params[0].varargs = false;
        let malformed = store.types.alloc(Type::Method(info.clone()));
        store
            .symbols
            .set_info(method, crate::core::SymbolInfo::Complete(malformed));
        assert!(!signature_references(&file, &targets, &store, &parameters).iter().any(|r| matches!(r.role, TypeReferenceRole::MethodParameter { parameter: p, .. } if p == parameter)));
        info.params[0].varargs = true;
        let signature = store.types.alloc(Type::Method(info));
        store
            .symbols
            .set_info(method, crate::core::SymbolInfo::Complete(signature));
        store
            .symbols
            .set_info(parameter, crate::core::SymbolInfo::Complete(defs.int));
        let mark = store.checkpoint();
        let refs = signature_references(&file, &targets, &store, &parameters);
        assert!(!refs.iter().any(|r| matches!(r.role, TypeReferenceRole::MethodParameter { parameter: p, .. } if p == parameter)));
        assert!(refs.iter().any(|r| matches!(r.role, TypeReferenceRole::MethodParameter { method: m, .. } if m != method)));
        assert_eq!(store.checkpoint(), mark);
    }

    #[test]
    fn desugared_annotations_reject_wrong_families_argument_order_and_exhausted_budgets() {
        let source = SourceId::from_index(7);
        let mut store = SemanticStore::new();
        let defs = crate::core::Definitions::bootstrap(&mut store);
        let mut packages = crate::core::Packages::new();
        let mut units = Vec::new();
        for (id, text) in [
            (
                1,
                "package scala\nclass Function1[A, R]; class Tuple2[A, B]",
            ),
            (2, "package other\nclass Function1[A, R]"),
            (3, "package other.scala\nclass Function1[A, R]"),
            (
                7,
                "class A; class B; class Use { def f(x: (A => B)): Int = 1; def pair(x: (A, B)): Int = 1; def ctx(x: A ?=> B): Int = 1 }",
            ),
        ] {
            units.push(
                crate::parse_source(SourceId::from_index(id), text, Default::default())
                    .unwrap()
                    .bind(&mut store.names)
                    .name("Shapes.scala", &mut store, &mut packages)
                    .unwrap()
                    .into_classes(&store)
                    .unwrap(),
            );
        }
        let file = &units[3];
        let targets = HashMap::new();
        let parameters = crate::source_type_parameters::TypeParameters::default();
        for (ordinal, budget, last_depth) in [(0, 4, 61), (1, 3, 62), (2, 3, 62)] {
            let method = file.classes()[2].methods().nth(ordinal).unwrap();
            let TreeKind::DefDef(def) = &file.ast().get(method.tree).kind else {
                panic!()
            };
            let TreeKind::ValDef(param) = &file.ast().get(def.value_param_clauses[0][0]).kind
            else {
                panic!()
            };
            let tree = param.tpt;
            let method_ty = crate::typer::SourceTyper::new(
                file.ast(),
                source,
                file.index(),
                &mut store,
                defs,
                &packages,
            )
            .complete_symbol(method.symbol)
            .unwrap();
            let Type::Method(info) = store.types.get(method_ty) else {
                panic!()
            };
            let ty = info.params[0].ty;
            let Type::Applied { tycon, args } = store.types.get(ty) else {
                panic!()
            };
            let tycon = *tycon;
            let args = args.clone();
            let role = TypeReferenceRole::MethodParameter {
                method: method.symbol,
                parameter: file
                    .index()
                    .symbol_at(source, def.value_param_clauses[0][0])
                    .unwrap(),
            };
            assert_eq!(
                capture_annotation(file, &targets, &store, tree, ty, role, &parameters)
                    .unwrap()
                    .len(),
                2
            );
            let mut wrong_args = args.clone();
            wrong_args[1] = args[0];
            let wrong = store.types.alloc(Type::Applied {
                tycon,
                args: wrong_args,
            });
            assert_eq!(
                capture_annotation(file, &targets, &store, tree, wrong, role, &parameters),
                None
            );
            let wrong = store.types.alloc(Type::Applied {
                tycon,
                args: vec![args[0]],
            });
            assert_eq!(
                capture_annotation(file, &targets, &store, tree, wrong, role, &parameters),
                None
            );
            if ordinal == 0 {
                for decoy in [&units[1], &units[2]] {
                    let tycon = store.types.alloc(Type::TypeRef {
                        prefix: defs.no_prefix,
                        target: TypeRefTarget::Symbol(decoy.classes()[0].symbol),
                    });
                    let wrong = store.types.alloc(Type::Applied {
                        tycon,
                        args: args.clone(),
                    });
                    assert_eq!(
                        capture_annotation(file, &targets, &store, tree, wrong, role, &parameters),
                        None
                    );
                }
            }
            for (remaining, depth, accepted) in [
                (budget, 0, true),
                (budget - 1, 0, false),
                (budget, last_depth, true),
                (budget, last_depth + 1, false),
            ] {
                let mut walk = Walk {
                    file,
                    targets: &targets,
                    store: &store,
                    remaining,
                    role,
                    parameters: &parameters,
                };
                assert_eq!(
                    walk.visit(tree, ty, None, depth, &mut Vec::new()).is_some(),
                    accepted,
                    "{ordinal}: {remaining}, {depth}"
                );
            }
        }
    }

    #[test]
    fn compound_annotations_require_matching_semantic_shape_and_share_wrapper_budgets() {
        let source = SourceId::from_index(7);
        let mut store = SemanticStore::new();
        let defs = crate::core::Definitions::bootstrap(&mut store);
        let mut packages = crate::core::Packages::new();
        let file = crate::parse_source(
            source,
            "class A; class B; class Use { def f(x: (A | B)): Int = 1 }",
            Default::default(),
        )
        .unwrap()
        .bind(&mut store.names)
        .name("Use.scala", &mut store, &mut packages)
        .unwrap()
        .into_classes(&store)
        .unwrap();
        let method = file.classes()[2].methods().next().unwrap().symbol;
        let ty = crate::typer::SourceTyper::new(
            file.ast(),
            source,
            file.index(),
            &mut store,
            defs,
            &packages,
        )
        .complete_symbol(method)
        .unwrap();
        let Type::Method(method_type) = store.types.get(ty) else {
            panic!()
        };
        let ty = method_type.params[0].ty;
        let Type::Or { left, right } = *store.types.get(ty) else {
            panic!()
        };
        let tree = file
            .ast()
            .iter()
            .find(|(_, n)| {
                matches!(
                    n.kind,
                    TreeKind::PhaseSpecific(crate::core::UntypedNode::Parens(_))
                )
            })
            .unwrap()
            .0;
        let mismatched = store.types.alloc(Type::And { left, right });
        let swapped = store.types.alloc(Type::Or {
            left: right,
            right: left,
        });
        let checkpoint = store.checkpoint();
        let missing = store.types.alloc(Type::NoType);
        store.rollback_to(checkpoint);
        let targets = HashMap::new();
        let parameters = crate::source_type_parameters::TypeParameters::default();
        let role = TypeReferenceRole::MethodResult { method };
        assert_eq!(
            capture_annotation(&file, &targets, &store, tree, ty, role, &parameters)
                .unwrap()
                .len(),
            2
        );
        for rejected in [mismatched, swapped, missing] {
            assert_eq!(
                capture_annotation(&file, &targets, &store, tree, rejected, role, &parameters),
                None
            );
        }
        for (remaining, depth, accepted) in
            [(4, 0, true), (3, 0, false), (4, 61, true), (4, 62, false)]
        {
            let mut walk = Walk {
                file: &file,
                targets: &targets,
                store: &store,
                remaining,
                role,
                parameters: &parameters,
            };
            assert_eq!(
                walk.visit(tree, ty, None, depth, &mut Vec::new()).is_some(),
                accepted
            );
        }
    }

    #[test]
    fn literal_components_authenticate_payloads_without_partial_references_or_extra_budget() {
        use crate::core::Constant;
        let source = SourceId::from_index(7);
        let mut store = SemanticStore::new();
        let defs = crate::core::Definitions::bootstrap(&mut store);
        let mut packages = crate::core::Packages::new();
        let file = crate::parse_source(
            source,
            "class A; class Pair[X, Y]; class Use { def f(x: Pair[1, A]): Int = 1 }",
            Default::default(),
        )
        .unwrap()
        .bind(&mut store.names)
        .name("Use.scala", &mut store, &mut packages)
        .unwrap()
        .into_classes(&store)
        .unwrap();
        let method = file.classes()[2].methods().next().unwrap();
        let info = crate::typer::SourceTyper::new(
            file.ast(),
            source,
            file.index(),
            &mut store,
            defs,
            &packages,
        )
        .complete_symbol(method.symbol)
        .unwrap();
        let Type::Method(info) = store.types.get(info) else {
            panic!()
        };
        let ty = info.params[0].ty;
        let Type::Applied { tycon, args } = store.types.get(ty) else {
            panic!()
        };
        let tycon = *tycon;
        let args = args.clone();
        let TreeKind::DefDef(def) = &file.ast().get(method.tree).kind else {
            panic!()
        };
        let TreeKind::ValDef(param) = &file.ast().get(def.value_param_clauses[0][0]).kind else {
            panic!()
        };
        let tree = param.tpt;
        let targets = HashMap::new();
        let parameters = crate::source_type_parameters::TypeParameters::default();
        let role = TypeReferenceRole::MethodParameter {
            method: method.symbol,
            parameter: file
                .index()
                .symbol_at(source, def.value_param_clauses[0][0])
                .unwrap(),
        };
        let refs =
            capture_annotation(&file, &targets, &store, tree, ty, role, &parameters).unwrap();
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0].ty.ty, ty);
        assert_eq!(refs[1].ty.ty, args[1]);
        for value in [
            Constant::Int(2),
            Constant::Long(1),
            Constant::FloatBits(1.0f32.to_bits()),
        ] {
            let wrong_value = store.types.alloc(Type::Constant(value));
            let wrong = store.types.alloc(Type::Applied {
                tycon,
                args: vec![wrong_value, args[1]],
            });
            let checkpoint = store.checkpoint();
            assert_eq!(
                capture_annotation(&file, &targets, &store, tree, wrong, role, &parameters),
                None
            );
            assert_eq!(store.checkpoint(), checkpoint);
        }
        for (remaining, depth, accepted) in
            [(5, 0, true), (4, 0, false), (5, 61, true), (5, 62, false)]
        {
            let mut walk = Walk {
                file: &file,
                targets: &targets,
                store: &store,
                remaining,
                role,
                parameters: &parameters,
            };
            assert_eq!(
                walk.visit(tree, ty, None, depth, &mut Vec::new()).is_some(),
                accepted,
                "budget={remaining}, depth={depth}"
            );
        }
    }

    #[test]
    fn dotted_name_requires_original_positions_syntax_metadata_and_traversal_budget() {
        let source = SourceId::from_index(7);
        let text = "class Use(x: model./* 😀 */`Item`)";
        let mut names = crate::core::NameInterner::new();
        let mut parsed = crate::parser::Parser::new(
            crate::core::SourceText::new(text).unwrap(),
            source,
            crate::lexer::ContextualScanner::new(text).unwrap(),
            &mut names,
        )
        .source_compilation_unit();
        assert!(parsed.diagnostics.is_empty());
        let tree = parsed
            .ast
            .iter()
            .find(|(_, n)| matches!(n.kind, TreeKind::Select(_)))
            .unwrap()
            .0;
        let locate = |ast: &AstArena<Untyped>, mut budget: usize, depth| {
            dotted_type_name(ast, &parsed.member_names, source, tree, depth, &mut budget)
        };
        let span = locate(&parsed.ast, 256, 0).unwrap().span().range();
        assert_eq!(&text[span.start() as usize..span.end() as usize], "`Item`");
        assert_eq!(locate(&parsed.ast, 0, 0), None);
        assert_eq!(locate(&parsed.ast, 256, 63), None);
        let position = parsed.ast.get(tree).position;
        parsed.ast.get_mut(tree).position = None;
        assert_eq!(locate(&parsed.ast, 256, 0), None);
        parsed.ast.get_mut(tree).position = Some(SourceSpan::new(
            SourceId::from_index(8),
            position.unwrap().span(),
        ));
        assert_eq!(locate(&parsed.ast, 256, 0), None);
        parsed.ast.get_mut(tree).position = position;
        let TreeKind::Select(mut select) = parsed.ast.get(tree).kind else {
            panic!()
        };
        let qualifier_position = parsed.ast.get(select.qualifier).position;
        parsed.ast.get_mut(select.qualifier).position = position;
        assert_eq!(locate(&parsed.ast, 256, 0), None);
        parsed.ast.get_mut(select.qualifier).position = qualifier_position;
        select.is_type_projection = true;
        parsed.ast.get_mut(tree).kind = TreeKind::Select(select);
        assert_eq!(locate(&parsed.ast, 256, 0), None);
    }
}
