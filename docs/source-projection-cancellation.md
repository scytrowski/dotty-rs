# Cooperative projection of named classes

Class projection now has an explicit control boundary after naming commits.
Compiler and LSP clients can stop reading a large named file, retain that exact
`NamedSource` and retry projection without parsing, binding or naming again.
The AST, semantic index and store keep their original identities and contents.

## Results and ownership

| Entry | Completed result | Source/structural rejection | Interruption |
| --- | --- | --- | --- |
| `source_declarations::source_classes_controlled` | Source-ordered strict class views | `AnalysisError::Failed(DeclarationError)` | `AnalysisError::Cancelled`; borrowed inputs remain available |
| `NamedSource::into_classes_controlled` | Strict `NamedClassSource` | `ClassProjectionError<AnalysisError<DeclarationError>>` retaining the named unit | The same envelope with `error: AnalysisError::Cancelled`, retaining the unit |
| `NamedSource::project_classes_controlled` | Supported complete classes and ordered omission reports | Invalid bindings reject the complete projection, retaining the unit | No partial classes/reports; original named unit returned |
| `ClassPreparation::from_named_controlled` | `ClassPreparation`, including typed findings | Omitted siblings produce `Prepared`; fatal projection produces `Rejected` | `ClassProjectionError<AnalysisCancelled>` retaining the named unit |

`ClassProjectionError<E = DeclarationError>` reuses the existing ownership
envelope. The default type and ordinary projection signatures retain their
original declaration error. Controlled methods add operational interruption in
the payload, without inventing a declaration error, location or message.
Display and error chaining forward the typed payload when callers request them.

All inputs must belong to one naming session. Successful naming has already
committed symbols, scopes, package entries and metadata; projection reads them
without mutation. Retrying means moving `*failure.named` into the projection
again with the same unchanged store and a fresh control. Renaming that file in
the existing session would repeat an already committed phase. Session-local IDs
do not authenticate foreign same-slot inputs or transfer across edited sources.

## Checkpoints and ordering

The shared reader checks before reading nodes, constructor clauses (including
empty clauses), parameter declarations, parents and body members. The final
check runs before returning either success or validation failure, so an observed
interruption takes precedence over a rejection. Ordinary and controlled entry
points share validation. The ordinary reader uses an infallible no-op policy;
the internal control carrier never escapes as a source error.

A class with an unsupported body statement is omitted completely by tolerant
projection; supported siblings and reports retain source order. Encountering
an invalid binding rejects the entire projection even after earlier supported
classes or omissions. Cancellation drops these local partial collections.
Naming diagnostics remain in the returned original named unit for a retry.

Read-only projections can run concurrently over the same immutable session and
named syntax, with separate controls and output vectors. This does not make
semantic-store mutation concurrent. Individual allocation, copying, lookup and
diagnostic-assembly helpers finish between checks. Check counts and interruption
latency are not stable guarantees. Publication still needs a revision check.

## Preparation boundaries and clients

The existing consuming `ParsedSource::prepare_classes_controlled` and
`prepare_classes_recovering_calls_controlled` retain their naming-transaction
contract: naming interruption rolls back that transaction, while their later
projection/recovery-record construction finishes without another check. For
post-commit projection control, use `name_controlled` followed by
`ClassPreparation::from_named_controlled`, or a controlled `NamedSource`
projection. Whole-session rollback is not implied by either workflow.

The standalone compiler fixture uses controlled strict projection, interrupts
it after naming and retries the returned unit. It compares generated class
bytes with an uninterrupted compilation and executes `40` and `7` on JDK 21
in both source orders. Its separate public-API test keeps AST identity, class
ownership/order and the exact typed omission range using only `dotty`.

The LSP fixture uses staged controlled naming/preparation for clean and
[admitted recovered sources](staged-recovered-naming.md). Its
worker budgets distinguish binding, final naming, post-commit projection and
source indexing, publishing only a complete newer revision. Existing protocol
tests retain diagnostics/navigation through edits, both URI orders, UTF-8/UTF-16,
CRLF and non-BMP text. Staged recovered projection retains original typed syntax
findings and selects recovery records cooperatively. The older recovered-call
convenience preparation keeps its existing boundary. The legacy disposable `IncompleteCallIndex` route separately
uses controlled class projection after recovered naming; interrupted disposable
sessions are dropped and retried fresh under that builder's existing contract.

## Verification

Focused tests interrupt every observed representative checkpoint and compare
same-session retries with ordinary results. They cover empty input, constructor
parameters, fields/methods, inheritance, unsupported siblings, exact invalid
bindings and error precedence, ownership recovery and concurrent readers.

```sh
cargo test -p dotty-rs --lib source_declarations --locked
cargo test -p dotty-rs --lib named_source::tests --locked
cargo test -p dotty-rs --lib class_preparation --locked
cargo test -p dotty-rs --lib analysis_control --locked
cargo test --manifest-path tests/fixtures/compiler-client/Cargo.toml \
  --test source_preparation_control_api --locked
DOTTY_CLASSFILE_REQUIRE_JDK=1 cargo test \
  --manifest-path tests/fixtures/compiler-client/Cargo.toml \
  --test multi_file controlled_compilation_retries --locked
cargo test --manifest-path tests/fixtures/lsp-client/Cargo.toml \
  worker_discards_revisions_interrupted --locked
```

The crate guide includes a self-contained executable retry example. Full checks
follow the workspace, documentation, standalone-client and mandatory JDK 21
gates. This operation neither changes Scala acceptance nor regenerates baselines.
