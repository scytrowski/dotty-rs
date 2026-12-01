//! Bounded syntax views of consecutive source value applications.
use super::{AstArena, TreeKind, Untyped};
use crate::{SourceId, TreeId};

/// The function spine of a source application, in written application order.
/// `f(1)()(2)` has three applications; calls inside operands or a receiver do
/// not add entries. A leading type application remains the base function.
/// This is a syntactic view: typing must establish whether the applications
/// consume method clauses, invoke a returned function, or are unsupported.
/// All IDs require the original, unmodified parse arena and source revision.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceApplicationChain {
    function: TreeId<Untyped>,
    applications: Box<[TreeId<Untyped>]>,
}

impl SourceApplicationChain {
    /// Captures a nonempty spine ending at `application`, read-only. Checks the
    /// source positions of every spine node, including its base function, and
    /// accepts an identifier, selection or type application as the base.
    /// Missing nodes/positions, another source, unsupported base forms, cycles
    /// and spines longer than 64 applications yield `None`. Same-slot foreign
    /// arena IDs cannot be authenticated; supply IDs from this exact arena.
    pub fn capture(
        arena: &AstArena<Untyped>,
        source: SourceId,
        application: TreeId<Untyped>,
    ) -> Option<Self> {
        let mut current = application;
        let mut applications = Vec::new();
        loop {
            let node = arena.try_get(current)?;
            if node.position?.source() != source {
                return None;
            }
            match &node.kind {
                TreeKind::Apply(call) => {
                    if applications.len() == 64 {
                        return None;
                    }
                    applications.push(current);
                    current = call.function;
                }
                TreeKind::Ident(_) | TreeKind::Select(_) | TreeKind::TypeApply(_)
                    if !applications.is_empty() =>
                {
                    break;
                }
                _ => return None,
            }
        }
        applications.reverse();
        Some(Self {
            function: current,
            applications: applications.into_boxed_slice(),
        })
    }

    /// Base function before the first value application. Selections retain
    /// their whole receiver and a `TypeApply` retains its written type arguments.
    pub fn function(&self) -> TreeId<Untyped> {
        self.function
    }

    /// Nonempty application IDs from the innermost function application to the
    /// requested outer application. Empty argument lists keep their positions.
    pub fn applications(&self) -> &[TreeId<Untyped>] {
        &self.applications
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::{Apply, ApplyKind, Ident, Tree, TypeApply};
    use crate::{Name, NameId, Namespace, SourceSpan, Span, TextRange};

    fn node(kind: TreeKind<Untyped>) -> Tree<Untyped> {
        Tree {
            kind,
            ty: (),
            position: Some(SourceSpan::new(
                SourceId::from_index(7),
                Span::without_point(TextRange::new(0, 1).unwrap()),
            )),
        }
    }
    fn ident(arena: &mut AstArena<Untyped>) -> TreeId<Untyped> {
        arena.alloc(node(TreeKind::Ident(Ident {
            name: Name::new(NameId::new(0), Namespace::Term),
            backquoted: false,
        })))
    }
    fn apply(
        arena: &mut AstArena<Untyped>,
        function: TreeId<Untyped>,
        args: Vec<TreeId<Untyped>>,
    ) -> TreeId<Untyped> {
        arena.alloc(node(TreeKind::Apply(Apply {
            function,
            args,
            kind: ApplyKind::Regular,
        })))
    }

    #[test]
    fn application_order_keeps_empty_lists_and_excludes_operand_calls() {
        let mut arena = AstArena::new();
        let reference = ident(&mut arena);
        let function = arena.alloc(node(TreeKind::TypeApply(TypeApply {
            function: reference,
            args: vec![],
        })));
        let other = ident(&mut arena);
        let operand = apply(&mut arena, other, vec![]);
        let first = apply(&mut arena, function, vec![operand]);
        let empty = apply(&mut arena, first, vec![]);
        let last = apply(&mut arena, empty, vec![operand]);
        let chain = SourceApplicationChain::capture(&arena, SourceId::from_index(7), last).unwrap();
        assert_eq!(chain.function(), function);
        assert_eq!(chain.applications(), [first, empty, last]);
        assert_eq!(
            SourceApplicationChain::capture(&arena, SourceId::from_index(7), operand)
                .unwrap()
                .applications(),
            [operand]
        );
        assert!(SourceApplicationChain::capture(&arena, SourceId::from_index(8), last).is_none());
        let selection = arena.alloc(node(TreeKind::Select(crate::ast::Select {
            qualifier: operand,
            name: Name::new(NameId::new(0), Namespace::Term),
            is_type_projection: false,
            backquoted: false,
        })));
        let selected_call = apply(&mut arena, selection, vec![]);
        let selected =
            SourceApplicationChain::capture(&arena, SourceId::from_index(7), selected_call)
                .unwrap();
        assert_eq!(selected.applications(), [selected_call]);
        assert_eq!(selected.function(), selection);
        arena.get_mut(function).position = None;
        assert!(SourceApplicationChain::capture(&arena, SourceId::from_index(7), last).is_none());
    }

    #[test]
    fn the_spine_limit_rejects_excessive_depth_and_cycles_without_panicking() {
        let mut arena = AstArena::new();
        let function = ident(&mut arena);
        let mut current = function;
        for _ in 0..64 {
            current = apply(&mut arena, current, vec![]);
        }
        assert_eq!(
            SourceApplicationChain::capture(&arena, SourceId::from_index(7), current)
                .unwrap()
                .applications()
                .len(),
            64
        );
        let excessive = apply(&mut arena, current, vec![]);
        assert!(
            SourceApplicationChain::capture(&arena, SourceId::from_index(7), excessive).is_none()
        );
        let TreeKind::Apply(call) = &mut arena.get_mut(current).kind else {
            panic!()
        };
        call.function = current;
        assert!(
            SourceApplicationChain::capture(&arena, SourceId::from_index(7), current).is_none()
        );
        assert!(
            SourceApplicationChain::capture(&arena, SourceId::from_index(7), TreeId::new(999))
                .is_none()
        );
        assert!(
            SourceApplicationChain::capture(&arena, SourceId::from_index(7), function).is_none()
        );
    }
}
