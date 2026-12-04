# Guarded plain wildcard cases in primitive call arguments

Base main: `4282e82d0aae7c190744c0971d495dbe1e6a9ef8`. Scala 3.9.0 reference revision
`777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

## Scope and increments

1. Reproduce the gap: the standalone match works, the identical call argument fails.
2. Admit `case _ if condition => body` prefixes for Int, Boolean, Long, Float and
   Double selectors through existing semantic validation and guard-only lowering.
3. Authenticate genuine wildcard/guard bindings and canonical types, guard order,
   exact instructions/frames/bounds, budgets and read-only rejection.
4. Execute JDK and pinned Scala original/from-TASTy clients, document the contract,
   and run repository and mandatory interoperability checks.

For example:

```scala
target.accept(x match {
  case _ if ready => first
  case _ if other => second
  case _ => fallback
})
```

Evaluate/store the selector exactly once, including when unused by every body.
Evaluate each reached guard once. A false guard continues at the immediately next
case; a selected body skips all later cases and guards. Wildcard guards promise no
exhaustiveness coverage, even for `if true`. Preserve a final unguarded plain/typed
wildcard or the existing proved exhaustive Boolean literal closing case.

Plain guard prefixes may mix with existing same-family typed guards, literal and
numeric-alternative prefixes. Existing nested/ascribed/conditional operand
composition, primitive result categories and Unit callees retain their bounds.
A plain wildcard's exact canonical pattern type authenticates the primitive family,
including when it precedes every literal/typed pattern. TASTy retains the original
IDENT wildcard and guard, with no manufactured TYPED wrapper or binder. Existing
source/typed validation authenticates genuine bindings, spans and children.

There is no selector reload, comparison, runtime type test, cast, boxing or
conversion for a guard-only wildcard prefix. The audit uses the actual selector,
guard and body stack peaks and preserves one/two-slot local allocation, nested
high-water marks and sibling slot reuse. It checks every false-guard edge, shared
result join, descriptor and entire StackMapTable. Validation is read-only and
failures publish no partial artifacts. Existing depth/node/output budgets remain.

Binders, unconditional wildcard prefixes, guarded final cases, a lone plain
wildcard, wildcard/typed/Boolean alternatives, reference selectors and unsupported
general argument blocks/locals/calls remain outside this increment.

## Focused evidence

Six expression tests cover original IDENT patterns and guard order across all five
selectors; 900 composition/result/receiver/layout forms; 25 Unit callees; ascribed selectors and nested
guard matches; mixed plain/typed/literal cases; deterministic output; and
an exhaustive Boolean literal close. The exact previously negative guarded plain
wildcard case explicitly moves to positive coverage.

Shared independent guard-only expectations cover 150 layouts with exact instructions,
descriptors, branch destinations, selector slots, stack/local bounds and complete
StackMapTable payloads. Both old typed and new plain pattern sources run against
these expectations independently. 8,915 corruptions of code/bounds/frames reject.
Thirty missing source bindings and fifty malformed typed plans reject read-only;
item/depth budgets and excluded patterns have focused regressions. A contract-unit
test covers compact stores, actual stack peaks and temporary-slot reuse for all
five plain wildcard selector families.

The producer replaces exactly 27 guarded typed prefixes in the existing frozen
source with plain wildcard guards. Typed fallbacks and single typed matches remain
as controls. Eight frozen clients are reused unchanged, with the original SHA-256
provenance checks; no producer/client is copied. Original Rust class/TASTy pairs and
classes rebuilt from isolated sidecars pass 35,504 Java/Scala runtime checks with
`-Xverify:all`, and original hashes remain unchanged. The distinct producer receipt
is `guarded_wildcard_matches`. Independent pinned Scala source compilation also
confirms all client expectations.

Coverage includes both receiver forms and argument positions, primitive/Unit
results, null/throwing guard precedence, skipped later dividing guards, state and
invocation counts, primitive extrema, signed zeros, infinities and NaN selectors.
NaN checks classify values; this adds no general payload guarantee or byte equality
with Scala's lowering. The pinned Scala matcher handles wildcard patterns directly
(`PatternMatcher.scala:528`) and wraps nonempty guards (`caseDefPlan`, lines 537–545).

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions guarded_wildcard_match --locked -- --nocapture --test-threads=1
```

The existing expression target remains mandatory in the JDK job and strict shard 3.
Retain all 38 strict targets, four assignments, historical baseline and unrelated
estimates. Remeasure only the complete serial expression target and derived totals.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,211 workspace tests (57 existing ignored), 75 all-feature doctests, the
standalone compiler client (156 passing across 22 targets, 12 existing ignored),
formatting, frontend boundaries, Clippy/rustdoc with warnings denied, workflow/
strict-inventory/timing checks and git diff --check. The mandatory JDK gate runs
1,160 tests across six targets with no ignored tests and required external checks.

The full strict expression target passed 299 tests in 865.16 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

All 38 strict targets passed across the four unchanged assignments: 558 tests,
no ignored tests. The three focused follow-ups, the expanded 1,678-test JVM
gate (20 targets, no ignored tests) and the aggregate all pass. All nineteen
producer receipts and original artifact hashes match their recorded expectations.

The later [Boolean literal alternative increment](jvm-boolean-match-alternative-arguments.md)
adds Boolean alternatives in argument positions; earlier Boolean-alternative
exclusions above record this document's original sprint scope.

The later [single plain wildcard increment](jvm-single-wildcard-call-arguments.md)
adds a sole `case _ => body` in primitive argument matches; earlier lone-wildcard
exclusions above record this document's original sprint scope.
