# Int bitwise conjunction in primitive call arguments

Reference: Scala 3.9.0 revision `777528f19a58e794c9954a42f433373472ec57f8`,
TASTy 28.9.0 and class-file major 65. Research base: main `9ade6ab276`.

300 source programs pass standalone JVM emission and fail paired JVM/TASTy
planning. Their 25 expression shapes already pass paired emission as standalone
method values. Standalone Rust JVM and independently Scala-source-produced
classes each pass 29,400 runtime checks. These are baseline observations,
not acceptance evidence for new paired/from-TASTy output.

Admit canonical `scala.Int.&` in the bounded operand trees of existing direct
one/two-argument same-source sibling calls. Compose masks with current Int
arithmetic, literals/formals/private current-this field reads, primitive
ascriptions, comparisons, Boolean logic and If conditions/branches. Masks may
control If arguments in all five primitive categories. Preserve exact callee
categories, receiver forms, caller arities and primitive/Unit callee results.
Boolean eager conjunction retains its separate canonical operator identity.
No new operator registry, AST/codec shape, frontend dependency or standalone
JVM lowering is needed. Int `|`, `^`, shifts, Long bitwise/arithmetic operators,
widening/boxing, new receiver/call forms and Block/local/Match/return/nested-call
argument shapes remain excluded.

1. Pin minimal iand/signed-name regressions and this contract.
2. Reuse semantic/wire intrinsic support; extend the bounded shape and encoded
   argument audit by canonical Int bitwise-and identity.
3. Test bindings/operator identity/types/limits, mixed categories/results,
   exact instructions/frames/bounds, determinism and read-only rejection.
4. Execute independent Java/Scala consumers on actual Rust pairs and isolated
   from-TASTy output, preserving original hashes and evaluation/exception order.
5. Update public docs and run repository/JDK/pinned Scala checks through the
   existing expression target, preserving strict inventory and assignments.

Validation reuses the existing canonical Int intrinsic validator and TASTy signed
operator projection. The argument audit authenticates Int bitwise-and identity,
recursively audits left then right, and consumes exact iand (0x7e). Its relative
peak is max(left peak, 1 + right peak), with the receiver and earlier arguments
included by the call audit. Comparison/If joins retain canonical stack-map checks.
Boolean eager & keeps its own canonical signature and Boolean-only operands.

Eight regressions cover 300 researched forms, 96 eager/selected/skipped exception
shapes, 240 mixed category/result/position/receiver combinations, and 84 encoded
layouts with exact stack/local bounds and frame counts. Every instruction byte
and selected bounds/frames are independently corrupted (3,271 cases), with typed
read-only rejection. Binding omissions, source/operator mismatch, foreign formals,
Boolean-vs-Int operator identity, repeated nodes, depth/item limits, signed names,
deterministic output, renamed/reordered declarations and exclusions are covered.

The new source fixture preserves the earlier conditional-call API while using
annotated Int masks for conditions in all five primitive argument categories and
for Int values. Exception modes 2/3 use a zero left mask operand and a dividing
right operand, so the existing expected ArithmeticException also tests eager
conjunction and its precedence over null invocation. The fixture reuses the
independent Java/Scala consumers and pins their hashes instead of copying them.
Each consumer passes 73,212 checks on actual Rust pairs and isolated from-TASTy
output (292,848 total); all six original hashes stay unchanged. Coverage includes
signed boundaries, exact floating bits, wide slots, primitive/Unit results,
argument order, state/aliasing, call counts and selected/skipped exceptions.
Separately compiled pinned Scala-source output passes the same expectations;
its hashes remain separate from Rust producer evidence. The receipt explicitly
identifies the mask fixture.

The full strict expression target passed 232 tests in 556.21 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate load.
Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.
