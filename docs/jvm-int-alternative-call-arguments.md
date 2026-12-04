# Int literal alternatives in primitive call arguments

This document records the Int-alternative increment. The
[Long-selector follow-up](jvm-long-match-call-arguments.md) extends the same
bounded argument path with 64-bit selectors and two-slot temporaries.

Base main: `07708b1989f519876c9d4260b3c012e15b68b18f`. Reference Scala 3.9.0
revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

Standalone matches already support literal alternatives. Primitive sibling-call
arguments reject the identical expression because their pattern preflight and
bytecode audit only admit individual literals. Extend that existing path for Int
literal alternatives; reuse canonical pattern validation, JVM match lowering and
TASTy ALTERNATIVE/MATCH/CASEDEF encoding.

## Increments

1. Reproduce the gap with a standalone control and an argument containing nested
   alternatives, duplicate literals, optional guards and a final wildcard.
2. Admit bounded Int literal alternatives in non-final cases. Authenticate source/
   typed identity and exact literal bits using existing pattern validation; audit
   every hit/miss edge and the shared guard/body before the existing result join.
3. Cover composition, primitive results, receivers, slots, malformed plans, budgets,
   exact control flow, constant widths, frames and deterministic artifacts.
4. Execute actual Rust pairs using independent Java/pinned Scala clients before
   and after isolated from-TASTy rebuilding; document and run the complete gates.

The selector runs once. Alternative literals are tested in source order. Every
hit enters the same guard/body, and a false guard skips the entire case. A selected
body skips later cases and joins the primitive result. Preserve nested alternative
structure and duplicate literals in TASTy. Parentheses inside alternative patterns
use existing canonical pattern handling; no declaration identity is reconstructed.

The final case remains an unguarded plain wildcard. Boolean argument matches retain
their existing two-case literal contract. Other selector families, binders, typed/
wildcard alternatives, guarded final wildcards and general argument blocks/locals/
returns/calls remain excluded. Existing arity, operand, depth, node and output
limits remain mandatory; validation is read-only and publishes no partial artifacts.

## Regression and interoperability evidence

Seven expression regressions cover 360 category/receiver/layout/composition forms,
five Unit callee forms, a 32-literal alternative, nested and parenthesized groups,
parenthesized leaves within alternatives, duplicate literals, signed extrema,
exact TASTy nested structure/order/guards and deterministic class/TASTy bytes.
Two newly valid old negatives move explicitly to positive coverage. Existing
Boolean and individual-literal match contracts retain their regressions.

In 60 layouts, assertions authenticate descriptors, selector stores/loads, all
hit/miss/false-guard destinations, shared result joins, stack/local bounds and
frame counts. 6,350 independent byte/bound/Integer-pool/frame corruptions reject.
A generated 140-method padding example forces ldc_w in both an early alternative
hit and the final miss test; 14 further opcode/index/target/pool corruptions reject,
including a changed Integer value with the same verification category.
Four missing pattern/child/guard bindings, nine malformed typed plans and item/
depth-budget failures reject read-only. Excluded pattern/fallback/selector cases
retain explicit negative coverage.

A small source fixture reuses the previous sprint's frozen Java/Scala clients.
It covers both receivers, wide formals, both argument positions, all five primitive
categories, Unit results, first/later alternative hits, failed guards, later cases,
defaults, duplicate literals, signed extrema, values separated by 65536, floating
raw bits, state and null/exception precedence. Independent pinned Scala source
compilation confirms the same client expectations. Actual Rust pairs and isolated
from-TASTy output each pass both clients: 4,128 checks per run, 16,512 total with
-Xverify:all, original hashes unchanged. The receipt is `int_alternative_arguments`.
Compatibility is semantic/runtime rather than byte equality with Scala's lowering.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions int_alternative_call_arguments --locked -- --nocapture --test-threads=1
```

The existing expression target remains mandatory in the JDK job and strict shard 3.
Retain all 38 strict targets, four assignments, historical baseline and unrelated
estimates. Remeasure only the complete serial expression target and derived totals.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,117 workspace tests (57 existing ignored), 68 all-feature doctests, the
standalone compiler client (143 passing, 12 existing ignored), formatting,
frontend dependency boundaries, Clippy/rustdoc with warnings denied, workflow/
strict-inventory/timing checks and git diff --check. The mandatory JDK gate runs
1,127 tests across six targets with no ignored tests and required external checks.

The full strict expression target passed 267 tests in 596.53 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

All 38 strict targets passed across the four unchanged assignments: 526 tests,
no ignored tests. The three focused follow-ups, the expanded 1,613-test JVM
gate (20 targets, no ignored tests) and the aggregate all pass. All fourteen
producer receipts and original artifact hashes match their recorded expectations.

The later [Boolean literal alternative increment](jvm-boolean-match-alternative-arguments.md)
adds Boolean alternatives in argument positions; earlier Boolean-alternative
exclusions above record this document's original sprint scope.
