# Cooperative indexing of named sources

`SourceDeclarationIndex::from_classes_controlled` and
`NamedClassSources::new_controlled` extend the shared `AnalysisControl` signal
through indexing of already named class views. Both borrow their inputs and
store read-only, own only the new lookup tables, and return no partial index.
This adds no source acceptance, driver, scheduler or production LSP server.

## Results, identity and retry

| Entry | Normal result | Validation failure | Interruption |
| --- | --- | --- | --- |
| `SourceDeclarationIndex::from_classes_controlled` | Same declaration lookup as `from_classes` | `AnalysisError::Failed(SourceDeclarationIndexError)` | `AnalysisError::Cancelled` |
| `NamedClassSources::new_controlled` | Same files, declarations and class lookups as `new` | `AnalysisError::Failed(NamedClassSourcesError)` | `AnalysisError::Cancelled` |

No new source error variant or string conversion is introduced. Invalid symbol
bindings, repeated declarations and duplicate source IDs retain their original
typed identities. Duplicate source detection still precedes declaration
validation, including for empty files. Within declaration validation, class,
constructor, constructor-field and body-member order matches the ordinary path.
Collections retain input file order independently of numeric source IDs.

Cancellation drops only newly built tables. Files, canonical ASTs, semantic
indexes, the store, packages and previous lookup views are unchanged. Retry
with the same inputs, a new iterator and fresh control; no parsing, binding or
naming is repeated. Earlier naming/preparation commits are not rolled back.
All IDs and views must still belong to one naming session. An index does not
authenticate foreign same-slot IDs or become valid for another source revision.
The caller continues to own version checks and publication.

Checks run before entering the caller's iterator, before reading files/classes,
between declaration entries, while building file/class lookups, and before
returning success or validation failure. Final cancellation takes precedence
over a validation error. Precancelled operations do not invoke `into_iter`.
Individual iterator callbacks, allocations and lookups finish between checks;
the caller's iterator can be partially consumed, and its side effects cannot
be undone. Neither poll counts nor cancellation latency are stable guarantees.
The builders leave navigation lazy and do not load a classpath or run typing.

These are separate read-only operations after
[source preparation](source-preparation-cancellation.md) and before
[signature/body analysis](cooperative-analysis-cancellation.md). Existing
consuming per-file preparation keeps its documented helper boundary;
[staged class projection](source-projection-cancellation.md) can be interrupted
while retaining the named unit for retry. Recovered-call
classification now has [controlled read-only admission](call-recovery-cancellation.md).
These operations do not make an entire compiler session atomic. The later
[controlled navigation builder](source-navigation-cancellation.md) prepares lazy
per-file caches when a query index needs them; these collection builders still
leave navigation untouched.

## Client integration and verification

- Unit tests interrupt every observed representative declaration/collection
  checkpoint, including empty input and final publication. They preserve all
  symbols/scopes, source views, package marks and previous index queries, then
  retry on the same inputs.
- Tests preserve exact invalid-owner/kind and duplicate errors, the precedence
  of duplicate empty files over bad declarations, and final cancellation after
  an ordinary rejection has already been found. Entry cancellation never enters
  the caller's input iterator.
- The standalone compiler client still depends only on `dotty`. It distinguishes
  two constructor fields named `seed` by canonical owner/file, tests both file
  orders, keeps the old collection and retries without naming. Its full pipeline
  compares exact class bytes and executes `40` and `7` on JDK 21 after interruption
  during collection construction and at its final check.
- The LSP fixture shares its revision token through the new collection builder.
  A deterministic worker test derives budgets from a 64-method file, interrupts
  declaration indexing and final collection publication after naming commits,
  and publishes only the fifth, current revision. Typed validation findings and
  operational interruption remain separate. Existing protocol tests cover
  source ordering, UTF-8/UTF-16, CRLF/non-BMP text and edited diagnostics/navigation.
- Legacy provisional-call preparation uses controlled collection builders too;
  rejected contexts still produce no candidates, while interruption escapes as
  an operational error. Existing checkpoint tests cover the consuming path.

Focused checks:

```sh
cargo test -p dotty-rs --lib source_declaration_index::cancellation_tests --locked
cargo test -p dotty-rs --lib named_class_sources::tests::cancellation --locked
cargo test -p dotty-rs --lib analysis_control::tests::source_indexes --locked
cargo test --manifest-path tests/fixtures/compiler-client/Cargo.toml \
  --test source_index_control_api --locked
DOTTY_CLASSFILE_REQUIRE_JDK=1 cargo test \
  --manifest-path tests/fixtures/compiler-client/Cargo.toml \
  --test multi_file controlled_compilation_retries --locked
cargo test --manifest-path tests/fixtures/lsp-client/Cargo.toml \
  worker_discards_revisions_interrupted --locked
```

The crate guide includes a self-contained runnable example of both builders,
typed rejection, old-index retention and retry. The ordinary and controlled
builders share validation; no compatibility baselines are regenerated.
