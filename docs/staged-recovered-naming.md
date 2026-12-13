# Staged naming of sources with unfinished calls

`ParsedSource::name_recovering_calls_controlled` extends staged naming and class
projection to the existing bounded unfinished-call recovery subset. A compiler
or LSP can retain the named unit, cancel projection or recovery-record selection,
and retry that exact unit without parsing, binding, classifying or naming again.

## Typed outcomes

| Input/outcome | Public data |
| --- | --- |
| Clean input | Normal `NamedSource`, with empty `syntax_diagnostics()` |
| Admitted unfinished calls | `NamedSource` retaining original typed syntax findings and canonical unavailable-body marks |
| Ineligible syntax | `AnalysisError::Failed(RecoveredNameSourceError)` whose `error` is `NameSourceError::Syntax` with the original parse |
| Naming failure | The same envelope with the original `NameSourceError` and any earlier admitted `syntax_diagnostics` |
| Interrupted admission/naming | `AnalysisError::Cancelled(AnalysisCancelled)`, with no published partial unit or diagnostics |

`RecoveredNameSourceError` preserves the existing naming error ADT rather than
adding a cancellation/source-error variant to it. Its syntax vector contains
findings admitted before entering naming. It is empty for clean input and for
admission rejection, where the original reports remain inside the rejected
parse. Recovered-mode naming can retain a structural `NamerError` where clean
naming has a confirmed `NamerDiagnostic`; this API forwards the original result
without reclassifying it or inventing a source location. Rendering stays optional.

Admission uses the existing classifier and bounds: intact ordinary method
headers, original diagnostic/application ownership, 64 levels and 4096 visited
nodes per body. Unrelated lexer/parser findings and damaged headers still reject
admission. Naming is a separate transaction in the original binding session.

## Commit, ownership and availability

Classification and naming observe control. A naming interruption restores its
transaction and preserves earlier units and interned names. The consumed parse
must be reparsed/rebound to retry naming with a fresh control. As in
`name_controlled`, the last naming check precedes commit. Canonical recovery
binding and diagnostic copying then finish without further checks. A later
cancellation can therefore yield a complete named result; it never exposes an
index with only some availability marks installed.

Each admitted canonical method is marked unavailable before `NamedSource` is
returned. Its declared signature remains usable, while inference/checking must
respect the existing unavailable-body contract. Binding uses the exact naming
index's source/tree definition and method symbol kind, rather than spelling or
allocation order. All IDs retain their single-session obligations.

`NamedSource::syntax_diagnostics` exposes the original combined findings in
stable byte order. Projection keeps canonical recovery records only for methods
in included classes, preserving original method/application/diagnostic ordering.
Unsupported classes can still have marks in the original naming index; their
records do not appear in the projected file. Strict and tolerant projections
share this selection, and controlled projections check during selection and
before returning it. Interruption drops the temporary subset and returns the
entire original named unit with all reports, records and availability marks.

`ClassPreparation::from_named_controlled` assembles admitted syntax findings,
naming reports and projection findings in that phase order. Its cancellation
error returns the named unit for same-session retry. The older consuming
`prepare_classes_*` APIs retain their existing naming rollback/helper boundary.
Neither workflow provides whole-session rollback or cross-revision identities.

Recovery binding uses one canonical index lookup per method. Projection indexes
included methods once and filters the original records using symbol/tree pairs;
it does not rescan all methods for each recovered body. Clean/legacy sources
without staged records skip this selection table entirely. Copying one record,
allocating, sorting and report assembly finish between cooperative checks.
These are algorithm/ownership contracts, not latency or benchmark claims.

## Clients and verification

The LSP fixture now uses staged naming for clean and admitted recovered input.
Its naming outcome also selects the legacy provisional route for rejected syntax,
so it no longer runs a preliminary admission query and then classifies again.
Worker tests interrupt admission, final naming, and post-commit projection; only
the complete latest revision is published. A unit test retains parser findings
before the exact typed recovered-mode namer failure. Existing stdio edit/repair,
UTF-8/UTF-16, CRLF/non-BMP and source-order regressions remain active.

The compiler fixture still has one `dotty` dependency. Its diagnostic client
uses the same staged path across provider/consumer/third-file edits. The JVM
regression interrupts after raw class projection, retries the returned unit,
checks second-parameter provisional help and withholds an incomplete class.
Independent classes execute `40` and `7` on JDK 21 in both source orders, before
and after repairing the unfinished call. The repaired class becomes emittable.

Focused reproduction:

```sh
cargo test -p dotty-rs --lib recovered_naming --locked
cargo test -p dotty-rs --lib class_preparation --locked
cargo test -p dotty-rs --lib projection_control --locked
cargo test --manifest-path tests/fixtures/compiler-client/Cargo.toml \
  --test recovered_source_api --locked
DOTTY_CLASSFILE_REQUIRE_JDK=1 cargo test \
  --manifest-path tests/fixtures/compiler-client/Cargo.toml \
  --test multi_file staged_recovery --locked
cargo test --manifest-path tests/fixtures/lsp-client/Cargo.toml --all-targets --locked
```

The public guide contains a self-contained executable recovered-name/projection
retry example. Full verification includes the workspace, strict documentation,
standalone clients and the mandatory JDK 21 gate. No grammar, recovery admission
bounds or compatibility baselines are changed.
