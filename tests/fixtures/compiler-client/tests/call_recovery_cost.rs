//! Opt-in release-mode evidence for the read-only unfinished-call classifier.
use dotty::core::{NameInterner, SourceId};
use dotty::parse_source;
use std::{hint::black_box, time::Instant};

#[test]
#[ignore = "opt-in release-mode recovery-only timing; source preparation is outside the interval"]
fn measure_call_recovery_classifier() {
    let samples: usize = std::env::var("DOTTY_RECOVERY_COST_SAMPLES")
        .ok()
        .map(|s| s.parse().unwrap())
        .unwrap_or(9);
    for methods in [1, 16, 64] {
        let inputs: Vec<_> = (0..64)
            .map(|file| {
                let mut text = format!("class C{file} {{\n");
                for method in 0..methods {
                    text.push_str(&format!(" def editing{method}(): Int = take(7,\n"));
                }
                text.push_str(" def good(): Int = 40\n}");
                let mut names = NameInterner::new();
                let parsed = parse_source(SourceId::from_index(file), &text, Default::default())
                    .unwrap()
                    .bind(&mut names);
                (names, parsed)
            })
            .collect();
        assert!(inputs.iter().all(|(_, p)| p.supports_call_recovery()));
        let diagnostics: usize = inputs.iter().map(|(_, p)| p.diagnostics.len()).sum();
        for sample in 0..samples {
            let start = Instant::now();
            let admitted: usize = inputs
                .iter()
                .map(|(_, p)| usize::from(black_box(p).supports_call_recovery()))
                .sum();
            let elapsed = start.elapsed().as_nanos();
            assert_eq!(admitted, 64);
            println!(
                "recovery_cost files=64 methods_per_file={methods} diagnostics={diagnostics} sample={sample} ns={elapsed}"
            );
        }
    }
}
