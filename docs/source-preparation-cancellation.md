# Cooperative binding and naming

This extends the shared `AnalysisControl` through the remaining session-bound
steps between [detached parsing](source-parsing-cancellation.md) and
[signature/body analysis](cooperative-analysis-cancellation.md). It adds no
compiler/session driver or production LSP server and changes no Scala grammar or
accepted semantic subset. Stores remain exclusively mutated by their owner.

## Public contracts

| Entry | Normal result | Interruption and retry |
| --- | --- | --- |
| `DetachedParse::into_session_controlled` | Ordinary `ParseResult`, with all names remapped | Drops the partial tree/reports. Already interned spellings remain; old IDs remain valid. Reparse to retry with a fresh control. |
| `DetachedSource::bind_controlled` | Original typed lexer/parser findings in stable byte order | Same retained-name policy. No partial parse or findings escape, including interruption after diagnostic sorting. |
| `name_compilation_unit_with_diagnostics_controlled` | `NamingOutcome`, or `AnalysisError::Failed(NamerError)` | `AnalysisError::Cancelled` rolls back this unit's naming transaction and returns no index or source report. Original AST can be retried in the same session. |
| `ParsedSource::name_controlled` | `NamedSource`, or `AnalysisError::Failed(NameSourceError)` | Same naming rollback, consumes the parse on every outcome; reparse/rebind to retry. |
| `prepare_classes_controlled` / `prepare_classes_recovering_calls_controlled` | Original typed `ClassPreparation` and diagnostics | Recovered-call classification can stop before naming, without changing the store. Cancellation during naming rolls back that transaction. Successful naming commits before projection/recovery-record construction; those helpers complete without another check. |

Binding does not roll back interned names. This matches the existing semantic
store rollback policy and avoids invalidating older IDs or copying the session
interner. Retrying the same input without interleaved binding produces the same
final IDs as uninterrupted binding; changed/interleaved input may retain unused
names. Bind completed files in deterministic input order. IDs have meaning only
within their original AST, interner, store and package registry.

Naming restores allocations, package registrations, insertions into existing
scopes, constructor/type-parameter/default-getter metadata and reciprocal
companion links, including interruption at the last commit checkpoint. Earlier
units and their indexes remain valid. The internal `NamerError::AnalysisCancelled`
carrier is classified before source rejection/structural errors are returned;
ordinary naming never generates it. Cancellation is not a language diagnostic.

The naming commit is intentionally distinct from class projection. Projecting an
unsupported declaration can return typed findings while keeping committed naming
state. Cancellation requested after the final naming check may still yield a
completed preparation result. Clients must guard publication by revision, as
they do for the existing controlled analysis phases. For post-commit interruption,
[controlled class projection](source-projection-cancellation.md) now returns the
entire named unit for retry. The consuming preparation methods above retain their
original naming-only cancellation boundary. For bounded unfinished calls,
[staged recovered naming](staged-recovered-naming.md) now carries syntax findings
and unavailable-body provenance into that retryable projection. Whole-session
rollback is separate.

Once named files are projected, [controlled declaration and file indexing](source-indexing-cancellation.md)
can be retried on those borrowed inputs without naming them again. Interruption
of that later read-only step leaves all preceding preparation commits intact.

Checks cover spelling/node/diagnostic binding, naming AST validation, package
traversal, declarations/parameters and the final commit. Allocation, individual
remapping, package-entry, shape/comparison, synthesis, sorting,
rollback and post-commit projection helpers finish between
checks. There is no stable check count, preemption or latency guarantee.

[Recovered-call classification](call-recovery-cancellation.md) now checks through
diagnostic provenance, call-list indexing and bounded method-body traversal. It
borrows its original parse and returns no partial admission data on interruption.

## Regression evidence

- Parser and facade tests interrupt every observed representative binding
  checkpoint, retain old IDs and retry to the exact ordinary AST/reports.
- Namer tests interrupt every observed checkpoint for generic/default-parameter,
  case-class/companion, enum, nested-class and new-package inputs. Checkpoint
  metadata, all symbols/scopes and package marks match the state with an earlier
  named unit; same-session retry succeeds.
- Facade tests cover strict/recovered preparation, original typed syntax/naming
  errors and exact source ranges, structural errors, and the post-commit
  projection boundary. Existing namer source tests remain authoritative for
  supported naming semantics.
- The compiler fixture still has exactly one `dotty` dependency. It consumes
  controlled binding/naming, retries interruption at naming's final check,
  compares generated class bytes against an uninterrupted run and executes
  `40` and `7` on JDK 21 in both file orders.
- The LSP fixture shares its revision token through binding and strict/recovered
  preparation. A deterministic worker test interrupts binding and the final
  naming checkpoint of a 64-method file and publishes only the newer revision.
  Existing stdio tests continue to validate version/encoding/diagnostic and
  navigation behavior. No editor-specific integration is needed for this API.

Run the focused tests with the pinned Rust toolchain:

```sh
cargo test -p dotty-parser binding_interruptions --locked
cargo test -p dotty-namer --locked
cargo test -p dotty-rs --lib class_preparation --locked
cargo test --manifest-path tests/fixtures/compiler-client/Cargo.toml \
  --test source_preparation_control_api --locked
DOTTY_CLASSFILE_REQUIRE_JDK=1 cargo test \
  --manifest-path tests/fixtures/compiler-client/Cargo.toml \
  --test multi_file controlled_compilation_retries --locked
cargo test --manifest-path tests/fixtures/lsp-client/Cargo.toml \
  worker_discards_revisions_interrupted --locked
```
