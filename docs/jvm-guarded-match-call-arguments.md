# Guarded Boolean matches with a wildcard call argument fallback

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
Wildcard prefixes, guarded final wildcards, extra cases, binders, alternatives,
typed patterns, non-Boolean selectors, partial coverage and general blocks/locals/
returns/nested calls in arguments remain outside this increment. The parser's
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
