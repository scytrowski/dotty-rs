# Exhaustive Boolean matches in primitive call arguments

This document records the original unguarded-literal increment and its evidence.
The [guarded/wildcard follow-up](jvm-guarded-match-call-arguments.md) extends the
current argument subset while preserving these original guarantees.

Base main: `64b585056a`. Reference Scala 3.9.0 revision
`777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

Research found 300 source programs accepted by direct JVM emission and rejected
by paired JVM/TASTy validation. Their 25 standalone match controls pass both paths.
The experiment varies five result categories, both case orders, ascriptions,
nested bodies/selectors, both receiver forms and six argument layouts.

## Contract and increments

1. Reproduce the missing MATCH operand under a sibling-call APPLY.
2. Admit exactly two unguarded Boolean literal cases, covering true and false
   in either order. Reuse semantic match validation, TASTy projection and JVM
   lowering. Audit the selector's temporary slot, branch destinations, result
   stack peak and exact method local bound.
3. Cover composition, case identity/order, malformed bindings/types, limits,
   determinism and independently corrupted bytecode and stack-map frames.
4. Execute actual Rust artifacts with independent Java and pinned Scala clients,
   and repeat after isolated Scala `-from-tasty` reconstruction.
5. Update supported-subset documentation and run repository/JDK/strict CI gates.

Selectors and bodies compose with existing bounded primitive arguments, including
nested matches. Results are Int, Boolean, Long, Float or Double. Match selectors
run once; only the selected body runs. Temporary slots are released after a match,
reused by sequential arguments and distinct while enclosing match bodies run.
TASTy retains original ordered MATCH/CASEDEF/literal nodes, without a synthetic
wildcard. Existing one/two-argument, receiver, caller-formal and result restrictions
remain in force, including Unit call results with primitive operands.

The original increment excluded guards, binders, alternatives, wildcard/default cases, non-Boolean selectors,
partial or repeated coverage, source locals/general blocks, returns and nested calls in
arguments. General match support is unchanged.
Canonical session identity, source/typed bindings and source spans remain mandatory;
validation is read-only and failure publishes no artifacts.

The reference semantics and compiler are pinned to the repository's
[Scala pattern-matching specification](https://github.com/scala/scala3/blob/777528f19a58e794c9954a42f433373472ec57f8/docs/_spec/08-pattern-matching.md).
Acceptance is semantic/runtime interoperability, not byte-for-byte equivalence
with Scala's different lowering of exhaustive matches.

## Acceptance evidence

Seven regression tests run in the existing expression target. They cover 300
compositions across all five primitive categories, both receivers and six layouts;
60 distinct result/receiver combinations including Unit; original ordered literal
patterns under APPLY/MATCH; fresh-session determinism and renamed/reordered
classes; omitted bindings, stale categories, changed pattern constants, guards,
case type/order, repeated/cyclic nodes and zero depth/item limits. Validation
failures leave the shared store unchanged. Another test checks exact descriptors,
selector stores/loads, stack/local bounds and frame counts in 120 layouts, then
rejects 5,601 independent instruction/operand/bound/frame corruptions.

The fixture preserves the existing conditional-call API and reuses its independent
Java/Scala clients instead of copying them. Its 149 matches include both orders,
nested selectors and bodies, masks/arithmetic/comparisons/ascriptions/short-circuit
conditions, sequential argument slot reuse, wide values/formals, Unit call results,
field/formal shadowing, mutable state, selected/skipped exceptions and null-receiver
precedence. Explicit Boolean ascriptions widen literal selectors: the frontend
continues to reject impossible opposite patterns on a bare singleton selector.
The compiler and consumers are pinned by provenance hashes. Separate compilation
of the source with pinned Scala confirms both clients' expected 73,212 checks.

Actual Rust class/TASTy pairs pass both clients before and after isolated Scala
`-from-tasty` rebuilding: 292,848 checks with `-Xverify:all`, and original artifact
hashes unchanged. The receipt identifies `boolean_match_arguments`. This is a
semantic/runtime guarantee, not a byte-for-byte TASTy or classfile round trip.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions boolean_match_call_arguments --locked -- --nocapture --test-threads=1
```

Use the pinned checkout/JDK/offline dependencies documented by the pickler oracle.
The existing expression target is already mandatory in the JDK job and strict
shard 3. Preserve the 38-target inventory, all four shard assignments, historical
baseline and unrelated target estimates; update only the expression target's
measured time and derived totals after its complete serial strict run.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,065 workspace tests (57 existing ignored), 66 all-feature doctests, the
standalone compiler client, formatting, frontend dependency boundaries, Clippy
and rustdoc with warnings denied, workflow/strict-inventory/timing checks and
`git diff --check`. The mandatory JDK gate executes 1,111 tests across six targets
with no ignored tests; external checks are required by the environment flag.

The full strict expression target passed 239 tests in 484.30 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.
