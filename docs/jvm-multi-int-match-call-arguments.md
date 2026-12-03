# Multiple Int cases in primitive call arguments

This document records the literal-case increment. The
[Int alternative follow-up](jvm-int-alternative-call-arguments.md) also admits
nested literal alternatives while retaining one guard/body per case.

Base main: `7dc30f14b486295b4fcf40f1295ffcd8a94158a5`. Reference Scala 3.9.0
revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

The existing JVM lowering and standalone semantic pickler support several Int
literal cases. The primitive sibling-call argument preflight and bytecode audit
previously required two cases, leaving the same expression unavailable in a call.

## Increment plan

1. Reproduce the gap with a standalone control and an argument containing repeated
   literals, multiple optional guards and a final wildcard.
2. Extend the existing pickler preflight and bytecode audit for an ordered sequence
   of Int literals followed by one unguarded plain wildcard. Reuse JVM lowering,
   semantic match validation and TASTy MATCH/CASEDEF encoding.
3. Cover primitive categories, both receivers, argument positions, nested selectors/
   guards/bodies, exact branch targets/joins/frames, malformed plans and limits.
4. Execute actual Rust artifacts with Java and pinned Scala, including isolated
   from-TASTy rebuilding; document results and run the complete CI gates.

Evaluate the selector once. Each reached case tests its exact signed Int pattern;
only a matching pattern evaluates its guard. A false guard continues at the next
case, including a repeated literal. A selected body skips all later cases and
joins the result. Support all five existing primitive result categories and Unit
callee results, within existing arity, operand, depth, node and bytecode limits.

Boolean argument matches retain their two-case contract. Other selector families,
alternatives, binders, typed/parenthesized patterns, wildcard prefixes, guarded
final wildcards and general argument blocks/locals/returns/calls remain excluded.
No new AST or semantic model, production dependency, numeric conversion, switch
optimization or public source-compiler surface is introduced.

Both producers borrow one canonical session and exact typed roots. Validation is
read-only, authenticates source/typed bindings and declaration identity, and
publishes no partial artifacts. Compatibility is semantic/runtime rather than
byte equality with Scala's lowering.

## Regression and interoperability evidence

Six focused expression regressions cover 360 category/receiver/layout/composition
forms, five Unit callee forms, repeated guarded literals, signed extrema, nested
selectors/guards/bodies and deterministic class/TASTy bytes. The old three-case
negative is explicitly moved to positive coverage. A 33-case example confirms that
there is no arbitrary new two/three-case ceiling. Existing limits remain mandatory.

In 60 layouts, assertions authenticate descriptors, stack/local bounds, selector
slots, every mismatch/false-guard destination, all result gotos and frame counts.
5,055 independent byte/bound/Integer-pool/frame corruptions are rejected, including
a changed middle-case constant with the same verification category. Four missing
middle-case bindings, seven malformed typed plans and item-budget failures reject
without mutating the session. Unsupported pattern/fallback/selector cases retain
negative coverage; existing Boolean and two-case Int regressions remain intact.

A small fixture covers both receiver forms, wide caller slots, both argument
positions, all five primitive categories, Unit results, repeated literal/guard
fall-through, later distinct literal hits, default selection, signed extrema,
values separated by 65536, floating raw bits, state and null/exception precedence.
Independent Java and Scala clients each execute 4,128 checks. Pinned Scala source
compilation confirms those expectations separately. The actual Rust pairs and
isolated from-TASTy output each pass both clients: 16,512 checks with -Xverify:all,
original hashes unchanged. The producer receipt is `multi_int_match_arguments`.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions multi_int_match_call_arguments --locked -- --nocapture --test-threads=1
```

The existing expression target remains mandatory in the JDK job and strict shard 3.
Retain all 38 strict targets, four assignments, historical baseline and unrelated
estimates. Remeasure only the complete serial expression target and derived totals.

The full strict expression target passed 260 tests in 641.32 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,110 workspace tests (57 existing ignored), 68 all-feature doctests, the
standalone compiler client (143 passing, 12 existing ignored), formatting,
frontend dependency boundaries, Clippy/rustdoc with warnings denied, workflow/
strict-inventory/timing checks and git diff --check. The mandatory JDK gate runs
1,127 tests across six targets with no ignored tests and required external checks.

All 38 strict targets passed across the four unchanged assignments: 519 tests,
no ignored tests. The three focused follow-ups, the expanded 1,606-test JVM
gate (20 targets, no ignored tests) and the aggregate all pass. All thirteen
producer receipts and original artifact hashes match their recorded expectations.
