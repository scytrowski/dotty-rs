use super::*;

fn probe(
    provider: &str,
    expression: &str,
    receiver: &str,
    reverse: bool,
) -> (crate::IncompleteCallIndex, String) {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let text = format!("class Use {{\n def run(b: {receiver}): Any = {expression}\n}}");
    let mut inputs = [
        (SourceId::from_index(7), "Box.scala", provider),
        (SourceId::from_index(2), "Use.scala", text.as_str()),
    ];
    if reverse {
        inputs.reverse();
    }
    let mut units = Vec::new();
    for (source, filename, text) in inputs {
        units.push(
            crate::parse_source(source, text, Default::default())
                .unwrap()
                .bind(&mut store.names)
                .prepare_classes_recovering_calls(filename, &mut store, &mut packages)
                .into_parts()
                .0
                .unwrap(),
        );
    }
    let sources = NamedClassSources::new(&units, &store).unwrap();
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut headers = crate::ClassHeaderPhase::prepare(
        &sources,
        &mut store,
        defs,
        &packages,
        &mut arena,
        &mut bindings,
    );
    headers.complete_all();
    let headers = headers.finish();
    assert!(
        headers.failures.is_empty() && headers.blockages.is_empty(),
        "{headers:?}"
    );
    let selection = sources.member_signatures(headers.ready, &store).unwrap();
    let mut signatures = crate::MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    signatures.complete_all(NoResolver);
    let signatures = signatures.finish();
    assert!(
        signatures.failures.is_empty() && signatures.blockages.is_empty(),
        "{signatures:?}"
    );
    (
        crate::IncompleteCallIndex::from_named_sources(&sources, store, defs, packages),
        text,
    )
}

#[test]
fn first_list_retains_concrete_receiver_types_and_original_declaration_identity() {
    let provider = "class Box[T] { def keep(x: T, y: Int): T = x }";
    for reverse in [false, true] {
        for (receiver, expected) in [("Box[Int]", "Int"), ("Box[Boolean]", "Boolean")] {
            let (index, text) = probe(provider, "b.keep(", receiver, reverse);
            let cursor = text.find("b.keep(").unwrap() + "b.keep(".len();
            let help = index.at(SourceId::from_index(2), cursor as u32).unwrap();
            let [candidate] = &*help.candidates else {
                panic!()
            };
            assert_eq!(candidate.active_parameter, Some(0));
            assert_eq!(candidate.target.source, SourceId::from_index(7));
            assert_eq!(
                &*candidate.parameters[0].ty.as_named().unwrap().name,
                expected
            );
            assert_eq!(&*candidate.parameters[1].ty.as_named().unwrap().name, "Int");
            assert_eq!(&*candidate.result.as_named().unwrap().name, expected);
            assert_ne!(candidate.receiver_ty, candidate.declaration_ty);
            assert_eq!(candidate.ty, candidate.receiver_ty);
            assert!(candidate.type_arguments.is_empty());
            assert_eq!(candidate.type_argument_origin, None);
            assert_eq!(
                &provider
                    [candidate.target.name.start() as usize..candidate.target.name.end() as usize],
                "keep"
            );
        }
    }
}
