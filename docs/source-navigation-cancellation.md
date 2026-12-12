# Cooperative source navigation preparation

`NamedClassSource::navigation_controlled` closes the lazy-navigation helper
boundary inside controlled checked/provisional index construction. It returns
`Result<&SourceFileCalls, AnalysisError<DeclarationError>>`. An original
structural rejection remains `Failed(DeclarationError)`; interruption is
`Cancelled(AnalysisCancelled)` and never becomes a source diagnostic or an empty
candidate success. No Scala acceptance, typing rule or backend lowering changes.

## Cache, identity and retry

A cold call prepares navigation locally, checking at entry, between classes and
body members (including fields), and before returning a result or publishing it.
A warm call checks before returning the cached success or failure. Complete
successes and structural failures are cached, sharing the original parsed tokens
and AST. An interrupted attempt publishes nothing; an unchanged source can retry
with a fresh control without parsing, binding or naming again. Semantic stores,
arenas, source bindings and previous owned query results are not mutated.

The cache belongs to one named source revision. It cannot authenticate foreign
same-slot arena IDs, survive edits as a current view, or transfer to a different
session. Callers must still guard document versions when publishing results.

Ordinary and controlled readers prepare outside the cache initializer. Concurrent
cold readers can duplicate preparation; the first complete result is published
and all successful readers borrow that same result. Cancellation never erases a
result another reader published. Cache publication and individual lookups or
allocations finish between checks; neither poll counts nor cancellation latency
are stable promises. Control callbacks must remain cheap and nonblocking under
the shared `AnalysisControl` contract.

`SourceFileCalls::new_controlled` supports callers assembling their own same-session
navigation metadata. It shares validation with `new`, retains input class/member
order and exact symbol/name/declaration ranges, and consumes its owned
`SourceCallNames` on every outcome. Prefer the named-source API when a retry must
reuse parsed metadata.

## Checked and provisional indexes

`ResolvedMemberIndex::build_controlled` and `build_with_headers_controlled` now
control each file's cold navigation traversal. Cancellation drops the unfinished
owned index; already complete per-file navigation caches may remain for a retry.
A genuine invalid binding still contributes the same typed declaration diagnostic
and does not prevent navigation in other valid files.

`IncompleteCallIndex::build_controlled` and `from_named_sources_controlled` control
navigation when a candidate's source provider is actually requested. Unused
providers keep their caches lazy. A private cancellation latch transports the
operational signal through optional candidate helpers, so omission of unsupported
candidates cannot swallow interruption. The disposable semantic session remains
consumed on all outcomes; retry that consuming API in a fresh session. Earlier
checked indexes stay readable. This is not whole-session rollback.

[Staged class projection after committed naming](source-projection-cancellation.md)
now has its own controlled boundary and ownership recovery. The consuming source
preparation convenience methods, individual parameter/type projection and sorting
helpers, backend emission and external callbacks retain their own boundaries. This increment does not add a compiler driver, scheduling policy or
production LSP server.

## Regression evidence

- Construction tests interrupt every observed representative checkpoint, including
  empty input, validation failure and final return, preserving exact targets.
- Cache tests cover cold cancellation and same-source retry, warm successes and
  failures, concurrent ordinary/controlled readers, and a cancelled reader while
  another reader publishes a complete result.
- Checked-index tests interrupt cold navigation before an invalid binding can
  become a diagnostic. Provisional tests retain candidate order and selection in
  both source orders and verify that unused providers stay lazy.
- The compiler fixture uses its single `dotty` dependency to cancel and retry
  navigation, preserve overload tokens and separate edited revisions. Existing
  controlled compilation tests compare artifacts and execute `40` and `7` on
  JDK 21 in both source orders.
- The LSP worker test interrupts every observed checkpoint of a two-file checked
  analysis, each with cold caches. Only the complete edited revision is published,
  with the new formal name and the original source target in the other document.
  Existing protocol tests retain UTF-8/UTF-16, CRLF and non-BMP edit coverage.

Focused reproduction:

```sh
cargo test -p dotty-rs --lib source_file_calls::tests --locked
cargo test -p dotty-rs --lib navigation_control --locked
cargo test -p dotty-rs --lib analysis_control --locked
cargo test --manifest-path tests/fixtures/compiler-client/Cargo.toml \
  --test source_index_control_api --locked
cargo test --manifest-path tests/fixtures/lsp-client/Cargo.toml \
  every_analysis_checkpoint --locked
DOTTY_CLASSFILE_REQUIRE_JDK=1 cargo test \
  --manifest-path tests/fixtures/compiler-client/Cargo.toml \
  --test multi_file controlled_compilation_retries --locked
```

The crate guide contains a self-contained runnable cancellation/retry example.
Full verification follows the repository's Rust, documentation, standalone-client
and mandatory JDK 21 gates. No compatibility baselines are regenerated and no
performance claim is inferred from checkpoint tests.
