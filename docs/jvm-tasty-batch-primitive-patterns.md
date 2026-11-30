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

## Implemented acceptance

The batch adapter projects the original typer bindings through
`SourceTypedBindings::pattern_value_bindings` and registers matching
`JvmLocalBinding::pattern` entries with the original typed CaseDef. JVM locals
retain their required typed declaration order. The existing JVM, pickler and
shared ABI validators authenticate supported types, declarations and case scopes;
the adapter does not invent semantic evidence or relax those checks.

Twelve focused tests extend the existing mandatory `jvm_tasty_expressions`
target. They cover all five binder families, six result families, ordinary
locals, guarded/nested/sibling cases, source-edge identity for implicit and
explicit patterns, fresh-session determinism, renamed/reordered classes,
read-only forged-plan rejection, limits, and failure before a batch callback.
Exact I/Z/J/F/D descriptors, load/store/return instructions, physical local slots
and full guard/join frame offsets/types are asserted, including Top holes for
case locals not initialized on every incoming path.

The complete producer test combines the three existing pinned fixture sources
under one package without duplicating their source, clients, reference excerpts
or provenance. It checks 199 methods, 213 MATCH, 151 BIND, 127 TYPED (including
six expression ascriptions) and 49 RETURN nodes in the actual batch output.
The existing independent Java clients run 5,200 checks against original Rust
classes under the mandatory JDK 21 verifier gate.

The strict Scala consumer authenticates all three existing fixture provenance
receipts and executes the original batch and isolated Scala `-from-tasty` output.
Its 12 Java/Scala executions perform 20,800 checks, covering selector/guard/body
effects, false guards, Long extrema and equal low 32 bits, signed floating zeros,
subnormals, infinities, NaNs, case isolation and local returns. The rebuild
classpath contains only copied sidecars and the Scala runtime. Original hashes
must remain unchanged. This is semantic/runtime interoperability, not byte
equality with Scala-produced fixtures.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions batch_primitive_patterns --locked -- --nocapture --test-threads=1
```

Use the pinned oracle's `SCALA39_ROOT`, `JAVA_HOME` and `COURSIER_MAVEN_ROOT`,
and put JDK 21 tools on PATH. The existing JDK/strict jobs already require the
target; the 38-target inventory and shard assignment remain unchanged.

All general local checks passed: 8,833 workspace tests (57 existing ignored),
46 all-feature doctests, Clippy/rustdoc with warnings denied, frontend boundaries,
the standalone compiler client and mandatory JDK 21 execution gate. The complete
129-test strict expression target passed serially in 291.77 seconds while other
release checks ran concurrently. The timing manifest records this sample with
unchanged inventory and assignments; it is not a controlled performance comparison.
