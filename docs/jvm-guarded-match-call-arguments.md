# Guarded Boolean matches with a wildcard call argument fallback

This document records the Boolean-selector increment and its evidence. The
[Int-selector follow-up](jvm-int-match-call-arguments.md) extends the current
argument subset while preserving these original guarantees.

Base main: `abddb2967c`. Scala 3.9.0 reference revision
`777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0, JVM major 65.

Research found 480 source programs accepted by direct JVM emission and rejected
by paired JVM/TASTy validation. Their 40 standalone match controls pass both
producers. The matrix covers five result categories, literal true/false prefixes,
guards, ascriptions, nested bodies/guards/selectors, both receiver forms and six
argument layouts.

## Contract and increments

1. Reproduce the missing guarded CASEDEF inside a call argument.
2. Extend the existing two-case Boolean argument subset with a literal prefix,
   optional Boolean guard and final unguarded plain wildcard. Reuse semantic
   pattern/guard validation, MATCH/CASEDEF encoding and JVM lowering.
3. Authenticate guard/wildcard identities, bindings, limits, exact branches,
   stack/local bounds and frames; retain read-only rejection and determinism.
4. Execute actual Rust pairs with independent Java/pinned Scala clients and
   repeat after isolated `-from-tasty` rebuilding, with original hashes unchanged.
5. Update public docs and run general/JDK/strict checks and PR CI.

The selector runs once. The guard runs once only on a literal pattern hit.
A failed pattern skips the guard; a false guard and a failed pattern reach the
same wildcard body. Only the selected body runs. Selectors, guards and bodies
compose with existing bounded operands, including If, ascriptions and nested
matches. Results are Int/Boolean/Long/Float/Double; the callee may also return Unit.
Existing caller formals, one/two-argument and receiver restrictions are retained.

The original unguarded opposite-literal form remains supported. Guarded literal
pairs without a wildcard remain rejected, even with a constant true guard.
The original increment excluded wildcard prefixes, guarded final wildcards, extra cases, binders, alternatives,
typed patterns, non-Boolean selectors, partial coverage and general blocks/locals/
returns/nested calls in arguments. The parser's
existing empty-statements case-body wrapper retains its prior bounded handling.

TASTy retains original patterns, case order and guard placement: CASEDEF children
are pattern, body, optional guard. No synthetic source wildcard or symbol is added.
The bytecode audit checks the selector slot, literal mismatch target, optional
guard `ifeq` to that same fallback, result join, exact stack peak and local-slot
high-water mark. Nested guard matches reserve a distinct slot while the outer
selector slot is live; sequential arguments reuse slots.

All plans borrow one canonical session. Existing ordinary match validation
authenticates source/typed bindings, spans, primitive types, wildcard identity,
coverage and joins. Failure is read-only and publishes no partial artifacts.
Acceptance is semantic/runtime interoperability with the pinned compiler, not
byte equality with Scala's lowering.

## Acceptance evidence

Seven expression regressions cover 480 researched forms and ten additional If
compositions, 60 result/receiver combinations including Unit, retained CASEDEF
guards, omitted guard/wildcard bindings, renamed/backquoted wildcards, invalid
primitive categories/case results, cyclic guards, case order and zero depth/item
limits. Validation failures leave the canonical store unchanged. In 120 layouts,
exact selector stores/loads, shared mismatch/false-guard destinations, joins,
descriptors, stack/local bounds and frame counts are checked; 6,896 independent
instruction/operand/bound/frame corruptions are rejected. Original opposite-literal
regressions remain in place, and the newly supported plain-wildcard negative is
explicitly moved to positive coverage. Extra cases and other exclusions stay
negative.

The fixture shares the established independent Java/Scala consumers instead of
copying them. Original Rust class/TASTy pairs and isolated Scala `-from-tasty`
reconstruction each pass both clients: 73,212 checks per run, 292,848 in total,
with `-Xverify:all` and unchanged original hashes. The receipt is identified as
`guarded_boolean_match_arguments`. Independently compiling the source with pinned
Scala confirms the same client expectations.

Coverage includes both literal prefixes, true/false/skipped guards, nested guards/
selectors/bodies, state and aliases, field/formal shadowing, primitive/Unit results,
argument order, wide locals and values, floating bit preservation, null receivers
and selected/skipped exceptions. A nonmatching literal has a dividing guard and
body, proving both are skipped. A false guard skips a dividing body; dividing
selected guards retain their exception precedence over invocation.

```sh
DOTTY_CLASSFILE_REQUIRE_JDK=1 DOTTY_REQUIRE_SCALA_TASTY_CONSUMER=1 cargo test --test jvm_tasty_expressions guarded_match_call_arguments --locked -- --nocapture --test-threads=1
```

Use the pinned checkout/JDK/offline dependencies documented by the pickler oracle.
The existing expression target remains mandatory in the JDK job and strict shard 3.
Retain all 38 strict targets, four assignments, historical baseline and unrelated
estimates. Remeasure only the complete serial expression target and derived totals.

All general repository checks pass locally with Rust 1.98.1 and JDK 21:
9,081 workspace tests (57 existing ignored), 66 all-feature doctests, the
standalone compiler client, formatting, frontend dependency boundaries, Clippy
and rustdoc with warnings denied, workflow/strict-inventory/timing checks and
`git diff --check`. The mandatory JDK gate executes 1,120 tests across six targets
with no ignored tests; external checks are required by the environment flag.

The full strict expression target passed 246 tests in 727.87 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.
