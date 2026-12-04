use super::*;
use crate::core::{
    Apply, ApplyKind, Block, Constant, Literal, NameInterner, SourceSpan, Span, TextRange, Tree,
};

fn parsed(text: &str) -> (NameInterner, ParsedSource<SyntaxDiagnostic>) {
    let mut names = NameInterner::new();
    let parsed = crate::parse_source(SourceId::from_index(7), text, Default::default())
        .unwrap()
        .bind(&mut names);
    (names, parsed)
}

#[test]
fn multiple_recovered_methods_keep_original_owner_application_and_diagnostic_order() {
    let text = "class Café {\r\n def before(): Int = 40\r\n def first(): Int = /* 😀 */ add(1)(\r\n def second(): Int = { val n = 7; take(n, }\r\n def after(): Int = 7\r\n}";
    let (names, parsed) = parsed(text);
    let bodies = parsed.call_body_recovery().unwrap();
    let methods: Vec<_> = bodies
        .iter()
        .map(|body| {
            let TreeKind::DefDef(def) = &parsed.syntax.ast.get(body.method).kind else {
                panic!()
            };
            names.resolve(def.name.as_name().text())
        })
        .collect();
    assert_eq!(methods, ["first", "second"]);
    let mut attributed = Vec::new();
    for body in bodies {
        assert!(body.diagnostics.windows(2).all(|p| p[0] < p[1]));
        for &i in &body.diagnostics {
            let owner = parsed.syntax.call_arguments.recovery_owner(i).unwrap();
            assert!(body.applications.contains(&owner));
            assert_eq!(
                parsed.syntax.diagnostics[i].source(),
                SourceId::from_index(7)
            );
            attributed.push(i);
        }
        for app in body.applications {
            assert!(matches!(
                parsed.syntax.ast.get(app).kind,
                TreeKind::Apply(_)
            ));
        }
    }
    attributed.sort_unstable();
    assert_eq!(
        attributed,
        (0..parsed.diagnostics.len()).collect::<Vec<_>>()
    );
}

#[test]
fn many_method_owners_are_preserved_and_unrelated_findings_still_reject_admission() {
    let mut text = "class C {\n".to_owned();
    for i in 0..64 {
        text.push_str(&format!(" def editing{i}(): Int = take(7,\n"));
    }
    text.push_str(" def good(): Int = 40\n}");
    let (names, mut parsed) = parsed(&text);
    let bodies = parsed.call_body_recovery().unwrap();
    assert_eq!(bodies.len(), 64);
    for (i, body) in bodies.iter().enumerate() {
        let TreeKind::DefDef(def) = &parsed.syntax.ast.get(body.method).kind else {
            panic!()
        };
        assert_eq!(
            names.resolve(def.name.as_name().text()),
            format!("editing{i}")
        );
    }
    parsed.diagnostics.pop();
    assert!(!parsed.supports_call_recovery());
    for text in [
        "class C { def bad(): Int = take( } /*",
        "class C { val n: Int 1; def bad(): Int = take( }",
    ] {
        assert!(!super::tests::parsed(text).1.supports_call_recovery());
    }
}

#[test]
fn an_application_reachable_from_two_method_bodies_is_ambiguous() {
    let (names, mut parsed) =
        parsed("class C { def editing(): Int = take(\n def other(): Int = 7\n}");
    let editing = parsed.call_body_recovery().unwrap().remove(0).method;
    let TreeKind::DefDef(def) = &parsed.syntax.ast.get(editing).kind else {
        panic!()
    };
    let shared = def.rhs;
    let other = parsed
        .syntax
        .ast
        .iter()
        .find(|(_, t)| matches!(&t.kind, TreeKind::DefDef(def) if names.resolve(def.name.as_name().text()) == "other"))
        .unwrap()
        .0;
    let TreeKind::DefDef(def) = &mut parsed.syntax.ast.get_mut(other).kind else {
        panic!()
    };
    def.rhs = shared;
    assert!(!parsed.supports_call_recovery());
}

fn alloc(arena: &mut AstArena<Untyped>, kind: TreeKind<Untyped>) -> TreeId<Untyped> {
    arena.alloc(Tree {
        kind,
        position: Some(SourceSpan::new(
            SourceId::from_index(7),
            Span::without_point(TextRange::new(0, 1).unwrap()),
        )),
        ty: (),
    })
}
fn leaf(arena: &mut AstArena<Untyped>) -> TreeId<Untyped> {
    alloc(
        arena,
        TreeKind::Literal(Literal {
            value: Constant::Int(7),
        }),
    )
}
fn application(arena: &mut AstArena<Untyped>, function: TreeId<Untyped>) -> TreeId<Untyped> {
    alloc(
        arena,
        TreeKind::Apply(Apply {
            function,
            args: Vec::new(),
            kind: ApplyKind::Regular,
        }),
    )
}
fn found(
    arena: &AstArena<Untyped>,
    root: TreeId<Untyped>,
    targets: &[TreeId<Untyped>],
) -> HashSet<TreeId<Untyped>> {
    let mut result = HashSet::new();
    visit_targets(
        arena,
        SourceId::from_index(7),
        root,
        &targets.iter().copied().collect(),
        |tree| {
            result.insert(tree);
        },
        || Some(()),
    )
    .unwrap();
    result
}

mod cancellation;

#[test]
fn ownership_keeps_targets_found_before_malformed_nodes_or_exhausted_work() {
    let mut arena = AstArena::new();
    let function = leaf(&mut arena);
    let early = application(&mut arena, function);
    let missing_position = leaf(&mut arena);
    arena.get_mut(missing_position).position = None;
    let root = alloc(
        &mut arena,
        TreeKind::Block(Block {
            stats: vec![missing_position],
            expr: early,
        }),
    );
    assert_eq!(
        found(&arena, root, &[early, missing_position]),
        HashSet::from([early])
    );
    let late = application(&mut arena, function);
    let mut stats = vec![late];
    for _ in 0..4094 {
        stats.push(leaf(&mut arena));
    }
    let root = alloc(&mut arena, TreeKind::Block(Block { stats, expr: early }));
    assert_eq!(found(&arena, root, &[early, late]), HashSet::from([early]));
    let huge = application(&mut arena, function);
    let TreeKind::Apply(app) = &mut arena.get_mut(huge).kind else {
        panic!()
    };
    app.args = vec![function; 4097];
    assert_eq!(found(&arena, huge, &[huge]), HashSet::from([huge]));
}

#[test]
fn ownership_preserves_depth_source_and_cycle_bounds() {
    let mut arena = AstArena::new();
    let target = leaf(&mut arena);
    let mut root = target;
    for _ in 0..64 {
        root = application(&mut arena, root);
    }
    assert_eq!(found(&arena, root, &[target]), HashSet::from([target]));
    root = application(&mut arena, root);
    assert!(found(&arena, root, &[target]).is_empty());
    let cycle = application(&mut arena, target);
    let TreeKind::Apply(app) = &mut arena.get_mut(cycle).kind else {
        panic!()
    };
    app.function = cycle;
    assert_eq!(
        found(&arena, cycle, &[cycle, target]),
        HashSet::from([cycle])
    );
    arena.get_mut(cycle).position = Some(SourceSpan::new(
        SourceId::from_index(9),
        Span::without_point(TextRange::new(0, 1).unwrap()),
    ));
    assert!(found(&arena, cycle, &[cycle]).is_empty());
}
