# Conditional primitive call arguments

Research on main `47542e0338` found 348 ordinary and 96 exception-focused source
programs accepted by standalone JVM emission and rejected by paired JVM/TASTy
validation. JDK 21 executed 69,600 checks on those classes; separately compiled
pinned Scala 3.9.0 sources passed the same expectations. The 192 previous
short-circuit argument controls and 29 standalone conditional expression controls
already passed paired emission. These are baseline observations, not new paired
or from-TASTy acceptance evidence.

Admit If values of exact Int, Boolean, Long, Float and Double categories in the
existing direct one/two-argument same-source sibling calls. Conditions use bounded
Boolean logic/Int comparisons; branches use matching primitive literals, caller
formals, private current-this field reads and nested If values, with existing Int
arithmetic/Boolean operators. If may also appear inside those operator trees and
inside another condition. Preserve receiver forms, caller arities, exact signatures
and primitive/Unit callee results. Unit/reference arguments, numeric widening,
boxing, local returns and general Block/Match/local/nested-call arguments remain
excluded.

1. Pin minimal regressions, the five categories and bounded source/typed scope.
2. Reuse semantic/wire If support; extend argument validation, canonical type
   projection and the conditional bytecode audit.
3. Test bindings/types, repeated nodes/limits, exact jumps/stack/locals/frames,
   determinism and read-only corrupt-artifact rejection.
4. Execute independent Java/Scala consumers on actual Rust pairs and isolated
   from-TASTy output, preserving original hashes; cover exact bits, selected-arm
   exceptions, null precedence and call counts.
5. Update public docs and run repository/JDK/pinned Scala gates.

Audit condition, ifeq, then value, goto and else value, authenticating the exact
else/join targets and both branch categories. The relative stack peak is
max(condition peak, then peak, else peak); the enclosing call adds its receiver
and preceding arguments, including category-two values. Reuse canonical
StackMapTable verification and existing depth/node budgets. Existing JVM lowering
and TASTy IF projection remain; parameter types come from canonical semantic
contracts, preserving specialization when a conditional has a singleton result.

Reference: Scala revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0,
class-file major 65 and [JVMS 21 conditional instructions](https://docs.oracle.com/javase/specs/jvms/se21/html/jvms-6.html#jvms-6.5.if_cond).

Nine regressions cover the 444 research/trap forms, 600 mixed category/result/
position/receiver combinations, 15 receiver-formal permutations, 3,060 independent
instruction/jump/frame/bounds corruptions (including constant-condition dead
arms), all condition/branch bindings, exact result/field/formal types, repeated
nodes, projection limits, singleton results with canonical signed callee types,
nested wire IF placement, deterministic output and explicit exclusions.

The three-class fixture has independent Java/Scala consumers using static
primitive calls and data tables. Each runs 73,212 checks on actual Rust public
paired output and on separately rebuilt isolated TASTy output (292,848 total),
preserving all six original hashes. Coverage includes all five categories, Int/
Long boundaries, signed floating zero/subnormals/infinity/quiet-NaN payloads,
both argument positions, two computed values, nested conditions/branches, Int
arithmetic and Boolean logic, category-two neighbors and caller slots, primitive/
Unit results, exact stored order and exactly-once calls, shadowing and aliases.
Exceptions verify selected versus skipped arms, always-evaluated conditions and
precedence over null receiver errors. Source-produced Scala reference checks are
separate evidence. The existing expression target carries the strict gate without
changing the 38-target inventory, four assignments or historical baseline.

The full strict expression target passed 216 tests in 713.71 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate
load. Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.

Primitive argument ascriptions, including wrappers inside conditions and branches,
are extended by [the ascribed argument contract](jvm-ascribed-call-arguments.md).
