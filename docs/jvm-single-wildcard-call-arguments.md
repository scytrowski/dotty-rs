# Single plain wildcard matches in primitive call arguments

Base main: `e399106557c80039b7c7e8e57e3c4f57adc4e940`. Reference Scala 3.9.0
revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

Current support also admits transparent parentheses around supported primitive
patterns; see [the parenthesized pattern contract](jvm-parenthesized-match-patterns.md).
The unparenthesized restriction below records this increment's historical scope.

## Increments and scope

1. Reproduce the gap: the standalone single wildcard match works, while the
   identical sibling-call argument is rejected.
2. Remove only the two case-count restrictions in argument preflight/audit;
   reuse existing canonical pattern validation, lowering and TASTy encoding.
3. Authenticate genuine IDENT/source edges, exact selector evaluation/store,
   instructions/bounds, slot reuse, limits and read-only rejection.
4. Execute JDK and pinned Scala original/from-TASTy clients; document and run the
   complete repository and interoperability gates.

```scala
target.accept((1 / divisor) match { case _ => value })
```

Support one unguarded, unparenthesized plain wildcard for Int, Boolean, Long,
Float and Double selectors. The pattern carries the selector's exact canonical
primitive type. Preserve its genuine source/typed binding and original IDENT in
TASTy, without inventing a TYPED wrapper, type tree, binder or declaration.

Evaluate/store the selector exactly once before the body, even if its value is
unused. A dividing selector must still throw before invoking a null receiver.
Preserve receiver and earlier-argument evaluation order and callee state/counts.
The match adds no pattern comparison, selector reload, type test, cast, boxing or
conversion. It adds no match branches or frames of its own; child selectors/bodies
retain their own control flow and frames. Use the actual stack peak, primitive
width, nested temporary high-water mark and sibling-slot reuse. Existing primitive
result categories, Unit callees and bounded nested/ascribed/conditional/arithmetic
argument composition retain their rules.

Validation is read-only and failures publish no partial artifacts. Existing depth,
node and output budgets remain mandatory. Binders, unconditional wildcard prefixes,
guarded sole/final cases (including constant-true guards), parenthesized plain
patterns, wildcard/typed/binder alternatives, reference selectors and unsupported
general argument blocks/locals/calls remain excluded.

## Focused evidence

Six expression tests cover original IDENT/single-case shape across all five
selectors; 1,200 composition/result/receiver/layout forms; 25 Unit callees;
ascribed/computed selectors; nested selector/body matches; and deterministic
output. For all 1,200 forms, complete code, bounds and child frames equal the
existing same-family typed control. Six historical negative table entries move
verbatim to positive coverage: three identical plain cases and their existing
ascription, If and bitwise compositions.

Shared independent expectations cover 50 layouts with exact descriptors, complete
instruction sequences, selector stores, primitive return instructions, physical
slots, stack/local bounds and absence of pattern tests or branch frames for the
simple field-body cases. Typed and plain sources each run against those expectations.
785 independent code/bound corruptions reject read-only. Twenty-five missing source
bindings and forty malformed typed plans reject with specific typed errors; limits
and excluded patterns have focused coverage. A contract-unit test verifies all
five selector families' actual stack peaks and one/two-slot temporary reuse across
two consecutive single-case operands.

The producer derives thirteen methods from the frozen guarded-typed source and
reuses all eight independent Java/Scala clients unchanged. Five sole methods and a
dividing selector use plain wildcards; injected-receiver methods, an Int method and
a Unit callee operand wrap their old matches. The source has exactly thirteen new
`case _ =>` patterns. Original source/client SHA-256 provenance is authenticated.

Actual Rust class/TASTy pairs and classes rebuilt from isolated sidecars pass
35,504 Java/Scala runtime checks with `-Xverify:all`, original hashes unchanged.
The distinct receipt is `single_wildcard_arguments`. Independent pinned Scala
source compilation separately confirms client expectations. Coverage includes
state/counts, both receiver forms/argument positions, primitive/Unit results,
unused wide selectors, nested body control flow, a throwing unused selector before
a null receiver invocation, extrema, signed zeros and non-finite selectors/results.
NaN checks classify values; this adds no payload guarantee or byte equality with
Scala's lowering. Pinned `PatternMatcher.scala:528` directly handles the wildcard,
and `caseDefPlan` keeps an unguarded body; actual runtime controls confirm selector
exception semantics in original and from-TASTy output.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions single_wildcard_call_arguments --locked -- --nocapture --test-threads=1
```

The existing expression target remains mandatory in the JDK job and strict shard 3.
Retain all 38 strict targets, four assignments, historical baseline and unrelated
estimates. Remeasure only the complete serial expression target and derived totals.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,231 workspace tests (57 existing ignored), 77 all-feature doctests, the
standalone compiler client (157 passing across 22 targets, 12 existing ignored),
formatting, frontend boundaries, Clippy/rustdoc with warnings denied, workflow/
strict-inventory/timing checks and git diff --check. The mandatory JDK gate runs
1,162 tests across six targets with no ignored tests and required external checks.

The full strict expression target passed 311 tests in 942.90 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

All 38 strict targets passed across the four unchanged assignments: 570 tests,
no ignored tests. The three focused follow-ups, the expanded 1,692-test JVM
gate (20 targets, no ignored tests) and the aggregate all pass. All twenty-one
producer receipts and original artifact hashes match their recorded expectations.
