use super::*;
use crate::core::{MethodKind, SymbolInfo, Type};
use crate::{CheckedClassBodies, ResolvedMemberIndex, SourceSymbolSignature};

#[test]
fn signatures_preserve_clause_binders_kinds_and_empty_lists() {
    let text = "class C { def plain: Int = 1; def empty(): Int = 1; def twice()(): Int = 1; def add(a: Int)(b: Int, c: Int)(using d: Int): Int = a + b + c + d; def legacy(implicit x: Int): Int = x }";
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let file = named(7, text, &mut store, &mut packages);
    let sources = NamedClassSources::new([&file], &store).unwrap();
    let arena = prepare_bodies(&sources, &mut store, defs, &packages);
    let index =
        ResolvedMemberIndex::build(&sources, &CheckedClassBodies::default(), &arena, &store);
    for (name, sizes, kinds) in [
        ("plain", vec![], vec![]),
        ("empty", vec![0], vec![MethodKind::Plain]),
        (
            "twice",
            vec![0, 0],
            vec![MethodKind::Plain, MethodKind::Plain],
        ),
        (
            "add",
            vec![1, 2, 1],
            vec![MethodKind::Plain, MethodKind::Plain, MethodKind::Contextual],
        ),
        ("legacy", vec![1], vec![MethodKind::Implicit]),
    ] {
        let (site, info) = index
            .symbol_info_at(file.source(), text.find(name).unwrap() as u32)
            .unwrap();
        let SourceSymbolSignature::Method {
            ty,
            clauses,
            result,
            ..
        } = &info.signature
        else {
            panic!()
        };
        assert_eq!(store.symbols.info(site.symbol), &SymbolInfo::Complete(*ty));
        assert_eq!(
            clauses
                .iter()
                .map(|c| c.parameters.len())
                .collect::<Vec<_>>(),
            sizes
        );
        assert_eq!(clauses.iter().map(|c| c.kind).collect::<Vec<_>>(), kinds);
        let mut next = *ty;
        for clause in clauses {
            assert_eq!(clause.ty, next);
            let Type::Method(method) = store.types.get(next) else {
                panic!()
            };
            next = method.result;
        }
        assert_eq!((next, result.ty), (defs.int, defs.int));
    }
}

#[test]
fn parameter_declarations_keep_owners_and_positions_across_all_clauses() {
    let text = "class C { def first(a: Int)()(using b: Int, c: Boolean): Int = a + b; def second(a: Int)(b: Int): Int = b }";
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let file = named(7, text, &mut store, &mut packages);
    let sources = NamedClassSources::new([&file], &store).unwrap();
    let _arena = prepare_bodies(&sources, &mut store, defs, &packages);
    let methods: Vec<_> = file.classes()[0].methods().map(|m| m.symbol).collect();
    let mut diagnostics = Vec::new();
    let parameters = crate::source_parameters::declarations(&file, &store, &mut diagnostics);
    assert!(diagnostics.is_empty());
    let parameters: Vec<_> = parameters
        .into_iter()
        .map(|p| {
            let crate::source_parameters::ParameterDeclaration::Method(p) = p else {
                panic!()
            };
            p
        })
        .collect();
    assert_eq!(parameters.len(), 5);
    assert_eq!(
        parameters
            .iter()
            .map(|p| (p.method, p.clause, p.ordinal))
            .collect::<Vec<_>>(),
        [
            (methods[0], 0, 0),
            (methods[0], 2, 0),
            (methods[0], 2, 1),
            (methods[1], 0, 0),
            (methods[1], 1, 0)
        ]
    );
    assert_ne!(parameters[0].parameter, parameters[3].parameter);
    assert_ne!(parameters[1].parameter, parameters[4].parameter);
    for p in parameters {
        assert_eq!(store.symbols.get(p.parameter).owner, Some(p.method));
        let name = &text[p.target.name.start() as usize..p.target.name.end() as usize];
        assert_eq!(
            name,
            store
                .names
                .resolve(store.symbols.get(p.parameter).name.text())
        );
    }
}

#[test]
fn navigation_keeps_all_clause_reads_and_annotations_when_a_sibling_fails() {
    let text = "class Base; class C { def keep(x: Base)(using y: Base): Base = y; def broken(x: Int)(y: Int): Int = false }";
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let file = named(7, text, &mut store, &mut packages);
    let sources = NamedClassSources::new([&file], &store).unwrap();
    let mut arena = prepare_bodies(&sources, &mut store, defs, &packages);
    let class = &file.classes()[1];
    let (body, report) = sources
        .check_class_body(
            class.symbol,
            &mut store,
            defs,
            &packages,
            &mut arena,
            NoResolver,
        )
        .into_parts();
    assert_eq!(report.errors.len(), 1);
    let mut bodies = CheckedClassBodies::default();
    bodies.record(body).unwrap();
    let index = ResolvedMemberIndex::build(&sources, &bodies, &arena, &store);
    let y = index
        .parameter_at(file.source(), text.find("y: Base").unwrap() as u32)
        .unwrap();
    assert_eq!((y.clause, y.ordinal), (1, 0));
    let use_y = text.find("= y").unwrap() as u32 + 2;
    let site = index.symbol_at(file.source(), use_y).unwrap();
    assert_eq!(site.symbol, y.parameter);
    assert_eq!(site.target, y.target);
    assert_eq!(
        index.references_to(y.parameter),
        [crate::core::SourceSpan::new(
            file.source(),
            crate::core::Span::without_point(
                crate::core::TextRange::new(use_y, use_y + 1).unwrap()
            )
        )]
    );
    let base = file.classes()[0].symbol;
    for (offset, _) in text.match_indices("Base").skip(1) {
        let site = index.symbol_at(file.source(), offset as u32).unwrap();
        assert_eq!(site.symbol, base);
    }
    assert_eq!(index.references_to(base).len(), 3);
    assert!(
        index
            .symbol_at(file.source(), text.find("= false").unwrap() as u32 + 2)
            .is_none()
    );
}
