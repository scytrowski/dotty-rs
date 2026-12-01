//! Owned receiver-adapted types of committed source member uses.

use crate::core::{
    MemberReferenceType, SemanticStore, SourceSpan, SourceTypedIndex, SymbolId, SymbolInfo,
    TermRefTarget, Type, TypeId,
};

/// A field or method's type at one committed written use. The declaration
/// remains separately available through `ResolvedMemberIndex::symbol_info_at`.
/// Names and structural types are owned; IDs and ranges belong to the original
/// semantic session and source revision, even after its arenas are released.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedMemberType {
    /// Exact written member name in UTF-8 bytes.
    pub origin: SourceSpan,
    /// Canonical declaration, shared by uses with different receiver arguments.
    pub member: SymbolId,
    /// Original completed declaration signature in the session type arena.
    pub declaration: TypeId,
    /// Name and signature after receiver adaptation, before substituting a
    /// method's own type arguments. For those, use `call_instantiation_at`.
    pub info: crate::SourceSymbolInfo,
}

pub(crate) fn checked_member_type<'a>(
    reference: TypeId,
    bindings: &'a SourceTypedIndex,
    store: &SemanticStore,
) -> Option<&'a MemberReferenceType> {
    validate_member_type(reference, bindings.member_type(reference)?, store)
}

pub(crate) fn validate_member_type<'a>(
    reference: TypeId,
    evidence: &'a MemberReferenceType,
    store: &SemanticStore,
) -> Option<&'a MemberReferenceType> {
    let Type::TermRef {
        target: TermRefTarget::Symbol(member),
        ..
    } = store.types.try_get(reference)?
    else {
        return None;
    };
    if !store.symbols.contains(*member)
        || evidence.member != *member
        || store.symbols.info(*member) != &SymbolInfo::Complete(evidence.declaration)
        || store.types.try_get(evidence.ty).is_none()
    {
        return None;
    }
    Some(evidence)
}

impl ResolvedMemberType {
    pub(crate) fn capture(
        origin: SourceSpan,
        reference: TypeId,
        bindings: &SourceTypedIndex,
        store: &SemanticStore,
    ) -> Option<Self> {
        let evidence = checked_member_type(reference, bindings, store)?;
        Some(Self {
            origin,
            member: evidence.member,
            declaration: evidence.declaration,
            info: crate::SourceSymbolInfo::capture_type(store, evidence.member, evidence.ty)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::{
        Definitions, Name, Namespace, SourceId, Span, Symbol, SymbolFlags, SymbolKind, SymbolLinks,
        SymbolOrigin, TextRange, Visibility,
    };

    #[test]
    fn retained_member_views_reject_absent_wrong_and_stale_evidence() {
        let mut store = SemanticStore::new();
        let defs = Definitions::bootstrap(&mut store);
        let name = Name::new(store.names.intern("same"), Namespace::Term);
        let declaration = Symbol {
            name,
            owner: Some(defs.object_class),
            kind: SymbolKind::Field,
            flags: SymbolFlags::EMPTY,
            visibility: Visibility::Public,
            info: SymbolInfo::Complete(defs.int),
            origin: SymbolOrigin::Source(SourceId::from_index(7)),
            annotations: vec![],
            position: None,
            links: SymbolLinks::default(),
        };
        let member = store.symbols.alloc(declaration.clone());
        let other = store.symbols.alloc(declaration);
        let reference = store.types.alloc(Type::term_ref(defs.no_prefix, member));
        let origin = SourceSpan::new(
            SourceId::from_index(2),
            Span::without_point(TextRange::new(0, 4).unwrap()),
        );
        let mut bindings = SourceTypedIndex::new();
        assert!(ResolvedMemberType::capture(origin, reference, &bindings, &store).is_none());
        let evidence = MemberReferenceType {
            member,
            declaration: defs.int,
            ty: defs.int,
        };
        bindings.record_member_type(
            reference,
            MemberReferenceType {
                member: other,
                ..evidence
            },
        );
        assert!(ResolvedMemberType::capture(origin, reference, &bindings, &store).is_none());
        bindings.record_member_type(reference, evidence);
        assert_eq!(
            ResolvedMemberType::capture(origin, reference, &bindings, &store)
                .unwrap()
                .member,
            member
        );
        store
            .symbols
            .set_info(member, SymbolInfo::Complete(defs.boolean));
        assert!(ResolvedMemberType::capture(origin, reference, &bindings, &store).is_none());
    }
}
