# Comparison call arguments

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
