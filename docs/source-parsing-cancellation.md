# Cooperative source scanning and parsing

This contract extends the shared `AnalysisControl` signal through scanning and
parsing. It does not add a compiler driver or production LSP server, change the
Scala 3.9.0 grammar subset, or make semantic stores concurrently mutable.

## Ownership, errors and retry

| Entry | Completed result | Interrupted state and retry |
| --- | --- | --- |
| `RawLexer::controlled().next()` | One original raw token/trivia item, or EOF/end | The interrupted item is withheld. Earlier items and partial diagnostics may remain. Discard the driver and restart its source with a fresh control. |
| `ContextualScanner::new_controlled` | Ordinary parser-facing tokens and typed lexical issues | Returns no partial scanner/diagnostics. Restart construction. The returned scanner does not retain control. |
| `DetachedParse::parse_controlled` | A tree, syntax metadata, typed parser issues and local names | Drops all those values. Recreate tokens and retry; no session interner was borrowed. |
| `dotty::parse_source_controlled` | The same detached file as `parse_source` | Shares one control through scanner construction and parsing, returning no partial file. Bind completed files in input order only. |

Lexer/facade operations separate `AnalysisError::Cancelled` from `Failed` with
the original `RawLexerError`. Parser interruption is `AnalysisCancelled`.
Recoverable malformed source still completes with the original lexer/parser
ADTs, source IDs, ranges and ordering. An operational interruption has no source
code/range and must not be published as a language error. The documented
`RawLexerError::AnalysisCancelled` carrier is classified at controlled boundaries;
an uncontrolled lexer never produces it.

Controls remain nonblocking, monotonic and shareable through `Arc`. The raw
lexer checks around items and periodically within long lexical runs. Contextual
construction checks physical line prefixes and raw items/layout output. The
parser checks entry, before/after token advancement and final completion. Its
private adapter replaces only the successor of a consumed token, with EOF at
the last real consumed end. This preserves spans cached by grammar productions.
All trees, diagnostics and local names from that unwind are discarded.

Lookahead/feedback, line-index creation, allocation/copying, final sorting and
individual name-remapping helpers run to completion between checks. Binding and
naming now have separate [controlled preparation entries](source-preparation-cancellation.md).
Backend emission and blocking caller/resolver operations retain their existing boundaries.
There is no stable check count, preemption or wall-clock cancellation deadline.
Cancellation does not implement incremental invalidation or cross-session ID
identity. Worker-local parsing can run in parallel; the session owner still
binds names in deterministic input order.

## Verification

Focused lexer tests compare exact items and typed diagnostics, interrupt every
observed representative checkpoint and stop inside long comments, whitespace,
identifiers, operators, numbers, strings and Unicode escape runs. Scanner tests
cover raw scanning, contextual construction and final publication. Parser tests
interrupt clean/recovered declarations, generic constructors/parents, layout,
applications and lambdas, preserving the ordinary bound syntax dump on success.
Precancelled parsing does not touch its token source; a stopped adapter retains
stable progress and performs no further token operations.

The full `library/src` and `compiler/src` at Scala revision
`777528f19a58e794c9954a42f433373472ec57f8` were materialized from Git objects,
so a sparse oracle checkout cannot silently reduce coverage. All **1236 files**
have identical uncontrolled/controlled bound syntax dumps, including AST,
metadata, typed issues and ranges. **3708** direct parser interruptions (entry,
midpoint and final check per file) return cancellation without panics. This is
Rust path equivalence on pinned real source, not a Scala grammar acceptance or
interoperability percentage. No historical compatibility baseline was replaced.

The corpus exposed a missing EOF exit in parenthesized lambda parameter
recovery. The fix preserves the existing first separator issue after a binding
and reports the existing missing-close issue before a binding/after a comma.
Focused regressions check parameter count, exact issue and zero-width EOF range;
controlled lambda tests exercise every observed interruption point.

The external compiler fixture has one dependency, `dotty`. It validates worker
isolation, typed reports, retry, and JVM execution/artifact equality (`40`, `7`)
in both source orders. LSP worker tests interrupt long scans and withhold the
revision; stdio edits through a long unclosed comment and repair check current
diagnostics, signature and exact definition range in both URI orders and
UTF-8/UTF-16 with CRLF and emoji. Completed intermediate revisions may publish
before a later edit is accepted; stale results still face the revision guard.

To repeat the corpus check (requires the pinned Git objects, Git and tar):

```sh
DOTTY_SCALA39_ROOT=/path/to/scala3 cargo test --release --locked \
  --manifest-path tests/fixtures/compiler-client/Cargo.toml \
  --test source_parse_control_evidence controlled_parsing_matches \
  -- --ignored --nocapture
```

`DOTTY_PARSE_CORPUS_TRACE=1` enables per-file/budget tracing for diagnosis.

## Measurement method

The release harness scans/parses 64 generated files and retains detached results.
One workload has sixteen Int methods/file (1024 methods), each with an eager
local and conditional. The other has one such method/file after a 16 KiB block
comment (1 MiB comment text total). Source generation, binding, validation and
teardown are outside the timer. Results must have no syntax issues and the same
AST-node counts. This measures scanning/parsing only, not the complete frontend,
LSP request latency or JVM emission.

The script below builds both binaries before timing. The baseline uses unchanged
production sources from `799d127b3f`; only a temporary harness is added, with its
controlled branch removed and ordinary-only mode enforced. Each of three rounds
samples that baseline before and after the current binary. Each process warms
its modes; current modes alternate for nine pairs. Thus each workload has 54
baseline observations and 27 observations per current mode, 216 raw samples in
[source-parsing-cancellation-samples.csv](source-parsing-cancellation-samples.csv).
No other local builds/tests ran during timing. CPU affinity applies after builds.

```sh
CARGO_INCREMENTAL=0 python3 tools/measure-source-parsing-control.py \
  --baseline 799d127b3f --cpu 0 \
  --output docs/source-parsing-cancellation-samples.csv
```

Run from the repository root with its pinned Rust toolchain. `--cpu` is optional
Linux timing affinity; the measured run used CPU 0 on AMD Ryzen 9 7940HS and Rust
1.98.1. The source production revision is `963026d928`; the harness/runner are in
the documentation/evidence commit. The ordinary raw lexer bypasses controlled
item bookkeeping when no control is installed. There are no CI timing thresholds.


Median times and full observed ranges (ms):

| Workload | Mode | Median | Range |
| --- | --- | ---: | ---: |
| 64 files / 1024 methods | Original main | 4.121 | 4.067–4.263 |
| 64 files / 1024 methods | Current ordinary | 4.254 | 4.175–4.489 |
| 64 files / 1024 methods | Current controlled | 4.672 | 4.615–4.922 |
| 64 files / 1 MiB comments | Original main | 3.947 | 3.928–3.990 |
| 64 files / 1 MiB comments | Current ordinary | 3.965 | 3.942–4.166 |
| 64 files / 1 MiB comments | Current controlled | 4.464 | 4.430–4.619 |

For method-heavy input, current ordinary vs original main was +0.133 ms (3.2%); enabling control vs current ordinary added 0.418 ms (9.8%). For long-comment input, current ordinary vs original main was +0.018 ms (0.4%); enabling control vs current ordinary added 0.499 ms (12.6%). 
These are observations from this protocol and machine, not universal overhead
bounds. In particular, they include process/hash/layout variation and overlapping
ranges. They do not extrapolate to complete compiler throughput or editor
cancellation latency. Preliminary samples used during tuning were replaced by
this final run after the ordinary item/block-comment fast paths were in place.
