//! The facade is the sole dependency for provisional and checked call queries.
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
use dotty::{
    CheckedClassBodies, ClassHeaderBindings, ClassHeaderPhase, IncompleteCallIndex,
    MemberSignaturePhase, NamedClassSources, ResolvedMemberIndex, SemanticDiagnostic, parse_source,
};

const OPS: SourceId = SourceId::from_index(7);
const USE: SourceId = SourceId::from_index(2);
type Analysis = (
    ResolvedMemberIndex,
    IncompleteCallIndex,
    Vec<SemanticDiagnostic>,
    Vec<dotty::PreparationDiagnostic>,
    String,
);
fn analyze(provider: &str, caller: &str, reverse: bool) -> Analysis {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let mut files = [(OPS, "Box.scala", provider), (USE, "Use.scala", caller)];
    if reverse {
        files.reverse();
    }
    let mut units = Vec::new();
    let mut preparation = Vec::new();
    for (source, filename, text) in files {
        let parsed = parse_source(source, text, Default::default())
            .unwrap()
            .bind(&mut store.names);
        let (file, diagnostics) = parsed
            .prepare_classes_recovering_calls(filename, &mut store, &mut packages)
            .into_parts();
        preparation.extend(diagnostics);
        units.push(file.unwrap());
    }
    let sources = NamedClassSources::new(&units, &store).unwrap();
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut headers = ClassHeaderPhase::prepare(
        &sources,
        &mut store,
        defs,
        &packages,
        &mut arena,
        &mut bindings,
    );
    headers.complete_all();
    let headers = headers.finish();
    assert!(headers.failures.is_empty() && headers.blockages.is_empty());
    let selection = sources
        .member_signatures(headers.ready.iter().copied(), &store)
        .unwrap();
    let mut signatures = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    signatures.complete_all(NoResolver);
    let (signatures, work) = signatures.finish_with_body_work();
    assert!(signatures.failures.is_empty() && signatures.blockages.is_empty());
    let mut bodies = CheckedClassBodies::default();
    let mut diagnostics = Vec::new();
    for class in headers.ready {
        let (body, report) = work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
        diagnostics.extend(report.into_semantic_diagnostics(&sources));
        bodies.record(body).unwrap();
    }
    let checked =
        ResolvedMemberIndex::build_with_headers(&sources, &bodies, &bindings, &arena, &store);
    let pending = IncompleteCallIndex::from_named_sources(&sources, store, defs, packages);
    (
        checked,
        pending,
        diagnostics,
        preparation,
        caller.to_owned(),
    )
}

fn named(ty: &dotty::SourceType) -> &str {
    &ty.as_named().unwrap().name
}

#[test]
fn concrete_constructor_queries_survive_session_release_in_either_order() {
    let provider = "class Box[T](val value: T)";
    let caller = "class Use { def explicit(): Box[Int] = new Box[Int](7); def inferred(): Box[Int] = new Box(8); def flag(): Box[Boolean] = new Box(true); def read(): Int = new Box[Int](9).value }";
    for reverse in [false, true] {
        let (index, _, diagnostics, preparation, _) = analyze(provider, caller, reverse);
        assert!(
            diagnostics.is_empty() && preparation.is_empty(),
            "{diagnostics:?} {preparation:?}"
        );
        let class = index
            .symbol_at(OPS, provider.find("Box").unwrap() as u32)
            .unwrap()
            .symbol;
        let declaration = index
            .symbol_at(OPS, provider.find("value").unwrap() as u32)
            .unwrap()
            .symbol;
        for ((at, _), (expected, origin)) in caller.match_indices("new Box").zip([
            ("Int", dotty::core::TypeArgumentOrigin::Explicit),
            ("Int", dotty::core::TypeArgumentOrigin::Inferred),
            ("Boolean", dotty::core::TypeArgumentOrigin::Inferred),
            ("Int", dotty::core::TypeArgumentOrigin::Explicit),
        ]) {
            let name = (at + 4) as u32;
            let cursor = (at + caller[at..].find('(').unwrap() + 1) as u32;
            let selected = index.construction_at(USE, name).unwrap();
            assert_eq!(selected.class, class);
            let help = index.construction_signature_at(USE, cursor).unwrap();
            let view = index.construction_instantiation_at(USE, name).unwrap();
            assert_eq!(help.instantiation, Some(view));
            assert_eq!(view.origin, origin);
            assert_eq!(named(&view.type_arguments[0]), expected);
            assert_eq!(named(&help.parameters[0].ty), expected);
            assert_eq!(help.declarations[0].parameter, declaration);
            assert_ne!(help.declarations[0].formal, declaration);
            let dotty::SourceTypeKind::Applied {
                constructor,
                arguments,
            } = &help.instance.kind
            else {
                panic!()
            };
            assert_eq!(constructor.as_named().unwrap().symbol, class);
            assert_eq!(named(&arguments[0]), expected);
            assert_eq!(index.symbol_at(USE, name).unwrap().target.source, OPS);
        }
        let value = index
            .member_type_at(USE, caller.rfind("value").unwrap() as u32)
            .unwrap();
        assert_eq!(value.member, declaration);
        let dotty::SourceSymbolSignature::Value(ty) = &value.info.signature else {
            panic!()
        };
        assert_eq!(named(ty), "Int");
        let (_, original) = index
            .symbol_info_at(OPS, provider.find("value").unwrap() as u32)
            .unwrap();
        let dotty::SourceSymbolSignature::Value(original) = &original.signature else {
            panic!()
        };
        assert_eq!(
            original.ty, value.declaration,
            "a field declaration must keep its class-owned type, not the constructor formal's type"
        );
    }
}

#[test]
fn constructor_errors_remain_typed_located_and_disappear_after_repair() {
    for reverse in [false, true] {
        for (provider, expression, is_bound, token) in [
            (
                "class Box[T](val value: T)",
                "new Box[Int](false)",
                false,
                "false",
            ),
            (
                "class Box[T <: Int](val value: T)",
                "new Box[Boolean](false)",
                true,
                "Boolean",
            ),
        ] {
            let caller = format!(
                "class Use {{ def good(): Int = new Box[Int](7).value; def bad(): Any = /* 😀 */ {expression} }}"
            );
            let (index, _, diagnostics, preparation, _) = analyze(provider, &caller, reverse);
            assert!(preparation.is_empty());
            let [diagnostic] = diagnostics.as_slice() else {
                panic!("{diagnostics:?}")
            };
            let dotty::SemanticIssue::Typing(error) = &diagnostic.issue else {
                panic!()
            };
            if is_bound {
                assert!(matches!(
                    error.error(),
                    dotty::typer::TyperError::ConstructorTypeArgumentBoundViolation {
                        source: USE,
                        parameter_index: 0,
                        ..
                    }
                ));
            } else {
                assert!(
                    matches!(error.error(),dotty::typer::TyperError::ApplicationArgumentTypeMismatch {source:USE,argument_index:0,actual_description,expected_description,..} if actual_description.as_ref()=="Boolean" && expected_description.as_ref()=="Int")
                );
            }
            let location = error.location().unwrap();
            assert_eq!(location.source(), USE);
            let range = location.span().range();
            assert_eq!(&caller[range.start() as usize..range.end() as usize], token);
            assert!(
                dotty::TypingDiagnostic::from_typer(error.error(), |_| None)
                    .location
                    .is_none()
            );
            assert!(
                index
                    .construction_at(USE, caller.find("new Box").unwrap() as u32 + 4)
                    .is_some()
            );
            assert!(
                index
                    .construction_at(USE, caller.rfind("new Box").unwrap() as u32 + 4)
                    .is_none()
            );
            let repaired = caller.replace(expression, "new Box[Int](8)");
            let (fresh, _, diagnostics, preparation, _) = analyze(provider, &repaired, reverse);
            assert!(diagnostics.is_empty() && preparation.is_empty());
            assert!(
                fresh
                    .construction_at(USE, repaired.rfind("new Box").unwrap() as u32 + 4)
                    .is_some()
            );
        }
    }
}

#[test]
fn provisional_constructor_formals_agree_with_checked_calls_and_follow_all_four_slots() {
    let provider = "class Box[T](val first: T, second: Int, val third: T, var fourth: Int)";
    for reverse in [false, true] {
        for (suffix, slot) in [("", 0), ("7,", 1), ("7,1,", 2), ("7,1,8,", 3)] {
            let caller = format!(
                "class Use {{\n def good(): Any = new Box[Int](1,2,3,4)\n def editing(): Any = /* 😀 */ new Box[Int]({suffix}\n}}"
            );
            let (checked, pending, diagnostics, preparation, _) =
                analyze(provider, &caller, reverse);
            assert!(diagnostics.is_empty());
            assert!(!preparation.is_empty());
            let cursor = caller.rfind('\n').unwrap() as u32;
            let help = pending.primary_constructor_at(USE, cursor).unwrap();
            assert_eq!(help.active_parameter, slot);
            assert_eq!(
                help.type_argument_origin,
                Some(dotty::core::TypeArgumentOrigin::Explicit)
            );
            assert_eq!(
                help.parameters
                    .iter()
                    .map(|p| named(&p.ty))
                    .collect::<Vec<_>>(),
                ["Int"; 4]
            );
            let good = checked
                .construction_signature_at(USE, (caller.find("(1,2,3,4)").unwrap() + 1) as u32)
                .unwrap();
            assert_eq!(help.constructor, good.construction.constructor);
            assert_eq!(help.declarations, good.declarations);
            let open = caller.rfind("new Box").unwrap() as u32 + 4;
            assert!(checked.construction_at(USE, open).is_none());
            assert!(checked.construction_instantiation_at(USE, open).is_none());
        }
        for expression in ["new Box(", "new Box(7,", "new Box[Int](7,1,false,"] {
            let caller = format!("class Use {{\n def run():Any = {expression}\n}}");
            let (_, pending, _, _, _) = analyze(provider, &caller, reverse);
            assert!(
                pending
                    .primary_constructor_at(USE, caller.rfind('\n').unwrap() as u32)
                    .is_none()
            );
        }
    }
}

#[test]
fn written_constructor_type_arity_keeps_counts_identity_and_source_range() {
    for reverse in [false, true] {
        let caller = "class Use { def bad(): Any = new Box[Int, Boolean](7) }";
        let (_, _, reports, _, _) = analyze("class Box[T](val value: T)", caller, reverse);
        let [report] = reports.as_slice() else {
            panic!("{reports:?}")
        };
        let dotty::SemanticIssue::Typing(error) = &report.issue else {
            panic!()
        };
        assert!(matches!(
            error.error(),
            dotty::typer::TyperError::ConstructorTypeArgumentArityMismatch {
                source: USE,
                expected: 1,
                actual: 2,
                ..
            }
        ));
        let location = error.location().unwrap();
        let range = location.span().range();
        assert_eq!(
            &caller[range.start() as usize..range.end() as usize],
            "Box[Int, Boolean]"
        );
    }
}
