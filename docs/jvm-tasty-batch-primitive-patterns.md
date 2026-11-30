# Primitive pattern binders in multi-class JVM/TASTy output

Reference: Scala 3.9.0 revision `777528f19a58e794c9954a42f433373472ec57f8`,
TASTy 28.9.0, class-file major 65. Base main: `537711302e1506698e2c77dd0a4eca46aa7565e7`.

## Scope and increments

1. Pin the existing public batch rejection and this bounded contract.
2. Register canonical primitive pattern bindings in both batch producer plans.
3. Cover source/typed identity, case isolation, ordinary locals, control flow,
   mixed-width slots/frames, malformed evidence, limits and deterministic output.
4. Consume real Rust batch artifacts and isolated Scala `-from-tasty` output,
   reusing the existing typed-primitive, Long and floating-selector fixtures.
5. Update public documentation and timing; require full Rust/JDK/Scala gates.

Accept the existing single-class Int/Boolean/Long/Float/Double binder subset:
plain binders, same-family typed binders, explicit binders over typed wildcards
or supported literals, guards with existing exhaustive fallbacks, nested matches
and sibling case scopes. Existing ordinary locals, assignments, same-class calls,
local returns, expected-Unit adaptation and six result families compose within
their current operand restrictions. Selector and reached-guard effects occur once.

The batch coordinator must preserve the original source pattern, typed Bind,
symbol, lexical scope and typed CaseDef from one source-typer session. Implicit
`n: T` and explicit `n @ (_: T)` retain their different canonical source edges;
synthetic pattern children receive no invented source mappings. Bindings must
not be reconstructed from names, source order or arena allocation order.

This adds no frontend semantics, pattern forms, JVM instructions or wire nodes.
The existing `case (n: T)` binding gap, new reference/Any patterns, runtime type
tests/casts/boxing, new constructor operands and partial-match/MatchError lowering
are excluded. Existing reference-local and cross-class call proofs stay bounded.

Research tested 150 supported binder variants: all passed independent JVM and
single-class paired output, and none passed public batch paired output. Canonical
manual plan assembly passed all 150 without lower-level producer changes; 15
no-binder controls passed both paths. All 25 unsupported controls still rejected.
The three combined existing fixtures have 199 methods, 151 BIND and 213 MATCH
nodes. Pinned Java/Scala clients passed 20,800 checks on the experimental Rust
artifacts and isolated from-TASTy output. This is feasibility evidence from
lower-level plans, separate from the required public batch API acceptance.
