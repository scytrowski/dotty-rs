use crate::core::{
    AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId, TypeArgumentOrigin,
};
use crate::{
    CheckedClassBodies, ClassHeaderBindings, ClassHeaderPhase, MemberSignaturePhase,
    NamedClassSources, ResolvedMemberIndex, SemanticDiagnostic, parse_source,
};
const OPS: SourceId = SourceId::from_index(7);
const USE: SourceId = SourceId::from_index(2);
const PROVIDER: &str = "class Item; class Ops[R] { def choose[T](value: R, result: T, flag: Boolean, last: Int): T = result; def choose[T](value: R, result: T, flag: Int, last: Int): T = result; def choose(value: R): R = value }";
fn check(
    provider: &str,
    caller: &str,
    reverse: bool,
) -> (ResolvedMemberIndex, Vec<SemanticDiagnostic>) {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let mut inputs = [(OPS, "Ops.scala", provider), (USE, "Use.scala", caller)];
    if reverse {
        inputs.reverse();
    }
    let units = inputs
        .into_iter()
        .map(|(id, name, text)| {
            parse_source(id, text, Default::default())
                .unwrap()
                .bind(&mut store.names)
                .name(name, &mut store, &mut packages)
                .unwrap()
                .into_classes(&store)
                .unwrap()
        })
        .collect::<Vec<_>>();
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
    let mut errors = Vec::new();
    for class in headers.ready {
        let (body, report) = work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
        errors.extend(report.into_semantic_diagnostics(&sources));
        bodies.record(body).unwrap();
    }
    (
        ResolvedMemberIndex::build_with_headers(&sources, &bodies, &bindings, &arena, &store),
        errors,
    )
}

#[test]
fn facade_explicit_overloads_share_canonical_targets_instantiation_and_type_references() {
    let caller = "class Use { def yes(o: Ops[Int], i: Item): Item = o.choose[Item](7, i, true, 2); def no(o: Ops[Int], i: Item): Item = o.choose[Item](7, i, 3, 2) }";
    for reverse in [false, true] {
        let (index, errors) = check(PROVIDER, caller, reverse);
        assert!(errors.is_empty(), "{errors:?}");
        let expected = PROVIDER
            .match_indices("choose")
            .take(2)
            .map(|(i, _)| index.symbol_at(OPS, i as u32).unwrap().symbol)
            .collect::<Vec<_>>();
        for (ordinal, (at, _)) in caller.match_indices("choose[Item]").enumerate() {
            let at = at as u32;
            let view = index.call_instantiation_at(USE, at).unwrap();
            assert_eq!(view.call.method, expected[ordinal]);
            assert_eq!(view.call.target.source, OPS);
            assert_eq!(view.origin, TypeArgumentOrigin::Explicit);
            assert_eq!(
                view.type_arguments[0].as_named().unwrap().name.as_ref(),
                "Item"
            );
            assert_eq!(
                view.clauses[0].parameters[0]
                    .ty
                    .as_named()
                    .unwrap()
                    .name
                    .as_ref(),
                "Int"
            );
            assert_eq!(view.result.as_named().unwrap().name.as_ref(), "Item");
            let info = index.member_type_at(USE, at).unwrap();
            let crate::SourceSymbolSignature::Method { ty, .. } = &info.info.signature else {
                panic!()
            };
            assert_eq!(*ty, view.binder);
            let reference = index.type_reference_at(USE, at + 7).unwrap();
            assert!(
                matches!(reference.role,crate::TypeReferenceRole::MethodTypeArgument {method,ordinal:0} if method==view.call.method)
            );
            assert_eq!(reference.target.unwrap().source, OPS);
            assert_eq!(index.references_to(view.call.method), &[view.call.origin]);
            let cursor = caller[at as usize..].find(", i, ").unwrap() + at as usize + 5;
            let help = index.call_signature_at(USE, cursor as u32).unwrap();
            assert_eq!(help.active_parameter, Some(2));
            assert_eq!(help.ty, view.callable);
        }
        let item = index
            .symbol_at(OPS, PROVIDER.find("Item").unwrap() as u32)
            .unwrap()
            .symbol;
        assert_eq!(index.references_to(item).len(), 6);
    }
}

#[test]
fn facade_failed_explicit_overload_keeps_typed_reasons_and_successful_sibling_sites() {
    let caller = "class Use { def good(o: Ops[Int], i: Item): Item = o.choose[Item](7, i, true, 2); def bad(o: Ops[Int], i: Item): Item = o.choose[Item](7, i, i, 2) }";
    for reverse in [false, true] {
        let (index, errors) = check(PROVIDER, caller, reverse);
        let [error] = errors.as_slice() else {
            panic!("{errors:?}")
        };
        assert_eq!(error.source(), Some(USE));
        let range = error.location().unwrap().span().range();
        assert_eq!(
            &caller[range.start() as usize..range.end() as usize],
            "o.choose[Item](7, i, i, 2)"
        );
        let crate::SemanticIssue::Typing(report) = &error.issue else {
            panic!()
        };
        assert_eq!(report.code(), Some("typer.no_applicable_overload"));
        let candidates = report.overload_candidates().collect::<Vec<_>>();
        assert_eq!(candidates.len(), 3);
        assert!(
            candidates
                .iter()
                .all(|c| c.target.unwrap().method.source == OPS)
        );
        assert!(candidates.iter().any(|c| matches!(
            c.reason,
            Some(crate::typer::OverloadRejection::NotPolymorphic)
        )));
        assert_eq!(
            candidates
                .iter()
                .filter(|c| matches!(
                    c.reason,
                    Some(crate::typer::OverloadRejection::ArgumentNonConformance {
                        argument_index: 2,
                        parameter_index: 2,
                        ..
                    })
                ))
                .count(),
            2
        );
        for candidate in &candidates {
            if matches!(
                candidate.reason,
                Some(crate::typer::OverloadRejection::ArgumentNonConformance { .. })
            ) {
                let parameter = candidate.target.unwrap().parameter.unwrap();
                assert_eq!(parameter.method, candidate.method);
                assert_eq!(parameter.ordinal, 2);
                assert_eq!(parameter.target.source, OPS);
                let range = parameter.target.name;
                assert_eq!(
                    &PROVIDER[range.start() as usize..range.end() as usize],
                    "flag"
                );
            }
        }
        let good = caller.find("choose[Item]").unwrap() as u32;
        let bad = caller.rfind("choose[Item]").unwrap() as u32;
        assert!(index.call_instantiation_at(USE, good).is_some());
        assert!(index.call_instantiation_at(USE, bad).is_none());
        assert!(index.type_reference_at(USE, good + 7).is_some());
        assert!(index.type_reference_at(USE, bad + 7).is_none());
    }
}

#[test]
fn named_generic_calls_retain_owned_instantiation_formal_slots_and_label_identity() {
    for (suffix, origin) in [
        ("[Item]", TypeArgumentOrigin::Explicit),
        ("", TypeArgumentOrigin::Inferred),
    ] {
        for reverse in [false, true] {
            let caller = format!(
                "class Use {{ def run(o: Ops[Int], result: Item): Item = o.choose{suffix}(last = 2, flag = true, result = result, value = 7) }}"
            );
            let (index, errors) = check(PROVIDER, &caller, reverse);
            assert!(errors.is_empty(), "{errors:?}");
            let at = caller.find("choose").unwrap() as u32;
            let view = index.call_instantiation_at(USE, at).unwrap();
            assert_eq!(view.origin, origin);
            assert_eq!(
                view.type_arguments[0].as_named().unwrap().name.as_ref(),
                "Item"
            );
            assert_eq!(
                view.clauses[0].parameters[0]
                    .ty
                    .as_named()
                    .unwrap()
                    .name
                    .as_ref(),
                "Int"
            );
            let args = index.call_arguments_at(USE, at).unwrap();
            assert_eq!(
                args.written.iter().map(|a| a.ordinal).collect::<Vec<_>>(),
                [3, 2, 1, 0]
            );
            for (argument, label) in args.written.iter().zip(["last", "flag", "result", "value"]) {
                let range = argument.label.unwrap();
                assert_eq!(&caller[range.start() as usize..range.end() as usize], label);
                let site = index.symbol_at(USE, range.start()).unwrap();
                assert_eq!(site.symbol, argument.parameter.parameter);
                assert_eq!(site.target.source, OPS);
                assert_eq!(argument.parameter.method, view.call.method);
                let help = index.call_signature_at(USE, range.start()).unwrap();
                assert_eq!(help.active_parameter, Some(argument.ordinal));
                assert_eq!(help.ty, view.callable);
            }
            let label = caller.find("result = result").unwrap() as u32;
            let value = label + "result = ".len() as u32;
            assert_ne!(
                index.symbol_at(USE, label).unwrap().symbol,
                index.symbol_at(USE, value).unwrap().symbol
            );
            assert_eq!(index.symbol_at(USE, value).unwrap().target.source, USE);
        }
    }
}
