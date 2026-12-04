//! Opt-in source-corpus equivalence and release-mode parsing measurements.
use dotty::core::{NameInterner, SourceId, SourceText};
use dotty::{
    AnalysisCancelled, AnalysisControl, CancellationToken, parse_source, parse_source_controlled,
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Instant,
};
struct Budget {
    allowed: usize,
    calls: AtomicUsize,
}
impl Budget {
    fn new(allowed: usize) -> Self {
        Self {
            allowed,
            calls: AtomicUsize::new(0),
        }
    }
}
impl AnalysisControl for Budget {
    fn check(&self) -> Result<(), AnalysisCancelled> {
        if self.calls.fetch_add(1, Ordering::Relaxed) < self.allowed {
            Ok(())
        } else {
            Err(AnalysisCancelled)
        }
    }
}
fn snapshot(parsed: dotty::DetachedSource) -> String {
    let mut names = NameInterner::new();
    names.intern("evidence seed");
    format!("{:?}", parsed.bind(&mut names))
}
fn scala_files(root: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(root).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            scala_files(&path, out);
        } else if path.extension().is_some_and(|s| s == "scala") {
            out.push(path);
        }
    }
}
#[test]
#[ignore = "requires DOTTY_SCALA39_ROOT pointing to the pinned source checkout"]
fn controlled_parsing_matches_the_pinned_source_corpus_and_survives_sampled_interruptions() {
    let root = PathBuf::from(std::env::var_os("DOTTY_SCALA39_ROOT").expect("pinned Scala sources"));
    let revision = std::process::Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["rev-parse", "HEAD"])
        .output()
        .unwrap();
    assert!(revision.status.success());
    assert_eq!(
        String::from_utf8(revision.stdout).unwrap().trim(),
        "777528f19a58e794c9954a42f433373472ec57f8"
    );
    // Existing oracle checkouts may be sparse. Read the committed complete
    // trees, not a possibly partial/edited working directory.
    let scratch = std::env::temp_dir().join(format!("dotty-parse-corpus-{}", std::process::id()));
    std::fs::create_dir(&scratch).unwrap();
    let archive_path = scratch.join("sources.tar");
    let archive = std::fs::File::create(&archive_path).unwrap();
    assert!(
        std::process::Command::new("git")
            .arg("-C")
            .arg(&root)
            .args([
                "archive",
                "--format=tar",
                "777528f19a58e794c9954a42f433373472ec57f8",
                "library/src",
                "compiler/src"
            ])
            .stdout(archive)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        std::process::Command::new("tar")
            .arg("-xf")
            .arg(&archive_path)
            .arg("-C")
            .arg(&scratch)
            .status()
            .unwrap()
            .success()
    );
    let mut paths = Vec::new();
    for path in ["library/src", "compiler/src"] {
        scala_files(&scratch.join(path), &mut paths);
    }
    paths.sort();
    assert_eq!(paths.len(), 1236, "complete pinned production source trees");
    let trace = std::env::var_os("DOTTY_PARSE_CORPUS_TRACE").is_some();
    let mut interruptions = 0;
    for (i, path) in paths.iter().enumerate() {
        let text = std::fs::read_to_string(path).unwrap();
        let id = SourceId::from_index(i as u32);
        if trace {
            eprintln!(
                "parse-control-corpus file={i} path={} phase=ordinary",
                path.display()
            );
        }
        let ordinary = snapshot(parse_source(id, &text, Default::default()).unwrap());
        if trace {
            eprintln!("parse-control-corpus file={i} phase=controlled");
        }
        let controlled = snapshot(
            parse_source_controlled(
                id,
                &text,
                Default::default(),
                Arc::new(CancellationToken::new()),
            )
            .unwrap(),
        );
        assert_eq!(ordinary, controlled, "{}", path.display());
        let probe = Budget::new(usize::MAX);
        let complete = dotty::parser::DetachedParse::parse_controlled(
            SourceText::new(&text).unwrap(),
            id,
            dotty::lexer::ContextualScanner::new(&text).unwrap(),
            Default::default(),
            &probe,
        )
        .unwrap();
        drop(complete);
        let count = probe.calls.load(Ordering::Relaxed);
        for allowed in [0, count / 2, count - 1] {
            if trace {
                eprintln!("parse-control-corpus file={i} phase=interrupt budget={allowed}");
            }
            let outcome = std::panic::catch_unwind(|| {
                dotty::parser::DetachedParse::parse_controlled(
                    SourceText::new(&text).unwrap(),
                    id,
                    dotty::lexer::ContextualScanner::new(&text).unwrap(),
                    Default::default(),
                    &Budget::new(allowed),
                )
            });
            assert!(
                matches!(outcome, Ok(Err(AnalysisCancelled))),
                "{}, budget {allowed}",
                path.display()
            );
            interruptions += 1;
        }
    }
    eprintln!(
        "parse-control-corpus files={} exact_differences=0 sampled_interruptions={interruptions} panics=0",
        paths.len()
    );
    std::fs::remove_dir_all(scratch).unwrap();
}

fn inputs(files: usize, methods: usize, comment_bytes: usize) -> Vec<String> {
    (0..files)
        .map(|i| {
            let mut source = format!("/* {} */\r\nclass C{i} {{\n", "a".repeat(comment_bytes));
            for method in 0..methods {
                source.push_str(&format!(
                    "def m{i}_{method}(x: Int): Int = {{ val n = x + 1; if n > 0 then n else 0 }}\n"
                ));
            }
            source.push('}');
            source
        })
        .collect()
}
fn measure(inputs: &[String], controlled: bool) -> (u128, Vec<usize>) {
    let token = Arc::new(CancellationToken::new());
    let mut results = Vec::with_capacity(inputs.len());
    let start = Instant::now();
    for (i, text) in inputs.iter().enumerate() {
        let id = SourceId::from_index(i as u32);
        let result = if controlled {
            parse_source_controlled(id, text, Default::default(), token.clone()).unwrap()
        } else {
            parse_source(id, text, Default::default()).unwrap()
        };
        results.push(result);
    }
    let micros = start.elapsed().as_micros();
    let mut names = NameInterner::new();
    let snapshot = results
        .into_iter()
        .map(|p| {
            let parsed = p.bind(&mut names);
            assert!(parsed.diagnostics.is_empty());
            parsed.syntax.ast.iter().count()
        })
        .collect();
    (micros, snapshot)
}
#[test]
#[ignore = "release-only manual timing; no CI timing thresholds"]
fn measure_source_parse_control_overhead() -> Result<(), Box<dyn std::error::Error>> {
    if cfg!(debug_assertions) {
        return Err("run with --release".into());
    }
    let baseline_only = std::env::var_os("DOTTY_PARSE_BENCH_BASELINE").is_some();
    eprintln!("parse-control-sample,case,pair,mode,micros");
    for (case, files, methods, comment) in [("methods64", 64, 16, 0), ("comments64", 64, 1, 16_384)]
    {
        let inputs = inputs(files, methods, comment);
        let (_, expected) = measure(&inputs, false);
        if !baseline_only {
            assert_eq!(measure(&inputs, true).1, expected);
        }
        for pair in 0..9 {
            let modes = if pair % 2 == 0 {
                [false, true]
            } else {
                [true, false]
            };
            for controlled in modes {
                if baseline_only && controlled {
                    continue;
                }
                let (micros, actual) = measure(&inputs, controlled);
                assert_eq!(actual, expected);
                let mode = if controlled { "controlled" } else { "ordinary" };
                eprintln!("parse-control-sample,{case},{pair},{mode},{micros}");
            }
        }
    }
    Ok(())
}
