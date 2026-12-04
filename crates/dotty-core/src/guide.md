## Create and retain one semantic session

Bootstrap builtins once, then keep the store, definitions, package registry,
and phase arenas together. A numeric ID only identifies a slot in its owning
arena; an ID from another session can have the same slot and cannot generally
be detected as foreign. Rollback invalidates identities allocated after the
checkpoint, even if a later allocation reuses their numbers.

```rust
use dotty_core::{Definitions, Name, Namespace, Packages, SemanticStore, Type};

let mut store = SemanticStore::new();
let definitions = Definitions::bootstrap(&mut store);
let packages = Packages::new();
let spelling = store.names.intern("Answer");
let term = Name::new(spelling, Namespace::Term);
let ty = Name::new(spelling, Namespace::Type);
assert_ne!(term, ty);
assert_eq!(store.names.resolve(term.text()), "Answer");
assert!(matches!(store.types.get(definitions.int), Type::TypeRef { .. }));
assert!(packages.is_empty());
```

[`SemanticStore::checkpoint`] and [`SemanticStore::rollback_to`] undo new
semantic allocations, default-getter relations, source constructor registrations
and source class parameter records. They
do not generally restore arbitrary edits to pre-existing symbols and scopes.
A transaction that changes existing entries needs its own journal; naming and
typing maintain such phase-specific state. Syntax arenas and [`Packages`]
also have their own rollback mechanisms.

## Convert byte positions for an editor

Source spans use UTF-8 byte offsets. Editor columns can count UTF-8 bytes or
UTF-16 code units; they are not Unicode scalar or display-width columns.

```rust
use dotty_core::source::{DocumentText, PositionEncoding};

let text = DocumentText::new("ż😀\r\nx".into())?;
assert_eq!(text.position(6, PositionEncoding::Utf16), Some((0, 3)));
assert_eq!(text.offset(0, 3, PositionEncoding::Utf16), Some(6));
assert_eq!(text.position(7, PositionEncoding::Utf16), None); // inside CRLF
assert_eq!(text.offset(0, 2, PositionEncoding::Utf16), None); // inside emoji
# Ok::<(), Box<dyn std::error::Error>>(())
```

Unchecked arena getters can panic on invalid indexes. Checked queries such as
[`TypeArena::try_get`] reject absent or unfilled slots, but still cannot
establish the provenance of a same-slot foreign ID. Symbol ownership, scope
membership, type binders, and original source-to-typed bindings remain
separate contracts. Allocation and syntactic construction do not perform
Scala semantic checking.

[`SourceTypedIndex`] also retains [`MethodInstantiation`] evidence for completed
method type applications. The exact typed callee selects the original `Poly`
binder, ordered arguments, substitution result and [`TypeArgumentOrigin`]. The
reference below a written or generated `TypeApply` keeps its own identity.
Recording this metadata performs no inference or tree rewriting. Session owners
must supply canonical IDs and restore the index with their typing transaction
on failure; merging indices preserves metadata from successful operations.

[`ast::SourceApplicationChain`] captures at most 64 consecutive source value
applications by tree identity, including empty lists. Nested operand calls and
calls in a selected receiver remain outside that spine. The view borrows no
arena but its IDs require the original parse. It does not establish that each
application is a method clause; semantic callers validate that distinction.


`SourceSemanticIndex` can withhold a canonical declaration's body before
completion using `mark_body_unavailable`. This is target-independent
availability metadata, separate from parser diagnostics. Derived identities
cannot acquire this marker. Preserve it for the original source revision and
build a new index after an edit; marking never revokes an already cached type.

Naming publishes declaration-ordered [`ClassTypeParameter`] records through
[`SemanticStore::record_source_class_type_parameters`]. Their symbols and
variance remain available to other source units without borrowing the original
AST. An empty registered list differs from unavailable metadata. Registration
validates endpoints and never completes bounds; callers must preserve the
original source order and single-session identity.

[`SourceTypedIndex::member_type`] retains a [`MemberReferenceType`] keyed by
an exact typed term-reference type. It separates the canonical declaration
signature from the type adapted to that receiver, before a method's own type
arguments are applied. Consumers authenticate the source-to-typed reference
and its target before using this evidence; a symbol alone cannot distinguish
`Box[Int]` and `Box[Boolean]` uses.

Naming also registers [`SourcePrimaryConstructor`] through
[`SemanticStore::record_source_primary_constructor`]. Its constructor-owned
parameters correspond by ordinal to the separately registered class-owned
parameters. Consumers in another source unit can use this canonical relationship
without inspecting the provider's AST. Registration validates owners, kinds,
origins and counts, is idempotent for identical data, and rolls back with the
store. It does not complete signatures or establish callable/argument support.

Owned type views use `SourceType` and `SourceLiteral`. They copy supported
semantic structure and names read-only from one store, keeping original IDs
while allowing the copied data to outlive the session. `SourceType::capture`
returns a typed error for unavailable, cyclic, unsupported or over-budget data;
it performs no resolution, widening or type inference. Both source query
indexes and typer diagnostic evidence can reuse this foundational projection.
The root `dotty` facade re-exports these same types.

## Cooperative analysis control

[`AnalysisControl`] is a target-independent, nonblocking cancellation policy.
Share a [`CancellationToken`] through `Arc` and create a fresh token for each
analysis or retry. Cancellation is monotonic and does not synchronize unrelated
data. [`AnalysisCancelled`] denotes interruption; [`AnalysisError`] keeps it
separate from an operation's original typed error. Consumers define checkpoint,
rollback and partial-result contracts. The core contract owns no project,
document revision, thread pool, source diagnostic or IO policy.
