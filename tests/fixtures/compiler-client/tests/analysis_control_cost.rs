//! Opt-in release measurement of the actual public frontend entry points.
use dotty::core::{
    AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId, SymbolInfo, Type,
};
use dotty::*;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

#[derive(Debug)]
struct Timings {
    headers: Duration,
    signatures: Duration,
    bodies: Duration,
    total: Duration,
}
type Snapshot = Vec<(String, Vec<SourceType>)>;

fn frontend(inputs: &[String], controlled: bool) -> (Snapshot, Timings) {
    let started = Instant::now();
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let files: Vec<_> = inputs
        .iter()
        .enumerate()
        .map(|(i, text)| {
            parse_source(SourceId::from_index(i as u32), text, Default::default())
                .unwrap()
                .bind(&mut store.names)
                .name(&format!("C{i}.scala"), &mut store, &mut packages)
                .unwrap()
                .into_classes(&store)
                .unwrap()
        })
        .collect();
    let sources = NamedClassSources::new(&files, &store).unwrap();
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let control = Arc::new(CancellationToken::new());
    let at_headers = Instant::now();
    let mut phase = if controlled {
        let mut phase = ClassHeaderPhase::begin(
            &sources,
            &mut store,
            defs,
            &packages,
            &mut arena,
            &mut bindings,
        );
        phase
            .prepare_constructors_controlled(NoResolver, control.clone())
            .unwrap();
        phase
    } else {
        ClassHeaderPhase::prepare(
            &sources,
            &mut store,
            defs,
            &packages,
            &mut arena,
            &mut bindings,
        )
    };
    if controlled {
        phase.complete_all_controlled(control.clone()).unwrap();
    } else {
        phase.complete_all();
    }
    let report = phase.finish();
    assert!(report.failures.is_empty());
    assert_eq!(report.ready.len(), inputs.len());
    let at_signatures = Instant::now();
    let selection = sources.member_signatures(report.ready, &store).unwrap();
    let mut phase = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    if controlled {
        phase
            .complete_all_controlled(NoResolver, control.clone())
            .unwrap();
    } else {
        phase.complete_all(NoResolver);
    }
    let (report, work) = phase.finish_with_body_work();
    assert!(report.failures.is_empty());
    let at_bodies = Instant::now();
    let mut bodies = CheckedClassBodies::default();
    for (_, class) in sources.classes() {
        let (body, report) = if controlled {
            work.check_controlled(
                class.symbol,
                &mut store,
                defs,
                &packages,
                &mut arena,
                NoResolver,
                control.clone(),
            )
            .unwrap()
            .into_parts()
        } else {
            work.check(
                class.symbol,
                &mut store,
                defs,
                &packages,
                &mut arena,
                NoResolver,
            )
        };
        assert!(report.errors.is_empty());
        bodies.record(body).unwrap();
    }
    let end = Instant::now();
    let mut snapshot = Vec::new();
    for (_, class) in sources.classes() {
        bodies.complete(class.symbol).unwrap();
        for method in class.methods() {
            let SymbolInfo::Complete(ty) = store.symbols.info(method.symbol) else {
                panic!()
            };
            let Type::Method(signature) = store.types.get(*ty) else {
                panic!()
            };
            let views = signature
                .params
                .iter()
                .map(|p| p.ty)
                .chain([signature.result])
                .map(|ty| SourceType::capture(&store, ty).unwrap())
                .collect();
            snapshot.push((
                store
                    .names
                    .resolve(store.symbols.get(method.symbol).name.text())
                    .to_owned(),
                views,
            ));
        }
    }
    assert_eq!(snapshot.len(), inputs.len() * 16);
    std::hint::black_box(&bodies);
    (
        snapshot,
        Timings {
            headers: at_signatures - at_headers,
            signatures: at_bodies - at_signatures,
            bodies: end - at_bodies,
            total: end - started,
        },
    )
}

#[test]
#[ignore = "release-mode cooperative control overhead measurement"]
fn measure_controlled_frontend() {
    println!("files,methods,pair,controlled,headers_us,signatures_us,bodies_us,total_us");
    for count in [64, 256] {
        let mut inputs: Vec<_> = (0..count).map(|i| {
            let parent = if i==0 { String::new() } else { " extends C0(seed)".to_owned() };
            let methods: String = (0..16).map(|m| format!("def m{i}_{m}(x: Int): Int = {{ val n = x + {m}; if n > 0 then n else 0 }}; ")).collect();
            format!("class C{i}(seed: Int){parent} {{ {methods} }}")
        }).collect();
        // Put the shared provider last to exercise blocked roots and released retries.
        inputs.rotate_left(1);
        let reference = frontend(&inputs, false).0;
        assert_eq!(reference, frontend(&inputs, true).0);
        for pair in 0..9 {
            for controlled in if pair % 2 == 0 {
                [false, true]
            } else {
                [true, false]
            } {
                let (snapshot, timing) = frontend(&inputs, controlled);
                assert_eq!(snapshot, reference);
                println!(
                    "{count},{},{pair},{controlled},{},{},{},{}",
                    count * 16,
                    timing.headers.as_micros(),
                    timing.signatures.as_micros(),
                    timing.bodies.as_micros(),
                    timing.total.as_micros()
                );
            }
        }
    }
}
