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
