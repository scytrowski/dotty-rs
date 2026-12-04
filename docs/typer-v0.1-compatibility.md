# Typer v0.1 source-to-TASTy semantic gate

This document records the source typer's supported contracts and accumulated
compatibility evidence. The implementation completes signatures and types
selected expressions, definitions, patterns, local scopes and contextual
applications; it has grown beyond the original signature milestone. Each
section describes its bounded subset and explicit unsupported cases.

The parity tests compare structurally normalized semantic snapshots from the
source parser/namer/typer and the TASTy unpickler. They do not compare arena IDs,
scope IDs, TASTy addresses, source positions, or allocation order. Historical
corpus tables and blocker counts apply to their recorded revisions and cohorts,
not to all source accepted by the current release branch. Start with the
[typer guide](../crates/dotty-typer/src/guide.md) for runnable library usage and
the [documentation map](README.md) for validation and evidence boundaries.

## Contextual arguments in Scala 3.9

The [v1 acceptance audit](typer-contextual-acceptance-v1.md) compares selected
upstream sites with the pinned compiler. All fifteen in-scope observations agree, including the four concrete
method bodies of the Scala library's `Fractional.scala`.

At the start of this work, the frontend preserved contextual clause kinds and
typed a number of explicit `using` applications. It could complete the
signature of `def read(using n: Int): Int` but a bare `read` could not
generally supply evidence. The implementation now runs the following sequence
through ordinary expression and method-definition typing.

| Increment | Observable behavior | Acceptance check |
| --- | --- | --- |
| 1. Clause application | Explicit `using`, omitted evidence and positional arguments to a legacy `implicit` clause preserve their distinct behavior. | `read` forwards the caller's parameter, `read(using 9)` overrides an ambiguous environment, and a positional legacy call emits the migration warning. |
| 2. Candidate discovery | Search parameters, block values, members, imports and nominal companions. Retain the receiver of each selection. | A nested local wins over an outer candidate. Bounded imports filter declarations, and a selected provider retains its type parameters at other use sites. |
| 3. Conditional evidence | Infer first-order provider type arguments from the goal, including instantiated parent types. Resolve each dependency transactionally before committing the chosen tree. | A `TC[Box[Int]]` goal builds a type application for `Int` and a call with `TC[Int]`. A failed probe can be retried. Tests distinguish missing evidence, ambiguous dependencies and divergence. |
| 4. Language entry points | The same search serves ordinary context bounds, curried methods, constructors, context functions and the supported library helpers. Overload resolution can use the expected result before evidence search. | Named witnesses have method-owned symbols. The body of a context lambda sees its own parameters. When evidence is absent, `NotGiven` selects the library companion's own `value` symbol. |
| 5. Separate compilation and execution | The classloader exposes binary providers. The JVM and semantic pickler consume already typed arguments in their supported method subsets. | A Rust-typed client selects a conditional Scala provider and its leaf from binary TASTy. Separate tests execute a Rust-emitted class and compile and execute a Scala client of Rust-emitted TASTy. |

Focused tests live in the typer’s [source search tests](../crates/dotty-typer/src/typer/tests/contextual_arguments.rs)
and [binary search tests](../crates/dotty-typer/src/typer/tests/contextual_binary.rs).
The [Scala controls](../crates/dotty-typer/tests/fixtures/contextual-arguments/check.py)
check compiler-printed applications, negative diagnostics and the provenance
of the binary evidence. Run them with `JAVA_HOME`, `SCALA39_ROOT` and
`COURSIER_MAVEN_ROOT` as in the pickler oracle. The output contracts are documented in the
[JVM backend](jvm-backend.md) and [semantic pickler](tasty-pickler-design.md#contextual-method-parameters).

### Further contextual semantics covered by regression tests

| Increment | Supported behavior | Regression control |
| --- | --- | --- |
| Case-class context bounds | For `case class Box[A: TC](value: A)`, `Box(1)` infers `A = Int` and supplies the caller’s `TC[Int]` to the generated companion method. `SourceTyper::type_generated_case_class_apply_body` types its constructor call using the value and witness parameters owned by `apply`. | The Scala 3.9 controls check both calls and the class-body witness. Missing and ambiguous evidence are diagnosed at `Box(1)`. Coverage is for generated `apply` with one written ordinary clause. |
| Case-class copy with context bounds | For the same single ordinary constructor clause, a generated instance `copy` defaults omitted trailing values to fields on the original receiver. Type inference uses the receiver’s field types and any supplied values. The constructor takes the copy method’s contextual parameters. | For `box: Box[Int]`, a unique caller witness supplies `box.copy[Int](box.copy$default$1[Int])(current)`. Zero or two witnesses produce a diagnostic at `box.copy()`. |
| Case-class bounds with written `using` | A trailing clause of plain contextual parameters can follow the ordinary constructor clause. For `Envelope[A: TC](value: A)(using trace: Trace)`, the constructor, generated `apply` and generated `copy` take `(using evidence$1: TC[A], trace: Trace)`. | The Scala 3.9 controls check both argument identities, the receiver field used by `copy`, and independent failures for each contextual argument. |
| Ordinary class context bounds | For `class Box[A: TC]`, `summon[TC[A]]` in a member resolves to the class's private witness. The primary constructor takes a separately bound `TC[A]` parameter. | With `leaf: TC[Int]` in scope, `new Box[Int]` types as `new Box[Int](leaf)()`. Missing and ambiguous evidence fail at the constructor selection. The Rust tests and pinned Scala controls use the same three sources. |
| Parameterized structural givens | A factory, its implementation class and its constructor have separately owned binders. The factory result retains the implementation type. | A client imports `Builders.given`, infers `boxes[Int]` and supplies its own leaf. Explicit selection of `.tag` works from source and from a Scala-generated TASTy/class-file pair. Type-only and contextual-only factories preserve their respective clauses. |
| Contextual defaults | A missing argument can invoke the indexed default getter of a source method, a source conditional provider, or a method loaded from Scala TASTy. The getter receives the original receiver and earlier clauses. | Tests check the getter's parameter identity, supplied evidence, rejection of ambiguity, rejection of an ill-typed default, and single evaluation of effectful operands. |
| Recursive by-name evidence | A successful recursive search across a by-name parameter creates a shared dictionary. Its synthetic definitions and references have canonical identities. | Two recursive dependencies refer to the same field. The strict variant diverges. Discarding a failed candidate rolls back its dictionary and symbols. |
| Implicit scope and dependent types | Search can follow transparent aliases, use an opaque type's companion, and preserve the stable term prefix of a nested type. | `p.Item` and `q.Item` select evidence from their respective receivers. A later contextual clause and result can depend on a stable argument to an earlier clause. |
| Other searches | A contextual receiver can provide an extension. A supported extractor can request trailing contextual clauses. Expected result and argument types can trigger a `scala.Conversion` instance or a unary `implicit def` with concrete or inferred type arguments. | The contextual consumer fixtures check selected symbols, nested scopes, ambiguity, and the order of arguments passed to `unapply`. |
| Output | The pickler and JVM backend accept selected curried contextual methods, polymorphic evidence identity methods, and methods returning a unary `Int ?=> Int` literal. | Scala 3.9 clients read the emitted TASTy. Separate JDK 21 harnesses verify and execute the emitted classes. |

### Contextual exports from source objects

A source object can export a public contextual member selected on a
package-owned object in the same source unit, including members inherited from
a source parent in that unit. Completing the exporting object's
signature enters a fresh method in its declaration scope. An exported
immutable value has the singleton result of the original qualified member.
A renamed forwarder keeps that target while exposing its new name to clients.
An unbounded `given` selector collects public evidence, a typed selector filters
by the required type, and `*` includes legacy implicit values. Private members
stay outside the exported scope.

For a provider of the form `boxed[A](using e: TC[A]): TC[Box[A]]`, the exported
method has its own binder. A caller importing `All.given` obtains
`All.boxed[Int](All.ints)`. The generated body passes its own parameters to
`Instances.boxed[A](e)`. Use `SourceTyper::type_export_forwarder_definition`
with the selected method symbol to inspect that definition in the same session.

A conditional provider can be monomorphic or take a leading type parameter
clause. Each nonempty `using` or legacy `implicit` clause retains its own
parameters and application. For example, an exported `curried[A,B](using
k: Key[A])(using t: Tag[B])` supplies `Curried.curried[Int, Boolean](k)(t)`
at the client. Its body selects the immediate target and forwards both clauses.
Type parameter bounds and dependencies on earlier clauses use the forwarder's
own parameters. In an exported `product(using f: Family, v: f.Out)`, the
type of the generated `v` selects `Out` on the generated `f`. Each re-export
introduces its own parameters and delegates to the immediately preceding method.

For chained exports, each generated method selects its immediate delegate.
When `Middle` exports `Leaf.ints` as `first` and `Public` exports
`Middle.given`, a call requiring `TC[Int]` after importing `Public.given` selects
`Public.first`. Its body selects `Middle.first`, whose body selects
`Leaf.ints`. Each selector sees the intermediate name, visibility, type and
contextual flag. Conditional methods at each level bind their own type and
value parameters. A failed client lookup rolls back any forwarders published
while completing the chain and retains the public candidate names for ambiguity.

For a receiver `Ints extends Base[Int]`, exporting the inherited `key` as
`selected` keeps the declaration `Base.key` and the singleton path `Ints.key`.
Typed selectors use the receiver’s instantiation. A conditional forwarder
can thus delegate to `Ints.pair[B](e)` with result `TC[Pair[Int, B]]`.
Search ranks generated candidates by the exporting owner. A diamond exposes
the same inherited declaration once, and an ordinary override masks a legacy
implicit. If both objects inherit the same concrete declaration, a wildcard
skips it and a named selector reports an error at the export clause.

Two objects exporting each other's givens with no declared evidence yield a
missing argument at the client call. Source completion allows up to 16 nested
requests to complete previously uncompleted export qualifiers on the same stack.
Exceeding this limit returns a typing error and restores the enclosing transaction.

The regression fixtures exercise source typing and compare it with Scala 3.9.0
typer output. Binary export targets, arbitrary stable qualifiers,
overload groups, interleaved type parameters, ordinary value clauses, and emission of these methods
in Rust-produced TASTy or JVM classes remain outside this contract.

When a receiver's instantiated method type has a contextual clause, term
member selection supplies its arguments before lookup. In `summon[A].show` the selected evidence is the
receiver of `show`. Missing or ambiguous evidence is diagnosed at the
`summon[A]` expression.

In a top-level method body, contextual search checks method parameters and
block-local evidence before members of the synthetic file owner. Those members
take precedence over package-level imports. The typer completes the file
owner with its indexed declaration scope and the canonical `Object` parent.

Between eligible modern givens in the same search scope, a declaration in a
derived class or trait takes priority over a declaration in its nominal base.
Unrelated declaring classes can still produce an ambiguity. Recursive search
first tries a compatible by-name dictionary reference. For closed nominal
application types, repeating the same provider across a by-name edge with more
applications and the same set of nominal declarations rules out that branch.
A concrete alternative can still supply the missing argument. Other type
shapes continue to use the existing recursion and resource limits.

Dependent contextual arguments are checked in declaration order. For
`read(using f: Family, v: f.Out): f.Out`, selecting a stable `p` as the first
argument makes the second expected type and the result `p.Out`. A value of
`q.Out` from another family does not satisfy this requirement. At an explicit
`read(using p)` call the typer keeps the supplied prefix and fills the omitted
suffix. An available default getter takes precedence for an omitted explicit
using argument. The same path substitution applies when searching all arguments
or materializing a conditional provider with an implicit or using clause.

A direct ordinary call to a monomorphic method with one strict plain clause
can bind all parameters by position or name. For `diff(left: Int, right: Int)`,
Scala 3.9.0 accepts `diff(right = 4, left = 9)`, `diff(left = 9, 4)` and
`diff(9, right = 4)`. It rejects the final operand of `diff(right = 4, 9)`.
Unknown or repeated names point to the written argument. An incompatible
value points to its RHS. The committed typed root retains the original callee
and formal ordinal of each operand in written order. A source default in this
clause has a registered parameterless getter whose signature is completed in
the declaring file. Omitted formals retain their getter symbols in declaration
order. Evaluation proceeds through the receiver, explicit operands in written
order, and omitted defaults in parameter order. Overload selection prefers
applicable alternatives that use no default. A missing required argument of a
partially bound named call identifies the method and unfilled formal.

For an unambiguously selected method with a known contextual or legacy implicit
signature, an explicit `using` clause can bind arguments by name. Missing slots
are filled in parameter order, so `read(using v = w)` can first select `p`
and check `w: p.Out`. Reordered strict operands execute once in written order
after the receiver and earlier clauses. By-name arguments stay deferred.
An explicit clause selects an available default getter for an omitted slot and
warns when a unique contextual argument would have been available (Scala E220).
Unknown names, duplicate bindings and misplaced positional arguments are diagnosed
at the offending argument. The NamedUsing fixtures cover source methods, an
exported given alias and a legacy implicit method.

For a selected polymorphic method, a named argument supplies constraints for its
declared parameter. Given `choose[A](using value: Box[A], fmt: Fmt[A])` and a
`b: Box[Int]`, `choose(using value = b)` infers `Int` and searches for
`Fmt[Int]`, including in a context expecting `Any`. A default getter replays
the inferred type arguments. The PolyNamed fixtures cover reordered operands,
bounds, a generic given export and legacy implicit methods.

Ordinary generic source methods also accept named operands in the first strict
required value clause, with explicit method types or operand-driven inference.
Each overload binds labels independently before inference and applicability;
constraints use formal slots rather than written positions. The selected typed
root retains the original callee, instantiation and written-to-formal permutation.
Strict operands are evaluated once in written order. Unsupported inference stays
explicit, and missing ordinary operands do not trigger contextual-witness search.
This does not extend named defaults, later clauses or generic construction.
The focused typer tests and standalone `generic_named_api` client cover these
contracts; the LSP stdio tests cover completion, inference and edit/repair in
UTF-8 and UTF-16. Source acceptance is checked against the pinned Scala 3.9.0
compiler; generic source typing does not establish JVM lowering support.
The focused oracle run used Scala revision
`777528f19a58e794c9954a42f433373472ec57f8` and the manifest-verified compiler
artifacts. Both file orders accepted single-method explicit/inferred calls and
explicit/inferred selection of either candidate-specific label. Both rejected
unknown/duplicate labels, a wrong value, missing required operand, bound failure
and an inapplicable overload. The negative controls are intentional source errors,
not unimplemented cases counted as compatibility successes.

An omitted witness can also constrain the selected method. For a source class
or trait with one invariant parameter, an open goal such as `Box[A]` can infer
`A` from a contextual value of type `Box[Int]`. The typer uses lexical and
imported values before implicit scope, checks independent type parameter bounds
before ranking candidates, and retains the selected witness. Written arguments
constrain their formals first. Omitted witnesses are then resolved in declaration
order: a later `Fmt[Int]` cannot break an earlier tie between `Box[Int]` and
`Box[Boolean]`. Putting `Fmt[A]` first allows both searches to succeed.
The OmittedWitness fixtures cover independent type parameters, exported and
legacy callees, default getters and the first failing search. Expected-result
inference for open goals, competing polymorphic or conditional providers, and
overload selection by argument name remain outside this subset.

Within a
simple source opaque alias's defining owner, contextual search can use its
representation. Outside that owner it uses the nominal type and its companion.
Higher-kinded inference and general proofs from opaque bounds remain open.

A source method can omit trailing ordinary arguments with defaults after a
contextual clause. In `narrow(using c: Context)(owner: String = root)`, the
call `narrow()` passes the selected context to both `narrow` and
`narrow$default$2`. The getter body resolves `root` using its own copy of
`c`. Explicit ordinary arguments keep their positions, and effectful earlier
operands shared with a getter are evaluated once.

For a classpath method, replay uses the link between a defaulted parameter
and its getter in the same TASTy template. The typer checks the copied clauses
and the result type before accepting the default. The binary Reader fixture
checks both a parameterless getter and a getter that reuses an earlier argument.
For the separately compiled `PairReader.pick(x: Int, y: Int)(using n: Int = y)`,
the typed client evaluates the parameterless method `reader`, then `left()`
and `right()`, into three temporaries. Both `pick` and `pick$default$3`
select the same receiver and take the same two argument symbols in source
order. The same sharing applies to `reader().pick(...)` when the result of
the call has the exact type of a top-level class loaded from Scala TASTy.
A stable receiver parameter needs no temporary. A supplied witness or an
explicit argument bypasses the getter. The separately compiled legacy
`legacy(x, y)(implicit n: Int = y)` follows the same rules. Ambiguity retains
both candidates and rolls back the failed application.

For `choose(using seed: Int)(value: Int = seed)` from a TASTy library,
`r.choose()` passes the same selected seed to `choose` and `choose$default$2`.
An applied receiver is evaluated once. A missing or ambiguous seed fails
at the first clause.

Earlier evidence can also pass through intervening ordinary and empty clauses.
For `fold(using seed: Int)(x: Int)(y: Int = seed, z: Int = x)`,
`r.fold(3)(7)` calls only `fold$default$4`. Omitting both values calls getters
3 and 4 in parameter order. With `reader().fold(using seed())(next())()`,
the typed tree evaluates the receiver, seed and earlier argument once, in that
order. Both getters replay those same values. An empty clause contributes an
application with zero arguments and leaves the flattened parameter ordinal
unchanged. A later `using` still searches at its own call site. For a legacy
`legacy(x: Int)(y: Int)(implicit n: Int = y)`, a missing witness calls
`legacy$default$3(x)(y)` with the two original clause boundaries.

The default getter of a method with a context bound takes the method type
parameters and the preceding term clauses. Witnesses merged into the defaulted
parameter’s own clause contribute to its ordinal only. In
`read[A: Ev as tc](v: tc.Out)(using n: Int = 1)`, the witness is
inserted before `v`. Both `read` and `read$default$3` bind `tc.Out` to their
own witness parameter. A projection `tc#Out` from a class named `tc` leaves
the witness in the final contextual clause. At a call site with
`e: Ev[Int]` and `v: e.Out`, omitting `n` inserts `read$default$3[Int](e)(v)`.
Both calls share the original typed arguments. An explicit `(using 1)`
passes the literal directly. For the unbounded abstract member `type Out`, a
value from an independent witness has a distinct type and is rejected.
For the default
`new Bar {}` in Scala’s `i8491.scala`, the typed tree binds an anonymous
class to the getter, calls its constructor and widens the result to the
source marker trait. Anonymous templates with members or inherited
implementation obligations remain deferred.

An extension can be contributed by a conditional given. For
`given ops[A](using TC[A]): Ops[A]` and an extension on `Box[A]` in `Ops[A]`,
selecting `x.render(3)` on a `Box[Int]` uses `ops[Int](tc).render(x)(3)`.
The receiver must determine the factory's type arguments within their bounds.
A missing or ambiguous factory dependency permits a viable alternative in the
receiver companion, including a conversion. If lookup fails, the selection
reports the provider and its unsatisfied dependency. A trailing `using`
on the selected method is filled at the call site after the ordinary arguments.
For `render(i: Int)(using fmt: Format)`, the full application is
`ops[Int](tc).render(x)(3)(fmt)`. An explicit `(using chosen)` supplies
the method argument even when implicit search for `Format` would be ambiguous.
If that provider also offers `render(b: Boolean): Boolean`, the ordinary
argument selects the overload before contextual arguments are synthesized.
Thus `x.render(true)` needs only the factory witness. A call with no applicable
overload reports the attempted provider at the selection.
When the ordinary clauses tie, an immediately following explicit `using`
clause can select the overload by its written argument types. For overloads
taking `Compact` and `Detailed`, omitting that clause leaves the selection
ambiguous even when only a `Compact` witness is in scope.

For extensions on the same receiver, a concrete overload can compete with a
unary method whose sole ordinary parameter has the type of its unbounded method
type parameter. With `keep[B](b: B): B` and `keep(i: Int): Boolean`,
`x.keep(2L)` becomes `ops[Int](tc).keep(x)[Long](2L)`. An `Int` argument
selects the concrete method by default. An expected `Int` result selects
`keep[Int](2)` instead.

A generic extension can take a final contextual witness. For
`keep[B](b: B)(using Format[B]): B`, a call on `Box[Int]` with argument
`2L` supplies `TC[Int]` to the provider and `Format[Long]` to the method.
An explicit `(using chosen)` passes that exact witness even when two
`Format[Long]` values are in scope. With an expected `Boolean`, `keep(2)` calls
the concrete method without looking for a format. An expected `Int` can instead select the
generic method and supply `Format[Int]`. A missing or ambiguous format on a
selected generic method is reported at the call.

A single final `using` clause can contain multiple strict witnesses. For
`keep[B](b: B)(using Format[B], Trace[B]): B`, the method receives both
witnesses in declaration order. A failed search for the second witness reports
the missing or ambiguous goal at the call and rolls back the partial application.

The ordinary argument can use a nominal upper bound, as in `B <: Base`,
and can have the shape `Box[B]` for a source class with one invariant
parameter. With receiver `Box[Int]` and ordinary argument `Box[Leaf]`,
where `Leaf extends Base`, the application is
`ops[Int](tc).take(x)[Leaf](b)(f, t)`. The generic formal wins over an
alternative taking `Any`; a concrete `Box[Leaf]` formal wins over the generic
one. A `Box[Other]` outside the bound is rejected even when the caller has
both witnesses for `Other`.

For overloads declared in the same owner, a receiver strictly
more specific than every other applicable receiver selects the method at the
first clause. For `Narrow[A] extends Box[A]`, putting the generic `keep` on
`Narrow[A]` and the concrete one on `Box[A]` makes `x.keep(2)` on a
`Narrow[Int]` call `keep[Int](2)`, even with an expected result of `Any`.
On a statically typed `Box[Int]` it calls the concrete method. An incompatible
argument or result on the selected overload does not reopen the wider receiver.
When two declarations in the same owner share the narrow receiver, resolution
continues at the ordinary clause with all receiver-applicable declarations.
For two narrow methods taking `Int` and `Boolean` and a wider generic method,
`keep(2L)` selects the wider method with type argument `Long`.
If two narrow methods also tie on the ordinary argument, a written `using`
can distinguish their contextual formals. Omitting it leaves an ambiguity
even with just one witness in scope. The ambiguity includes an applicable
wider generic method.

For extension declarations in a trait and a nominal base trait, specificity
compares both the receiver type and the declaring class. If the derived trait
declares the narrow generic method, it wins at the receiver clause. If the base
declares that method and the derived trait declares the wider concrete method,
the priorities tie at the receiver: the ordinary argument selects the derived
method for an `Int` and the inherited generic method for a `Long`. The selected
method is adapted on the instantiated provider in both cases. Other polymorphic
parameter shapes remain deferred.

Conversion insertion covers value adaptation to
a known expected type, including ordinary method arguments. For a unary
`implicit def wrap[A](x: Box[A]): Wrapped[A]`, adapting a `Box[Int]` to
`Wrapped[Int]` produces `wrap[Int](x)`. The typer infers type arguments from
the receiver and can fill remaining arguments from the expected result. It
checks the instantiated bounds, input, and result before selecting a method.
A unary conversion can also take a final legacy implicit clause. For
`implicit def wrap[A](x: Box[A])(implicit tc: TC[A]): Wrapped[A]`, both an
argument expecting `Wrapped[Int]` and a selection of `x.show` use
`wrap[Int](x)(tc)`. A missing witness permits a fallback conversion in the
receiver companion. Equally eligible witnesses report a dependency ambiguity
at the operand and prevent that companion fallback. The result and evidence
types in this form must be independent of the value of the receiver, and the
result must be independent of the witness value.
With `import scala.language.implicitConversions`, this search still reaches a
receiver companion when the classpath adapter cannot project the feature
marker’s nested type. An imported user conversion with the same name remains
eligible.
For a missing source selection
such as `x.show`, the typer considers monomorphic `scala.Conversion[From, To]`
values, conditional givens returning a conversion, and unary `implicit def`
methods. For a generic method the receiver
must determine all type arguments. For example, selecting `show` on a
`Box[Int]` can produce `wrap[Int](x).show`. The receiver must conform to `From` and
`To` must expose an accessible `show`. A direct member wins. Two equally
eligible conversions produce an ambiguity at the selection, including when
their output types differ. Search checks lexical scopes before the receiver’s
companion. For `given wrap[A](using TC[A]): Conversion[Box[A], Wrapped[A]]`,
selecting `x.show` on a `Box[Int]` with witness `tc` produces
`wrap[Int](tc).apply(x).show`. A missing or ambiguous dependency allows the
search to try another conversion, including one in the receiver companion.
If none succeeds, the selection reports the failed dependency. When a viable
conditional given and a unary `implicit def` compete in the same class, the
given wins. A unary conversion declared in a subclass takes precedence over
an inherited given.
A monomorphic structural given can contribute its instantiated
`Conversion` parent. An unrelated unary `apply` or a private member on a
conversion’s result does not make that candidate eligible.

The frontend accepts a wider range of typed trees than either producer can emit.
In particular, the recursive dictionary tests inspect typed declarations and
references. The context-function producer tests exercise a method returning a
literal, including a reference to an enclosing `Int` parameter. Other closure
representations and the precise supported method signatures are described in the
[JVM backend](jvm-backend.md) and [pickler contracts](tasty-pickler-design.md#contextual-method-parameters).

To reproduce the Scala controls, run the two fixture drivers in the pinned
pickler-oracle environment. The first driver also checks the bytes of the
separate-compilation fixtures.

```sh
python3 crates/dotty-typer/tests/fixtures/contextual-arguments/check.py
python3 crates/dotty-typer/tests/fixtures/contextual-consumers/check.py
```

## Reproduction and oracle

Run the deterministic parity suite with:

```text
cargo test -p dotty-typer --test semantic_parity --locked
```

The checked-in semantic `.tasty` fixtures are real compiler output from Scala
3.9.0. Their source files are adjacent in
[`crates/dotty-tasty-unpickler/tests/fixtures/semantic`](../crates/dotty-tasty-unpickler/tests/fixtures/semantic),
and `generate.sh` documents how to regenerate them using the Scala 3.9.0
compiler artifacts. The Scala compiler source checkout used by this repository
is pinned to revision
`777528f19a58e794c9954a42f433373472ec57f8` (`3.9.0` tag); the fixture
compiler version is pinned to the exact Maven artifact version `3.9.0`.

The suite currently compares plain and generic classes, traits, class
parameters/accessors, explicit superclass and applied generic parents, explicit
self types, nested classes, aliases, and explicit method signatures. Method
cases cover polymorphic binders and `ParamRef`, empty and multiple clauses,
contextual clauses, overloads, and an extension method. Module classes include
nested modules; the constructor fixture compares a completed primary-
constructor signature. An ID-independence test constructs the same class graph
with different arena and scope allocation, and negative tests prove that parent
and parameter-reference changes are detected.

A mismatch reports the normalized semantic path and the first differing
normalized component from each frontend. Builtin package-prefix normalization
is deliberately limited to named Scala and `java.lang` builtin targets.

## Expression typing layout

## Bounded class-parameter variance (issue #2212)

The Typer records canonical class-owned type-parameter symbols and their
declared variance in constructor declaration order. Missing source `+`/`-` and
missing supported TASTy variance markers mean invariant class parameters.
The existing `TypeParam::declared_variance` optionality for polymorphic and
type-lambda binders remains a separate contract.

For supported first-order nominal views, direct and inherited matching class
views compare covariant arguments by subtyping in the found-to-expected
direction, contravariant arguments in the reverse direction, and invariant
arguments by the existing equivalence relation. Nested comparisons use the
existing bounded relation. This does not add declaration-site variance
position checking, higher-kinded variance, inference, wildcard capture,
recursive types, or general bound reasoning. Declaring variance is preserved;
its legality is not certified by this Typer slice. Incomplete source ClassInfo
is still not completed implicitly by `TypeRelation`.

The pinned Scala 3.9 `Option[+A]` / `Some[+A]` artifacts provide a loader
control for metadata identity and variance. The diagnostic precondition from
issue #2212 explicitly completes source `Option`, `Some` and `None$` ClassInfo;
the resulting `None$ <: Option[B]` and union checks do not establish that the
unchanged full `Option.map` root is accepted, because ordinary source
completion ordering remained a separate boundary at that stage. Issue #2220
closes that caller-ordering gap: the final expected-expression conformance
boundary now prepares only its adapted actual and expected operands through
the existing journaled relation-type completion helper. The unchanged
`Option.scala#tree=214` full `DefDef` types in fresh sessions without
diagnostic precompletion. Direct `is_subtype` and `conforms` calls still do not
complete missing source ClassInfo implicitly. The replay and protected cohort
receipts are recorded in
[`typer-stdlib-acceptance-iv/expected-expression-completion-2220.md`](typer-stdlib-acceptance-iv/expected-expression-completion-2220.md).

The recorded pre-change diagnostic used dotty-rs base
`39828fa7eb6916845a01395e761089fcd6f21854` and pinned Scala revision
`777528f19a58e794c9954a42f433373472ec57f8`. With those three source ClassInfo
values explicitly completed, `Some[B] <: Option[B]` and `Nothing <: B` were
true, but `None$ <: Option[B]` was false because `equivalent_class_views`
required invariant argument equivalence. Therefore the unchanged union check
was false and the full `Option.scala#tree=214` replay stopped at
`ExpectedExpressionTypeMismatch` on tree 213 under that diagnostic
precompletion. This before-state is recorded in the issue #2212 diagnostic
report; it is not an ordinary-completion success claim.

`SourceTyper::type_expression_inner` is the expression dispatcher. It handles
typed-tree cache lookups, raw generic-constructor preparation, dispatch, and
source-to-typed index updates. Expression-specific behavior lives under
`crates/dotty-typer/src/typer/expression/`: references and selections,
control flow, assignments, construction, and blocks/local definitions each
have dedicated modules. Block-local symbol and source-tree metadata is owned
by the block module.

Handlers share the same `SourceTyper` state and pass the existing info journal
and pending source-tree mappings through recursive typing. The enclosing
typing transaction remains responsible for publishing those mappings on
success and rolling back semantic mutations and typed-tree cache entries on
failure. Keep cache insertion and rollback behavior in that orchestration
layer when adding expression handlers.

Source `Parens` wrappers are transparent expression nodes: they are typed in
the same `ExpressionContext` as their enclosed tree and map to that exact
typed-tree identity. The Typed AST keeps the enclosed expression's own type
and source position; it has no synthetic parentheses node. The checked
Scala 3.9.0 `-Vprint:typer` fixture in
[`parenthesized-expressions`](../crates/dotty-typer/tests/fixtures/parenthesized-expressions/ParenthesizedExpressions.typed-tree.txt)
pins nested `(x)` as `x` and `(1)` as `1`. Tuple syntax remains a separate
`UntypedNode::Tuple` form.

## Inherited nested class names

A template with one explicitly applied direct parent can resolve an unqualified
type name in its body to a public class or trait declared by that parent. The
type retains the enclosing receiver as its prefix. For example, the parameter
type `NumericOps` in a trait `Slice[T] extends scala.math.Numeric[T]` denotes
`Slice.this.NumericOps`. A method type parameter of the same name takes
precedence. The regressions cover source declarations and a class compiled
into the pinned Scala library.

## Singleton source types

Source singleton type trees (`x.type`, stable selections, and `this.type`) are
projected to the exact stable `TermRef` or `ThisType` represented by their
reference path. Stable identifier and selection resolution preserves the
resolved symbol and selection prefix. Mutable values, methods, overloaded
selections, and references outside identifier, selection, parenthesized, and
`this` paths remain errors; arbitrary expressions are not typed as a side
effect of projecting a type. Failed projection uses the enclosing type
projection transaction so symbol completion and type-cache mutations roll back.

Literal singleton syntax parses as `SingletonTypeTree` around a `Literal`
node. Scala 3.9.0 accepts Boolean, Char, Int, Long, Float, Double, and String
literal singleton annotations; its typed-tree oracle covers `true`, `false`,
`1`, `2`, `'a'`, `1L`, `1.0f`, `1.0d`, and `"foo"`. Source projection maps
those forms directly to `Type::Constant`, preserving their exact payload.
Projection caches the singleton type on the source type tree, repeated
projection reuses that `TypeId`, and a failed enclosing transaction rolls the
cache and type allocation back. Constant types pass the existing singleton
stability check without creating term symbols.

The source subset is explicit. Scala has no Byte or Short literal-type token;
numeric literals retain their lexical Int, Long, Float, or Double constant
kind. `null` is not a type-reference literal, `Unit` and `Null` are ordinary
class types, and Class / UTF-16-only constants do not arise from source literal
syntax. These unsupported semantic constant kinds return
`UnsupportedSingletonLiteralKind` with a stable kind label.

The #880 pinned audit identified 22 local-method first blockers from the one
`true` singleton declaration `actionable` in `CheckUnused.scala`. The #881
rerun moved all 22 past source type projection. #882 added exact constant
relations, #883 preserves an expression's exact constant when the expected
type contains a singleton alternative, and #884 pins source singleton result
annotations through projection and expected expression typing for `true`,
`false`, and `1`. The rerun still stops these 22 corpus methods at
`ImportQualifierNotFound`; it does not count them as fully typed. This supports
local value initializers, local method results, and method arguments while
ordinary expected types continue to use the underlying widened type. Literal
singleton annotations also reify into typed type trees. The audit measures
first-blocker movement and does not claim full method typing.

The semantic model already has `Type::Constant`, and source literal
expressions retain exact constant types. The bounded relation validates and
compares Unit, Boolean, Byte, Short, Char, Int, Long, Float, and Double
constants by their semantic payload. Separately allocated constants with equal payloads
are equivalent; unequal values are unrelated. These constants conform to the
canonical builtin type already held by `Definitions`, while the reverse
relation remains false. Constant alternatives also participate in the existing
bounded union rules. Expression widening uses the same constant-to-builtin
mapping as the relation.

String constants support exact equality and resolve their underlying type
through the canonical classfile-backed `java.lang.String` identity. If that
class cannot be resolved or does not have the exact Java package owner chain,
string literal typing remains deferred and String constant conformance remains
unsupported. UTF-16-only strings share that underlying type, while Class
constants remain outside the supported relation subset and return
`TypeRelationError::UnsupportedType`. `Class` constants are not treated as
nominal class views. `require_stable_selection_prefix` continues to accept
supported constant types as stable prefixes. TASTy decoding maps wire constant
types to the same `Type::Constant` representation. Expected expression
adaptation preserves an exact constant only when the normalized expected type
contains a constant singleton, including a union alternative; all other
expectations use normal expression widening before conformance. This remains
limited to literal constants and does not add general bidirectional typing.

At an expression boundary whose expected type is canonical `Unit`, a
successfully typed non-`Unit`, non-`Nothing` value is adapted to a typed block
whose stat is the original expression and whose final expression is `()`.
This preserves the value computation and its selected symbols while giving the
enclosing result type `Unit`; ordinary conformance remains unchanged. The
Scala 3.9 `PropImpl.clear` oracle confirms this shape for `underlying -= key`.
In the frozen ordinary-method audit, its analysis root (tree 99) now types as
`Unit` in both deterministic passes; it remains an observed, unprotected root,
and the 25-root cohorts and committed receipt are unchanged.

Source `null` expressions are represented by the canonical
`Definitions.null_type` `TypeRef`, rather than `Type::Constant(Constant::Null)`.
The typer supports an explicitly annotated `Null` result, an inferred bare
`null` result, local values annotated with a non-generic top-level class from
the current source unit, and `If` joins between `null` and such a class in
either branch order. `Null` also conforms to canonical `Object`; the existing
top-type rule permits it where `Any` is expected. Primitive targets such as
`Int` and `Boolean` are rejected. Direct `Type::Constant(Constant::Null)`
relations remain unsupported, as do generic or external class targets,
general union erasure, flow narrowing, and `-Yexplicit-nulls`.
`NullIdentityAcceptance.scala` keeps the selected `AnyRef.eq/ne` symbols and
source `Null` types observable in the JVM acceptance test; emitted descriptors
and backend frame joins do not replace the Typer's original source types.

Class literals and general constant folding remain unsupported until their own
source and relation contracts are specified.

## Pattern typing foundation

Pattern typing has its own recursive-ready entry point under
`typer/expression/patterns.rs`; it consumes the selector prototype type and
the current expression context, and records source-to-typed identity in
`SourceTypedIndex`. The supported roots are an ordinary unquoted wildcard,
lowercase variable identifiers, literal constants, stable term identifiers and
selections, explicit bindings over wildcard, literal, or stable-value
patterns, plus a bounded subset of typed patterns (`_: T`, `x: T`, and
`x @ (_: T)`), and non-binding alternatives of supported patterns.
Wildcards become typed `Ident(_)` nodes carrying the selector prototype.
Variable identifiers lower to typed `Bind(name, _)` nodes and introduce one
typer-owned local symbol in the case scope. Explicit `name @ _` uses the same
symbol creation path and maps both source Bind and source wildcard nodes.
Typed wildcard patterns project and reify `T` as a typed `TypeTree`; their
typed `Typed` node carries `T`. Typed variable patterns lower to one `Bind`
whose body retains the typed test, and the case-local binder has value info
`T`, so guards and bodies see the narrowed type. An explicit binder around a
typed wildcard uses the same narrowing when the typed pattern is the complete
bound body.
Pattern-bound identifiers in the case body resolve through ordinary local
scope lookup, shadow outer names for that case, and remain isolated from sibling
cases. Backquoted identifiers and uppercase-leading identifiers are resolved
as stable term references rather than classified as variables. Stable patterns
use ordinary expression lookup and preserve the resolved symbol; mutable
values and method references are rejected as unstable. Other pattern roots
remain explicitly deferred.

Variable classification mirrors the parser's source convention: unquoted
names beginning with `_` or a lowercase Unicode character are variable
patterns, except `_`, `true`, `false`, and `null`. This keeps the Typer
independent of parser-private helpers while pinning the same rule with focused
regressions. A variable's symbol info is the selector prototype, and the typed
Bind's own type is a `TermRef` to that exact symbol. An implicit variable root
maps to the typed Bind; the synthetic wildcard child does not get a fabricated
source mapping.

Pattern selector adaptation preserves an exact `ConstantType`. Other selector
types use the existing expression type-widening rules. Literal pattern types
remain constant types and are checked against the selector prototype; when the
selector prototype is itself a constant, the literal must have the same
constant value. Otherwise, the existing bounded conformance relation must
prove compatibility;
unresolved type relations are reported as deferred rather than guessed. This follows the pinned
Scala 3.9.0 typer: [`typedIdent`](https://github.com/scala/scala3/blob/777528f19a58e794c9954a42f433373472ec57f8/compiler/src/dotty/tools/dotc/typer/Typer.scala#L622-L637)
returns the wildcard tree with the pattern prototype, while
[`typedMatch`](https://github.com/scala/scala3/blob/777528f19a58e794c9954a42f433373472ec57f8/compiler/src/dotty/tools/dotc/typer/Typer.scala#L2210-L2225)
keeps a constant selector type and widens other selector types before typing
the cases. The fixture in
[`wildcard-patterns`](../crates/dotty-typer/tests/fixtures/wildcard-patterns)
records the source shape and the normalized expected wildcard tree.
The `T` in a typed pattern must currently be a non-generic nominal class or
trait reference (or a builtin with a supported runtime-test representation).
The existing bounded
relation must prove compatibility in at least one direction between `T` and
the selector; proven unrelated types produce a focused mismatch, while
unsupported relations and runtime-test shapes such as generic applications,
aliases, intersections, type parameters, and non-reifiable `TypeRef` prefixes
are deferred. Package prefixes are permitted; path-dependent and applied
prefixes are not. This does not
synthesize `TypeTest`/`ClassTag` evidence or implement GADT refinement.
[`typed-patterns`](../crates/dotty-typer/tests/fixtures/typed-patterns)
records the normalized source and typed shape for the supported subset.
The normalized variable and explicit Bind shapes are pinned in
[`variable-patterns`](../crates/dotty-typer/tests/fixtures/variable-patterns).
Literal and stable-value pattern shapes are pinned in
[`value-patterns`](../crates/dotty-typer/tests/fixtures/value-patterns).
Alternative branches use the same selector prototype and retain source order.
Their widened pattern types are folded through the existing bounded branch
join; unsupported relations produce a focused alternative-join error. Binding
patterns in any branch are rejected before they can enter the case scope. The
literal and stable-value source shapes are pinned against Scala 3.9.0 in
[`pattern-alternatives`](../crates/dotty-typer/tests/fixtures/pattern-alternatives).

Extractor applications with a simple identifier, stable selected-value, or
package-qualified object qualifier resolve through ordinary
expression/stable-selection typing, look up exactly one `unapply`, validate
its plain unary method shape, and check
`selector <: input` with the bounded relation. Boolean-result extractors
accept zero nested patterns and lower to `UnApply` with empty pattern and
implicit lists. For the supported Option-like result protocol, the result must
expose parameterless `isEmpty` with Boolean type and parameterless value `get`;
the adapted `get` value type is passed unchanged as the nested pattern
prototype. The typed `UnApply` retains the selector/input prototype as its own
type and the exact selected `unapply` symbol. Nested patterns reuse the
existing case-local binder machinery and may naturally contain another
supported unary extractor.
For TASTy-owned no-term-clause methods, semantic loading represents the
external member as `ByName(result)`; the extractor value boundary consumes that
result type while preserving the canonical symbol signature. Explicit empty
term clauses and other callable shapes remain unsupported. Result-protocol
members use ordinary member-selection precedence, so a direct `Tuple2._1`
bucket hides inherited `Product2._1`; direct overload buckets and incomparable
inherited declarations remain ambiguous.
The pinned Scala 3.9.0 oracles and normalized shapes are recorded in
[`unary-option-extractors`](../crates/dotty-typer/tests/fixtures/unary-option-extractors),
[`boolean-extractors`](../crates/dotty-typer/tests/fixtures/boolean-extractors),
[`selected-extractors`](../crates/dotty-typer/tests/fixtures/selected-extractors),
and [`binary-product-extractors`](../crates/dotty-typer/tests/fixtures/binary-product-extractors).

Product extraction accepts N source arguments when it can discover the
consecutive parameterless value selectors `_1` through `_N`. A direct
`unapply` result must conform to `scala.Product`; selectors are discovered
through ordinary inherited member lookup. If the direct result is not a
product or its selectors do not match the source arity, the Option-like path
checks `isEmpty` and reads selectors from the type returned by `get`, without
using selectors declared by the wrapper. When that fallback is unavailable,
the direct selector-arity error is preserved. The typer probes `_N+1` so a
wider product is rejected instead of silently truncated; a methodic or
otherwise invalid next selector is treated as absent.
Each component is passed to recursive pattern typing in source order and
remains in the existing CaseDef-local binding scope. Missing, ambiguous, or
otherwise unsupported required selectors return a focused extractor error.
The normalized pinned fixture records both direct product and `get` result
shapes.

Zero or multiple nested patterns for scalar Option-like extractors, nonzero
nested patterns for Boolean extractors, missing/ambiguous selected qualifier members,
missing/overloaded Option-like protocol members, and non-Boolean `isEmpty`
return focused extractor errors. Products with missing or nonconsecutive
selectors and source argument counts that do not match the discovered product
arity are rejected explicitly. Tuple source patterns lower through the
canonical `scala.TupleN` companion's generic `unapply`, retaining the selected
extractor identity and recursively typing each component. Empty tuple syntax
is the Unit literal pattern; one-element parentheses remain transparent. A
missing canonical tuple class, companion, or supported `unapply` shape is
reported through `TuplePatternResolutionDeferred`, without synthesizing tuple
symbols. The selector must be compatible with the instantiated tuple input;
disjoint types fail, and relations outside the bounded checker are deferred.
Generic or overloaded extractor APIs beyond the canonical tuple
`unapply`, contextual, erased, repeated, or by-name parameters, `unapplySeq`,
and pattern constraint inference remain unsupported. The
foundation resolution shape is recorded in
[`extractor-foundation`](../crates/dotty-typer/tests/fixtures/extractor-foundation).
Infix pattern syntax remains a separate deferred form and returns
`InfixPatternDeferred`; it is counted independently from ordinary extractor
applications in the pinned corpus audit.

The dedicated `type_case_def` helper in `expression/match_expr.rs` types
supported `CaseDef` nodes independently; `Match` expression typing
is supported for matches whose cases use wildcards, variable patterns, typed
patterns in the bounded subset above, literal patterns, stable-value patterns,
the unary Option-like and N-ary product extractors above, tuple patterns, non-binding alternatives, or explicit
bindings over wildcard, literal, stable-value, and typed wildcard patterns. An explicit binder's info is normally the selector prototype; when
its complete nested pattern is a typed wildcard, its info is narrowed to that
pattern type. The nested pattern retains its own type. It types the
selector once, preserves the selector's own type, and computes the shared
pattern prototype by preserving constants and widening other expression
types. It delegates each case to `type_case_def` in source order and builds a
typed Match with its ordered typed cases. The Match result folds widened case
body types through the same bounded branch join used by `if`: equivalent and
subtype-related values retain the supported branch behavior, while unrelated
values use the current `Type::Or` fallback. This intentionally does not
implement Scala 3.9's general `TypeComparer.lub`; unions are not normalized
beyond the existing relation rules. Nested wildcard matches are supported.

For supported patterns, including unary Option-like extractors, guards are typed after pattern bindings are entered
and before the body, in the same case-local scope. They use canonical Boolean
as the expected type and retain their own typed expression type. Guard types do
not participate in Match result joining. Pattern, guard, and body failures
roll back the case and enclosing Match transaction. Unsupported patterns,
including unsupported tuple resolution and extractor protocols, fail
before guard or body typing. Empty Match nodes and failed case typing return
focused errors, and the enclosing expression transaction rolls back all case
and selector state on failure. The normalized
[`wildcard-case-def` fixture](../crates/dotty-typer/tests/fixtures/wildcard-case-def)
records this typed shape. In pinned Scala 3.9.0,
[`typedCase`](https://github.com/scala/scala3/blob/777528f19a58e794c9954a42f433373472ec57f8/compiler/src/dotty/tools/dotc/typer/Typer.scala#L2383-L2412)
types a pattern with the selector prototype, and
[`assignType(CaseDef, ...)`](https://github.com/scala/scala3/blob/777528f19a58e794c9954a42f433373472ec57f8/compiler/src/dotty/tools/dotc/typer/TypeAssigner.scala#L446-L464)
uses the typed body type for ordinary term cases.
The related [`wildcard-match` fixture](../crates/dotty-typer/tests/fixtures/wildcard-match)
records simple, multi-case, and nested Match shapes and calls out the bounded
join divergence.
The [`guarded-patterns` fixture](../crates/dotty-typer/tests/fixtures/guarded-patterns)
records variable, explicit-bind, literal, stable-value, and wildcard guard
shapes.

## Real-source local-definition audit

Run the pinned Scala 3.9.0 source audit with:

```text
SCALA39_ROOT=/path/to/pinned/scala3 \
  cargo test -p dotty-typer --test local_definition_audit \
  pinned_scala39_local_definition_audit -- --ignored --nocapture
```

The report retains local declaration counters and adds a deterministic
`expression_forms` histogram for the required term-expression shapes in named
method bodies. The histogram follows AST term children before naming or typing
and excludes parameter and type trees, so an early import/classpath failure
cannot hide later expression forms. It prints every supported histogram key,
including zero counts.

`parser_diagnostics` counts parser diagnostic kinds separately. Failed local
methods are attributed to the nearest enclosing root-method failure and
reported as stable buckets with a top-level family: resolution/classpath
environment, parser/namer, unsupported expression syntax/semantics, local
declaration deferral, type relation/inference/completion, or other. For
example, unsupported forms use `UnsupportedExpression::InfixOp` and deferred
block declarations retain their subkind, such as
`LocalBlockDeclarationDeferred::import`. Each failure bucket includes up to
five lexicographically ordered representative source paths. Bucket and
histogram rows sort by count descending, then name.

Resolution/classpath failures remain visible in the report and are grouped
separately from unsupported expression forms. A high resolution-failure count
is evidence about the audit environment or missing semantic inputs; it should
not be read as a count of typer features that need implementation. No corpus
counts are recorded here unless the pinned full audit is run for that change.

## Classpath-backed source typing

Run the integration harness with:

```text
cargo test --test classpath_source_typing
```

The harness exercises the public parser/namer/typer pipeline with a
`ClasspathSymbolResolver` in the root facade test target. This keeps the
production dependency direction unchanged: `dotty-typer` depends on
`dotty-core`, while the facade test target can use both the typer and
classloader. It checks an imported external package/class, classfile-backed
member selection and application, canonical package/class/member ownership,
missing and malformed symbols, ambiguity propagation, and rollback followed
by a successful retry. A companion case hands a package registry produced by
the TASTy unpickler to the classpath resolver and checks that an already
entered class keeps its `SymbolId`.

For Scala 3.9 library objects, the classpath resolver exposes a `ModuleClass`
only when its cached package/object identity validates the object/module pair.
The typer uses that canonical identity for `Source.stdin` and for explicit,
renamed, wildcard, and local imports from `scala.io.Source`; the selected
member remains owned by the module class, distinct from the `Source` companion
class. Source-owned objects keep their namer-provided module scope. Missing or
unvalidated external module identities remain explicit and are never inferred
from a matching `Foo$` spelling. A failing external selection rolls back its
loaded package and object state, and a later valid selection can resolve the
object again.

The session lifecycle is:

1. Create one `SemanticStore` and call `Definitions::bootstrap` once.
2. Parse and name source using one `Packages` registry.
3. Move that registry into `LoadingSession::with_packages` and construct the
   classpath resolver with the same store's `Definitions`.
4. Construct `SourceTyper` with the named source and install the resolver with
   `with_resolver`.
5. After typing, hand the resolver's session to the next adapter with
   `into_session`; use `into_packages` only when that adapter accepts
   `Packages` directly.

The pinned Scala 3.9 collection fixture exercises external generic TASTy
adaptation: `IndexedSeq[A]` retains its class parameter and applied parent
views, and `seq(index)` selects the nearest `apply` declaration when the
inherited `SeqOps` and `Function1` signatures are equivalent. The typed result
retains the exact source `A` symbol, while a non-`Int` index is rejected.
External generic substitution requires the resolver to provide canonical
class-parameter symbols in declaration order and a receiver view with matching
arity; without that metadata, the typer keeps
`ExternalGenericInstantiationDeferred`. Unsupported parent argument shapes
remain explicit `Type::Error` slots rather than being inferred or erased.

## Supported source contract

Block preindexing recognizes a bounded local extension shape: one method with
one explicit receiver parameter, no type parameters, and a `DefDef` body.
Before statement typing, it allocates a typer-owned `EXTENSION` method symbol,
a method-owned scope, and an uncompleted receiver parameter symbol owned by
that method. The original receiver parameter tree remains available through
the same extension-prefix metadata accessor used for namer-owned methods. Local
method completion reuses the preindexed receiver symbol, completes its declared
type, and builds the extension signature from the receiver clause followed by
the method's ordinary clauses. Inferred results are typed in the method scope,
so the receiver is available to the body. During block lowering, a supported
`ExtensionMethods` wrapper becomes one ordinary typed `DefDef` with the
receiver as its first value-parameter clause. The source extension root and
method definition map to the same typed node, and the receiver source tree
maps to its typed parameter.

Selected calls support one lexically visible local extension with the
requested term name, one explicit receiver, a monomorphic method, and ordinary
plain receiver and argument clauses. The resolver searches typer-owned local
extension methods in the active block scopes only; it does not search imports,
packages, companions, implicit scope, or the classpath. An applicable nominal
member on a modeled receiver takes precedence. Local extension fallback runs
only after nominal lookup completes successfully and finds no supported member
candidate, or after a supported ordinary call is inapplicable. Missing class
information is not evidence that a member is absent: the typer preserves that
lookup error and does not try an extension. The fallback checks the local
extension receiver and ordinary arguments, then lowers the call as an
identifier application with the receiver as its first argument clause. A
same-named ordinary local method is not an extension candidate, nested blocks
shadow deterministically, and multiple same-named extension candidates remain
explicitly deferred rather than selecting by allocation or source order.

Primitive `Definitions` provide canonical types but no class member scopes in
the current semantic store. A local extension call on a primitive can resolve
when a completed nominal member index is available and confirms that the
selected name has no ordinary member. Without that information, the typer
preserves `MemberLookup` rather than risking an extension masking a standard
primitive member. This does not model primitive members or external class
members. Unsupported extension group shapes remain
`LocalBlockDeclarationDeferred`; unsupported receiver/signature shapes use
focused `LocalMethodSignatureDeferred` features, and unresolved receiver types
retain the underlying type-resolution error.

For the tested subset, source Typer completion currently supports:

- declared simple, qualified, and applied type references;
- source declarations entered by the namer, including classes, traits,
  parameters, fields, methods, and type members;
- explicit class parents and explicit self types;
- class parameters with explicit types, including `val` accessors;
- method signatures with explicit parameter types and inferred result types,
  polymorphic binders, multiple term clauses, empty clauses, and `using`
  clauses. Inferred results come from the typed method body after expression
  widening, and the typed body is retained for later consumers. Recursive
  inferred results are rejected explicitly, including self and mutual cycles;
- extension-method signatures whose receiver and declared signature are
  supported by the source Typer;
- aliases and bounds represented by the current semantic type model;
- source singleton type trees (`x.type`, stable selections, and `this.type`),
  projected to their resolved `TermRef` or `ThisType`; unstable or arbitrary
  expression paths remain errors;
- source union and intersection trees using exactly `|` and `&`, lowered to
  `Type::Or` and `Type::And` while preserving parser grouping. The pinned
  Scala 3.9.0 fixture is
  [`union-intersection-types`](../crates/dotty-typer/tests/fixtures/union-intersection-types).
  Projection is bounded to 256 recursive source type trees; excess depth
  returns a typed error. Arbitrary infix type operators remain explicitly
  unsupported;
- wildcard arguments in applied source types, projected as
  `Type::Wildcard { bounds }` with canonical `Nothing`/`Any` defaults;
  wildcard capture, variance checks, and inference through wildcard bounds
  remain deferred. Declaration bounds continue to project as `Type::Bounds`;
- ordinary repeated parameter type syntax (`T*`) as `Type::Repeated { element }`
  in parameter info plus the method signature's `varargs` marker. This does not
  model the runtime `Seq[T]` value visible inside a method body;
- class header completion as `ClassInfo`, including its parent list, declared
  members, prefix, and explicit self type where supplied.
- primary constructor signature normalization for a plain constructor.
- direct source parent constructor applications with one plain, uncurried
  primary-constructor clause. The typer resolves the selected constructor by
  its canonical symbol, types the application under the child primary
  constructor's expression context, checks ordinary arity and argument
  conformance, and records the original application and argument trees in
  `SourceTypedIndex`. `ClassInfo.parents` remains a list of parent types; it
  does not carry constructor expressions. Parent arguments cannot read the
  uninitialized child receiver through `this` or unqualified instance members;
  constructor parameters remain directly available. Named arguments to a public
  source primary constructor retain their written-to-formal ordinals, including
  reordered child parameters. Reordering that needs evaluation temporaries is
  unsupported in a parent header. Curried, contextual, erased,
  by-name, repeated, defaulted, generic, secondary, and private parent
  constructors are rejected.
- For an inherited binary member class of a directly applied generic parent,
  the constructor is checked with the outer type arguments of that parent.
  In Scala 3.9.0's `Fractional[T]`, this makes the parameter of
  `extends NumericOps(lhs)` use the enclosing trait's `T`. Its typed
  constructor selection keeps the `Fractional.this` prefix. Inside a subclass
  of `Numeric[Int]`, the inherited conversion takes an `Int`. Passing a
  `Boolean` to `NumericOps` reports the mismatch at the argument.

Expression typing currently includes typed identifiers, stable term selections,
ordinary method application on a direct constructor result, literal expressions,
plain method applications, `New` nodes, and blocks with
expressions, local `val`/`var` definitions with or without explicit types, and
local methods with explicit result types.
Ordinary left-associative term infix calls lower through selected-member
application, including overload selection and generic argument inference. Their
typed shape is a `Select` followed by an `Apply`; the Scala 3.9.0 oracle fixture
is `crates/dotty-typer/tests/fixtures/infix-expressions/InfixExpressions.scala`.
For an unbounded type parameter, a left-associative call can select a member
through an implicit conversion. With the pinned Scala library,
`import Fractional.Implicits.*` makes `x / y` select `infixFractionalOps[T]`,
pass `x` and the in-scope `Fractional[T]` in separate clauses, and call
`FractionalOps./(y)` with result type `T`. The contextual v1 controls compare
this elaboration with explicit conversion calls and with Scala 3.9.0.
For the real `InlineInfoAttribute.read` corpus path, the source typer also
registers the exact canonical `Int.&(Int): Int` method. This bounded increment
does not add the other bitwise overloads, and it does not extend the JVM
backend's existing nine-operation intrinsic subset.
The four supported prefix operators (`!`, `~`, `+`, `-`) select the corresponding
`unary_` member on their operand. The typed shape is a `Select` for a parameterless
method or value member; the operand may be a mutable local. This matches the
pinned Scala 3.9.0 fixture in
`crates/dotty-typer/tests/fixtures/prefix-expressions/`. An empty-parentheses
method requires an explicit argument list in that compiler and is rejected here.
Prefix selection uses the shared zero-argument member path, including inherited
members, applied receiver adaptation, and transparent source aliases. Expected
typing checks the resulting value type after selection; no expected-result
inference is added for overloaded or polymorphic unary members.
Source annotation projection is available as an internal semantic helper for
term expression typing. It recognizes the parser's
`Apply(Select(New(type), <init>), arguments)` shape, resolves the exact
annotation class, and preserves supported literal arguments in source order as
`AnnotationArguments::Known`. The class must derive from the session's resolved
`scala.annotation.Annotation` symbol; missing ancestry is deferred, while a
known unrelated class is rejected. The first slice checks one plain constructor
against numeric and boolean constants and defers unsupported overloads,
argument types, or arity differences where parameter defaults are unknown. It
attaches no fabricated typed constructor tree, so
`Annotation.tree` is `None`; the annotation type is cached in the source type
index and no annotation child is inserted into `SourceTypedIndex`. Projection
is transactional and repeated requests reuse one `AnnotationId`. Term-mode
`Annotated(expr, annotation)` now lowers to an ordinary typed ascription whose
`Type::Annotated` carries that exact ID. Stable term references retain their
singleton type; literals and parameters use the existing expression widening
path. Nested annotations retain source order, and failures roll back annotation,
type, and typed-tree state. `SemanticStore::has_annotation` follows the outer
`Type::Annotated` chain and identifies `scala.unchecked` through its resolved
class symbol and canonical class path; this records identity only and does not
implement warning suppression. Source type-tree annotations and
capture-checking wrappers remain unsupported.
Right-associative infix calls (operators ending in `:`) remain explicitly
deferred because they require Scala's operand rewrite.
It also supports expected-type conformance checks, source type ascriptions, direct
assignments to mutable locals and fields, ordinary `if` expressions over the
supported expression subset, condition-bearing `while` expressions, and local
`return` expressions in methods with an explicit result type.
Expected typing widens the expression type for the existing conformance
relation without changing the child tree's own type; a typed ascription node
carries the projected source type. Assignment requires an exact mutable symbol
reference, checks the right-hand side through expected typing, and produces
`Unit`. Selected field types are adapted to the receiver.

An ordinary source `New` node projects and retains its exact instance type,
including applied type arguments, and reifies its source type tree as a typed
`TypeTree`. Only concrete ordinary classes can be instantiated: traits,
abstract classes, module classes, packages, unresolved/non-class references,
and type parameters are rejected explicitly. Simple aliases and the existing
transparent wrappers are normalized only to discover the class symbol; the
typed `New` keeps the unnormalized projected type. Anonymous-template `new`
is deferred. Constructor discovery reads only the target class's declaration
scope, returns every `<init>` constructor in insertion order, and never walks
parent classes. For a source member class with a single non-polymorphic
constructor clause independent of its own term binder, the application can
keep the enclosing instance. The two factories in `Fractional.scala`
produce `Fractional.this.FractionalOps` and `num.FractionalOps`
respectively. The latter conforms to `Fractional[T]#FractionalOps`
through the declared type of the witness `num`. Different witness paths
remain distinct.

A primary constructor application preserves its constructor
symbol in the typed selection and reuses ordinary method argument checking,
including nested curried clauses. For a generic primary constructor, explicit
type arguments are read from the typed `New` instance type and instantiate the
constructor's exact `Poly` binder by index. Ordinary lower and upper bounds
use the same relation as explicit method type applications, and the
instantiated final result must agree with the instance class and type
arguments. When class type arguments are omitted, a generic primary
constructor can infer them from widened term argument types. Inference uses the
constructor Poly binder and parameter indices, supports matching applied type
constructors recursively, and combines constraints from curried clauses.
Repeated equivalent constraints succeed; conflicts and unconstrained
parameters are errors, without a `Nothing`/`Any` fallback or LUB. The inferred
arguments pass through the same bounds checker and Poly instantiator as other
generic calls. The typed `New` is finalized only after inference succeeds, so
it and the final constructor application retain the same applied instance
type. No synthetic source `TypeApply` is introduced. Primary and secondary
constructors participate in overload resolution. This includes competition
between an inferable generic primary constructor and monomorphic secondary
constructors. With explicit owner type arguments, the instantiated signature
of a generic primary constructor competes with monomorphic secondary
constructors. Candidates are filtered by arity and argument conformance, then
the unique most-specific applicable signature is selected. Ambiguity and
no-applicable errors retain candidate identities and rejection reasons.
Inference for raw generic `new` is supported when a generic primary constructor
wins. If a raw generic `new` selects a secondary constructor, typing is
explicitly rejected because its signature has not been adapted using inferred
owner type arguments. Explicit constructor `using` clauses can contribute
inference constraints. Calls also insert monomorphic contextual arguments in
normalized constructor clause order, including the empty clause generated
for a context-only constructor. Expected-type constructor inference remains deferred.

A secondary constructor in a generic class keeps the enclosing class's type
parameters in its result, for example `C[A]`; those parameters remain owned by
the class and are not rebound as constructor parameters. Scala 3.9.0's pinned
[syntax grammar](https://github.com/scala/scala3/blob/777528f19a58e794c9954a42f433373472ec57f8/docs/_docs/reference/syntax.md#L442-L443)
does not allow a secondary constructor to declare its own type-parameter
clause, so such recovered source is reported as unsupported instead of being
typed as a generic constructor.

An `if` condition is checked against canonical `Boolean`. Both branches are
typed in the same lexical context and retain their own types in the typed AST.
The join widens branch value types, chooses an equivalent/supertype branch
when the supported nominal relation can prove it, and otherwise produces
`Type::Or`. Union subtyping implements only the two recursive rules required by
that join and is bounded by depth and comparison limits. Intersections and
other advanced relations remain explicit unsupported cases. Scala 3.9.0's
`TypeAssigner.assignType(If, ...)` combines the typed branch types with `|`
([pinned source](https://github.com/scala/scala3/blob/3.9.0/compiler/src/dotty/tools/dotc/typer/TypeAssigner.scala#L428-L429));
the focused tests pin this subset's literal widening, nominal supertype, and
unrelated-class union behavior. An omitted source `else` uses the parser's
synthetic Unit tree and follows the same branch typing and join path.

A `while` condition is checked against canonical `Boolean`; its body is typed
as an ordinary expression in the same lexical context, so a block creates its
scope through the existing block path. The body's value is discarded without
a Unit conformance check, and the typed loop has canonical `Unit` type. This
result type matches Scala 3.9.0's `TypeAssigner.assignType(WhileDo)`
([pinned source](https://github.com/scala/scala3/blob/3.9.0/compiler/src/dotty/tools/dotc/typer/TypeAssigner.scala#L476-L477)).
The parser currently represents ordinary loops with a condition; conditionless
loops and `Nothing` results are not part of this source typing contract.

A local `return` follows the semantic owner chain to its enclosing source
method and projects that method's explicit result type through normal method
completion. Its expression is checked against that type, and the typed Return
node has canonical `Nothing` type, matching Scala 3.9.0's
`TypeAssigner.assignType(Return)`
([pinned source](https://github.com/scala/scala3/blob/3.9.0/compiler/src/dotty/tools/dotc/typer/TypeAssigner.scala#L473-L474)).
For a bare source `return`, the parser preserves an absent operand and Scala
3.9.0's `typedReturn` supplies a synthetic Unit literal before expected-type
checking
([pinned source](https://github.com/scala/scala3/blob/3.9.0/compiler/src/dotty/tools/dotc/typer/Typer.scala#L2445-L2473)); the source typer mirrors that behavior. Returns in methods with inferred results and valid explicit `Return.from` targets remain deferred; malformed targets return a focused error. Constructors are outside this contract. Since `Nothing` conforms as the bottom type, a return in one `if` branch leaves the other branch's ordinary result type intact. If the existing bounded conformance relation cannot decide whether the return expression matches the declared result, typing reports a focused unsupported-relation error.

An inferred local
uses the already typed RHS and `widen_expression_type`; it does not repeat
identifier, member, or application lookup. The pinned Scala 3.9.0 source, TASTy,
and normalized typed-tree oracle are in
[`local-value-inference`](../crates/dotty-typer/tests/fixtures/local-value-inference).
They show `val n = 1` as `val n: Int = 1`, while the RHS remains a literal.
Inferred declarations publish the widened type and `var` retains its mutable
flag. The synthetic missing annotation's source `TypeTree` maps to the typed
`TypeTree` that carries the inferred type.
Blocks type their statements in order, preserve the typed Block shape and
source position, and use the final expression's own type without widening it.
Each block allocates an empty scope in `SemanticStore` owned by the current
semantic expression owner; nested blocks push nested scopes. A block-local
import is retained as a typed `Import` statement, then becomes active for later
statements. Nested blocks inherit active outer imports, but imports declared in
them do not leak outward. Local import state is typer-owned and rolls back with
failed expression transactions. Explicit, wildcard, renamed, and hidden
selectors reuse source-import resolution for term and type names. Before typing
statements, each block pre-enters its direct local method headers in source
order. A local method receives a typer-owned `Method` symbol and a distinct
method-owned scope; the local method index retains its source tree, scope, and
enclosing block expression context without modifying `SourceSemanticIndex`.
This makes forward references and same-name overload buckets visible during
name lookup. Local methods with explicit result types complete generic,
curried, ordinary, implicit, and contextual parameter clauses through the
shared method-signature builder. The bounded local extension subset supports
one non-contextual receiver clause and methods without extension type
parameters or right-associative names; its receiver is completed through the
same builder. Type parameters and term parameters receive
typer-owned symbols in the method's distinct scope, with source-tree identity
and the declaration site's lexical type context retained without changing
`SourceSemanticIndex`. Forward calls can complete and use these signatures on
demand; overload selection uses the shared application resolver. The typed
`DefDef` retains its type parameters and each term clause. Local methods can
infer plain, generic, and curried result types from their typed bodies. Generic
results are rebound to the final `Poly` binder, and the synthetic source result
`TypeTree` maps to a typed node carrying that result. Forward calls can trigger
inference before the definition statement. Self and mutual inferred-result
cycles fail deterministically and roll back completion state; an explicit
result type can break a mixed recursive cycle, as confirmed against the pinned
Scala 3.9.0 compiler by
[`explicit-breaks-inference-cycle.scala`](../crates/dotty-typer/tests/fixtures/local-method-results/explicit-breaks-inference-cycle.scala).
Local by-name parameters in explicit local method signatures now use the
shared method-signature builder, which projects them as `Type::ByName` and
preserves the same parameter symbol in the method scope and body. Mixed
ordinary/by-name clauses and an inferred-result path are covered by focused
tests. A value reference keeps its `TermRef` to the parameter symbol, while
value widening unwraps the parameter's `Type::ByName` to its result type so
the method body can be checked against its declared result or infer that
result type. Parameter-dependent result types, erased parameters, higher-kinded
and aliased type-parameter bounds, and unsupported parameter modifiers remain
explicitly deferred. Inline parameters on local `inline` methods retain
`SymbolFlags::INLINE` and use the shared method-signature builder; the same
parameter on a non-inline local method remains deferred. Inline expansion is
not implemented.
Bounded non-polymorphic applications accept by-name
formals by checking each argument against the formal's result type while
retaining `Type::ByName` in the method signature. The typed `Apply` retains the
original typed argument expression; the typer does not synthesize a thunk or
change runtime evaluation semantics. This works for local calls and ordinary
resolved method signatures. Generic by-name inference and overload sets with
by-name candidates remain deferred; erased and repeated parameters retain
their existing application deferrals.

The #899 profile recorded 14 `LocalMethodSignatureDeferred` first-blocker
observations: 8 by-name observations (2 direct origins and 6 inherited
siblings) and 6 parameter-modifier observations. After #900 and #902, the
supplemental Scala 3.9.0 corpus audit records zero signature observations. The
8 by-name observations moved past the signature guard in #900; all 6
parameter-modifier observations (one direct origin and five inherited
siblings in `MegaPhase.scala`) moved past it in #902 by accepting the existing
`Inline` symbol flag. The audit was run twice with JDK feature release 21 and
the pinned Scala source/artifact inputs; normalized output matched
byte-for-byte. The two direct by-name origins, `instantiateCFT` and `cases`,
still have `ImportQualifierNotFound` as their first blocker. Their applications
remain behind the enclosing blocker, so the audit does not observe
`ByNameApplicationParameterDeferred` at those sites. #901 removes that failure
for the bounded local-call fixture. No additional local methods became fully
typed in the full corpus audit. Parameter-dependent results, erased
parameters, and other unsupported modifiers remain covered by focused
unsupported-case fixtures. These profile results are blocker movements, not
semantic success.

The #901 application audit keeps the corpus and focused fixture results
separate. Before #901, the `ByNameCall.scala` local-call fixture produced one
`ByNameApplicationParameterDeferred` failure; after #901 it produces zero and
its local method types successfully. The two direct by-name corpus methods
still have `ImportQualifierNotFound` as their first blocker, so zero corpus
calls reach application typing before or after this change. This increment
therefore moves one focused fixture past the application blocker and no corpus
method past its enclosing blocker.

### #903 local-method hardening and audit

The focused regression family now covers a generic local method with a
by-name parameter, two nested same-name generic methods with separate
parameter scopes and owners, and a forward call completed from a pre-entered
by-name signature. Failure coverage includes missing-type projection inside a
by-name formal, a late local method body mismatch after signature completion,
by-name application argument mismatch with deterministic rollback, and the
selected #902 inline parameter failure path. The nested fixture checks that
each method's parameter retains `Type::ByName` over its own type-parameter
symbol and that method signatures rebind the result to the correct `Poly`
binder. Generic by-name application inference and by-name overload candidate
selection remain explicitly deferred.

The pinned Scala 3.9.0 audit was rerun twice with JDK 21; normalized output
matched byte-for-byte and is unchanged from the post-#902 corpus profile. The
14 `LocalMethodSignatureDeferred` observations from the #899 baseline remain
at zero. `ByNameApplicationParameterDeferred` remains zero in the pinned
corpus because neither direct by-name origin reaches application typing;
the focused by-name call fixture also has zero such failures. Both direct
by-name origins and all six selected inline rows still stop at
`ImportQualifierNotFound`, and the full corpus types 0 of 3,297 local method
definitions. These are explicit blocker outcomes, not semantic success. The
full-corpus audit does not report `RecursiveInferredMethodResult`; focused
self- and mutual-recursion tests still pin its deterministic error and
rollback behavior. The
current Typer ranking and evidence-based next-slice recommendation are in the
[corpus audit](typer-classpath-corpus-audit-3.9.0.md#933-hardening-result-and-next-sprint-recommendation).

Ordinary repeated parameters use `Type::Repeated` in parameter symbol info and
the shared method-signature builder's `varargs` marker; references to them in
method bodies remain deferred. A method body is typed in a method
context that composes the declaration-site lexical context with the
method-owned parameter scope. Its RHS is checked against the explicit result
type, and the typed `DefDef`, typed type and value parameter definitions,
result `TypeTree`, and RHS are retained with source mappings. The definition
tree type is a `TermRef` to the exact local `Method` symbol. Explicit
recursion, forward calls, and reads of enclosing locals are supported. Nested
method headers are indexed only by their own block. The block scope, local
method and parameter symbols/scopes and metadata, typed nodes, local symbol
mappings, and source mappings are rolled back when any part of the enclosing
block fails. Failed signature completion also leaves the local method's
pre-indexed scope and missing info intact. A local `val` or
`var` with a source-written type
shadows outer bindings throughout the statement sequence, including its own
initializer; a reference to the local while it is being initialized reports a
recursive initializer error. Explicitly typed initializers are checked against
their declared types. Inferred initializers are typed before the new local is
entered, so they resolve an outer binding of the same name or report ordinary
name lookup failure. Unsupported methodic, bounds, incomplete, and other
non-value inferred infos return a focused error. Both typed explicit and
inferred locals are entered with one stable symbol identity; a later failure in
the block rolls back local symbols, source mappings, and typed nodes.

Unqualified calls can resolve one ordinary public, concrete method declared
directly on a single source superclass in another file. The superclass header
must be complete in the shared store. A missing method signature is reported
as `MemberTypeUnavailable` for the provider symbol. Overloaded inherited
methods in this lookup remain deferred. Local values and parameters retain
precedence over the superclass member.

Local value symbol flags use the shared `dotty-core::source_modifier_flag`
mapping, with a bounded Typer policy for the source forms measured by #929.
`var` preserves `MUTABLE`, and `final val` preserves `FINAL`; the supported
PatDef path applies those flags to each exposed final binder while generated
aggregate temporaries retain only `SYNTHETIC`.

#931 types direct block-local `implicit val` declarations and named local
`given` declarations through the common local-value path. They preserve
`IMPLICIT` or `GIVEN` and any source/Namer modifiers (named givens in the
measured source carry `FINAL | LAZY`). Explicit references after the
declaration use ordinary local-scope lookup. Contextual declarations enter the
scope only after their initializer and type checks succeed; their initializer
does not see the new local as already initialized. Anonymous local alias givens use the same type-derived names as member givens;
the local symbol and typed declaration carry the invented name. The preserved
`LAZY` flag on named givens does not enable general lazy-value typing or runtime
lowering. Local contextual and lazy values with source annotations or explicit
visibility modifiers return `LocalValueMetadataDeferred` before symbol
allocation, because the bounded typed local-value node does not yet preserve
those metadata fields.

#932 also types direct local `lazy val` declarations with inferred or explicit
types through the common local-value path. The symbol carries exactly `LAZY`
(not `MUTABLE`), and ordinary explicit reads after the declaration resolve to
that symbol. Type inference, explicit expected-type checking, and nested-block
shadowing use the ordinary local-value rules. Source Typer emits no lazy
initialization state or runtime-lowering trees. Other modifier combinations,
including lazy pattern definitions, remain deferred.

The checked-in fixtures under
`crates/dotty-typer/tests/fixtures/local-lazy-values/` were compiled with the
pinned Scala 3.9.0 compiler. Inferred direct and mutual lazy cycles report E045
(`Recursive lazy value … needs type`); explicitly typed direct self-reference
compiles with an infinite-loop warning. Explicitly typed forward reference to a
later lazy value compiles. This Typer increment conservatively returns
`RecursiveLazyLocalValueInitializer` for direct self-reference in either type
form because it does not model Scala's cycle inference or warning analysis.
Forward references from an earlier local lazy initializer to a later lazy
declaration are supported when every direct statement in the containing block
is a local `lazy val`. Explicit target types are available when the block is
preindexed; inferred target types are completed on demand, including acyclic
chains of inferred lazy values. A cycle encountered while inferring a forward
target returns `RecursiveLazyLocalValueInitializer`, and chains deeper than 64
inferred targets return `InferredLocalLazyTypeDepthExceeded`. Mixed blocks
retain declaration-order behavior; this prevents later lazy declarations from
becoming visible across eager initialization barriers or local method
declarations. The pinned Scala 3.9.0 fixture `Forward.scala` covers explicit
and single inferred forward references. A separate Rust regression covers an
acyclic chain of inferred targets.

The frozen classpath corpus profile records three inferred local lazy values
across two declarations and two files, but those rows stop at enclosing
resolution/classpath blockers before the declarations are typed. This focused
change therefore has no measured corpus uplift; the full typer corpus result
remains 0 / 3,297 fully typed local methods.

Named local contextual values participate in omitted argument search, including
lookup initiated by the supported library helpers and contextual consumers. `inline val` declarations and lazy pattern
definitions remain deferred. Recursive inferred lazy initializers remain
unsupported and report `RecursiveLazyLocalValueInitializer`; the acyclic
forward-reference subset is described above.
Unsupported modifiers, duplicate modifiers, and unsupported or inconsistent
modifier sets return `LocalValueModifierDeferred` with the source tree and
complete modifier set.

#933 hardens these slices with a mixed block containing ordinary, implicit,
lazy, and mutable locals. The regression checks declaration order, exact
modifier flags, lexical references between declarations, assignment to only
the mutable local, and that lazy typing adds no lowering trees. Contextual
application remains unsupported. The audit retains all 21 #929 observations
across 14 declarations and 8 files, including the remaining `inline val`
deferral. The cohort has no `PatDef` observations, so none moved into a
PatDef-specific blocker. None of the 3,297 corpus local methods fully type;
16 cohort rows now stop at `ImportQualifierNotFound`, and the pinned resolver
materializes no external member symbols. The next bounded semantic slice
recommended from the refreshed profile is `UnsupportedTypeTree::FunctionWithMods`;
the corpus audit compares it against anonymous classes, remaining local
declarations, and the separate classpath resolution gate.

### Local-definition source audit v1 (historical)

The first-generation audit scanned the pinned Scala 3.9.0 `library/src` and
`compiler/src` trees and tried source typing for named method bodies that
contain local definitions, without a real classpath resolver. Its command was:

```text
SCALA39_ROOT=/tmp/scala3-3.9.0 \
  cargo test -p dotty-typer --test local_definition_audit --locked \
  -- --ignored --nocapture
```

The corpus contains 1,236 Scala files at source revision
`777528f19a58e794c9954a42f433373472ec57f8`. The audit identifies local
declarations from block statement lists, so members of a local class are not
misclassified as enclosing-method locals. At this typer revision, it found
23,218 local declaration nodes: 19,020 local values, 3,778 local methods, 36
local type definitions, 74 local classes, 58 local objects, 228 local imports,
and 24 pattern bindings found by traversing local pattern definitions. No local
method body typed successfully in this source-corpus run (0/3,778). This
conservative corpus number measures methods for which an
enclosing named method body can be typed as a whole without the classpath/session
loader; it does not contradict the focused local-method regressions, which type
supported examples against their complete in-memory source context.

The five largest local-method failure categories were `ImportQualifierNotFound`
(2,046; `BCodeBodyBuilder.scala`, `BCodeHelpers.scala`, `BCodeSkelBuilder.scala`,
`BCodeUtils.scala`, `BTypeLoader.scala`), `UnsupportedExpression` (572;
`BCodeBodyBuilder.scala`, `BCodeSkelBuilder.scala`, `BCodeSyncAndTry.scala`,
`BTypes.scala`, `GenBCode.scala`), `NoSuccessfulEnclosingMethodTyping` (483;
`BackendUtils.scala`, `GenericSignatureVisitor.scala`, `BoxUnbox.scala`,
`Desugar.scala`, `TreeInfo.scala`), `LocalBlockDeclarationDeferred` (272;
`ScalaPrimitives.scala`, `BCodeBodyBuilder.scala`, `BCodeHelpers.scala`,
`BackendUtils.scala`, `ClosureOptimizer.scala`), and
`NamerError::InvalidVisibilityQualifier` (127; `TypeComparer.scala`,
`ProtoTypes.scala`). The audit reports stable sorted buckets and representative
paths. Its fixture tests repeated-run determinism and excludes local-class
members from the enclosing method's local-definition counts.

This result is retained for historical comparison. The classpath-backed
second-generation run below supersedes its missing-classpath limitation and
is the current audit reference.

### Classpath-backed Scala 3.9.0 source audit

The second-generation audit uses the same pinned `library/src` and
`compiler/src` roots and runs the real `ClasspathSymbolResolver` through the
integration path validated by #580. Each Scala source file is one isolated
audit unit with one `SemanticStore`, one `Definitions`, source packages seeded
into one `LoadingSession`, and (when the file has target methods) one
`SourceTyper`; the resolver session is shared throughout that unit. A single
read-only classpath index is shared by the units. Per-file read, parser, namer,
and typing failures are captured without stopping the corpus run. Per-file
stores prevent unrelated source declarations from affecting each other's
IDs. The audit counts resolver requests and outcomes; the classloader also
offers an explicit, opt-in dependency-load profile that is disabled by default
and kept separate from semantic success counters. Session cache reuse across
files is not counted because stores are intentionally independent.

Regenerate the checked report with one full audit run by default:

```sh
SCALA39_ROOT=/path/to/scala3-3.9.0 \
JAVA_HOME=/path/to/jdk-21 \
SCALA39_JDK_RELEASE=21 \
tools/typer-classpath-corpus-audit/run
```

To verify determinism, pass `--verify-determinism`; this runs the full audit a
second time and compares the normalized reports byte-for-byte:

```sh
SCALA39_ROOT=/path/to/scala3-3.9.0 \
JAVA_HOME=/path/to/jdk-21 \
SCALA39_JDK_RELEASE=21 \
tools/typer-classpath-corpus-audit/run --verify-determinism
```

The script rejects a Scala checkout whose `HEAD` is not
`777528f19a58e794c9954a42f433373472ec57f8`. It constructs
`SCALA39_CLASSPATH` itself from these pinned Maven artifacts under
`COURSIER_MAVEN_ROOT` (default
`$HOME/.cache/coursier/v1/https/repo1.maven.org/maven2`):

- `org.scala-lang:scala3-library_3:3.9.0`;
- `org.scala-lang:scala-library:3.9.0`;
- `org.scala-lang:scala3-compiler_3:3.9.0`;
- `org.scala-lang:tasty-core_3:3.9.0`;
- `org.scala-lang:scala3-interfaces:3.9.0`;
- `org.scala-lang.modules:scala-asm:9.9.0-scala-1`;
- `org.scala-sbt:compiler-interface:1.12.0`;
- `org.scala-sbt:util-interface:1.11.5`.

The explicit `JAVA_HOME/jmods` plus those jars are the complete classpath
inputs; ambient `CLASSPATH` is ignored. The corpus checkout's `out/` is empty,
so the pinned published library/compiler jars provide compiled Scala symbols.
The script runs the ignored corpus test twice, extracts only its normalized
report section, compares the sections byte-for-byte, and then writes
[`typer-classpath-corpus-audit-3.9.0.md`](typer-classpath-corpus-audit-3.9.0.md).
In the recorded environment (OpenJDK 21.0.8), the profile-enabled audit test took
about 173 seconds per run; peak memory was not measured. Determinism
verification runs it twice, so it takes about six minutes on this worker. The
normal workspace test suite skips this audit.

The report keeps v1 counts and shows deltas, exact
`UnsupportedExpression::<AST kind>` and
`LocalBlockDeclarationDeferred::<kind>` buckets, method-body structural AST
counts, parser/namer/recovery separation, up to five deterministic representative
paths per bucket, and a top-ten list of Typer-owned first blockers with
per-bucket scope notes for the top five. `NoSuccessfulEnclosingMethodTyping`
is reported as a downstream count and excluded from semantic-gap ranking.
Classpath-resolution buckets are also reported separately and excluded from
the Typer-semantic ranking so missing external symbols cannot masquerade as
Typer features.

Issue #973 extends JVM classfile signature lookup to enclosing non-static
member-class scopes. Method parameters shadow the current class, and class
parameters shadow progressively more distant enclosing classes; static nested
classes stop that lookup. The regression uses real JDK 21
`ClassSpecializer$SpeciesData` bytes and confirms its `key` field references
the canonical `K` parameter symbol owned by `ClassSpecializer`. In two
byte-identical pinned-corpus runs, the #972 cohort's 163 unresolved type
variable errors across 30 requested roots falls to zero. Total member
resolution errors fall from 452 to 347, while external member requests move
from 7,802 to 7,895 as resolution reaches further. One ordinary function-type
row moves from `SymbolResolution` to the deeper `ImportQualifierNotFound`
blocker; this is resolution movement, not a claim that the affected method now
types successfully. At that #973 checkpoint, 342 unresolved Scala TASTy
supertypes remained. #974 resolves the shared `scala/Function1` parent
reference and reduces the remaining cohort to 212 errors across 26 classes and
51 files; member-resolution errors fall from 347 to 217 while requests rise
from 7,895 to 8,070 as resolution proceeds further. The detailed report
records the fixed roots, newly exposed failures, and per-parent TASTy shape
details, along with the still-blocked broader classpath gate.

The source Typer consumes the classpath symbols produced by the classloader;
it does not reproduce Scala's default imports while decoding a binary
supertype. The TASTy decoder uses compiled package/owner references, including
shared address targets, as the authority for a parent's binary name. If the
compiled reference cannot establish that identity, class loading remains an
explicit unresolved-supertype error rather than guessing from the source
package. See the classloader section of the pinned audit for the Scala 3.9.0
shape breakdown and residual cohort.

The `local_patdefs` section profiles source `PatDef` shapes, binders, and
typed outcomes inside named method bodies. Outcomes are grouped by
immutable/mutable/lazy form, binder count, root pattern family, inferred vs
explicit type, and final Typer failure bucket, with occurrence and file counts.
The supported Scala 3.9 subset is strict inferred local `val`/`var` definitions
with one source pattern and zero or more supported binders. Mutable final
binders use ordinary local symbols flagged `MUTABLE` and work with the existing
assignment path; `final` flags apply to exposed binders independently. Non-lazy
zero-binder `var` patterns preserve the effect/check
expression and introduce no symbol, matching the pinned `Desugar.makePatDef`
contract. `lazy` and other unsupported modifier forms use the focused
`LocalValueModifierDeferred` error; explicitly typed forms use focused PatDef
deferrals;
unsupported tuple, infix, extractor, or typed-pattern behavior keeps its
downstream specific error. The complete lowering and identity contract is
pinned in [`typer-patdef-lowering-3.9.0.md`](typer-patdef-lowering-3.9.0.md).

This `local_patdefs` inventory is distinct from the exact
`LocalBlockDeclarationDeferred::val/var definition` first-blocker cohort.
Issue #929 profiles that cohort by the declaration tree reported by the
block-typing error. The pinned Scala 3.9.0 audit finds 21 observations across
8 files, representing 14 distinct declarations; all are modified `ValDef` AST
nodes, with no `PatDef` rows. Repeated sibling-method observations
are kept separate from distinct declarations in the generated corpus report.

The #581 baseline resolved 1,965 packages from the classpath, reused 5,025
source packages, and materialized no external classes or members (3,884
unresolved member requests and 91 resolver errors). The #610 rerun resolves
2,530 external packages and reuses 6,406 source packages. It materializes one
external class, but no non-class members: the resolver records one successful
member request because that result is the class symbol itself. It records
5,070 unresolved member requests, 116 errors, 25 distinct packages, one class,
and zero members. This does not meet #610's real external class/member
materialization gate.

The previous `java/lang/Object` / `java/lang/Class` circular-load failures are
gone. Remaining resolver errors are dominated by JDK classfile signatures
whose generic references cannot be resolved (`K` in
`java/lang/invoke/ClassSpecializer$SpeciesData`), which cascade through
`Object` and reflection types (80 errors), plus 34 published Scala TASTy files
whose supertype references cannot be resolved to names. Thus the measured
classloader limitation is now unresolved JDK generic-signature variables and
Scala library TASTy supertypes. The updated audit records this as a blocker;
it does not claim that the #605/#606 resolver integration gate passed.

### #975 package type and member materialization

After #973–#974, a package `TypeRef` plus a unique type name can load a
classpath class into its canonical package/session identity. The pinned
Scala 3.9/JDK 21 audit reports 358 class-symbol successes across 29 classes
(125 first loads and 233 same-file session reuses), while non-class external
member successes remain zero. The current corpus records 7,493 unresolved
external member requests and 217 loader errors. Thus class identities now
materialize in the corpus, but the enclosing source methods still do not
reach successful external-member typing.

Focused real-artifact tests cover the lookup boundary that the corpus does not
exercise: the checked-in JDK 26 `DayOfWeek.class` resolves from `java.time` and
exposes `getValue`; the pinned Scala 3.9 `scala.io.Source.tasty` resolves from
`scala.io`, exposes `getLines`, and reaches inherited `isEmpty` through normal
Typer parent lookup. Identity, completed `ClassInfo`, declaration scope, and
repeated-request reuse are asserted. The JDK class's transitive dependencies
are small synthetic stubs, so this test requires no installed JDK.

Package term requests remain unresolved unless an authoritative module
identity is already present. Existing incomplete source classes are not
replaced by classpath duplicates because there is no safe in-place completion
contract. Applying external generic receiver arguments uses ordered canonical
class-parameter metadata; missing metadata or malformed arity remains a
focused deferred/error boundary. Resolver failures roll back store and session
state, and retries remain covered by the classloader and source-typing tests.
Frozen cohort outcomes and the unchanged full pinned report are recorded in
the #975 section of
[`typer-classpath-corpus-audit-3.9.0.md`](typer-classpath-corpus-audit-3.9.0.md).

### #1020 deferred classloader member identities

Classloader completion now keeps superclass/interface parents eager while
using canonical identity shells for member descriptors, generic signatures,
bounds, annotation identities, and bounded named/applied TASTy member types.
A completed external class may contain `TypeRef`s to classes whose info is
still `Missing`. This issue does not add on-demand completion to Typer member
lookup (#1021) or direct resolver access (#1022). Callers needing those members
must currently complete the referenced class explicitly. Existing #975/#976
corpus measurements remain historical evidence; new shell/completion counters
are available for the follow-up #1023 audit.

### #1021 on-demand external ClassInfo

Nominal member lookup now offers external Missing class identities to the
resolver's bounded `complete_class` hook. Current source classes keep their
source completion path. Declined/unowned identities retain
`ClassInfoUnavailable`; recognized completion errors use
`ExternalClassCompletion`, and reported success is checked for valid class
identity, ClassInfo, and declarations. Applied receiver views remain attached
to candidates; the typer substitutes them only when the resolver supplies
ordered canonical class-parameter metadata.
A parent shell is completed only when lookup visits its inheritance branch;
classpath loading itself still eagerly completes direct hierarchy parents.

Completion participates in the existing expression/lookup transaction:
pre-existing shells return to their prior info on failure, newly created
symbols are removed, and retry preserves canonical identities. Focused source
fixtures select fields through member shells and inherited fields through a
shell receiver, with exact byte-read order and rollback assertions. This hook
is limited to resolver-owned external classes; direct resolver member-prefix
completion is documented in #1022 below; the full CompletionId engine remains
separate work.

### #1022 direct members through external shells

Direct resolver requests now complete owned Missing class prefixes atomically
before searching their declaration scopes. Applied and ThisType forms are
supported, while Explicit requests target only their stated owner. Missing
members and ambiguous Unique requests undo any completion caused by that call;
errors retain focused resolution failures. Source-owned Missing prefixes stay
unresolved and package-term/object materialization remains a separate boundary.
Generic receiver substitution and overload ranking are unchanged.

Source regression coverage uses local imports of a static JVM field through a
pre-existing shell: a later expression error restores the shell and removes
member symbols and typed mappings, and retry succeeds. Real checked-in JDK 26
DayOfWeek and pinned Scala 3.9 Source fixtures cover direct member requests.
Audit counters distinguish member declaration kinds, successful requests after
shell completion, canonical prefix/member keys, and completed-prefix reuses.
The [frozen #976 attribution](typer-deferred-prefix-cohort-3.9.0.md) finds no
eligible external shells among its incomplete-prefix rows; it does not infer
current corpus improvement or changes to all ImportQualifierNotFound rows.

### #976 classpath audit and transaction hardening

The final pinned Scala 3.9/OpenJDK 21.0.8 audit was run twice and the normalized
reports matched byte-for-byte. It retains the #972 request-shape cohorts,
#973 generic-signature regressions, #974 TASTy parent rows, #975 class/member
gate, and frozen #946/#826–#829/#856–#858/#880/#899/#929 cohorts. The source
typing retry regression now also checks the semantic-store checkpoint, typed
tree and source-type mappings, package links, declaration scopes, and the
reloaded class identity after rollback. Local methods remain 0/3,297; the
largest first blocker is `ImportQualifierNotFound` at 2,908 observations in
277 files. This remains classified as resolution/classpath environment, not a
Typer semantic success or failure.

The audit now records resolver requests in order for each enclosing method
attempt and extracts the exact qualifier path for `ImportQualifierNotFound`.
For imports, the cause is attributed to the last failed request matching that
path; unrelated requests in the method are excluded. Other resolution
first-blockers require a single distinct failed resolver target/outcome to
receive a cause. Missing or ambiguous correlations are reported as `unknown`
with candidate causes and targets. The generated table includes counts, files,
distinct targets, target examples, and successfully materialized prefix
classes for `ImportQualifierNotFound`, `SymbolResolution`, `TypeNameNotFound`,
`MemberLookup`, and `TermNameNotFound`.

The external class gate remains at 358 successes across 29 class identities;
external non-class member successes remain zero, with 7,493 unresolved member
requests and 217 load errors. Package-term lookup accounts for 2,749
unsupported outcomes across 80 distinct request keys in 115 files even though
type-side resources exist for 2,212 requests (51 keys) and companion `$`
resources exist for 2,196 requests (46 keys). Resource presence does not yet
provide a canonical module identity, so these are evidence for a bounded
package term/object implementation, not permission to guess one.

Opt-in dependency profiling observed 958 top-level class loads. Median nested
dependency depth was 0, p95 was 140, maximum was 141, and the largest single
request reached 1,048 distinct classes. The largest profile roots are
`dotty/tools/io/AbstractFile` requests from classpath and TASTy operations.
This skew is evidence that eager transitive loading has a pathological tail;
the single next sprint recommendation is lazy/deferred dependency completion,
with the profile used to bound and verify the reduction. Semantic ranking stays
separate: `AnonymousClassInstantiationDeferred` remains the largest individual
Typer-owned semantic gap at 32 observations in 15 files. The full normalized
metrics, deterministic top-root list, frozen cohort rows, and source-state
provenance are in the [#976 audit report](typer-classpath-corpus-audit-3.9.0.md).

For the #610 feature comparison against #581, first-blocker counts moved from
146 to 0 for `UnsupportedExpression::Parens`, 146 to 0 for
`UnsupportedExpression::InfixOp`, and 139 to 0 for
`LocalBlockDeclarationDeferred::import`. The complete rankings and the next
first errors are recorded in the linked report. These are reachability and
first-error movements, not by themselves proof of semantic completion. Two
`RightAssociativeInfixDeferred` sites remain; ordinary left-associative infix
blockers are gone. The latest pinned audit after #682 records 7,437 structural
Match nodes and 21,736 cases (2,111 guarded). Its root histogram includes
4,648 wildcards, 1,145 variable identifiers, 1,735 stable identifiers, 623
stable selections, 1,365 literals, 5,384 typed variables, 380 typed
wildcards, 443 alternatives, 479 tuples, 4,282 extractor-looking Apply
roots, and 468 infix roots. These are source-corpus counts, not counts of
expressions that the Typer supports.

The expanded isolated case probes type 212 wildcard and 30 variable/bind
cases. No other case family or extractor protocol succeeds under this
classpath and enclosing-method context; the audit still materializes zero
external class/member symbols. This is an environment/coverage limit, not
evidence against the focused extractor, alternative, and tuple tests. The
probes record first error variants, tuple-resolution subcategories,
successful protocols, and representative files. Infix patterns are counted
as explicitly deferred. The report keeps method-level Match blockers separate
from isolated-case failures and the global semantic-gap ranking. See the
[normalized audit report](typer-classpath-corpus-audit-3.9.0.md) for current
counts and the next-increment recommendation.

The #720 rerun snapshot used the same pinned revision, JDK 21, corpus roots,
and classpath; two normalized runs matched byte-for-byte. At that snapshot,
the #715 baseline's 107 unsupported type-tree first blockers in 36 files had
fallen to 26 in 10 files. The remaining snapshot counts were `Function` (11
in 7 files), `FunctionWithMods` (13 in 2 files), and ordinary annotated types
(2 in 1 file). Those figures are retained as historical #720 measurements.

The latest #738 rerun still uses the pinned Scala revision, JDK 21, corpus
roots, and classpath, and its two normalized runs matched byte-for-byte. It
records 28 unsupported type-tree first blockers in 12 files: `Function` (12
in 8 files), `FunctionWithMods` (13 in 2 files), and ordinary annotated types
(3 in 2 files). Wildcard/bounds, union, intersection, singleton, and repeated-
type blockers remain zero. The current global leaders are local pattern
definitions (87 in 23 files) and `PrefixOp` expressions (66 in 23 files). The
independent structural inventory records source prevalence and file counts
even when an earlier error prevents projection. The audit recommends a
transactional local pattern-definition slice as the next main increment;
function types, refinements, type lambdas, match types, and annotation/capture
syntax remain separate candidate families. See the [latest normalized audit
report](typer-classpath-corpus-audit-3.9.0.md) for detailed counts and
prerequisites.

The #772 rerun uses that same pinned Scala revision, JDK 21, corpus roots, and
classpath; two independent report generations, each internally checked for
determinism, matched byte-for-byte. The generic `UnsupportedExpression::PrefixOp`
and term `UnsupportedExpression::Annotated` first-blocker buckets are both
0, down from 66 / 23 files and 64 / 14 files. This records blocker movement,
not corpus semantic success: no local method fully typed, and external member
materialization remains zero. The source inventory contains 4,529 prefix
operators and 401 term `Annotated` nodes. Prefix operator counts are `!` 4,327,
`+` 1, `-` 104, and `~` 97; operator-specific successes and
`@unchecked`-like uses are not attributed by this first-blocker workflow. The
refreshed top semantic blocker is `MissingDeclaredType` (34 in 15 files), with
anonymous class instantiation (32 in 15 files) and local extension methods
(25 in 5 files) next. The audit recommends a focused local extension slice
because it has a bounded owner and reuses existing extension receiver
metadata; classpath materialization remains a separate reachability gate. See
the [#772 normalized report](typer-classpath-corpus-audit-3.9.0.md) for the
global ranking, representative paths, first-error counts, and candidate
analysis.

The previous wildcard-only report recorded 1,666 Match first-blocker methods,
2,151 Match nodes, and 6,615 cases. It stopped at `Match`, so downstream
pattern counters below were not reached in that snapshot. The current
collector includes the typed-pattern relation/runtime-test errors added by
later increments; its 284 first-blocker methods are therefore a broader error
inventory, not a strictly like-for-like total.

| First blocker | Previous report | Current report | Movement |
| --- | ---: | ---: | --- |
| `UnsupportedExpression::Match` | 191 | 0 | -191 |
| Unsupported variable identifier pattern | 0 observed | 0 | remains absent |
| Binding-body unsupported pattern | 0 observed | 6 | now exposed downstream |
| Literal pattern type mismatch/relation | 0 observed | 0 | none observed |
| Stable-identifier pattern relation deferred | 0 observed | 9 | now exposed downstream |
| Guard-specific deferred/error bucket | 0 observed | 0 | none observed |
| Typed-pattern runtime-test deferral | 0 observed | 155 method blockers; 9 local-def failures | now exposed downstream |
| Typed-pattern relation deferral | 0 observed | 31 method blockers | now exposed downstream |
| Typed-pattern mismatch | 0 observed | 0 | none observed |
| Match-case result widening/join errors | 0 observed | 0 | none observed |

The current values count first errors, not every occurrence in every method;
the isolated case probes separately find 450 runtime-test, 43 relation, and
258 type-tree projection deferrals. `UnsupportedExpression::Match` and
unsupported variable identifier patterns have ceased to appear as first
blockers; the remaining errors point to concrete pattern families and
selector adaptation.

### Extractor-pattern support and remaining audit scope

The normalized extractor profile contains 4,282 extractor-looking root
patterns. It sees 5,970 extractor roots: 5,534 simple identifiers and 436
selected extractors. Argument arities remain concentrated at one (2,409) and
two (2,823), followed by three (467); the profile also sees arities through
22. It found no type-applied extractor, sequence wildcard, or named pattern
argument. There are 468 infix roots and 780 infix forms including nested
ones. Representative files include
`compiler/src/dotty/tools/backend/jvm/opt/BoxUnbox.scala`,
`compiler/src/dotty/tools/dotc/ast/Trees.scala`, and
`compiler/src/dotty/tools/dotc/cc/SepCheck.scala`.

Scala 3.9.0 source inspection and `-Vprint:typer` on a small pinned compiler
fixture show that a source `Apply` extractor pattern is not typed as an
ordinary method call. [`Applications.typedUnApply`](https://github.com/scala/scala3/blob/777528f19a58e794c9954a42f433373472ec57f8/compiler/src/dotty/tools/dotc/typer/Applications.scala#L1718-L1975)
resolves the extractor object/member, invokes
`unapply` first and falls back to `unapplySeq`, applies the selector as the
extractor input, and constructs a typed `UnApply` whose children are the typed
argument patterns. Explicit type arguments are handled on the extractor
function. Overloaded resolution, aliases, and trailing type parameters need
their own constraints; Scala rejects `unapply` signatures with type parameters
after the last explicit term clause because `UnApply` cannot encode them.

The typer now supports Boolean, unary Option-like, and N-ary direct/product-
inside-`get` extractors, plus tuple syntax lowered through canonical
`scala.TupleN.unapply`. Components are recursively typed in source order, so
alternatives inside product components use the existing branch checks. The
classpath-backed corpus probes report no successful extractor protocols
because external members still do not materialize; focused tests and the
pinned tuple fixture cover the supported semantics independently. Remain
deferred: `unapplySeq`, arbitrary generic or overloaded extractors, explicit
extractor type applications, contextual clauses, named pattern arguments,
and general pattern-constraint inference. Structural counts cannot establish
the prevalence of implicit/contextual extractor parameters.

Pinned Scala 3.9.0 `Applications.typedUnApply` checks the selector against the
extractor's first parameter. If the selector conforms, that selector type is
the `UnApply` type; otherwise Scala performs pattern-type constraint
inference and types nested arguments from the extractor result. For
`unapply`, Scala handles Boolean results (zero arguments), `Option`-like
results through `get`, and product results through component selectors.
`unapplySeq` additionally expands sequence/product tails.
[`TypeAssigner.assignType(UnApply, ...)`](https://github.com/scala/scala3/blob/777528f19a58e794c9954a42f433373472ec57f8/compiler/src/dotty/tools/dotc/typer/TypeAssigner.scala#L543-L544)
gives `UnApply` its prototype type. `typedUnApply` supplies the selector type when it
conforms to the extractor input, and the extractor input type when Scala must
constrain the pattern; neither case uses the extractor's `Option` or product
return type as `Typed UnApply.ty`. The existing case-scope transaction,
explicit binder entry, and recursive pattern typing can be reused for each
extracted component; component types should be passed as child prototypes and
all bindings should remain inside the current case scope.

The audit counts 443 alternative roots and 479 tuple roots. Alternatives
remain supported when branches introduce no bindings; incompatible branch
joins are explicit errors. Tuple patterns use the same `UnApply` and
product-selector lowering as extractors. The pinned fixture confirms that
`case (left, right)` becomes `Tuple2.unapply[Any, Any]`, nested tuple
components lower recursively, `(single)` remains one binder, and `()` is the
Unit literal pattern. Of the 479 tuple-shaped source patterns in the corpus,
8 are empty `()` patterns and lower as Unit literals.

The post-sprint typed-pattern inventory has 155 first-blocker runtime-test
deferrals, 31 unsupported type-relation deferrals, and 258 type-tree projection
deferrals in the isolated corpus probes (the first two categories also appear
as 450 and 43 probe failures across all candidate cases). The runtime-test
error currently groups generic/erased and other unsupported runtime shapes;
it does not expose separate counts for those subtypes. No GADT-refinement or
`TypeTest`/`ClassTag` synthesis error is reported because neither operation is
implemented as a distinct typer path yet. The evidence does not make that work
urgent: retain these boundaries while the extractor and type-projection
increments are developed, and split the runtime categories only when a
focused implementation requires that distinction.

The ranked list remains a deterministic inventory of Typer-owned first errors
observed after the resolver calls that succeeded; unresolved external symbols
remain separate from Typer semantic gaps, and later failures in those bodies
are not known.

Application sites can resolve lexical, imported, and selected overload buckets
for supported monomorphic methods and `Poly -> Method` candidates. Generic
candidates infer type arguments from the already typed and widened arguments
using the same direct `ParamRef` and nested `Applied` rules as a single generic
callee. Inferred arguments are checked against ordinary bounds before generic
and monomorphic candidates enter the same applicability and specificity
selection. Only a unique method whose instantiated formal types are strictly
more specific than every other applicable candidate is selected. Selected
members use receiver-adapted signatures, including inherited generic methods.
Arguments are typed once per overload set. Candidate-local inference conflicts,
argument mismatches, and bound violations reject that candidate; unsupported
inference or conformance shapes remain conservative when they could compete.
A contextual overload can use the expected result of an identifier, selection,
or tied application when exactly one result after omitted clauses conforms.
Evidence availability does not break an overload tie. Other standalone
overloaded identifiers and selections remain deferred.

Application syntax is checked against the current method clause: regular
applications consume plain or legacy implicit clauses. Passing positional arguments
to a legacy implicit clause emits a migration warning. Explicit `using` applications consume
contextual or legacy implicit clauses. Explicit arguments use the ordinary
typing, widening, arity, and conformance checks, and the typed `Apply` retains
its `ApplyKind`. Overload applicability applies the same clause-kind filter, so
a mismatched candidate cannot win solely because its argument types match.
Generic inference uses the current explicit clause, including contextual or
legacy implicit clauses passed with `using`, and the supported direct-parameter
and matching applied-type constraints also participate in overload selection.
Curried plain-then-contextual calls continue from the exact result callable of
the first clause, including after generic inference. At a value use, a remaining
contextual or legacy implicit clause can be supplied by monomorphic context
parameters, local aliases or directly declared lexical members. For supported
monomorphic values, the nearer matching scope takes precedence. At one level
a strictly more general matching declared type wins, in line with Scala 3.9.
Contextual lookup also reads named imports, exclusions, legacy implicit wildcard
imports, and unbounded or nominally bounded given selectors. A bounded selector tests
the declaration and preserves its polymorphism for later searches. Imported
values retain their receiver in the typed selection. After lexical search finds
no candidate, applied types contribute their constructor and argument anchors;
nominal anchors contribute their linked companion and base classes. Candidates
in these companions are ranked together. For ordinary member methods, context
bounds enter a witness parameter for each source bound. Named and aggregate
bounds preserve order. The witnesses precede the first term clause whose
parameter type mentions them, merge into a trailing contextual clause, or
form a final clause. Conditional providers with inferable
result-type binders can infer through instantiated nominal parents. They build
a typed type application and recursively supply their
contextual clauses. Missing or cyclic dependencies can eliminate a candidate;
ambiguity in a dependency propagates unless a strictly better viable provider
resolves the search. Search has explicit depth and work limits.
Each inserted ordinary typed application
retains the exact selected parameter reference. Missing and ambiguous evidence
report the expected type and source site. The binary Scala library's
`Predef.implicitly` uses its real method signature. For the transparent inline
`Predef.summon`, the singleton return type refers to the exact evidence
parameter and the typed result retains the selected argument. Local definitions
shadow the default import. For the library class `scala.util.NotGiven[T]`,
failed candidate probes, including ambiguity in a nested search for `T`,
produce a reference to the linked companion’s `value` method. Explicit `using` keeps its own kind.
See the Scala 3.9 controls under `tests/fixtures/contextual-arguments` in the
typer crate. Erased
parameters remain unsupported for explicit application. A by-name contextual
formal searches for evidence of its result type and keeps the argument
expression under the by-name clause. A recursive dependency crossing a by-name
position can reference an enclosing goal. The outermost search emits a local
holder class with one field for each linked goal and one allocated instance.
Initializers select the fields on `this`; the result selects them on that
instance. Strict cycles report divergence. A failed candidate restores the
dictionary together with the semantic and typed arenas. The synthetic class
uses the frontend's Object parent. Scala's JVM serialization marker and binary
emission of these local classes are outside this typing contract. Bounded by-name
formals use their result type for argument conformance and retain the source
argument node in the typed `Apply`; polymorphic inference and overload sets
containing by-name candidates remain deferred. The Scala
grammar rejects repeated parameters in contextual clauses; ordinary repeated
parameter application remains deferred. Source and local-method parameter
types ending in `*` project to `Type::Repeated { element }`; the parameter
symbol retains that marker while the owning `MethodType` stores the element
type with its existing `varargs` flag. Projection is restricted to parameter
declarations, and malformed non-final or implicit/contextual repeated
parameters return focused errors. Scala 3.9 TASTy spells this signature as
`Seq[T] @Repeated`,
which the semantic parity test normalizes to the source `Repeated` plus
`varargs` contract. References to repeated parameters inside method bodies
remain deferred because their runtime `Seq[T]` type is not modeled here.

`SourceTyper::expression_context_for` builds a method or constructor body
context from its indexed source declaration context and owned scope. Term
lookup checks typer-local scopes from innermost to outermost before source
scopes and their import rules, preserving each matching overload bucket. The
method scope is reused as indexed, so parameters are not entered a second time.
Constructor contexts expose constructor-owned parameters for lookup, but
constructor-body typing is not otherwise implemented. `push_local_scope` adds
empty block scopes without changing the source-context graph.

`SourceTyper::field_initializer_context_for` builds a separate context for an
initialized `ValDef` field owned by an ordinary source class. The semantic
index keeps this separate from the field declaration context, which remains
the source of truth for completing its declared type. Namer records the
primary-constructor scope as the initializer context's nearest lexical scope,
then chains to the declaration-point class context. This lets ordinary lookup
see the existing constructor parameter identities first, then class members
and preceding imports. The expression owner remains the enclosing class, so
`this` has class ownership; the Typer does not push a method or local block
scope. Trait and module-class fields, fields without source provenance or an
initializer, and malformed owner/context relationships are rejected with a
focused context error. This entry point builds context only; field completion
uses it to type an initializer when inferring that field's type.

`SourceTyper::type_field_initializer(field)` looks up the field's source
initializer and checks it against the field type in one transaction. It
returns the typed RHS recorded in the driver's source-to-typed index. When
field inference has already typed that RHS in the same driver, the caller
gets the existing root. A fresh driver that shares the completed field
signature types the RHS into its own output. If the initializer fails, the
field signature, typed arena and mappings retain their pre-call state.

`complete_symbol` infers ordinary source fields owned by a class when their
canonical `ValDef` has an initializer and a synthetic inferred `TypeTree`.
For inferred fields, source `var` syntax must agree with the semantic
`MUTABLE` flag; a mismatch is a focused error. It types the initializer in the
field context, widens the result, validates it as a value type, and caches the
inferred type for the source `TypeTree`. Short acyclic dependencies between
inferred fields are supported; recursive dependencies and chains deeper than
the fixed completion limit return typed errors. Mutable field reads and
assignments use the inferred type, so incompatible assignments are rejected
when the existing type relation can prove the mismatch. Inferred `lazy val`
fields on ordinary source classes also use this path. Their `LAZY` flag is
preserved; this types the value without synthesizing lazy initialization or
runtime-lowering trees. Acyclic forward references to later lazy fields are
supported, while recursive inference returns `RecursiveInferredFieldType`
rather than Scala's E045 diagnostic. The pinned Scala oracle fixture is
[`class-lazy-fields`](../crates/dotty-typer/tests/fixtures/class-lazy-fields/ClassLazyFields.scala).
`inline`, `given`, `implicit`,
module-class, and mutable lazy fields remain deferred, as do unsupported
initializer expressions. Explicit field annotations continue through the
declared-type completion path.

The #858 pinned Scala 3.9.0 corpus audit ran twice and produced byte-identical
normalized reports. It tracks each of the 10 mutable-class occurrences across
6 files by source path and local-method tree index. `MissingDeclaredType`
decreased from the #856 snapshot's 20 occurrences in 8 files to 10 in 3 files;
the remaining records are ordinary and inline module-class fields. The moved
first blockers include `ImportQualifierNotFound`, `MemberLookup`,
`TypeNameNotFound`, and `UnsupportedTypeTree::Annotated`; these outcomes do not
establish successful enclosing-method typing. Direct `complete_symbol`
probes cover all 7 distinct mutable fields in those 6 files: 4 fields (6
weighted occurrences) complete, while 3 fields (4 occurrences) reach two
`ImportQualifierNotFound` blockers and one `TypeNameNotFound`. See the
[classpath audit report](typer-classpath-corpus-audit-3.9.0.md#858-mutable-class-field-inference-audit)
for the direct field results, all 10 method outcomes, and the refreshed
backlog recommendation.
The cross-crate classpath regression also types an inferred field selection
from an external `Ping` class, then checks that a missing external member rolls
back loaded symbols, typed trees, symbol completion, and the inferred type
cache before a successful retry.

Explicit positional type applications are supported for one resolved `Poly`
callee. Type arguments use the expression's lexical context, require exact
arity, and are checked against ordinary lower and upper bounds before the Poly
binder is instantiated. Typed `TypeApply` nodes retain the exact function
reference and carry projected type arguments as typed `TypeTree` nodes.
Overloaded type applications, unsupported bounds, and unsupported source type
argument forms return typed deferrals/errors.

Plain applications of one resolved `Poly` whose result is one immediate plain
`Method` infer type arguments from the method's term arguments. Inference is
binder/index based and supports direct `ParamRef` formals and matching nested
`Applied` type constructors. Repeated equivalent constraints are accepted;
conflicts do not compute a least upper bound. Concrete formal fragments still
require conformance, and inferred arguments are checked against instantiated
ordinary bounds. Unconstrained parameters and unsupported shapes return typed
errors. Expected-result inference, variance solving, inherited-constructor
matching, inference through unions/intersections, relation solving for those
types, wildcard capture, match-type reduction, type-lambda unification,
implicit search, and numeric weak conformance remain deferred.

There is one narrower exception for a uniquely selected, authenticated
current-source generated case-class `apply` ([#2282](https://github.com/scytrowski/dotty-rs/issues/2282)).
It requires exactly two first-order covariant class parameters with canonical
`Nothing..Any` bounds, one plain value parameter whose entire type is one
current Poly `ParamRef`, and the authenticated case class applied to both
current Poly parameters in declaration order as the immediate result. After
ordinary argument inference establishes the field-bearing slot, only the
proved absent slot is minimized to canonical `Nothing`; normal Poly
instantiation, bound checks, and argument conformance still apply. The
generated method's Poly parameters remain ordinary method parameters; class
covariance comes from the canonical ordered source-class metadata and the
shared constructor type-parameter source trees establish the positional
mapping. This does not apply to user-defined or binary factories, overloaded
factory competition, constructors, invariant/contravariant parameters,
noncanonical or dependent bounds, unsupported field shapes, or any other
unconstrained generic call. The typed application retains its original
generated method identity and produces `Right[Nothing, A]` or
`Left[B, Nothing]`; it does not rewrite the result from an expected type or
create a synthetic source `TypeApply`. These application proofs do not imply
that the complete `Either.swap` method is accepted; that remains a separate
whole-method gate.

Source and TASTy snapshots intentionally normalize adapter-specific identity
and provenance. TASTy's package prefixes on the built-in Scala and
`java.lang.Object` references normalize to the source Typer's canonical
no-prefix form. The TASTy class scope also contains a synthetic `writeReplace`
method for serializable compiler output; that exact synthetic method is omitted
from class member equality. These are named, narrow normalizations; other
members and type components remain part of equality.

## Deferred work

The parity gate does not claim support for arbitrary Scala 3.9 source. These
parts remain deferred until their source semantic implementation and fixtures
are ready:

- expression forms outside the supported identifier, selection, literal,
  application, `New`, block, ordinary `if`, condition-bearing `while`, local
  `return`, supported `Match` patterns, unary prefix operators, and term
  annotations, including `try`, lambdas, and other forms that are not currently
  handled by the expression typer;
- other local `def` signature/body shapes, class, type, and pattern
  declarations;
- generic overload inference outside the structural candidate-local subset,
  contextual overload disambiguation outside the supported clauses, general dependent result
  application, and right-associative extension normalization;
- expected-type-driven constructor inference, selecting constructor overloads, and
  anonymous-class lowering;
- enum semantics, case-class synthetic APIs, and `derives`;
- context-bound witnesses on traits, enums and polymorphic function literals;
- default imports and general standard-library member lookup;
- ordinary and bounded contextual source function types are projected as
  canonical applied function-class types (#827 below). Refined types, type
  lambdas, and match types remain separate work; match-type reduction is also
  unsupported;
- ordinary annotated source type trees and capture-checking-only type syntax
  remain unsupported. Term expressions use the shared `Type::Annotated` /
  `AnnotationId` representation described above; this does not project type-tree
  annotations, declaration annotations, capture wrappers, or arbitrary
  compile-time annotation arguments;
- advanced parent feasibility and compiler-generated wrapper members.

Scala 3.9 TASTy records inferred/default module self references that source
`ClassInfo` completion does not yet synthesize. For module classes only, the
normalizer treats a missing self type and the matching compiler-generated
module self reference as the same default. Explicit non-default self types are
still compared structurally. Do not treat this gate as evidence of general
expression typing or full Scala source compatibility.

## Canonical source function class identities (#826)

`SourceTyper::source_function_class` resolves ordinary function classes
through the entered `scala` package and configured semantic resolver. Scala
3.9 does not ship `ContextFunctionN` classpath files: its `scala` package
synthesizer creates these traits on demand. When the resolver cannot find a
contextual class, the source typer materializes its canonical synthetic class
symbol in the shared `scala` package scope, including its contextual `apply`
signature. The paired
`source_function_type_constructor` returns the corresponding package-qualified
`TypeRef`, ready for later applied function type construction.

The bounded source API accepts arities 0 through 22. Ordinary and contextual
functions remain distinct (`scala.FunctionN` versus
`scala.ContextFunctionN`). Missing ordinary classpath identities and requests
above the bound return explicit typer errors. Scala 3.9 also synthesizes
higher-arity source function classes and erases them through
`scala.runtime.FunctionXXL`; this increment does not synthesize those classes.
The API does not by itself type function expressions or apply contextual
arguments. See the
[pinned Scala 3.9 identity reference and fixture](../crates/dotty-typer/tests/fixtures/function-class-identities/FunctionClassIdentities.oracle.md).

Issue #946 profiled the remaining `FunctionWithMods` first blockers and pinned
the Scala 3.9 impure function identities. In capture-checking mode, ordinary
`=>` and contextual `?=>` arrows carry `Impure` metadata and normalize through
`scala.ImpureFunctionN` / `scala.ImpureContextFunctionN` aliases, whose bodies
are retaining-cap annotated applications of `FunctionN` / `ContextFunctionN`.
The pre-#949 audit's 13 observations are 3 distinct one-argument ordinary
`ImpureFunction1` source trees in 2 files. The #950 audit freezes all 13 rows
individually; after #949 the live `FunctionWithMods` first-blocker bucket is
0 / 0 and all 13 enclosing methods stop at `SymbolResolution`. The corpus
types 0 / 3,297 local methods. The identity API resolves or
materializes these canonical aliases. The reference pins the exact alias representation,
the generic-alias normalization prerequisite, and the boundaries around
erased and capture-set function types: [impure function identity reference](../crates/dotty-typer/tests/fixtures/function-class-identities/ImpureFunctionTypeIdentities.oracle.md).
The identity layer models contextuality and purity as separate dimensions.
Its family constructor resolves pure `FunctionN` / `ContextFunctionN` classes
and validates or materializes impure `TypeAlias` identities with the pinned
`TypeLambda` and `RetainsCap` body. Issue #949 adds source projection for the
exact capture-checking `Impure` ordinary and `Given, Impure` contextual forms;
the alias is preserved in the source type and opened by normalization on
demand.

## Applied generic alias normalization (#948)

`TypeNormalizer::dealias_top` opens an applied generic alias by substituting
its exact type arguments into the alias `TypeLambda` using binder identity and
parameter index. This is a structural operation, not type inference: it does
not infer missing arguments or validate their declared bounds. It supports
nested applied aliases, preserves nested binder identity, and reports arity
mismatches, malformed alias bodies, alias cycles, and depth exhaustion with
focused normalization errors. Failed instantiation rolls back its allocations.

A bare generic alias reference still returns
`AliasRequiresSubstitution`; it is never opened with free type parameters.
Non-alias applied types keep their arguments unchanged. Lookup normalization
also opens applied aliases before member/class inspection, so existing
normalization consumers observe the instantiated target without adding
function-name special cases. This lets the impure function aliases above
normalize to their annotated `FunctionN` / `ContextFunctionN` applications.
The nominal subtype relation keeps the `RetainsCap` annotation and returns
`UnsupportedType` until capture-set semantics are modeled. Other annotations
remain transparent to relation normalization and retain the existing typing
behavior.

## Source function type projection (#827)

The source type projector maps ordinary `() => R`, `A => R`, and multi-parameter
function types to `Applied(scala.FunctionN, [parameters..., result])`. It
recurses through nested parameter and result types and reuses the source type
cache and transaction journal. `FunctionWithMods` accepts only the exact
modifier vectors `[Given]`, `[Impure]`, and `[Given, Impure]`, projecting them
through `ContextFunctionN`, `ImpureFunctionN`, and `ImpureContextFunctionN`
respectively. The impure forms preserve their canonical `TypeAlias` in the
projected type; generic alias normalization opens its `RetainsCap` body on
demand. Erased parameters, capture-set result forms, visibility or annotation
modifiers, and all other modifier combinations remain explicit unsupported
type-tree errors. This does not add contextual argument search or contextual
function expression typing.

The pinned Scala 3.9 local-definition audit after #829 was run twice with
byte-identical output. `UnsupportedTypeTree::Function` moved from 12
occurrences in 8 files at the #825 baseline to zero. The pre-#949 bucket
`UnsupportedTypeTree::FunctionWithMods` had 13 occurrences in 2 files; #949
adds support for the exact ordinary and contextual impure forms while keeping
erasure, capture-set results, and unsupported modifier combinations deferred.
The #950 corpus reran twice with byte-identical output: the live bucket is now
0 / 0 and every frozen baseline row reaches `SymbolResolution`. These counts
measure first-blocker movement, not full source semantic parity. The audit used the pinned source revision
`777528f19a58e794c9954a42f433373472ec57f8` and JDK 21.
See the [pinned function-type reference and typed-tree fixture](../crates/dotty-typer/tests/fixtures/function-type-projection/FunctionTypeProjection.oracle.md).

## Explicitly typed function literals (#828)

Ordinary function literals with explicit parameter types now type to a shared
`Closure` node whose type is the canonical applied `scala.FunctionN` type.
The closure references a typer-owned synthetic method definition. Each
parameter is a method-owned `Parameter` symbol in a lambda scope nested over
the surrounding lexical scopes; the body is typed in that scope, and its
widened type becomes the synthetic method result. The bounded slice covers
zero, one, and multiple parameters, block bodies, local value initializers,
and lambdas passed to an already-supported method application.

Missing parameter types, parameter modifiers, annotations, and duplicate
parameter names remain explicit errors. Inferred one- and multi-parameter
lambdas report `UnsupportedFunctionLiteralParameter`; this remains outside
the increment even when the audit moves those inputs past the generic
`UnsupportedExpression::Function` blocker. The contextual-argument increment also types explicit `?=>` lambdas,
including a single unannotated parameter with a contextual expectation. Its
synthetic method owns the evidence parameters used in the body. Values of the
canonical synthesized `ContextFunctionN` call the instantiated `apply` method
with explicit or searched arguments. An expected contextual function can wrap
a non-lambda body in a closure with fresh evidence parameters before typing
the body. Two nested unary contextual expectations can introduce two synthetic
methods at the same source expression. The source binding identifies the outer
closure, and each typed closure links to its own definition and ordered formals.
In `Int ?=> (Boolean ?=> Int)`, a call requiring both types reads one
parameter from each method. When both layers supply the same type, the
inner parameter wins. The inner closure captures an outer parameter only
when it uses it. An instance method call also captures the receiver, which
the outer closure retains for constructing the inner closure. Shared
object-owned values do not require a capture. Deeper implicit abstractions
remain unsupported.

For a method `build: Int ?=> (Boolean ?=> Int)`, the client expression
`build(using 7)(using true)` applies each layer explicitly. At an `Int`
expectation, `build` searches for an `Int` and then a `Boolean`, while
`build(using 7)` searches only for the `Boolean`. With an expected
`Boolean ?=> Int`, the latter expression produces a closure whose binder
supplies the second argument. Missing or ambiguous evidence at the second
layer rolls back the first application. These checks cover typed client
trees and the Scala 3.9.0 typer oracle.

Failed lambda typing rolls back its
synthetic method, parameter symbols, scopes, typed nodes, and source mappings. The pinned
Scala 3.9.0 typer and `lambdaLift` shapes, including source positions, are
recorded in the [function-literal fixture](../crates/dotty-typer/tests/fixtures/function-literals/FunctionLiterals.oracle.md).
The #829 rollback regression forces a late failure by omitting `scala.Function1`;
after synthetic method and parameter setup, both the first attempt and retry
return `SourceFunctionClassNotFound` with the store, typed AST, type cache, and
source mappings restored to their checkpoints.

The #829 comparison reran the pre-#826 baseline's same 25 local methods,
matched by source path, line, and method name, against the post-#829 typer.
For the 13 old `UnsupportedExpression::Function` cases, 9 now stop at
`UnsupportedFunctionLiteralParameter` in `Synthesizer.scala`; the other 4
stop at `ImportQualifierNotFound` in `Scala2Unpickler.scala`. None fully typed.
For the 12 old `UnsupportedTypeTree::Function` cases, all now stop at
`SymbolResolution` across the same 8 files; none fully typed. The frozen
`UnsupportedTypeTree::FunctionWithMods` cohort was 13 in 2 files and now has
zero current first blockers; all 13 rows are retained individually. The
comparison records each method and its current first blocker in the [audit
report](typer-classpath-corpus-audit-3.9.0.md#826-829-source-function-support).
No local method fully typed in the full corpus run, and external member
materialization remains zero. The refreshed pre-field-inference audit ranks
`MissingDeclaredType` (34 in 15 files) first and recommends the immutable
inferred `Class` field slice scoped in
[#825](typer-classpath-corpus-audit-3.9.0.md#historical-825-recommendation-pre-856). That
slice is implemented in #856; the audit counts remain the baseline taken
before field inference was added.


### #1023 deferred classpath hardening gate

The [hardening report](typer-deferred-classpath-hardening-3.9.0.md) documents
lifecycle/regression policy, before/after dependency metrics, frozen cohort
accounting, and exactly one current next-sprint recommendation. The unchanged
[#976 baseline](typer-classpath-corpus-audit-976-3.9.0.md) is retained separately
from the [current audit](typer-classpath-corpus-audit-3.9.0.md).

For a directly comparable run use `JAVA_HOME` pointing to Temurin OpenJDK
21.0.8, the pinned Scala checkout/artifacts above, and `--verify-determinism`.
The runner compares two normalized outputs byte-for-byte and emits the report
plus `*-deferred-cohorts.tsv`. The comparison tool rejects missing frozen rows, lost successful class target
keys, a reduced class-success count, a changed typed-method denominator, p95
depth above 70, and full-completion fanout above 524. Shell identities touched are reported separately.

### #1051 package-term and Scala module audit

The pinned Scala 3.9.0 audit retains the immutable 2,749-request / 80-key
package-term profile and 369-row #1046 first-blocker cohort. The resolver now
reports canonical Object successes and distinct verified object identities
separately from attempted target keys, and distinguishes successful module
members from member requests that miss or fail. Across two deterministic runs,
1,791 requests resolved to canonical Objects across 46 verified identities;
zero corpus requests reached module-member lookup. The focused real-artifact
source fixture nevertheless verifies `scala.io.Source.stdin` end to end.
See the [#1051 checkpoint](typer-classpath-corpus-audit-3.9.0.md#1051-package-term-hardening-checkpoint)
for frozen-row movement, blocker reasons, performance limits, and the single
next-sprint recommendation. No default-import behavior is implied.

### #1130 intermediate classpath packages

The classpath resolver can reuse or materialize canonical package symbols for
intermediate paths when a usable class/TASTy resource exists anywhere below
the complete requested path. Direct package evidence and descendant-only
evidence remain distinguishable in resolver audit traces. Missing next
segments remain unresolved, source-owned packages retain their identity and
members, and a non-package term collision is reported as an ambiguity. Package
prefix recognition does not change source import precedence or establish a
class/object member at the package name. Package entry and rollback use the
shared `Packages` registry, preserving its existing origin and ownership
rules.

### #1131 qualified source imports through descendant packages

Source imports have end-to-end regressions for classes and real Scala 3.9
TASTy Objects when the classpath contains only a deeper package descendant.
Coverage includes explicit, renamed, wildcard, and block-local Object imports;
`_root_` qualification when a local term shadows the first package segment;
source-owned package identity and declarations; and coexistence of a TASTy
class and Object with the same name. A failure after resolving an Object import
must roll back package and symbol state, typed trees, and source indexes, while
a subsequent valid expression must resolve the canonical Object again. These
checks exercise the shared typer import path without adding default imports or
a second resolver.

### #1174 stacked package precedence and root qualification

After local lexical and import bindings miss, unrooted import qualifiers
search the actual current source package, then only the enclosing package
contexts represented by stacked package clauses, and finally the canonical
root package. Dotted package declarations do not create synthetic lexical
parents. An explicit import binding keeps its existing precedence over package
candidates. Once a qualifier resolves to a package, a missing later member does
not restart lookup from a lower-priority package. Explicit `_root_`
qualification begins at the canonical root symbol and never asks the classpath
resolver to resolve `_root_` as a package segment. Regression coverage includes
stacked-versus-dotted declarations, current-versus-enclosing TASTy packages,
imported-name shadowing, root qualification under a relative-name collision,
and failure after selecting a higher-priority package.

### #1072 post-parity Object module reprofile

The current audit also emits
`typer-classpath-corpus-audit-3.9.0-object-module-reprofile.tsv`, joined against
the immutable 576-row #1051 checkpoint in
`typer-classpath-corpus-audit-1051-object-module-blockers.tsv`. Stable keys use
source paths and AST tree indexes, never arena IDs. The frozen rows include the
method and failed-attempt trees, direct/inherited attribution, and any exact
package-term requests/module identities observed at the baseline. Current rows
separate Object origin, ModuleClass lookup outcome and state, completion,
member lookup, rollback, and the enclosing method's current first blocker.

The ignored audit test reports progress every 25 files; these progress messages
are outside the normalized report. `--verify-determinism` still compares the
normalized report itself byte-for-byte. A completion or member result marked
`rolled_back` is an attempted operation and is not counted as committed
semantic state.

### #1073 corrected resolver-parity checkpoint

Source-owned objects obtain their `ModuleClass` from the source semantic index;
external objects require the classpath resolver's authoritative module
identity. A `$`-suffixed class name alone never establishes an Object. The
audit-wrapper fixture checks exact parity with the direct classpath resolver
for the pinned Scala 3.9.0 `scala.io.Source.stdin`, including successful
ModuleClass completion, a resolved `stdin` member, and a missing-member result.
Rollback regressions also verify that observations remain visible as attempts
while rolled-back symbols do not count as committed state, and that the same
module member can be resolved again after rollback.

The corrected corpus contains 17 external ModuleClass completions and 58
module-member successes across nine distinct members. It retains all 576
#1051 module observations and all 369 #1046 module/import rows; 197 rows moved
past their baseline first blocker and none of the 3,297 local methods typed.
The largest attributable residual is first-segment/package import resolution:
2,394 observations across 209 files and 30 targets. The 31 remaining
`ObjectModuleClassUnavailable` rows have no authoritative Object target
identity, so they do not establish a new broad module-completion gap.

See the [#1073 corrected audit checkpoint](typer-classpath-corpus-audit-3.9.0.md#1073-post-auditresolver-parity-gate-and-next-sprint)
and [append-only classpath comparison](typer-deferred-classpath-hardening-3.9.0.md#1073-post-parity-comparison-and-sprint-recommendation)
for the independent metric definitions, limits, and single recommended next
sprint. The two normalized pinned reports compared byte-for-byte.


### #1180 lexical import resolution checkpoint

Pinned Scala 3.9.0 regressions cover package candidate identity and precedence,
stacked versus single-dotted package clauses, `_root_` lookup, final imported
member selection and rollback/retry. In the real `Resident.scala` fixture, the
relative qualifier `core` selects package `dotty.tools.dotc.core`; the final
`Contexts` selection is the canonical TASTy Object at
`dotty.tools.dotc.core.Contexts`. The method still has a later
`TypeNameNotFound` blocker, so this does not count as a fully typed method.
The full weighted reconciliation and deterministic profile are recorded in
the [#1180 checkpoint](typer-classpath-import-prefix-profile-1180-3.9.0.md).

The later audit-cost follow-up bypasses discarded resolver-observation
collection for ordinary match-case probes and uses rollback-aware reverse
indexes for classpath module identities. A targeted `tpd.scala` method profile
improved from 6,214 ms to 3,546 ms (512 member requests: 4,939 ms to 2,797 ms
inside lookup). The full-corpus rerun stopped at 250 / 1,236 files after about
20 minutes at that checkpoint. A subsequent pair of full pinned runs completed
all 1,236 files with identical normalized reports; typed methods remain
0 / 3,297, and deferred-loading limits passed at p95 depth 0 / 6 and completed
class fanout 9 / 16. Current blocker
counts and direct origins are summarized in the [#1180 blocker sidecar](typer-classpath-corpus-audit-1180-current-blockers.tsv).
See the completion report in
[`typer-classpath-corpus-audit-3.9.0.md`](typer-classpath-corpus-audit-3.9.0.md).

### #1339 package-owned Object import qualifiers

After existing lexical bindings and source package-scope declarations miss,
an unrooted import qualifier checks for both a corresponding child package
and a unique Term member from the candidate package. A classpath result
is accepted only when it is a canonical Object owned by that package and the
resolver confirms its ModuleClass identity. Missing evidence remains a miss;
malformed or ambiguous evidence is reported and does not continue at a lower
package candidate. If the same classpath candidate has both Package and Object
evidence, the qualifier reports explicit ambiguity. Both providers are probed
before choosing so the result is stable whether or not a prior lookup warmed
the Object in the shared package scope. Explicit `_root_` continues to start
at the canonical root.

The real Scala 3.9.0 compiler `Contexts.tasty` regression resolves
`import Contexts.*` to its package-owned Object, then resolves
`withFreshTyperState` through the Object's ModuleClass. The focused resolver
profile records one package-term request / Object success and one later
module-member success; repeated qualifier lookup is satisfied by the entered
package scope. This counts qualifier and selected-member operations
separately, and does not count a fully typed method. A source-owned `Contexts`
in the same package keeps its identity when the classpath also contains the
compiler TASTy Object. Missing lookup and malformed non-Object resolver
results leave store and resolver checkpoints unchanged. A package and Object
both entered under the same term name in one source package scope produce an
explicit ambiguity rather than an allocation-order choice. A separate
classpath fixture reports both a real compiler Object and the matching
package-prefix evidence; fresh lookup, Object-warmed lookup, and retry all
report the same ambiguity with no semantic-store mutation.

## Post-compiler-module audit checkpoint (#1342)

The latest pinned full-corpus audit and stable #1180 import reconciliation are
summarized in the [post-compiler-module audit checkpoint](typer-classpath-corpus-audit-post-compiler-modules-3.9.0.md).
These measurements preserve the 3,297-method denominator and distinguish
Object qualification, ModuleClass attempts, selector outcomes, and fully typed
methods.

### #1342 final audit closeout

The post-compiler-module checkpoint records the two serial, byte-identical
Scala 3.9.0 corpus runs, current blocker ranking, #1180 reconciliation, and a
single evidence-based next-sprint recommendation. Its final closeout evidence
maps the eight required rollback/atomicity cases to the focused production and
`AuditResolver` regressions and records the successful workspace CI run. See
[`the #1342 audit checkpoint`](typer-classpath-corpus-audit-post-compiler-modules-3.9.0.md#1342-closeout-status).

### #1417 final TASTy-parent audit gate

The final parent-resolution checkpoint preserves the #1342 root and cohort
identities and records parent decoding separately from full class/module
completion, selected-member resolution, and full local-method typing. The
current audit requires two sequential, byte-identical full runs over 1,236
files and the unchanged 3,297-method denominator. The hard deferred-loading
limits are p95 depth <= 6 and completed-class fanout <= 16. The
[checkpoint](typer-classpath-corpus-audit-post-tasty-parents-3.9.0.md) remains
incomplete until the manually initiated hosted audit reconciles every frozen
root and its source attribution.

### Class headers and inferred member signatures across source files

The standalone compiler client names the sources and completes their constructor
signatures by class symbol through `NamedClassSources::complete_constructor_signature`.
A symbol outside the selected classes produces `ClassHeaderError::InvalidClass`
before typing. The same collection routes header and member
signature attempts to the canonical source file and index. The collection's
declaration index includes the source ID, enclosing class and symbol kind.
The header phase accepts indexed classes and the member phase accepts indexed
fields and methods. The underlying member API validates its inputs even for
a cached signature.

- `Ok(SignatureCompletion::Complete(ty))` gives the canonical signature.
- `Ok(SignatureCompletion::BlockedOn(dependency))` identifies a missing method
  or public field signature or, during header completion, a class header in a
  different source of the batch. The attempt has rolled back. The client can
  complete the dependency in its owning source and retry the original request.
- A member typing failure preserves the original `TyperError` along with the
  requested symbol and its indexed declaration. An unavailable class
  outside the batch retains `NewClassInfoUnavailable`, and an unavailable
  method or public field outside the batch retains `MemberTypeUnavailable`.

For `class Derived(start: Int) extends Base(start)`, the client can receive
`BlockedOn` with the symbol of `Base` even when its constructor signature is
already complete. After completing the base header, retrying the derived
header records the typed parent application and its argument in the
session's header bindings under the derived source ID. A type mismatch in the
argument remains a typing error. Earlier applications and their typed arena
remain available for planning.

After headers, `dotty::try_complete_class_field_signatures` visits class-owned
constructor fields followed by public fields declared in the class body. For
`val answer = provider.value()`, `BlockedOn { field, dependency }` identifies
`answer` and the missing method in the provider's file. The client completes
that method in its owning source. For `val answer = provider.seed`, the
dependency is the symbol of the public field `seed`. With `val seed = 40`,
both signatures complete as `Int` in either file order. The client follows
individual member symbols, reports a closed path for cycles involving fields,
and retries blocked fields after their dependencies complete. Completed fields
retain their types across retries. A field error includes the class and field
symbols and the original `TyperError`. The later `type_class_body` call
produces the typed initializers used by the backend. Clients that resolve
binary dependencies can pass the same mutable `SymbolResolver` to
`dotty::type_class_body_with_resolver` for successive classes in that session.
For example, the external client uses the JDK classpath resolver to check a
string literal against a source method parameter.

A caller driving `MemberSignaturePhase` can finish with
`finish_with_body_work` and keep both the signature report and a
`ClassBodyWork` for the selected classes. Its `check` visits ready body
declarations in source order. Rejected, blocked and remaining signatures
keep their reasons in the snapshot. Skipping even one declaration makes the
body partial, including when every attempted body succeeds. Partial bindings
support navigation. Only a complete body can be passed to the JVM planner.
Rebuild the snapshot after further signature attempts or source edits.
`CheckedClassBodies::record` takes the owner from the outcome of each
check. The collection retains navigation bindings after diagnostics move
to the client. `NamedClassSources::definition_at` uses those bindings and
the original files' navigation indices. `NamedClassSources::resolved_call_at`
also returns the selected method symbol and written caller token. An owned
`ResolvedCallIndex` built from the committed checks supports definition and
direct-call reference queries for one revision after the arenas are released.
For JVM planning, `complete`
distinguishes a missing body, a partial body and a rejected class.

Direct constructor, class-header, member-signature and body diagnostics can
be retained as `SemanticDiagnostic`. The report carries its phase and
declaring context separately from the original typer issue and source
location. Structural rejections preserve the requested symbol. Body warnings
carry their class and source range. Consumers choose wording and position
encoding and can keep the report after the original arenas are dropped.

After signature completion, `dotty::check_class_body` uses the same resolver
to check every member in declaration order. Each failed method or field
initializer contributes its first error and rolls back its own typing attempt.
The returned `ClassBodyCheck.body` holds the complete `TypedClassBody` on
success or the ordered member errors on failure. On either outcome,
`ClassBodyCheck.diagnostics` pairs each committed typer diagnostic with its
`SourceId`. For example, a successful positional call to a legacy implicit
clause yields `TyperWarning::ImplicitClauseWithoutUsing` at the argument
even if another method fails. Clients can inspect the typed payload or render
it with `SourceDiagnostic::from_typer_warning`. Its stable code is
`typer.implicit_clause_without_using`. The arena retains
the successful members' trees. The original `type_class_body` entry points
stop at the first failure.

`NamedClassSources::class` resolves a class symbol to its file and canonical
class view. The collection's `type_class_body` and `check_class_body` methods
use that pair with the caller's resolver and typed arena. For a symbol outside
the indexed classes, both report `ClassBodyError::InvalidClass` before typing.

Both entry points return failures reportable with `ClassBodyError::diagnostic`.
Look up the original untyped AST by source ID. The report carries severity,
a message and an optional `SourceSpan`. For an `Int` parameter, `only(false)`
reports `Expected Int, found Boolean` at the five bytes of `false`. A missing
AST or one belonging to another source leaves the location empty and preserves
the message. `MemberSignatureError::diagnostic` uses the same
`TypingDiagnostic` when the failure occurs during signature inference.
For a parameterless method, `provider.value(1)` reports
`Expected 0 arguments, got 1` at the whole call in either phase.
Missing type names, missing term names and expected-expression type mismatches
also have stable codes and default messages. Clients can select their own
wording by matching the original `TyperError`.

`ClassFieldSignatureError::diagnostic` produces the same report for a field
completed through the class-wide field pass. For constructor and class header
errors, pass the original `TyperError` directly to `TypingDiagnostic::from_typer`.
For example, if `Base` expects an `Int`, checking
`class Derived(start: Boolean) extends Base(start)` locates the argument
`start` in the parent call in Derived.scala.

Clients that publish after analysis can instead convert the three phase errors
with `into_reported_error`. The result retains the original typer error, the
enclosing symbols and its optional validated byte span. Structural errors are
returned in their original wrapper. For indexed constructors and headers,
`complete_constructor_signature` and `try_complete_class_header_reported`
capture the original error and optional location in `ClassHeaderError::Typing`.
For a raw header or constructor failure,
`ReportedTyperError::from_class` takes the class and optional member.
`call_identity` is available for supported call retries within one analysis.
Use the original document version for the byte range and discard retry keys
when analyzing an edit.

For a direct method call such as `a.take(42)`, pass the original call tree to
`TypedClassBody::selected_method` with its source arena, the typed arena and
the store from the same session. The resulting symbol identifies the overload
chosen by the typer. For a source method, `SourceDeclarationIndex::get` locates
its file and class, and that file's `SourceSemanticIndex::definition_of` gives
the declaration tree and hence its source range. The query returns `None` when
the body has no binding for the call or the source callee has no direct typed
counterpart, as in an inserted `apply` selection.

For an editor query, retain `ParseResult::call_names` alongside the source
arena. `TypedClassBody::selected_method_at` takes a UTF-8 byte offset in
that file and resolves a cursor on the written name of a parenthesized call.
In `a.take(42)` each byte of `take` selects the method. The receiver, dot,
parentheses and argument yield `None`. After an edit, query the new parse
and its corresponding typed body.

For a file containing several top-level classes, build `dotty::SourceFileCalls`
once after naming, using the parser's call names and the source-ordered class
views. Keep it alongside the file's source arena. Its `selected_method_at`
query finds the enclosing class by binary search, then looks up its body in
`TypedClassBodies`. If only the first class has been typed, calls in that
class can already resolve. A call in the second class yields `None` until
its body is recorded. Both queries use the same file index.

With `check_class_body`, the file index can also navigate from a successfully
typed member of a class with errors. `SourceFileCalls::definition_at` takes a
lookup for the enclosing class check and one for the defining file. Its result
contains the source ID, the declaration range and the exact name token range.
A client can also move the errors and warnings out with `ClassBodyCheck::into_parts`
and use `SourceFileCalls::definition_at_with_bindings` with the retained
`CheckedClassBody`. Partial classes carry the successful source-to-typed
mappings, and invalid classes have no mappings. JVM planning requires a complete
`TypedClassBody`.

For a call with the wrong number of arguments, pass the original
`TyperError::ApplicationArityMismatch` and its untyped AST to
`dotty::typer_error_span`. The returned `SourceSpan` covers the call
expression, including the receiver in `provider.value(1)`. The caller can
use the source ID and byte range to display the expression alongside the
expected and actual argument counts. For `ApplicationArgumentTypeMismatch`
on a source `Apply`, the same function returns the position of the argument
at the index carried by the error. For example, it locates `true` in
`provider.diff(9, true)` and the use of `start` in `extends Base(start)`.
The error owns `expected_description` and `actual_description` for reporting
after rollback. These short labels use simple declaration names and summarize
complex types. The raw type IDs describe the state at the point of failure:
their slots may disappear or be reused after rollback.
A missing tree or position, a foreign source, an out-of-range argument, or
an unsupported expression shape or error variant yields `None`. Use the
AST from the same parse because tree slots and source IDs can be reused.
A multi-file client can call `dotty::typer_error_span_with(error, ast_for)`
to look up that AST by source ID. A missing file yields `None`.
Both functions locate the checked expression for `ExpectedExpressionTypeMismatch`
and the initializer of a local declaration for `LocalValueTypeMismatch`.
For missing or ambiguous term and type names and for `WrongTypeNameKind`,
a recorded position must belong to the same source and lie within the
reported tree. If the error has no recorded position, the tree supplies
the range. For `MemberNotFound` the reported tree supplies the range,
including the qualifier in `obj.missing`. For an `if` or `while` condition
type mismatch, the range covers the condition. A return type mismatch
locates the returned expression or, for a bare `return`, the instruction itself.
An immutable or non-assignable assignment target points to the left-hand side.
An expected-type mismatch in the assigned value points to the right-hand expression.
An explicit type argument count mismatch locates the whole type application
(`f[Int, Boolean]`), and a bound violation locates the offending type argument.
A call with no applicable overload or several equally applicable overloads
locates the whole call. The original error retains the rejected candidates and
their reasons, or the ambiguous candidates. Clients can match each rejected
symbol's `dotty::typer::OverloadRejection` to report its expected and actual
argument counts or the index and types of a nonconforming argument.

For `A.f(b: B) = b.g()`, the external client observes the symbol of `B.g`,
completes it and retries `A.f`. A call to the same zero-argument method with
one argument produces `ApplicationArityMismatch` at the call site after the
dependency completes. The client queries the phase's recorded
dependency for the blocked provider and reports the closed cycle path. Both methods in the two-file cycle
remain incomplete. The JVM client fixture also compares class bytes for both
input orders and executes the inferred call on JDK 21.

A regular explicit allocation may name and reorder the required parameters of
a public, monomorphic source primary constructor with one ordinary clause of
plain parameters, public `val` and `var` parameters, or a mixture. The class must have a single constructor. Argument checking
uses declaration slots. Strict operands that move are evaluated once in written
order, before the constructor invocation. The committed typed root retains the
written-to-formal permutation, including when evaluation requires a block.

### Generic primary construction across files

Naming publishes the exact source primary constructor and its ordered,
constructor-owned type parameters in the canonical semantic store. Constructor
lookup can use this evidence without consulting another file's AST. Explicit
allocations such as `new Box[Int](7)` use the original constructor Poly binder,
retain bound and value-argument checks, and work independently of input order.
Constructor bound diagnostics locate a written type argument when that exact
source application is available; inferred-bound failures locate the call.
Missing or inconsistent source trees never manufacture a location.
Written explicit target-arity failures retain the canonical constructor and
counts in `ConstructorTypeArgumentArityMismatch` at the source `New` type;
type-only discovery retains `ConstructorTargetGenericArityMismatch` without
inventing a location.

Raw `new Box(7)` also uses the existing operand-driven inference across files.
`SourceTypedIndex::constructor_instantiation` retains the exact primary callee,
allocation, original Poly binder, ordered arguments, substituted callable and
explicit/inferred origin. Failed enclosing expressions roll this evidence back.
The allocation and substituted result are equivalent types, not necessarily
identical arena IDs. Expected-type inference remains outside this contract.

For one public required ordinary primary value clause, the retained facade
accepts applied instance types only with exact constructor substitution evidence.
`construction_instantiation_at` exposes copied type arguments, their origin,
concrete parameters and the instance; `construction_signature_at` shares that
view and canonical class-owned declarations and constructor-owned formals.
Missing or foreign callee/allocation evidence contributes no generic navigation.
Constructor-field declaration queries retain the completed class-owned field
type, not the constructor formal's separately owned type parameters. Until that
canonical generic field type is complete, declaration information is unavailable.

The parser records the unqualified allocation token separately from explicit
type arguments. `RequiredPrimaryClause` describes value shape independently of
polymorphism; it does not itself authorize named generic arguments or JVM emission.

Unfinished explicit `new Box[Int](` reuses `type_application_function` to
instantiate a unique public primary constructor without checking the current
operands. Provisional constructor views expose the original binder, concrete
callable, ordered arguments and origin. Complete operands constrain all formal
positions; raw generic unfinished calls, named generic constructor operands and unsupported
constructor shapes contribute no candidate. An inspection never certifies the
unfinished application or publishes it as a committed reference.




### Generic source receivers across files

Naming records ordered class type parameters and declared variance in the
canonical semantic store. A typer checking another file uses those records
before consulting binary resolver metadata. Completed source bounds and
ClassInfo are still required. Receiver arguments substitute into selected
fields, methods and parent views without rewriting declaration signatures;
raw source generic receivers remain explicitly unsupported. This applies to
the existing bounded source generic subset, not arbitrary higher-kinded or
binary generic instantiation.

### Generic constructor client validation

The standalone compiler-client test `generic_constructor_api` depends only on
`dotty` and exercises explicit/inferred construction, concrete retained types,
canonical formals, four provisional positions, typed value/bound/arity errors
and repair in both file orders. The LSP stdio tests cover the corresponding
protocol behavior, edits, UTF-8/UTF-16, emoji and CRLF. The pinned Scala 3.9.0
compiler at revision `777528f19a58e794c9954a42f433373472ec57f8`
accepts the two-file Box/Four/Limited positive cases in both source orders and
rejects wrong value, bound and type-arity controls. This evidence concerns the
source frontend; generic JVM class emission is outside this increment.


### Typed written source references

The facade's `ResolvedMemberIndex::type_reference_at` projects canonical symbols,
owners, exact token ranges, optional source targets, typed roles and owned
`SourceType` values from completed signatures and committed call evidence.
The supported syntax includes unqualified or package-qualified named/nested
applied types, unions, intersections, parentheses, function components and tuple
elements in method and
single ordinary primary-constructor parameter signatures, method results,
completed class-body field annotations and committed ordinary method-local
annotations, explicit class/method type parameter bounds, and explicit checked method or
primary-allocation type arguments. This is a read-only projection of existing
typing, not additional language acceptance. Unsupported annotations publish no
partial prefix; each walk is limited to 64 levels and 256 syntax nodes alongside
the existing owned-type budgets. Inferred arguments have no written occurrences.
Written `|` and `&` must match the completed `Type::Or` or `Type::And` in
source operand order; neither operator nor parentheses introduce a symbol.
Already-checked parenthesized/compound explicit method arguments retain one
original source/typed root. This does not extend the type relation: unsupported
intersection conformance and bound checks retain their original typed causes.
Explicit method and constructor bound-check failures have distinct stable codes
and point at the complete written type argument when its original AST is
available; absent or inconsistent ASTs yield no location. Completed signature
occurrences survive body failure, while failed locals and applications publish
no speculative occurrences.

`type_parameter_at` retains completed bounds and canonical class/method ownership.
Constructor-owned type parameter copies redirect navigation to the original
class parameter, while their contextual types preserve executable binder IDs.
The parser records exact original declaration-name tokens separately from
variance, comments and bounds. `symbol_at` and `references_to` share the same
identities, deduplicate allocation names and preserve input-file/byte ordering.
Builtins can have typed occurrences without any local source target. Failed
bodies preserve completed signature occurrences; failed signatures and deferred
or failed applications contribute none. Recovered provisional arguments do not
become committed reference sites. Clients rebuild after edits and keep IDs and
byte ranges scoped to one semantic session and revision.

Completed class-body field signatures and ordinary committed method-local
`val`/`var` annotations also supply occurrences. `TypeReferenceRole::Field`
retains the declaring class/field and `Local` retains the method/local identity.
The same bounded annotation walk projects simple and nested applied types;
there is no new name resolution or inference. Explicit field types survive
initializer failures. Local annotations require an exact retained source/typed
binding and matching typed declaration; rolling back the member removes all
its local occurrences. Missing bodies or typed roots yield no local projection.
Qualified package-owned types contribute only their terminal class/trait token;
package prefixes and dots have no occurrence. The original parser name metadata
supplies exact ranges, including comments and backticks; completed semantic types
supply canonical identity. Qualifier segments count against the existing walk
budgets. Aliases, non-package selections and unsupported nested shapes still
discard the whole annotation, even when the typer accepts the underlying program.
Inferred placeholders and pattern binders,
field-initializer locals and local-method declarations remain outside this view.

Generic class-body field initializers compare class parameters with the matching
primary-constructor copies through the store's registered parameter order.
Typed RHS references retain executable constructor formals. Inferred field
signatures rebind those copies to class parameters, including in supported
nested applied types, so receiver substitution specializes an inferred field
on `Box[Int]` to `Int`. Different ordinals, unrelated classes and shadowing
method parameters remain distinct; no name-based equivalence or general bound
inference is introduced. Failed initializers preserve completed field signatures
and independent committed methods.

An undecidable expected-type comparison keeps
`ExpectedExpressionConformanceUnsupported` and its nested `TypeRelationError`.
It has code `typer.expected_expression_conformance_unsupported`, independently
of the mismatch category, and `typer_error_span` locates the checked expression
in the original source. Missing, foreign or unpositioned trees retain the ADT
without a location. Rendering is optional and reads no rolled-back type slots.

The focused Scala 3.9.0 check used revision
`777528f19a58e794c9954a42f433373472ec57f8` and manifest-verified compiler
artifacts. Both file orders accepted nested value annotations, the shadowed
class/method parameter example, and qualified nested annotations. Both rejected
a wrong field initializer and a missing local type. Scala acceptance does not
extend the remaining Rust typing/projection boundaries.
The standalone `value_annotation_api` tests additionally keep owned snapshots
across type edits, failed members and repair, with a same-named decoy declaration.

The standalone `type_reference_api` compiler-client tests depend only on `dotty`.
They cover nested applications, shadowing, bounds, decoy same-named declarations,
explicit and inferred calls, typed failure controls, source order and revision
replacement after releasing the session arenas. LSP protocol tests exercise the
same values through hover, definition and references in UTF-8/UTF-16 with emoji,
CRLF and edits. Standalone overloaded type applications without a value call retain the typed
`OverloadedTypeApplicationDeferred` error and supply no speculative references;
selected inferred overloads retain their existing checked evidence. Generic JVM
emission is outside this occurrence-index contract.

The pinned Scala 3.9.0 compiler at revision
`777528f19a58e794c9954a42f433373472ec57f8` accepts the two-file
Item/Box/Use/Holder/Shadow positive source cases in both source orders, including
nested applications, explicit call/allocation arguments and shadowed parameters.
This checks source-language acceptance independently; it does not certify the
facade's navigation data, which the focused and client regressions assert.


### Qualified written type occurrences and clients

`SourceMemberNames::type_name` retains exact parser tokens for ordinary identifier
and dotted type-reference paths, including intermediate qualifier segments and
backticks. Intervening comments stay outside the name token. `ResolvedMemberIndex` uses this metadata with completed
semantic types to project terminal package-owned class/trait names. It does not
perform another lookup or infer identity from qualifier spelling. The shared
walk covers method and ordinary primary-constructor annotations, fields, checked
method locals, explicit bounds and checked type arguments in the existing
method/allocation shapes. Compatibility method/constructor type queries include
the same supported class-name tokens. Package prefixes and dots have no class
occurrence; aliases, non-package selections and unsupported nested shapes still
suppress the whole annotation. The existing allocation/parent query restrictions
remain; this does not add qualified allocation or parent class-name queries.

The qualifier traversal shares the 64-level/256-node budget and validates original
source IDs, positions and syntax tokens. Projection is read-only. Signature
occurrences survive body failure; local and call-argument occurrences require
committed evidence and disappear when their enclosing attempt rolls back.

The sole-dependency `qualified_type_api` compiler client checks canonical owners,
same-named decoys, typed errors, edits, repair and owned snapshots after dropping
the arenas. The LSP stdio case checks exact backquoted Unicode ranges and targets,
references, missing local types, rejected calls and a qualifier edit to another
package in both URI orders and UTF-8/UTF-16. The pinned Scala 3.9.0 oracle at
`777528f19a58e794c9954a42f433373472ec57f8`, using manifest-verified compiler
artifacts, accepts four controls (all annotation/argument roles, Unicode types,
a nested union, and the LSP source) and rejects missing
types and a wrong explicit generic operand in both file orders: twelve checks.
Scala source acceptance and the Rust projection/rollback assertions are separate
evidence; this adds no source-language or generic JVM emission guarantee.

### Generic class-body field initialization and clients

The focused regressions exercise ordinary, `val` and `var` constructor formals,
explicit class-parameter fields, nested applied field types, inferred signatures,
receiver-specialized reads and writes, and retry after a rejected initializer.
Class and constructor symbols stay distinct. The conformance relation uses only
the authenticated primary-constructor correspondence; it preserves typed failures
for unrelated parameters, different ordinals and shadowing method binders.

The standalone `generic_field_api` compiler client has only the `dotty` dependency.
It retains declaration and receiver-adapted types after dropping the session,
checks both source orders with a same-named decoy class, and rebuilds through a
wrong initializer, repair and a field-type edit. The original snapshot remains
readable. The LSP stdio regression adds definition/references, the exact typed
failure marker, changing receiver arguments, UTF-8/UTF-16, CRLF and emoji.

A focused Scala 3.9.0 oracle run at revision
`777528f19a58e794c9954a42f433373472ec57f8`, using manifest-verified compiler
artifacts, accepted four controls (plain fields, accessor parameters, nested
inferred types and method shadowing) and rejected three (swapped class
parameters, a shadowing method's incompatible result, and swapped nested types)
in both file orders: fourteen checks. This verifies Scala source acceptance;
the Rust tests separately verify API identity, rollback, owned views and editor
updates. Generic JVM emission and general type-parameter-bound inference remain
outside this change.

### Explicit overloaded method applications and clients

`SourceTyper::explicit_type_application_candidates` prepares accessible bare or
stable selected methods, resolving a written leading type-argument list once.
Each typed candidate retains its original symbol, receiver-adapted binder,
shared ordered type arguments and either a substituted callable or a definite
`OverloadRejection`. Monomorphic methods and type-argument arity mismatches have
separate typed reasons; substituted bound failures reuse the existing bound
rejection. Unsupported bound relations fail conservatively. Inspection neither
chooses a method nor commits a source callee/value application. Success can retain
semantic allocations and checked receivers in its disposable session; failures
use the existing expression transaction and restore state.

Complete positional overloaded calls reuse this preparation and ordinary
applicability/specificity ranking. The selected typed reference, TypeApply and
`MethodInstantiation` retain canonical identities and `Explicit` origin. Value
operands are typed once; an entirely rejected explicit list reports its reasons
without typing values. Failed calls and injected late failures restore mappings
and evidence and can be retried in the same store. Named explicit overloads support their first strict required ordinary clause, and standalone overloaded type applications without a
value call remain deferred. Their diagnostic span now authenticates the original
TypeApply; without a matching source tree the ADT remains unlocated.

The facade copies checked evidence and provisional candidate data into existing
owned query views. It does not construct checked instantiations for provisional
candidates. Cursor prefixes preserve four formal positions and filter overloads
that differ at the third parameter, including generic and inherited receivers
and completed prefixes followed by later/contextual clauses. Rejection locations
include canonical method targets and generic ordinary value-parameter names.
The standalone compiler test `explicit_overload_api` uses only `dotty`; LSP stdio
regressions cover navigation, references, diagnostic ranges and edits through
failure/repair, both input orders and UTF-8/16 with emoji and CRLF. Generic JVM
emission and eta expansion are outside this source frontend increment.

The pinned Scala 3.9.0 compiler at revision
`777528f19a58e794c9954a42f433373472ec57f8` independently accepts the
receiver-adapted and curried/inherited positive examples and rejects bound,
type-arity, value and ambiguity controls, in both source orders. Separate controls
cover a monomorphic child competing with a generic base and a true generic override. This compiler
check is not a claim of identical diagnostic wording; exact library ADTs and
source ranges are asserted by focused and client tests.

### Compound written type occurrences and clients

`compound_types` checks constructor, method, result, field, local and bound
annotations, checked explicit method and allocation arguments, nested
applications, parentheses and repeated operands in both source orders. Each leaf
retains its own type, canonical owner and role; the enclosing owned type keeps
`Union`/`Intersection` structure. Source/semantic operator mismatches, swapped
operands, missing types and exhausted shared traversal budgets publish no
partial annotation. Parenthesized applied constructors retain the whole applied
view at their constructor token.

The sole-dependency `compound_type_api` compiler client exercises the same
contracts after releasing the session arenas. It checks same-named decoys,
shadowing method parameters, failed bodies, missing local types, a wrong explicit
operand, unsupported intersection bound checks, repair and an annotation edit
to another package. It does not interpret typed IDs across analysis revisions.
The LSP stdio regression checks individual leaf definitions/references and
structural hover values, a union-to-intersection edit, the two distinct
unsupported-bound codes and full argument ranges, rollback and repair in both
URI orders and UTF-8/UTF-16 with backquoted Unicode names, CRLF and emoji.

A focused Scala 3.9.0 oracle run at revision
`777528f19a58e794c9954a42f433373472ec57f8`, using manifest-verified compiler
artifacts, accepts six controls (annotation roles, bounds/explicit arguments,
intersection conformance, compiler-client sources, LSP union sources and an LSP
intersection edit) and rejects missing local types and a wrong explicit operand
in both file orders: sixteen checks. Scala accepts the intersection-conformance
control that Rust reports as typed unsupported behavior. Source acceptance is
separate evidence from the Rust API identity, rollback and navigation assertions;
this change adds no intersection-subtyping or generic JVM emission guarantee.

### Written function and tuple components and clients

`ResolvedMemberIndex::type_reference_at` projects named components of already
completed ordinary/contextual function and tuple annotations. Functions retain
the canonical `scala.FunctionN`/`ContextFunctionN` application with parameter
arguments followed by the result; tuple elements retain `scala.TupleN` order.
Function arities 0–22 and tuple arities 2–22 follow existing typer projection.
Named function parameters contribute their type components under the containing
annotation role, without introducing navigation declarations for their names.
Arrows, commas, parentheses and implicit constructors contribute no symbol.
Owned structural types remain the existing `SourceTypeKind::Applied` values.
Erased, impure, annotated and other unsupported function modifiers remain outside
this occurrence view. This does not add general dependent function typing.

The shared traversal validates the selected semantic constructor's family,
arity, package ownership and prefix, plus exact original child positions and
source order. It performs no constructor lookup. Named parameter wrappers count
against the same 64-level/256-node budget. Mismatched families, same-named decoys
outside the root `scala` package, reordered semantic arguments and exhausted
budgets publish no partial annotation. Store reads are immutable.

The typer retains already-checked function/tuple method arguments and ordinary
local annotations as one exact typed `TypeTree`. Reification requires that same
source/tree/type entry in its transactional `SourceTypeIndex`; another tree with
the same spelling is insufficient. Rollback restores cache entries, typed/source
mappings, local bindings and selected method instantiations together. Existing
bounds and conformance checks still run first. Contextual-value evaluation keeps
its existing argument search and can report `MissingContextualArgument` even
where Scala's expected contextual-function typing accepts the source below.
This increment does not change that separate typing limitation.

The sole-dependency `function_tuple_type_api` compiler client verifies canonical
identities, applied shapes and containing roles after arena release in both file
orders. It checks explicit allocations, a selected generic overload, missing
local components, a wrong explicit operand, repair and a function-to-tuple edit
targeting a same-named class in another package. The LSP stdio test additionally
checks exact Unicode ranges, definition/references, structural hover and checked
signature help through errors and edits in both URI orders and UTF-8/UTF-16,
including CRLF and emoji. Small source declarations provide nominal Scala
identities in these isolated API fixtures; they are not implementations of the
standard library.

A focused Scala 3.9.0 oracle at revision
`777528f19a58e794c9954a42f433373472ec57f8`, using manifest-verified compiler
artifacts and the real standard library, accepts six controls (ordinary function
components, tuple/contextual components, compiler-client sources, contextual
value evaluation, LSP sources and a function-to-tuple edit) and rejects missing
local components and a wrong explicit operand in both file orders: sixteen
checks. The contextual-value control is accepted by Scala and retains Rust's
existing typed `MissingContextualArgument` boundary. Source-language acceptance
is separate evidence from the Rust API identity, rollback, navigation and
revision tests. Function/tuple invocation semantics, general conformance and
JVM emission remain outside this change.


### Owned by-name/repeated parameter modes and clients

`SourceType::capture` retains the exact `ByName { result }` and
`Repeated { element }` types as owned `SourceTypeKind` variants. Wrappers share
the existing 64-level/256-node traversal budget, cycle detection and typed
unavailable/unsupported failures. Capturing is read-only and yields no partial
view on failure. Names and structural children remain readable after arena
release; all IDs keep their original session meaning.

`SourceSignatureParameter::varargs` preserves the canonical method formal flag.
For source `T*`, the method formal retains its element type and this flag; the
parameter symbol retains the distinct `Type::Repeated` marker. Generic method
formals keep the original `Poly`/`ParamRef` binder correspondence, which must not
be reconstructed by comparing the marker's raw element ID or by spelling.
Malformed repeated method formals (non-final, contextual/implicit, erased,
by-name or an embedded `Repeated` type) have no owned signature projection.
Written type components inside method `=> T` and `T*` annotations preserve their
canonical identities, token spans and containing `MethodParameter` role.
Marker/flag mismatch and exhausted shared budgets publish no partial annotation;
arrows and stars contribute no reference.

Committed positional non-polymorphic by-name calls expose checked signatures,
argument order and exact formal bindings, including multiple value clauses.
Unfinished unique-method help checks completed operands against the by-name
result while preserving its wrapper in the presented signature. Accessible
unsupported overload buckets are suppressed as a whole; hiding those candidates
must not select a strict sibling. Named by-name calls and first-clause generic
by-name inference remain outside this query contract. A generic later clause
needs a checked substitution from an earlier clause. Repeated declaration
capture does not enable repeated-call help or sequence typing.

Existing `VarargsApplicationParameterDeferred`,
`VarargsParameterReferenceDeferred` and `UnsupportedPolymorphicApplicationShape`
ADTs now have shared stable codes and optional default rendering. Source
locations authenticate the original tree and source: the whole call for the
two application failures and the parameter read for the reference failure.
Missing, mismatched or unpositioned trees retain the typed error without a
fabricated range. These codes do not acquire call-error deduplication identities.
Failed bodies publish no checked call evidence, while independent members and
completed declarations stay queryable.

The sole-dependency `parameter_mode_api` compiler fixture covers exact owned
method and parameter types, canonical generic binders, checked and unfinished
four-slot calls, repeated/poly/operand errors, failure/repair, mode edits and
retained snapshots in both file orders. LSP protocol tests cover provider and
consumer edits, method/parameter hover, leaf definition, checked/provisional
signature help, diagnostic removal and independent-member survival in both URI
orders and UTF-8/UTF-16 with backquoted Unicode, CRLF and emoji. Type formatting
and protocol conversion remain client responsibilities.

A focused Scala 3.9.0 oracle at revision
`777528f19a58e794c9954a42f433373472ec57f8`, using manifest-verified compiler
artifacts and the real standard library, accepts eight controls (declaration
modes, compiler-client sources, LSP sources, strict-mode edits, compatible
repeated calls, generic by-name calls, named by-name calls and repeated reads
returned as `Any`) and rejects two (a repeated read returned as `Int` and a
wrong by-name operand) in both file orders: twenty checks. Scala accepts valid
repeated, generic by-name and named by-name controls beyond Rust's currently
supported application subset. The repeated-read control returning `Any` is
distinct from the invalid `Int` result used to exercise Rust's earlier deferred
read error. Source-language acceptance is separate evidence from Rust's API
identity, rollback and revision assertions. No thunk, runtime sequence, overload
inference or JVM lowering implementation is added by these projections.


### Owned literal singleton queries and external clients

`SourceTypeKind::Literal` retains a typed `SourceLiteral` for the existing
Boolean, Char, Int, Long, Float, Double and UTF-8 String source singleton subset.
The original semantic type identity is preserved. Character code units and
floating bit patterns are lossless, including signed zero and NaN payloads;
strings are copied as decoded text from the original name table. These values
are owned presentation data, not a second canonical constant model. Their
structural equality does not implement Scala conformance or widening.
Unit, Null, Byte, Short, Class, UTF-16-only String constants and unavailable
interned strings retain a typed unsupported projection. Source `Unit`/`Null`
annotations remain named types. Stable term/this singleton views are unchanged.

Completed methods, fields and locals retain these types after arena release.
Checked method and constructor instantiations retain explicit literal type
arguments. Annotation traversal authenticates each `SingletonTypeTree` and its
original positioned literal against the completed constant payload. Literals
contribute no navigation symbol; surrounding class/type-parameter occurrences
keep their roles and exact tokens. Applied, compound, function and tuple shapes
share the existing depth/node budget. A wrong value/kind or exhausted budget
publishes no partial annotation.

`SourceTyper::expression_type_for_expected` exports the existing constant-aware
expression type selection. It preserves a direct constant when the expected
type contains a singleton alternative and otherwise uses ordinary widening.
It neither checks conformance nor retypes an expression. Success can retain
symbol completion and resolver allocations; errors restore the same semantic,
resolver and source-type-cache state as ordinary expression widening. The
expected-type search memoizes completed negative union searches by type ID and
depth, avoiding exponential tree expansion of shared DAGs without concealing
depth errors on deeper reuse. A 64-node shared-union regression checks progress,
a later literal alternative and the existing depth failure; no wall-clock
threshold is used.

Unfinished method and supported primary-constructor help reuse this operation
for completed operands. Four-slot overloads that differ at the third literal
retain the right provisional signatures and agree with checked call selection.
Explicit generic arguments, later clauses and by-name result types use the same
adaptation. Unfinished operands still drive no generic inference, and unsupported
parameter modes keep their existing conservative boundaries. String annotation
views do not add String value typing without the canonical Java String identity.

The sole-dependency `literal_type_api` compiler client checks decoded payloads,
canonical selected overloads and class targets, generic instantiations, exact
mismatch ADTs/codes/ranges, absent locations without an original tree, source
edits, repair and readable old snapshots in both file orders. LSP stdio tests
exercise declarations, literal-containing applied types, definitions, checked
and unfinished signature help, wrong operands and results, provider/consumer
edits and independent-member survival in both URI orders and UTF-8/UTF-16 with
CRLF and non-BMP text. Formatting stays in the client. Existing diagnostic
argument descriptions retain the generic `<literal type>` label. The diagnostic
evidence API below now captures the compared types before a failed transaction
discards them; ordinary query snapshots do not reconstruct those discarded types.

A focused Scala 3.9.0 oracle at revision
`777528f19a58e794c9954a42f433373472ec57f8`, using manifest-verified compiler
artifacts and the real standard library, accepts eight controls (values/calls,
nested annotations/applications, String singleton results, function/tuple
components, compiler-client sources, LSP sources, provider edits and equivalent
String escape spelling) and rejects four (a wrong literal operand, a wrong
result, a wrong third overload value and a missing nested component) in both
file orders: twenty-four checks. Scala acceptance is separate evidence from
Rust API identity, rollback, projection and revision assertions. This increment
adds no literal-specific JVM lowering, stable-path projection or new conformance
semantics.

### Owned type evidence for failed comparisons

`TypeMismatchTypes` retains separate `Result<SourceType, SourceTypeError>` values
for the actual and expected types at a failed comparison. The owning shared
projection definitions now live in `dotty-core`; their existing facade paths
remain the same Rust types. Capturing evidence is read-only and independently
bounded to 64 levels and 256 visited nodes per side. Unavailable, cyclic,
unsupported or over-budget data remains a typed projection failure, without
erasing the other side or replacing the original typing error. A failed side
publishes no partial type view. Supported structure, copied names, decoded
literal values, character code units and floating bits outlive the session.
Original IDs cannot be used to recover discarded state: rollback can reuse
their slots. Evidence must be captured before that rollback, not reconstructed
from an old error ID afterward.

`ApplicationArgumentTypeMismatch`, `ExpectedExpressionTypeMismatch`, the
specialized condition/return/local-initializer variants described below, and each
`OverloadRejection::ArgumentNonConformance` carry the pair. The typer and
reported facade errors expose `mismatched_types()` without allocation or arena
access. Overload failure as a whole returns `None`; its candidates retain their
own comparisons and existing written/formal ordinals. Candidate reasons are
captured when retained after the overload set fails. Generic inference moves
an already captured error pair rather than recapturing discarded type slots.
Assignment-target failures, branch joins and unsupported-conformance errors
remain outside `mismatched_types()`'s subset. The broader `compared_types()`
described below includes the six indecisive relation variants. An assignment RHS mismatch already uses
`ExpectedExpressionTypeMismatch`. Optional legacy descriptions and library
default messages stay available; formatting is a compiler/LSP decision.

Unit regressions force type-slot reuse after rollback and retain the original
literal comparison. Root tests cover failed field/method attempts and separate
overload reasons. The sole-dependency `owned_mismatch_api` client releases
stores and error objects before inspecting retained evidence, checks canonical
constructors in `Box[2]` versus `Box[1]`, typed unsupported/over-budget data,
missing locations without the original tree, independent successful calls and
repair in both file orders. LSP protocol tests exercise direct and nested
literal comparisons, per-candidate related information, provider/consumer
errors and edits, surviving declarations/calls and clearing diagnostics in
both URI orders with UTF-8/UTF-16, CRLF and non-BMP text. The client chooses
`Expected 1, found 2` from ADTs; it does not parse legacy description strings.

A focused Scala 3.9.0 oracle at revision
`777528f19a58e794c9954a42f433373472ec57f8`, using manifest-verified compiler
artifacts and the real standard library, accepts the repaired client, a matching
provider/caller edit and repaired nested literal annotation, and rejects direct
argument, field, result, overload-set and nested applied-type mismatches in both
file orders: sixteen checks. Scala acceptance is separate evidence from Rust's
rollback, ownership, ID, diagnostic-range and revision assertions. This API
change adds no source-language acceptance, conformance or JVM lowering rule.

### Specialized condition, return and local-initializer evidence

`IfConditionTypeMismatch`, `WhileConditionTypeMismatch`,
`ReturnExpressionTypeMismatch` and `LocalValueTypeMismatch` retain the same
`TypeMismatchTypes` through `mismatched_types()`. Condition and explicit-value
return adapters move the already captured pair without re-reading discarded
IDs. Bare returns capture canonical `Unit` against the declared result. Local
`val`/`var` initializers capture their adapted type and annotation before the
enclosing attempt restores allocations, scopes and typed mappings. Their
original variants, source/tree identities and actual/expected IDs remain intact.
The new public `types` field is required for downstream manual construction.

The four stable categories are `typer.if_condition_type_mismatch`,
`typer.while_condition_type_mismatch`, `typer.return_expression_type_mismatch`
and `typer.local_value_type_mismatch`. Facade reports retain codes, enclosing
class/member ownership and views after arena release, even without an AST.
Locations still validate the original condition, return value/bare return, or
local initializer. Missing/unpositioned children and wrong-source trees do not
produce guessed ranges. Unsupported relations keep their typed causes and
remain separate from a proven mismatch and from a failed type projection.
Library default formatting remains optional; the LSP fixture chooses messages
from the typed views.

Unit regressions include transient union condition types, forced discarded-slot
reuse, retry stability, explicit and bare returns, literal local `val`/`var`
initializers, applied literal arguments and unsupported parameter relations.
Facade tests retain ownership, codes and comparisons with original, foreign or
absent trees. The sole-dependency compiler fixture covers all four variants,
the existing assignment RHS path, exact spans, canonical provider identity,
independent calls, failed-local absence, repair and readable old snapshots in
both source orders. LSP stdio tests cover consumer errors and repairs, provider
errors and partial repair, changing `Box[2]` to `Box[1]`, surviving declarations
and independent calls in both URI orders and UTF-8/UTF-16 with CRLF, non-BMP text
and an accented local name. Two inline JVM control expectations gain only the
new owned evidence in their error detail; rejection categories and original
IDs remain unchanged. Revision-specific oracle reports are not regenerated.

A focused Scala 3.9.0 oracle at revision
`777528f19a58e794c9954a42f433373472ec57f8`, using manifest-verified compiler
artifacts and the real standard library, rejects each consumer's condition,
explicit/bare/literal return, local `val`/`var`, assignment RHS and applied-local
mismatch and accepts its repaired source in both file orders: thirty-six checks.
This verifies source acceptance independently of Rust's typed-error payloads,
rollback, ownership, range validation and edit tests. No source-language,
conformance or JVM lowering rule changes in this increment.

### Owned evidence for indecisive conformance checks

`TypeComparisonTypes` is an outcome-neutral alias for `TypeMismatchTypes`, with
the same Rust identity, fields, projection limits and debug representation.
`TyperError::compared_types()` and `ReportedTyperError::compared_types()` borrow
the existing proven-mismatch pairs and pairs retained by these indecisive errors:
`ApplicationArgumentConformanceUnsupported`,
`ExpectedExpressionConformanceUnsupported`, `IfConditionConformanceUnsupported`,
`WhileConditionConformanceUnsupported`, `ReturnExpressionConformanceUnsupported`
and `LocalValueConformanceUnsupported`. Their `types` field is now required for
manual construction. Capture it before rollback, never by rereading discarded
IDs. The existing narrower `mismatched_types()` returns `None` for each one.
`OverloadRejection::compared_types()` borrows its existing nonconformance pair;
unsupported/name/arity/bound reasons and whole overload failures do not acquire
an invented pair. No conformance or candidate-selection rule changes.

The original error ADT and typed `TypeRelationError` cause distinguish an
undecidable check from a proven mismatch. Independently typed projection failures
describe evidence quality, not that relation cause. Capturing supported names,
parameters and nested structures is read-only and independently bounded to
64 levels and 256 visited nodes per side. Condition/explicit-return adapters
move the captured pair; bare returns retain `Unit` versus the declared result;
local `val`/`var` initializers retain the adapted type and annotation. All paths
capture before their enclosing transaction rolls back. Copied data survives
arena release and discarded-slot reuse, but symbol/binder IDs remain tied to
the originating session. Existing successful work and retry behavior remain.

The six codes follow the `typer.<variant_in_snake_case>` spelling, including
the existing `typer.expected_expression_conformance_unsupported`. The other
five categories are newly classified. Codes and copied types require no AST.
Facade reports retain class/member ownership and validate the original expected
expression, condition, return value/bare return, or local initializer. Missing,
inconsistent, unpositioned or wrong-source trees do not produce guessed spans.
The argument variant additionally requires `argument_tree`, an optional exact
source value link excluding a named-argument wrapper. Written operands use their
written index in the current argument list, fixing the previous formal ordinal
for reordered named arguments. The facade validates that link before reporting
the value range. Extension receiver failures retain `None` and legacy ordinal
zero; they remain unlocated instead of pointing at the first written operand.
Callers must preserve the original same-session AST: same-slot foreign IDs cannot
be authenticated. These indecisive errors do not acquire a call identity.

Unit regressions force transient type-slot reuse, compare canonical parameter
symbols and polymorphic binders, retry failures, and distinguish unrelated
same-named classes and parameters. Facade tests check typed causes, codes,
ownership and exact source sites with original, foreign or absent ASTs. The
sole-dependency compiler client covers ten expression shapes in both file orders,
indecisive-to-proven-to-valid signature edits, retained snapshots after arena
release, failed-local absence and an independent successful call. LSP protocol
tests cover the same transitions plus provider edits in both URI orders and
UTF-8/UTF-16 with CRLF, emoji and an accented local name. Presentation remains
client policy: the fixture uses `Cannot check whether T conforms to Int` and
later `Expected Int, found Boolean` from ADTs, with a fallback if projection
fails. Library default messages remain available and no strings are parsed.

A focused Scala 3.9.0 oracle at revision
`777528f19a58e794c9954a42f433373472ec57f8`, using manifest-verified compiler
artifacts and the real standard library, rejects each unsupported generic
comparison and each concrete mismatch and accepts each repair, in both file
orders: sixty checks. Scala's acceptance classification is independent of
Rust's explicitly incomplete conformance engine, typed-error payloads,
rollback, source-range and revision tests. This API increment adds no
source-language acceptance or JVM lowering rule.

The focused ordinary-cohort gate keeps its historical receipts unchanged.
For `SortedMap.unsorted`, the original `ClassInfoUnavailable` blocker now also
retains a typed unsupported actual projection and canonical `Map[K, V]` expected
view. Its verifier accepts only this exact measured diagnostic extension in
both passes, preserving the original cause, source site, result and all other
root fields. Negative tests reject changed symbols, names, types, causes,
results and divergent passes; this does not count as additional typed acceptance.

### Cooperative cancellation of signature and body work

`SourceTyper::controlled` separates `AnalysisError::Cancelled` from the original
typed language/structural error. Shared control types live in `dotty-core` and
are re-exported by the facade. Polls cover recursive signature completion,
source type syntax, expression traversal and transaction entry/commit. Existing
rollback restores store/resolver state, local/scope caches, warnings and typed
roots/mappings. Earlier commits remain available. Controlled signature mapping
publication additionally restores its destination if cancellation follows merge.
Uncontrolled APIs keep their existing results. The documented internal
`TyperError::AnalysisCancelled` carrier receives no diagnostic code or source site.

Facade phases retain their waits and failure cache on cancellation. A fresh
control can continue unready signatures; cancellation never marks a provider
failed. Interrupted body checks retain earlier members in a typed partial result
that cannot be used as a complete backend plan. Tests force each observed
checkpoint, retry with retained work, preserve a cross-file waiter and compare
fresh/retried class bytes and JVM output. A real classpath loading test verifies
resolver/store rollback and same-session retry. LSP protocol/worker tests cover
obsolete revisions and rapid edits in both encodings and URI orders.

These contracts add no source-language acceptance, conformance or emission rule.
Cooperative checks do not preempt blocking resolver/caller code or promise a
wall-clock bound. Detailed guarantees, partial-result obligations and measured
control overhead are recorded in
[cooperative-analysis-cancellation.md](cooperative-analysis-cancellation.md).
