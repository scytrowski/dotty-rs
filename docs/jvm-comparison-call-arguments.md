# Comparison call arguments

The later [short-circuit argument contract](jvm-short-circuit-call-arguments.md)
also admits && and || within these operand trees.

Research on main `28edf4a1b0` found 180 source programs accepted by standalone
JVM emission and rejected by paired JVM/TASTy validation. JDK 21 executed 6,660
checks on those classes; separately compiled pinned Scala 3.9.0 sources passed
the same expectations. Fifteen controls with the same expressions outside call
arguments already passed paired emission. These are baseline observations, not
new paired or from-TASTy acceptance evidence.

Admit canonical Int <, <=, >, >=, ==, != and Boolean ==, != as arguments of the
existing direct one/two-argument sibling calls. Compose them with the supported
Int arithmetic and Boolean !, &, |, ^ trees over exact primitive literals,
caller formals and private current-this field reads. Retain the existing receiver,
caller arity, exact signature and primitive/Unit result restrictions. Short-circuit
logic, general If/Block/Match/local/nested-call arguments, widening and new receiver
shapes remain excluded.

1. Pin the minimal regression, 180 source forms and this bounded scope.
2. Reuse semantic validation and TASTy projection; extend canonical operand shape
   checks and bytecode auditing for comparisons.
3. Test identities, bindings, both jump targets, frames, stack/local bounds,
   limits, determinism and read-only rejection without partial artifacts.
4. Execute independent Java/Scala consumers on actual Rust pairs and isolated
   from-TASTy output, preserving original artifact hashes.
5. Update public contracts and run all repository, JDK and pinned Scala gates.

Reference: Scala revision `777528f19a58e794c9954a42f433373472ec57f8`, TASTy 28.9.0,
class-file major 65 and [JVMS 21 comparison instructions](https://docs.oracle.com/javase/specs/jvms/se21/html/jvms-6.html#jvms-6.5.if_icmp_cond).

The implementation starts from main `2a4be02d85`. Only the pickler's bounded shape
preflight and the paired contract's streaming argument audit need production
changes. Existing canonical semantic validation, JVM lowering and signed TASTy
APPLY/SELECTin projection are reused. Int equality keeps its Any-to-Int canonical
specialization separate from Boolean equality's own canonical method identity.

Each comparison consumes its two exact Int or Boolean operands and authenticates
the appropriate if_icmp opcode, iconst_0, goto and iconst_1. Both jump targets must
match the emitted true path and join. Its relative stack peak is max(left peak,
1 + right peak); the enclosing call adds the receiver and preceding argument
widths. The existing canonical CFG audit checks every StackMapTable payload,
including the receiver and earlier arguments at comparison branch joins. Node
and depth budgets, exact method/field references and read-only rejection remain.

Nine tests cover the minimal descriptor/instruction regression, 180 source forms,
480 mixed category/result/position/receiver combinations, three receiver-formal
positions, 1,632 independent instruction/branch/bounds/frame corruptions, eight
operator identities and source bindings, repeated leaves, projection depth limits,
exact signed operator/callee TASTy signatures, deterministic output and exclusions.

The three-class fixture has independent Java and Scala consumers, each executing
17,559 checks against actual Rust public paired output and against classes rebuilt
from isolated TASTy: 70,236 checks in total. Original hashes are unchanged. Coverage
includes signed Int boundaries, overflow, arithmetic within comparisons, Boolean
truth tables, both argument positions, category-two neighbors, all primitive/Unit
results, exactly-once calls, private val/var fields, formal shadowing, shared aliases,
independent state, null receivers and arithmetic exceptions before invocation.
Separately compiling the fixture source with pinned Scala provides reference
evidence; it is not evidence that Rust-produced TASTy was consumed. The existing
expression target carries the strict gate without changing the 38-target inventory,
four assignments or historical baseline.

The full strict expression target passed 198 tests in 531.65 seconds locally
with pinned Scala/JDK and serial libtest execution under concurrent full-gate
load. Only its measured estimate and derived totals change. Local tests use
opt-level=1/debug=0; this is a validation timing, not a performance comparison.
