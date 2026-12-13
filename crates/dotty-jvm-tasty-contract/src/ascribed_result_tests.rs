use super::*;
use dotty_core::Constant;
use dotty_core::ast::{Literal, Tree, TypeTree, TypedExpr};

fn leaf(ast: &mut AstArena<Typed>, ty: dotty_core::TypeId) -> TreeId<Typed> {
    ast.alloc(Tree {
        kind: TreeKind::Literal(Literal {
            value: Constant::Int(7),
        }),
        position: None,
        ty,
    })
}
fn cast(ast: &mut AstArena<Typed>, expr: TreeId<Typed>, ty: dotty_core::TypeId) -> TreeId<Typed> {
    let tpt = ast.alloc(Tree {
        kind: TreeKind::TypeTree(TypeTree),
        position: None,
        ty,
    });
    ast.alloc(Tree {
        kind: TreeKind::Typed(TypedExpr { expr, tpt }),
        position: None,
        ty,
    })
}
#[test]
fn ascribed_results_follow_only_canonical_typed_edges_with_exact_wrapper_counts() {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    for ty in [
        defs.int,
        defs.boolean,
        defs.long,
        defs.float,
        defs.double,
        defs.unit,
    ] {
        let mut ast = AstArena::<Typed>::new();
        let value = leaf(&mut ast, ty);
        let mut root = value;
        assert_eq!(
            primitive_call_result_root(&ast, &defs, root),
            Ok((value, 0))
        );
        for n in 1..=dotty_jvm::JVM_EXPRESSION_DEPTH_LIMIT {
            root = cast(&mut ast, root, ty);
            assert_eq!(
                primitive_call_result_root(&ast, &defs, root),
                Ok((value, n))
            );
        }
        root = cast(&mut ast, root, ty);
        assert_eq!(
            primitive_call_result_root(&ast, &defs, root),
            Err("call result ascription exceeds the JVM depth limit".into())
        );
    }
    // Non-primitive ascriptions keep the existing outer root and do not enter
    // the primitive sibling-call audit.
    let mut ast = AstArena::<Typed>::new();
    let value = leaf(&mut ast, defs.any_type);
    let root = cast(&mut ast, value, defs.any_type);
    assert_eq!(primitive_call_result_root(&ast, &defs, root), Ok((root, 0)));
}
#[test]
fn ascribed_results_reject_forged_type_trees_family_changes_stale_edges_and_cycles() {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    for mutation in 0..5 {
        let mut ast = AstArena::<Typed>::new();
        let value = leaf(&mut ast, defs.int);
        let root = cast(&mut ast, value, defs.int);
        let TreeKind::Typed(wrapper) = ast.get(root).kind else {
            panic!()
        };
        let expected = match mutation {
            0 => {
                ast.get_mut(wrapper.tpt).ty = defs.boolean;
                "call result TypeTree differs from its canonical primitive"
            }
            1 => {
                ast.get_mut(wrapper.tpt).kind = ast.get(value).kind.clone();
                "call result TypeTree differs from its canonical primitive"
            }
            2 => {
                let inner = cast(&mut ast, value, defs.boolean);
                let TreeKind::Typed(c) = &mut ast.get_mut(root).kind else {
                    panic!()
                };
                c.expr = inner;
                "call result ascription changes its primitive family"
            }
            3 => {
                let checkpoint = ast.checkpoint();
                let stale = leaf(&mut ast, defs.int);
                ast.rollback_to(checkpoint);
                let TreeKind::Typed(c) = &mut ast.get_mut(root).kind else {
                    panic!()
                };
                c.expr = stale;
                "stale call result ascription"
            }
            _ => {
                let TreeKind::Typed(c) = &mut ast.get_mut(root).kind else {
                    panic!()
                };
                c.expr = root;
                "call result ascription exceeds the JVM depth limit"
            }
        };
        assert_eq!(
            primitive_call_result_root(&ast, &defs, root),
            Err(expected.into())
        );
    }
}
