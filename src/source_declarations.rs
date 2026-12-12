//! Source-ordered declarations of ordinary top-level classes after naming.

use crate::core::{
    AstArena, SemanticStore, SourceDefinition, SourceId, SourceSemanticIndex, SourceSpan,
    SymbolFlags, SymbolId, SymbolInfo, SymbolKind, SymbolOrigin, Template, Tree, TreeId, TreeKind,
    Type, TypeRefTarget, Untyped, Visibility,
};
use std::{convert::Infallible, fmt};

#[cfg(test)]
mod cancellation_tests;

/// A canonical declaration tree and its symbol in the naming session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Declaration {
    /// Canonical symbol entered for this declaration by the namer.
    pub symbol: SymbolId,
    /// Original untyped definition tree bound to the symbol.
    pub tree: TreeId<Untyped>,
}

/// An initialized field or concrete method in the class body.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassMember {
    /// An initialized source field in the class body.
    Field(Declaration),
    /// A concrete source method in the class body.
    Method(Declaration),
}

impl ClassMember {
    /// Canonical symbol of this field or method in its naming session.
    pub fn symbol(self) -> SymbolId {
        let (Self::Field(d) | Self::Method(d)) = self;
        d.symbol
    }
}

/// IDs from a named class, in source order. All IDs refer to the caller's session.
#[derive(Debug)]
pub struct SourceClass {
    /// Canonical class symbol entered by the namer.
    pub symbol: SymbolId,
    /// Original untyped class definition tree bound to the symbol.
    pub tree: TreeId<Untyped>,
    /// Primary constructor symbol.
    pub constructor: SymbolId,
    /// Class-owned field symbols from primary constructor parameter clauses,
    /// in clause and parameter order. Constructor-owned formals have separate identities.
    pub constructor_fields: Vec<SymbolId>,
    /// Original parent trees, including constructor applications.
    pub parents: Vec<TreeId<Untyped>>,
    /// Body declarations, preserving interleaved field and method order.
    pub members: Vec<ClassMember>,
}

pub(crate) fn direct_source_parent(store: &SemanticStore, class: SymbolId) -> Option<SymbolId> {
    if !store.symbols.contains(class) {
        return None;
    }
    let SymbolInfo::Complete(info) = *store.symbols.info(class) else {
        return None;
    };
    let Some(Type::ClassInfo(info)) = store.types.try_get(info) else {
        return None;
    };
    let [parent] = info.parents.as_slice() else {
        return None;
    };
    let Some(Type::TypeRef {
        target: TypeRefTarget::Symbol(parent),
        ..
    }) = store.types.try_get(*parent)
    else {
        return None;
    };
    if info.class != class || !store.symbols.contains(*parent) {
        return None;
    }
    let symbol = store.symbols.get(*parent);
    (symbol.kind == SymbolKind::Class && matches!(symbol.origin, SymbolOrigin::Source(_)))
        .then_some(*parent)
}

impl SourceClass {
    /// Checks the caller's body view against the original named template before typing.
    pub(crate) fn body_source(
        &self,
        ast: &AstArena<Untyped>,
        index: &SourceSemanticIndex,
        store: &SemanticStore,
    ) -> Option<SourceId> {
        let SourceDefinition::Canonical { source, tree } = index.definition_of(self.symbol)? else {
            return None;
        };
        if tree != self.tree {
            return None;
        }
        let (reader, template) =
            named_class_template(self.symbol, tree, ast, source, index, store)?;
        (template.body.len() == self.members.len()
            && template
                .body
                .iter()
                .zip(&self.members)
                .all(|(&tree, &member)| reader.body_member(tree, self.symbol) == Ok(member)))
        .then_some(source)
    }

    /// Initialized body fields in declaration order.
    pub fn fields(&self) -> impl Iterator<Item = Declaration> + '_ {
        self.members.iter().filter_map(|member| match member {
            ClassMember::Field(field) => Some(*field),
            ClassMember::Method(_) => None,
        })
    }

    /// Concrete source methods in declaration order.
    pub fn methods(&self) -> impl Iterator<Item = Declaration> + '_ {
        self.members.iter().filter_map(|member| match member {
            ClassMember::Method(method) => Some(*method),
            ClassMember::Field(_) => None,
        })
    }
}

/// The first unsupported source construct or inconsistent naming input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeclarationError {
    /// A declaration or statement outside the supported source subset.
    Unsupported {
        /// Identity of the original source file in this session.
        source: SourceId,
        /// Source tree associated with the rejected declaration or binding.
        tree: TreeId<Untyped>,
    },
    /// A tree, symbol or owner is inconsistent with the naming inputs.
    InvalidBinding {
        /// Identity of the original source file in this session.
        source: SourceId,
        /// Source tree associated with the rejected declaration or binding.
        tree: TreeId<Untyped>,
    },
}

/// An owned declaration error and its byte span captured against the original
/// parse. Tree IDs in the error belong to that parse. Apply the span only to
/// the same version of the source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeclarationDiagnostic {
    /// Original rejection, suitable for matching before choosing message text.
    pub error: DeclarationError,
    /// Offending tree's position when available in the original source.
    pub location: Option<SourceSpan>,
}

impl DeclarationError {
    /// ID of the file being projected, including when a tree has no position.
    pub fn source_id(&self) -> SourceId {
        let (Self::Unsupported { source, .. } | Self::InvalidBinding { source, .. }) = *self;
        source
    }

    /// Captures the location while the original parse is available. The report
    /// can be retained after the arena is dropped without formatting the error.
    pub fn diagnostic(self, ast: &AstArena<Untyped>) -> DeclarationDiagnostic {
        DeclarationDiagnostic {
            error: self,
            location: self.location(ast),
        }
    }

    /// Position of the rejected declaration in the original untyped arena.
    /// Returns `None` for a missing tree or an absent or foreign source position.
    pub fn location(&self, ast: &AstArena<Untyped>) -> Option<crate::core::SourceSpan> {
        let (Self::Unsupported { source, tree } | Self::InvalidBinding { source, tree }) = *self;
        ast.try_get(tree)?.position.filter(|p| p.source() == source)
    }
}

impl fmt::Display for DeclarationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot read source declarations: {self:?}")
    }
}
impl std::error::Error for DeclarationError {}

/// Reads one named package root containing ordinary concrete classes with initialized
/// fields and concrete methods. Other package statements and class-body statements
/// produce an error at the offending tree. Parents are retained as untyped trees.
/// Pass the AST, index and store from the same naming session. The returned IDs
/// can be kept while the typer extends that store. Field and method declarations
/// point to their definition trees, as required by the source typer.
pub fn source_classes(
    ast: &AstArena<Untyped>,
    root: TreeId<Untyped>,
    source: SourceId,
    index: &SourceSemanticIndex,
    store: &SemanticStore,
) -> Result<Vec<SourceClass>, DeclarationError> {
    read_source_classes(ast, root, source, index, store, Err)
}

// A callback can retain one unsupported site per package statement. A malformed
// root or inconsistent binding always rejects the complete projection.
pub(crate) fn read_source_classes(
    ast: &AstArena<Untyped>,
    root: TreeId<Untyped>,
    source: SourceId,
    index: &SourceSemanticIndex,
    store: &SemanticStore,
    unsupported: impl FnMut(DeclarationError) -> Result<(), DeclarationError>,
) -> Result<Vec<SourceClass>, DeclarationError> {
    read_with_check(ast, root, source, index, store, unsupported, || {
        Ok::<(), Infallible>(())
    })
    .map_err(|error| match error {
        ReadError::Declaration(error) => error,
        ReadError::Stopped(never) => match never {},
    })
}

/// Reads the same strict ordinary-class subset as [`source_classes`] with
/// cooperative checks between declarations, constructor clauses/parameters,
/// parent trees and body members, and before returning success or rejection.
/// Cancellation drops the unfinished view; borrowed AST, naming index and store
/// remain unchanged and can be retried with a fresh control. All inputs must
/// belong to the same naming session. Original declaration failures remain in
/// [`crate::AnalysisError::Failed`]; cancellation supplies no source diagnostic.
/// Individual lookups, allocations and copies finish between checks. No latency
/// bound or stable poll count is promised.
pub fn source_classes_controlled(
    ast: &AstArena<Untyped>,
    root: TreeId<Untyped>,
    source: SourceId,
    index: &SourceSemanticIndex,
    store: &SemanticStore,
    control: &dyn crate::AnalysisControl,
) -> Result<Vec<SourceClass>, crate::AnalysisError<DeclarationError>> {
    read_source_classes_controlled(ast, root, source, index, store, Err, control)
}

pub(crate) fn read_source_classes_controlled(
    ast: &AstArena<Untyped>,
    root: TreeId<Untyped>,
    source: SourceId,
    index: &SourceSemanticIndex,
    store: &SemanticStore,
    unsupported: impl FnMut(DeclarationError) -> Result<(), DeclarationError>,
    control: &dyn crate::AnalysisControl,
) -> Result<Vec<SourceClass>, crate::AnalysisError<DeclarationError>> {
    let result = read_with_check(ast, root, source, index, store, unsupported, || {
        control.check()
    });
    control.check().map_err(crate::AnalysisError::Cancelled)?;
    result.map_err(|error| match error {
        ReadError::Declaration(error) => crate::AnalysisError::Failed(error),
        ReadError::Stopped(error) => crate::AnalysisError::Cancelled(error),
    })
}

fn read_with_check<E>(
    ast: &AstArena<Untyped>,
    root: TreeId<Untyped>,
    source: SourceId,
    index: &SourceSemanticIndex,
    store: &SemanticStore,
    mut unsupported: impl FnMut(DeclarationError) -> Result<(), DeclarationError>,
    check: impl Fn() -> Result<(), E>,
) -> Result<Vec<SourceClass>, ReadError<E>> {
    let reader = Reader {
        check,
        ast,
        source,
        index,
        store,
    };
    let TreeKind::PackageDef(package) = &reader.node(root)?.kind else {
        return Err(DeclarationError::Unsupported { source, tree: root }.into());
    };
    // Packages can be shared between sources and have no canonical definition tree.
    let owner = index
        .symbol_at(source, root)
        .filter(|&id| {
            store.symbols.contains(id) && store.symbols.get(id).kind == SymbolKind::Package
        })
        .ok_or(DeclarationError::InvalidBinding { source, tree: root })?;
    let mut classes = Vec::new();
    for &tree in &package.stats {
        match reader.class(tree, owner) {
            Ok(class) => classes.push(class),
            Err(ReadError::Declaration(error @ DeclarationError::Unsupported { .. })) => {
                unsupported(error)?
            }
            Err(error) => return Err(error),
        }
    }
    Ok(classes)
}

// The same identity check is used when a JVM planner receives individual inputs.
pub(crate) fn canonical_symbol(
    store: &SemanticStore,
    index: &SourceSemanticIndex,
    source: SourceId,
    tree: TreeId<Untyped>,
    owner: SymbolId,
) -> Option<SymbolId> {
    let id = index.symbol_at(source, tree)?;
    if !store.symbols.contains(id)
        || index.definition_of(id) != Some(SourceDefinition::Canonical { source, tree })
    {
        return None;
    }
    let symbol = store.symbols.get(id);
    (symbol.owner == Some(owner) && symbol.origin == SymbolOrigin::Source(source)).then_some(id)
}

pub(crate) fn named_class_template<'a>(
    class: SymbolId,
    tree: TreeId<Untyped>,
    ast: &'a AstArena<Untyped>,
    source: SourceId,
    index: &'a SourceSemanticIndex,
    store: &'a SemanticStore,
) -> Option<(Reader<'a>, &'a Template<Untyped>)> {
    if !store.symbols.contains(class) {
        return None;
    }
    let owner = store.symbols.owner(class)?;
    if !store.symbols.contains(owner) || store.symbols.get(owner).kind != SymbolKind::Package {
        return None;
    }
    let reader: Reader<'_> = Reader {
        check: || Ok(()),
        ast,
        source,
        index,
        store,
    };
    let (symbol, template) = reader.class_template(tree, owner).ok()?;
    (symbol == class).then_some((reader, template))
}

/// Collects the canonical constructor fields and public body fields in declaration order.
pub(crate) fn signature_fields(
    class: SymbolId,
    ast: &AstArena<Untyped>,
    index: &SourceSemanticIndex,
    store: &SemanticStore,
) -> Option<(SourceId, Vec<SymbolId>)> {
    let SourceDefinition::Canonical { source, tree } = index.definition_of(class)? else {
        return None;
    };
    let (reader, template) = named_class_template(class, tree, ast, source, index, store)?;
    let (_, mut fields) = reader.constructor(class, template.constructor).ok()?;
    for &tree in &template.body {
        if let ClassMember::Field(field) = reader.body_member(tree, class).ok()?
            && store.symbols.get(field.symbol).visibility == Visibility::Public
        {
            fields.push(field.symbol);
        }
    }
    Some((source, fields))
}

#[derive(Debug, PartialEq, Eq)]
enum ReadError<E> {
    Declaration(DeclarationError),
    Stopped(E),
}
impl<E> From<DeclarationError> for ReadError<E> {
    fn from(error: DeclarationError) -> Self {
        Self::Declaration(error)
    }
}

pub(crate) struct Reader<'a, C = fn() -> Result<(), Infallible>> {
    check: C,
    ast: &'a AstArena<Untyped>,
    source: SourceId,
    index: &'a SourceSemanticIndex,
    store: &'a SemanticStore,
}

impl<'a, E, C: Fn() -> Result<(), E>> Reader<'a, C> {
    fn node(&self, tree: TreeId<Untyped>) -> Result<&'a Tree<Untyped>, ReadError<E>> {
        (self.check)().map_err(ReadError::Stopped)?;
        self.ast
            .try_get(tree)
            .filter(|node| node.position.is_none_or(|p| p.source() == self.source))
            .ok_or(
                DeclarationError::InvalidBinding {
                    source: self.source,
                    tree,
                }
                .into(),
            )
    }

    fn declaration(
        &self,
        tree: TreeId<Untyped>,
        owner: SymbolId,
    ) -> Result<Declaration, ReadError<E>> {
        let source = self.source;
        let symbol = canonical_symbol(self.store, self.index, source, tree, owner)
            .ok_or(DeclarationError::InvalidBinding { source, tree })?;
        Ok(Declaration { symbol, tree })
    }

    fn class_template(
        &self,
        tree: TreeId<Untyped>,
        owner: SymbolId,
    ) -> Result<(SymbolId, &'a Template<Untyped>), ReadError<E>> {
        let source = self.source;
        let TreeKind::TypeDef(def) = &self.node(tree)?.kind else {
            return Err(DeclarationError::Unsupported { source, tree }.into());
        };
        let TreeKind::Template(template) = &self.node(def.rhs)?.kind else {
            return Err(DeclarationError::Unsupported { source, tree }.into());
        };
        let class = self.declaration(tree, owner)?.symbol;
        let symbol = self.store.symbols.get(class);
        if symbol.kind != SymbolKind::Class
            || !symbol
                .flags
                .intersection(
                    SymbolFlags::ABSTRACT
                        | SymbolFlags::CASE
                        | SymbolFlags::ENUM
                        | SymbolFlags::GIVEN,
                )
                .is_empty()
        {
            return Err(DeclarationError::Unsupported { source, tree }.into());
        }
        Ok((class, template))
    }

    fn class(&self, tree: TreeId<Untyped>, owner: SymbolId) -> Result<SourceClass, ReadError<E>> {
        let (class, template) = self.class_template(tree, owner)?;
        let (constructor, constructor_fields) = self.constructor(class, template.constructor)?;
        for &parent in &template.parents {
            self.node(parent)?;
        }
        let mut members = Vec::with_capacity(template.body.len());
        for &tree in &template.body {
            members.push(self.body_member(tree, class)?);
        }
        Ok(SourceClass {
            symbol: class,
            tree,
            constructor,
            constructor_fields,
            parents: template.parents.clone(),
            members,
        })
    }

    fn constructor(
        &self,
        class: SymbolId,
        ctor_tree: TreeId<Untyped>,
    ) -> Result<(SymbolId, Vec<SymbolId>), ReadError<E>> {
        let source = self.source;
        let ctor_error = DeclarationError::InvalidBinding {
            source,
            tree: ctor_tree,
        };
        let TreeKind::DefDef(ctor) = &self.node(ctor_tree)?.kind else {
            return Err(ctor_error.into());
        };
        let constructor = self.declaration(ctor_tree, class)?.symbol;
        if self.store.symbols.get(constructor).kind != SymbolKind::Constructor {
            return Err(ctor_error.into());
        }

        let mut constructor_fields = Vec::new();
        for clause in &ctor.value_param_clauses {
            (self.check)().map_err(ReadError::Stopped)?;
            for &tree in clause {
                if !matches!(self.node(tree)?.kind, TreeKind::ValDef(_)) {
                    return Err(DeclarationError::InvalidBinding { source, tree }.into());
                }
                let id = self.declaration(tree, class)?.symbol;
                match self.store.symbols.get(id).kind {
                    SymbolKind::Field => constructor_fields.push(id),
                    SymbolKind::Parameter => {}
                    _ => return Err(DeclarationError::InvalidBinding { source, tree }.into()),
                }
            }
        }
        Ok((constructor, constructor_fields))
    }

    fn body_member(
        &self,
        tree: TreeId<Untyped>,
        class: SymbolId,
    ) -> Result<ClassMember, ReadError<E>> {
        let source = self.source;
        Ok(match &self.node(tree)?.kind {
            TreeKind::ValDef(field) if field.rhs.is_some() => {
                let decl = self.declaration(tree, class)?;
                if self.store.symbols.get(decl.symbol).kind != SymbolKind::Field {
                    return Err(DeclarationError::InvalidBinding { source, tree }.into());
                }
                ClassMember::Field(decl)
            }
            TreeKind::DefDef(method) if method.rhs.is_some() => {
                let decl = self.declaration(tree, class)?;
                match self.store.symbols.get(decl.symbol).kind {
                    SymbolKind::Method => ClassMember::Method(decl),
                    SymbolKind::Constructor => {
                        return Err(DeclarationError::Unsupported { source, tree }.into());
                    }
                    _ => return Err(DeclarationError::InvalidBinding { source, tree }.into()),
                }
            }
            _ => return Err(DeclarationError::Unsupported { source, tree }.into()),
        })
    }
}
