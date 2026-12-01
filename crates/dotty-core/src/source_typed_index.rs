//! Mapping from source trees to their typed replacements.

use std::collections::HashMap;
use std::fmt;

use crate::ast::{AstArena, Tree};
use crate::{SourceId, SymbolId, TreeId, TypeId, Typed, Untyped};

/// A source tree already has a different typed tree recorded in the index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConflictingTypedTree {
    /// Source unit whose mapping conflicted.
    pub source: SourceId,
    /// Untyped source tree with duplicate mappings.
    pub untyped: TreeId<Untyped>,
    /// Typed tree already stored.
    pub existing: TreeId<Typed>,
    /// Different typed tree that was attempted.
    pub attempted: TreeId<Typed>,
}

impl fmt::Display for ConflictingTypedTree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for ConflictingTypedTree {}

/// Stable source-to-typed identity for forms represented by one typed node.
#[derive(Clone, Debug, Default)]
pub struct SourceTypedIndex {
    trees: HashMap<(SourceId, TreeId<Untyped>), TreeId<Typed>>,
    named_calls: HashMap<TreeId<Typed>, NamedCallBinding>,
    method_instantiations: HashMap<TreeId<Typed>, MethodInstantiation>,
    constructor_instantiations: HashMap<TreeId<Typed>, ConstructorInstantiation>,
    synthetic_definitions: HashMap<TreeId<Typed>, SymbolId>,
    member_types: HashMap<TypeId, MemberReferenceType>,
}

/// A checked member reference's type as seen through its exact receiver.
/// The index key is the typed reference's own `Type::TermRef` identity, not
/// the declaration symbol: two receivers can select that symbol at different types.
/// This evidence precedes substitution of a method's own type parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemberReferenceType {
    /// Canonical field or method selected by the reference.
    pub member: SymbolId,
    /// Original completed declaration signature, which remains unchanged.
    pub declaration: TypeId,
    /// Receiver-adapted value type or callable, including a method's own `Poly` binder.
    pub ty: TypeId,
}

/// One omitted ordinary argument supplied by a registered getter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DefaultedArgument {
    /// Zero-based declaration ordinal.
    pub formal: usize,
    /// Canonical getter symbol in the call's session.
    pub getter: SymbolId,
}

/// Correspondence retained for a checked ordinary call with labels or defaults.
#[derive(Clone, Debug)]
pub struct NamedCallBinding {
    /// Original typed callee before capturing the receiver in a temporary.
    pub function: TreeId<Typed>,
    /// Formal ordinal for each written operand, including positional operands.
    pub written_to_formal: Box<[usize]>,
    /// Omitted formals and their getters in declaration order.
    pub defaulted: Box<[DefaultedArgument]>,
}

/// How a completed method application obtained its type arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeArgumentOrigin {
    /// Type arguments were written in a source type application.
    Explicit,
    /// The typer inferred the arguments while checking a value application.
    Inferred,
}

/// The exact result of a successful method type instantiation in this session.
/// The index key is the typed callee used by the value application, which may
/// be a `TypeApply` or an unchanged method reference. This metadata does not
/// insert nodes into the typed tree. All IDs share the index's original arenas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MethodInstantiation {
    /// Original method reference below any generated or written `TypeApply`.
    pub function: TreeId<Typed>,
    /// Exact `Type::Poly` binder used by this typing operation.
    pub binder: TypeId,
    /// Completed type arguments in binder order.
    pub arguments: Box<[TypeId]>,
    /// Exact callable type returned by substitution, before value application.
    pub callable: TypeId,
    /// Whether the source supplied the type arguments.
    pub origin: TypeArgumentOrigin,
}

/// A successful generic primary constructor substitution for one exact callee.
/// The key is the typed `<init>` selection used by the value application. This
/// evidence belongs to the same semantic session and typed arena as the index;
/// it is not proof that arbitrary foreign IDs or later source revisions match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstructorInstantiation {
    /// Original primary constructor selected by typing.
    pub constructor: SymbolId,
    /// Exact typed `New` receiver of the constructor selection.
    pub allocation: TreeId<Typed>,
    /// Original constructor `Type::Poly` binder.
    pub binder: TypeId,
    /// Completed arguments in that binder's declaration order.
    pub arguments: Box<[TypeId]>,
    /// Callable after type substitution and before applying value arguments.
    pub callable: TypeId,
    /// Exact allocation instance type. The substituted callable result is semantically
    /// equivalent, but may have a different arena identity.
    pub instance: TypeId,
    /// Whether the source supplied or typing inferred the arguments.
    pub origin: TypeArgumentOrigin,
}

impl SourceTypedIndex {
    /// Creates an empty source-to-typed mapping.
    pub fn new() -> Self {
        Self::default()
    }

    /// Looks up the typed replacement for one source tree.
    pub fn get(&self, source: SourceId, untyped: TreeId<Untyped>) -> Option<TreeId<Typed>> {
        self.trees.get(&(source, untyped)).copied()
    }

    /// Records a source-to-typed mapping, allowing insertion of the same pair twice.
    pub fn insert(
        &mut self,
        source: SourceId,
        untyped: TreeId<Untyped>,
        typed: TreeId<Typed>,
    ) -> Result<(), ConflictingTypedTree> {
        if let Some(existing) = self.get(source, untyped) {
            if existing != typed {
                return Err(ConflictingTypedTree {
                    source,
                    untyped,
                    existing,
                    attempted: typed,
                });
            }
            return Ok(());
        }
        self.trees.insert((source, untyped), typed);
        Ok(())
    }

    /// Adds mappings into the same session arena. On conflict the index is
    /// unchanged and the first conflict in source and tree index order is returned.
    pub fn merge(&mut self, other: Self) -> Result<(), ConflictingTypedTree> {
        if self.is_empty()
            && self.named_calls.is_empty()
            && self.method_instantiations.is_empty()
            && self.constructor_instantiations.is_empty()
            && self.synthetic_definitions.is_empty()
            && self.member_types.is_empty()
        {
            *self = other;
            return Ok(());
        }
        let conflict = other
            .trees
            .iter()
            .filter_map(|(&(source, untyped), &attempted)| {
                let existing = self.get(source, untyped)?;
                (existing != attempted).then_some(ConflictingTypedTree {
                    source,
                    untyped,
                    existing,
                    attempted,
                })
            })
            .min_by_key(|error| (error.source.index(), error.untyped.index()));
        if let Some(error) = conflict {
            return Err(error);
        }
        self.trees.extend(other.trees);
        self.named_calls.extend(other.named_calls);
        self.method_instantiations
            .extend(other.method_instantiations);
        self.constructor_instantiations
            .extend(other.constructor_instantiations);
        self.synthetic_definitions
            .extend(other.synthetic_definitions);
        self.member_types.extend(other.member_types);
        Ok(())
    }

    /// Removes the mapping for a source tree, if present.
    pub fn remove(&mut self, source: SourceId, untyped: TreeId<Untyped>) -> Option<TreeId<Typed>> {
        self.trees.remove(&(source, untyped))
    }

    /// Records the exact typed root and pre-lowering function of an ordinary named call.
    /// All IDs must belong to this index's typed arena. The caller supplies a complete
    /// permutation of the selected clause in written order after successful typing.
    pub fn record_named_call(
        &mut self,
        root: TreeId<Typed>,
        function: TreeId<Typed>,
        written_to_formal: Box<[usize]>,
    ) {
        self.record_call_binding(
            root,
            NamedCallBinding {
                function,
                written_to_formal,
                defaulted: Box::default(),
            },
        );
    }

    /// Records a checked call with explicit and defaulted slots. The two sets
    /// must cover the declaration exactly once. All IDs share this index's session.
    pub fn record_call_binding(&mut self, root: TreeId<Typed>, binding: NamedCallBinding) {
        self.named_calls.insert(root, binding);
    }

    /// Returns the argument binding of this exact typed call or its evaluation-order block.
    pub fn named_call(&self, root: TreeId<Typed>) -> Option<&NamedCallBinding> {
        self.named_calls.get(&root)
    }

    /// Records a completed instantiation for this exact typed callee. The caller
    /// must supply the original binder, ordered arguments and substitution result
    /// from a successful typing operation in this session. Recording again replaces
    /// that callee's metadata. Transaction owners must restore the index on failure.
    pub fn record_method_instantiation(
        &mut self,
        callee: TreeId<Typed>,
        instantiation: MethodInstantiation,
    ) {
        self.method_instantiations.insert(callee, instantiation);
    }

    /// Borrows the completed instantiation for this exact typed callee. Returns
    /// `None` for a callee without retained instantiation evidence. No inference
    /// or substitution is performed and the original semantic arenas are required.
    pub fn method_instantiation(&self, callee: TreeId<Typed>) -> Option<&MethodInstantiation> {
        self.method_instantiations.get(&callee)
    }

    /// Records a constructor substitution authenticated by the producer against
    /// the original source, canonical declaration, exact callee and allocation.
    /// All IDs must belong to this session. A containing failed expression must
    /// restore the previous index, including this evidence.
    pub fn record_constructor_instantiation(
        &mut self,
        callee: TreeId<Typed>,
        evidence: ConstructorInstantiation,
    ) {
        self.constructor_instantiations.insert(callee, evidence);
    }

    /// Borrows substitution evidence for this exact typed constructor callee.
    /// Missing evidence does not trigger reconstruction or inference.
    pub fn constructor_instantiation(
        &self,
        callee: TreeId<Typed>,
    ) -> Option<&ConstructorInstantiation> {
        self.constructor_instantiations.get(&callee)
    }

    /// Records a successful receiver adaptation for an exact typed `TermRef`.
    /// The caller must authenticate the reference, declaration and adaptation
    /// in this session. This performs no lookup, inference or substitution.
    /// Repeating a key replaces its evidence; transaction owners restore the
    /// index on failure. All referenced arenas must be the index's original ones.
    pub fn record_member_type(&mut self, reference: TypeId, evidence: MemberReferenceType) {
        self.member_types.insert(reference, evidence);
    }

    /// Borrows retained receiver adaptation for this exact reference type.
    /// Missing evidence does not authorize reconstruction from declaration spelling.
    pub fn member_type(&self, reference: TypeId) -> Option<&MemberReferenceType> {
        self.member_types.get(&reference)
    }

    /// Allocates a compiler-generated definition and binds it to its symbol.
    /// The typed arena and index must belong to the same compiler session.
    pub fn alloc_synthetic_definition(
        &mut self,
        arena: &mut AstArena<Typed>,
        symbol: SymbolId,
        definition: Tree<Typed>,
    ) -> TreeId<Typed> {
        let tree = arena.alloc(definition);
        self.synthetic_definitions.insert(tree, symbol);
        tree
    }

    /// Returns the canonical symbol of a source-free typed definition.
    pub fn synthetic_definition_symbol(&self, tree: TreeId<Typed>) -> Option<SymbolId> {
        self.synthetic_definitions.get(&tree).copied()
    }

    /// Returns the number of recorded source trees.
    pub fn len(&self) -> usize {
        self.trees.len()
    }

    /// Returns whether the index contains no mappings.
    pub fn is_empty(&self) -> bool {
        self.trees.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{AstArena, Ident, Tree, TreeKind};
    use crate::{SemanticStore, Type};

    #[test]
    fn receiver_evidence_merges_and_conflicts_do_not_publish_it() {
        let reference = TypeId::new(4);
        let evidence = MemberReferenceType {
            member: SymbolId::new(1),
            declaration: TypeId::new(2),
            ty: TypeId::new(3),
        };
        let mut left = SourceTypedIndex::new();
        left.record_member_type(reference, evidence);
        let mut right = SourceTypedIndex::new();
        right.record_member_type(TypeId::new(5), evidence);
        left.merge(right).unwrap();
        assert_eq!(left.member_type(reference), Some(&evidence));
        assert_eq!(left.member_type(TypeId::new(5)), Some(&evidence));
        let source = SourceId::from_index(7);
        left.insert(source, TreeId::new(1), TreeId::new(2)).unwrap();
        let mut rejected = SourceTypedIndex::new();
        rejected
            .insert(source, TreeId::new(1), TreeId::new(3))
            .unwrap();
        rejected.record_member_type(TypeId::new(6), evidence);
        assert!(left.merge(rejected).is_err());
        assert_eq!(left.member_type(TypeId::new(6)), None);
    }

    #[test]
    fn instantiation_metadata_merges_even_without_source_tree_entries() {
        let make = |slot| MethodInstantiation {
            function: TreeId::new(slot),
            binder: TypeId::new(1),
            arguments: vec![TypeId::new(2)].into_boxed_slice(),
            callable: TypeId::new(3),
            origin: TypeArgumentOrigin::Inferred,
        };
        let first = TreeId::new(4);
        let second = TreeId::new(5);
        let mut left = SourceTypedIndex::new();
        left.record_method_instantiation(first, make(4));
        let mut right = SourceTypedIndex::new();
        right.record_method_instantiation(second, make(5));
        left.merge(right).unwrap();
        assert_eq!(left.method_instantiation(first), Some(&make(4)));
        assert_eq!(left.method_instantiation(second), Some(&make(5)));
        let mut copy = left.clone();
        let source = SourceId::from_index(7);
        let tree = TreeId::new(8);
        copy.insert(source, tree, first).unwrap();
        let mut conflicting = SourceTypedIndex::new();
        conflicting.insert(source, tree, second).unwrap();
        assert!(copy.merge(conflicting).is_err());
        assert_eq!(
            copy.method_instantiation(first),
            left.method_instantiation(first)
        );
    }

    #[test]
    fn synthetic_definitions_with_the_same_name_bind_distinct_symbols() {
        let mut store = SemanticStore::new();
        let definitions = crate::Definitions::bootstrap(&mut store);
        let name = crate::TermName::new(store.names.intern("evidence"));
        let mut arena = AstArena::new();
        let tpt = crate::ast::TypedAstBuilder::new(&mut arena, &store.types)
            .type_tree(definitions.int, None);
        let definition = Tree {
            kind: TreeKind::ValDef(crate::ast::ValDef {
                name,
                tpt,
                rhs: None,
                metadata: (),
            }),
            ty: definitions.int,
            position: None,
        };
        let mut index = SourceTypedIndex::new();
        let first = SymbolId::new(1);
        let second = SymbolId::new(2);
        let first_tree = index.alloc_synthetic_definition(&mut arena, first, definition.clone());
        let second_tree = index.alloc_synthetic_definition(&mut arena, second, definition);
        assert_eq!(index.synthetic_definition_symbol(first_tree), Some(first));
        assert_eq!(index.synthetic_definition_symbol(second_tree), Some(second));
        assert_eq!(index.synthetic_definition_symbol(tpt), None);
    }

    #[test]
    fn source_tree_lookup_is_scoped_by_source_id() {
        let mut untyped_arena = AstArena::<Untyped>::new();
        let mut store = SemanticStore::new();
        let name = store.names.intern("value");
        let source_tree = untyped_arena.alloc(Tree {
            kind: TreeKind::Ident(Ident {
                name: crate::Name::new(name, crate::Namespace::Term),
                backquoted: false,
            }),
            position: None,
            ty: (),
        });
        let mut typed_arena = AstArena::<Typed>::new();
        let ty = store.types.alloc(Type::NoType);
        let typed_tree = typed_arena.alloc(Tree {
            kind: TreeKind::Ident(Ident {
                name: crate::Name::new(name, crate::Namespace::Term),
                backquoted: false,
            }),
            position: None,
            ty,
        });
        let mut index = SourceTypedIndex::new();
        let source_a = SourceId::from_index(1);
        let source_b = SourceId::from_index(2);

        index.insert(source_a, source_tree, typed_tree).unwrap();

        assert_eq!(index.get(source_a, source_tree), Some(typed_tree));
        assert_eq!(index.get(source_b, source_tree), None);
    }

    #[test]
    fn reinserting_the_same_mapping_is_idempotent() {
        let mut untyped_arena = AstArena::<Untyped>::new();
        let mut store = SemanticStore::new();
        let name = store.names.intern("value");
        let source_tree = untyped_arena.alloc(Tree {
            kind: TreeKind::Ident(Ident {
                name: crate::Name::new(name, crate::Namespace::Term),
                backquoted: false,
            }),
            position: None,
            ty: (),
        });
        let mut typed_arena = AstArena::<Typed>::new();
        let ty = store.types.alloc(Type::NoType);
        let typed_tree = typed_arena.alloc(Tree {
            kind: TreeKind::Ident(Ident {
                name: crate::Name::new(name, crate::Namespace::Term),
                backquoted: false,
            }),
            position: None,
            ty,
        });
        let mut index = SourceTypedIndex::new();
        let source = SourceId::from_index(1);

        index.insert(source, source_tree, typed_tree).unwrap();
        index.insert(source, source_tree, typed_tree).unwrap();

        assert_eq!(index.len(), 1);
    }

    #[test]
    fn merging_indexes_preserves_source_identity_and_rejects_conflicts_atomically() {
        let a = SourceId::from_index(0);
        let b = SourceId::from_index(1);
        let tree = TreeId::new(0);
        let first = TreeId::new(1);
        let second = TreeId::new(2);
        let mut index = SourceTypedIndex::new();
        index.insert(a, tree, first).unwrap();
        let mut batch = SourceTypedIndex::new();
        batch.insert(a, tree, first).unwrap();
        batch.insert(b, tree, second).unwrap();
        index.merge(batch).unwrap();
        assert_eq!(index.get(a, tree), Some(first));
        assert_eq!(index.get(b, tree), Some(second));

        let mut conflicting = SourceTypedIndex::new();
        conflicting.insert(b, tree, first).unwrap();
        conflicting.insert(a, TreeId::new(7), second).unwrap();
        conflicting.insert(a, tree, second).unwrap();
        assert_eq!(
            index.merge(conflicting),
            Err(ConflictingTypedTree {
                source: a,
                untyped: tree,
                existing: first,
                attempted: second
            })
        );
        assert_eq!(index.len(), 2);
        assert_eq!(index.get(a, tree), Some(first));
        assert_eq!(index.get(b, tree), Some(second));
    }

    #[test]
    fn conflicting_mapping_reports_existing_and_attempted_trees() {
        let mut untyped_arena = AstArena::<Untyped>::new();
        let mut store = SemanticStore::new();
        let name = store.names.intern("value");
        let source_tree = untyped_arena.alloc(Tree {
            kind: TreeKind::Ident(Ident {
                name: crate::Name::new(name, crate::Namespace::Term),
                backquoted: false,
            }),
            position: None,
            ty: (),
        });
        let mut typed_arena = AstArena::<Typed>::new();
        let first_ty = store.types.alloc(Type::NoType);
        let first = typed_arena.alloc(Tree {
            kind: TreeKind::Ident(Ident {
                name: crate::Name::new(name, crate::Namespace::Term),
                backquoted: false,
            }),
            position: None,
            ty: first_ty,
        });
        let second_ty = store.types.alloc(Type::NoType);
        let second = typed_arena.alloc(Tree {
            kind: TreeKind::Ident(Ident {
                name: crate::Name::new(name, crate::Namespace::Term),
                backquoted: false,
            }),
            position: None,
            ty: second_ty,
        });
        let mut index = SourceTypedIndex::new();
        let source = SourceId::from_index(1);
        index.insert(source, source_tree, first).unwrap();

        let error = index.insert(source, source_tree, second).unwrap_err();

        assert_eq!(error.existing, first);
        assert_eq!(error.attempted, second);
        assert_eq!(index.get(source, source_tree), Some(first));
    }
}
