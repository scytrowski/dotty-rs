# Bounded call recovery: classification and cooperative control

`ParsedSource::supports_call_recovery_controlled` checks the same admission as
`supports_call_recovery`, borrowing the original bound parse. `Ok(true)` admits
bounded unfinished-call provenance, `Ok(false)` is ordinary ineligible syntax,
and `Err(AnalysisCancelled)` is operational interruption. Original syntax findings
remain typed and unchanged; cancellation adds no diagnostic, code or source range.
No naming, signature completion or expression typing runs in this predicate.

Retry the same unmodified parse with a fresh control. Controlled class
preparation uses the same classifier before naming; interruption there leaves
the semantic store and earlier named units intact. That preparation consumes
its parse on every outcome, so retrying the consuming preparation API requires
reparsing/rebinding. Naming's transaction and subsequent post-commit projection
retain [their separate contracts](source-preparation-cancellation.md).

## Ownership and bounds

The classifier checks the original sorted diagnostic multiset and parser-owned
call-recovery provenance. It indexes diagnostic-to-application and unfinished
application membership once, then visits each eligible method body once for all
requested targets. It retains written method/application order, original
diagnostic order and ambiguity rejection when two method bodies own one target.
Diagnostic positions never invent ownership: a parser finding can point at the
next declaration while belonging to an earlier unfinished application.

The previous DFS order, supported expression shapes, source-position checks and
limits (64 levels, 4096 visited nodes and pending entries per body) remain in
effect. Targets reached before a later malformed node or exhausted traversal
retain their evidence, matching the prior independent per-target searches.
There is no new Scala syntax or semantic acceptance in this change.

Cooperative checks cover entry and final classification, the diagnostic/list/
template/method passes, body nodes and pending child edges. Interruption discards
all temporary ownership tables and admission records. Final cancellation wins
even when classification has already found an ineligible source. Sorting,
allocation and individual diagnostic equality helpers complete between checks;
checkpoint counts and cancellation latency are not stable guarantees.

## Verification

Focused tests cover multiple recovered methods, exact tree/diagnostic ordering,
CRLF/non-BMP text, unattributed findings, damaged headers, shared-body ambiguity,
cycles, foreign/missing source positions, depth/work limits and targets found
before traversal stops. Representative controlled queries and internal admission
records are interrupted at every observed checkpoint and retried on the same
parse, preserving all syntax and diagnostics.

Both external clients now use [staged recovered naming](staged-recovered-naming.md)
and controlled projection. The compiler fixture still has one `dotty` dependency,
preserves an earlier file on interruption, and executes `40` and `7` on JDK 21
in both source orders after retry. The LSP worker interrupts admission, final
naming and recovered projection, then publishes only a complete newer revision.
Its current naming outcome also routes rejected syntax to the legacy provisional
path, eliminating the earlier preliminary query followed by a second classifier.
The classifier optimization below remains revision-specific measurement evidence;
no cross-revision admission cache is introduced.

```sh
cargo test -p dotty-rs --lib call_recovery --locked
cargo test -p dotty-rs --lib class_preparation --locked
cargo test --manifest-path tests/fixtures/compiler-client/Cargo.toml \
  --test recovery_control_api --test recovered_source_api --locked
DOTTY_CLASSFILE_REQUIRE_JDK=1 cargo test \
  --manifest-path tests/fixtures/compiler-client/Cargo.toml \
  --test multi_file controlled_compilation_retries --locked
cargo test --manifest-path tests/fixtures/lsp-client/Cargo.toml \
  worker_discards_recovered_revisions --locked
```

## Reproducible recovery-only measurement

The public-only ignored fixture constructs 64 bound files before timing, with
1, 16 or 64 unfinished methods plus one valid sibling per file. Each unfinished
method contributes three original parser findings. Each sample checks that all
64 files remain eligible. Only `supports_call_recovery` calls and their result
aggregation are timed: source generation, parsing/binding, validation of samples,
teardown, naming, typing, publication and JVM generation are outside the interval.
Cancellation-enabled query overhead is not measured by this experiment.

`tools/measure-call-recovery.py` builds an archived unchanged baseline and the
current binary before timing, copies their executables, and runs three rounds of
baseline-before/current/baseline-after, nine samples per workload and phase.
Each binary warms the classifier before recording samples. The script checks
workload/sample completeness and emits raw CSV plus revision, compiler, source
digest and executable-hash metadata. The checked-in observations used a baseline
binary built from the recorded revision before editing production code; its
hash is in the metadata. The default reproduction builds that revision afresh.

Measured with Rust 1.98.1, release profile, incremental compilation off, AMD
Ryzen 9 7940HS and CPU 0 affinity for timing only. Baseline:
`34c081c2018974554a44648e9e0c39df52a9d8f8`; measured library source:
`e10d4448853fcc8bc4137a29a20cb33b34f9c698`. Subsequent changes add documentation
and measurement tooling. There are 243 observations, 27 per table cell.

Median milliseconds for the whole 64-file classification pass:

| Unfinished methods per file | Baseline before | Current | Baseline after |
| ---: | ---: | ---: | ---: |
| 1 | 0.0587 | 0.0708 | 0.0575 |
| 16 | 13.235 | 1.469 | 12.685 |
| 64 | 205.912 | 5.795 | 201.245 |

The larger fixtures improve by roughly 9× and 35×. For one unfinished method
per file, the added indexes cost about 13 µs across all 64 files (roughly 22%).
This is phase-specific evidence, not an end-to-end compiler or editor latency
claim. Raw observations and the complete metadata are in
[the CSV](call-recovery-cancellation-samples.csv) and
[JSON receipt](call-recovery-cancellation-samples.json).

Reproduce from the repository root with the pinned toolchain:

```sh
python3 tools/measure-call-recovery.py --cpu 0 \
  --output /tmp/call-recovery-samples.csv
```

The default baseline is the recorded pre-change revision. `--baseline-exe` can
reuse a caller-built binary from that revision; the caller owns its provenance,
and the script records its hash. Omit `--cpu` when CPU 0 is unavailable. The
archived checkout receives only the ordinary public-API benchmark harness;
production baseline code and frozen compatibility expectations are unchanged.
