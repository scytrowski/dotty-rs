# Int-selector matches in primitive call arguments

This document records the initial two-case increment. The
[multi-case follow-up](jvm-multi-int-match-call-arguments.md) extends Int argument
matches to ordered literal prefixes with optional guards and a final wildcard.

Base main: `d9456e558031cbf8e198edfe36c8e84a9821b7fb`. Scala 3.9.0 reference
revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

Research found 480 source programs accepted by direct JVM emission and rejected
by paired JVM/TASTy planning. Their 40 standalone match controls pass both
producers. The matrix covers five result categories, signed Int patterns,
arithmetic/mask/ascribed selectors, optional guards, nested matches, both receiver
forms and six argument layouts.

## Contract and increments

1. Reproduce the missing Int-pattern CASEDEF in a call argument.
2. Admit an Int selector, one exact Int literal case with an optional Boolean
   guard, and a final unguarded plain wildcard. Reuse semantic match validation,
   MATCH/CASEDEF encoding and JVM lowering; extend the existing operand audit.
3. Authenticate primitive categories, literal values, guard/wildcard bindings,
   branches, stack/local bounds and frames; test malformed plans, budgets,
   determinism, constant-push widths and signed extrema.
4. Execute actual Rust pairs with independent Java/pinned Scala clients and
   repeat after isolated `-from-tasty` rebuilding with original hashes unchanged.
5. Update public docs and run general/JDK/strict checks and PR CI.

Selectors, guards and bodies compose with existing bounded primitive operands.
Evaluate the selector once and a reached guard once. A failed literal skips the
guard; a mismatch and a false guard reach the same wildcard body. Only the
selected body runs. Results are Int/Boolean/Long/Float/Double; the callee may also
return Unit. Existing call arities, caller formals and receiver restrictions stay
in force. The supported Boolean argument forms retain their previous behavior.

Signed Int patterns retain all 32 bits. The audit uses the exact constant push,
selector store/load, `if_icmpne`, optional guard `ifeq`, result join, stack peak and
temporary-slot high-water mark. The comparison follows the Java 21
[integer branch instruction contract](https://docs.oracle.com/javase/specs/jvms/se21/html/jvms-6.html#jvms-6.5.if_icmp_cond).
No switch optimization or numeric conversion is introduced.

Extra cases, Int exhaustiveness without a wildcard, wildcard prefixes, guarded
final wildcards, binders, alternatives, typed/parenthesized patterns, Long/Float/
Double/reference selectors and general blocks/locals/returns/nested calls in
arguments remain excluded. The existing empty-statements case-body wrapper is
retained only at that boundary.

Both producers borrow one canonical session and exact typed roots. Ordinary match
validation authenticates source/typed bindings, spans, primitive types, raw signed
literal syntax, wildcard identity, coverage and joins. TASTy retains original
patterns, order and guard placement without synthetic declarations or defaults.
Failure is read-only and publishes no partial artifacts. Acceptance means
semantic/runtime compatibility, not byte equality with Scala's lowering.

## Acceptance evidence

Eight expression regressions cover 480 researched forms and ten additional If
compositions, 60 result/receiver combinations including Unit, retained integer
patterns and guards, omitted selector/pattern/guard/wildcard bindings, mismatched
primitive families/literal values, changed case types/order, renamed/backquoted
wildcards, cyclic guards and zero depth/item limits. All failures leave the store
unchanged. Newly supported old negatives are explicitly moved to positive coverage;
existing Boolean cases and remaining exclusions retain regression coverage.

In 120 layouts, exact descriptors, selector stores/loads, literal pushes,
shared mismatch/false-guard destinations, joins, stack/local bounds and frame counts
are checked. Every code byte and selected bounds/frames are independently corrupted:
6,910 cases are rejected. Fifteen signed pattern values span iconst, bipush, sipush
and ldc ranges in both receiver forms. A 140-method padding case forces ldc_w;
four additional opcode/index/pool-value corruptions are rejected, including a changed
Integer value with an unchanged verification category. This is bounded regression
coverage, not a switch-density or performance benchmark.

The fixture shares established independent Java/Scala consumers instead of copying
them. Actual Rust pairs and isolated Scala `-from-tasty` rebuilding each pass both
clients: 73,212 checks per run, 292,848 in total, with `-Xverify:all` and unchanged
original hashes. The receipt is identified as `int_match_arguments`. Independently
compiling the source with pinned Scala confirms the same client expectations.

Coverage includes signed extrema, patterns across immediate/constant-pool widths,
computed field selectors, both match families, nested selectors/guards/bodies,
state/aliases/shadowing, wide values/formals, exact floating transport, primitive/
Unit callee results, argument order, null receivers and selected/skipped exceptions.
Nonmatching selector/pattern pairs 0/65536 and 32767/-32769 must skip a dividing
guard and body; narrowing both operands to 16 bits would incorrectly alias them.
False guards skip dividing bodies, and selected dividing guards retain their
exception precedence over invocation.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions int_match_call_arguments --locked -- --nocapture --test-threads=1
```

Use the pinned checkout/JDK/offline dependencies documented by the pickler oracle.
The existing expression target remains mandatory in the JDK job and strict shard 3.
Retain all 38 strict targets, four assignments, historical baseline and unrelated
estimates. Remeasure only the complete serial expression target and derived totals.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,098 workspace tests (57 existing ignored), 67 all-feature doctests, the
standalone compiler client, formatting, frontend dependency boundaries, Clippy
and rustdoc with warnings denied, workflow/strict-inventory/timing checks and
`git diff --check`. The mandatory JDK gate executes 1,123 tests across six targets
with no ignored tests; external checks are required by the environment flag.

The full strict expression target passed 254 tests in 857.12 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.
