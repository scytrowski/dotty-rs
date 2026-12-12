# LSP integration fixture

This standalone Rust package exercises the public `dotty` API as a language
server would. Cargo builds a test executable named `dotty-lsp`. The fixture
owns its workspace and lockfile, so its LSP dependencies stay outside the
compiler library. The production language server belongs with the future
compiler in a separate repository.

Set `JAVA_HOME` to a JDK 21 installation for the binary dependency test.
From this directory, run the protocol regression with:

```sh
cargo test --locked
```

The integration test starts the executable and exchanges LSP messages over
standard input and output. It opens two CRLF documents, edits a call in memory
to select a different overload, and checks the declaration and name ranges in
the other document. A type error in a sibling method produces a versioned
diagnostic while navigation still works. Repairing the method clears the
diagnostic. The test runs with UTF-8 and UTF-16 positions and an emoji before
the call. A second scenario checks an inferred field in Consumer.scala against
a method in Provider.scala in both file orders. Signature and body checking
report one error at `provider.value(1)`. Editing it to `provider.value()`
clears the diagnostic. The fixture routes direct semantic diagnostics by
`SemanticDiagnostic::source`. It keeps the typed payload until publication,
including warnings from successful members of a partial class.
The fixture calls `finish_with_body_work` and checks signature-ready members.
A rejected signature supplies its own marker. Independent checked methods
retain their navigation bindings while a dependency is broken. The fixture
records each outcome in `CheckedClassBodies` and builds one `ResolvedMemberIndex`
for the current document versions. Both `textDocument/definition` and
`textDocument/references` read this index after the semantic arenas are released.
Source navigation uses `ResolvedMemberIndex::symbol_at`; references additionally
accept typed occurrences without a source definition through `type_reference_at`.
For `textDocument/hover` the fixture reads type occurrences and parameters before
falling back to `symbol_info_at` on the same revision.
It formats the typed class, value or method locally and returns the written name
range in the negotiated encoding. Editing a call changes the selected signature;
a rejected call returns JSON `null` until repaired.

For `textDocument/signatureHelp`, the client passes the insertion position to
`ResolvedMemberIndex::call_signature_at`. It renders the selected method and
its formal parameters, highlighting the formal bound to the written argument at the cursor.
The stdio regression checks nested calls, a change of overload after an edit,
and a rejected sibling call in both negotiated encodings. The request covers
completed source method applications with a committed source target, including
generic calls with retained instantiation evidence. Multiple
ordinary clauses and explicit `using` clauses retain declaration order, while
`active_clause` and its local parameter ordinal select the flat LSP parameter
index. Hover and signature help render every clause and distinguish `()` from
`()()`. Inside an empty list the fixture keeps the full label and sends an empty
parameter array, avoiding LSP 3.17's fallback highlight of parameter zero. Stdio
tests cover four arguments across three lists, overload selection after an edit,
UTF-8/UTF-16 positions, later-clause parameter definitions/references, nested
empty lists, and a rejected sibling followed by repair. The compiler-client
integration additionally checks both file orders and snapshots after arena release.
Named arguments and defaults retain their first ordinary clause subset. For an
unfinished call the fixture keeps the parser diagnostics, then builds an
`IncompleteCallIndex` at the end of the revision. It returns the compatible
signatures in lookup order. When a written name selects different formal
ordinals, each signature carries its own `activeParameter`. Agreement uses
the shared top-level field. Hover continues to require a
committed target. The four-parameter stdio test keeps two overloads through
the first two arguments and narrows them when the third argument is typed.
A second stdio test keeps the call unchanged, edits the local third argument’s
initializer from `2` to `false`, then undoes the edit. The fourth formal
changes from `Boolean` to `Int` and back in both position encodings. The test
also exercises the same call inside `val result = …`. Completing the fourth
argument and closing the call selects the predicted overload and clears the
syntax diagnostic.

Generic methods also accept reordered named arguments in the first strict
required ordinary clause, with explicit or inferred method types. The stdio
regression opens an explicit named prefix, completes it, removes the explicit
types, changes a candidate-specific label, introduces a wrong operand and repairs
the call. It checks all four formal highlights, concrete signatures, label
definitions/references and diagnostic cleanup in both URI orders and position
encodings, with CRLF and non-BMP text before the call. A separate unsupported
inference test checks a located diagnostic and repair using explicit types.
The fixture still keeps all message rendering locally; the library reports typed
errors and canonical identities. These cases do not add generic JVM emission.

For first-clause ordinary source defaults the fixture displays `= …` from the
parameter's registered getter. The provider-edit stdio test removes a default,
checks the missing required formal on the unchanged call and restores the
signature by undoing the edit in either encoding.

Bare calls follow lexical shadowing. Adding `val pick = 0` before the call
suppresses its signature help until undo. Member calls also follow access at
the use site. Changing one overload in `Ops.scala` to `private` removes it
from the other open document’s candidates. The other overload stays visible
for compatible prefixes, and undo restores the original suggestions at the
same cursor position.

The references request accepts positions on direct calls, supported field accesses, method parameter
reads, ordinary method-local values and variables, and their declaration names. Field queries cover public selections,
bare uses of the enclosing class’s fields, and its private body fields written
with a bare name or `this`. The stdio tests rename a parameter so it shadows a
field and then undo the edit. The bare read changes from a field to a parameter at the same byte offset,
while the explicit and cross-file field references stay available. Overload tests
check the exact parameter token and its references in UTF-8 and UTF-16.
Tests for nested blocks check distinct local declarations and reads before and
after a sibling method fails. Renaming a local to shadow a parameter redirects
a read at the same offset; undo restores both reference lists.
The method signature scenario follows both type annotations in `def copy(x: Base): Base = new Base()`.
Editing only the parameter type to `Peer` moves one reference. The result and allocation continue to
point to `Base`. Undo restores all three references in both UTF-8 and UTF-16.
The construction scenario follows the class, argument and method in `new Base(start).read()`.
An edit to `new Peer(start)` retargets the allocation and `read` method. Undo restores
both links, and a separate subclass retains its reference to `Base` throughout.
The superclass scenario follows `Base` in `extends Base(start)` into its defining file.
An edit to `Peer(start)` and undo move one reference while preserving the other subclass
and the argument definition in both position encodings.
The index includes committed parent argument bindings from the header phase.
An edit between two constructor parameters in a parent application moves that
reference between declarations while retaining the initializer reads in both files.
The `includeDeclaration` option adds the defining name. An edit that moves one
call between overloads preserves the other caller, even with a failing sibling. The fixture renders the message at
publication. Two inferred fields with matching bad calls retain independent
markers as each field is repaired.

The fixture uses `ClassHeaderPhase::complete_all` to visit headers and retry released waiters. Its final report supplies
the classes eligible for member checking, dependency blockages and the original
constructor and header errors. A protocol test checks that the
marker on the parent argument clears after an unsaved change to its type.
Another test opens a constructor with an unknown type after an emoji. It checks
the range in both position encodings, repairs the type in memory and resolves
a call to the same overload in a separate file before and after the repair.
A class waiting on the broken constructor stays free of secondary diagnostics.
Its own call becomes navigable once the base class is repaired.
When no source range is available, it sends the message to the editor log
and leaves the document free of a marker for that error.

The fixture passes its session resolver to `MemberSignaturePhase::complete_all` for members selected from ready classes.
A protocol test breaks the initializer of `seed`, checks the original diagnostic
and an independent sibling error, then repairs the initializer and verifies the
cross-file definition link in both UTF-8 and UTF-16. Completion wakes
direct waiters. Both phases produce a `SignatureBlockageReport` with the
source positions of the cycle participants. A stdio regression creates and
repairs a cross-file inheritance cycle. Only its two participants receive
cycle markers. A third document containing a downstream class keeps its
independent call error through both edits.

The field-declaration scenario opens `private[Missing] val hidden: Int 1`.
It checks for one parser report at the literal. Inserting `=` exposes the
naming report at `Missing`, and removing the qualifier clears the document.
A subsequent edit puts two declarations on one line. Inserting a semicolon
clears the resulting separator diagnostic.
Both clients bind the result of `dotty::parse_source` with `DetachedSource::bind`
to obtain owned `SyntaxDiagnostic::Lexer` and `SyntaxDiagnostic::Parser` values.
Both clients use `ParsedSource::prepare_classes` to collect prepared files for
`NamedClassSources` and retain the original `PreparationDiagnostic` payloads.
A stdio test inserts a trait between two classes, checks its diagnostic after
an emoji in both position encodings, and follows a call from a second document
to the overload in the later class. Editing the trait into a class clears the
marker and preserves the link. It uses this collection to resolve signatures by
symbol and find the caller and target files for direct-call navigation.
The stdio test continues navigating between two clean files while a third
moves through parser rejection, namer rejection and repair.
The server renders preparation diagnostics at publication and sends each
available stable code in the LSP diagnostic's `code` field. A cross-file
stdio test checks that navigation resumes on the first partially prepared
version, while the model still reports an omitted trait. The final edit
clears that report in both position encodings.

A separate protocol test opens a field with a missing equals sign and a trailing
unterminated comment. Closing the comment removes its marker while the parser
marker stays on the literal. Inserting the equals sign clears the document.
Reopening the comment produces a lexer diagnostic even when parsing is clean.
The test checks the document version and exact UTF-8 and UTF-16 positions.

For a positional call to a legacy implicit clause, analysis retains the typed
warning until publication. The stdio test checks its stable code, warning
severity and argument range alongside an independent argument type error. After
the type error is repaired, editing `f(1)` to `f(using 1)` clears the warning.

For a quick interoperability check with Neovim 0.10+, run from this directory:

```sh
cargo build --locked
DOTTY_LSP_BIN="$PWD/target/debug/dotty-lsp" nvim --clean --headless -l tests/editor.lua
```

The editor command jumps from a call in B.scala to the method name in A.scala.


The public-field stdio scenario reads and writes a constructor field. Editing
the writer's receiver type moves that usage to a body field in a different class.
A subsequent Boolean assignment reports the mismatched value and removes the
uncommitted write. The sibling method's read remains navigable in both UTF-8
and UTF-16.

The external dependency test compiles `demo.External` with `javac --release 21`.
The test passes the absolute class output directory in the fixture's optional
`initializationOptions.classDirectory`. The server combines that directory with
`$JAVA_HOME/jmods/java.base.jmod` and borrows this classpath for each fresh
analysis. After deleting only `External.class`, the test reopens the same
document to trigger a new analysis and checks the constructor diagnostic in
UTF-8 and UTF-16. The client also tests the underlying typed error before
publishing it.

For a checked `a.pick(right = right)`, definition, hover and references use
the retained member index for both tokens. The label targets the formal of
the selected overload; the operand targets the caller's local declaration.
The stdio test changes only the local initializer from `4` to `true` and
back. It verifies both reference lists and both definition ranges after each
edit in UTF-8 and UTF-16.

For rejected ordinary overloads, the client publishes one diagnostic on the call.
With `publishDiagnostics.relatedInformation`, it includes each candidate's operand
or label and its available provider declaration. The stdio fixture changes
`pick(right = true)` to `pick(flag = true)`, checks the repaired definition link,
then undoes the edit and verifies the restored evidence in UTF-8 and UTF-16.

For a checked direct superclass call, signature help displays the parent clause
in declaration order. In `extends Base(count = initial, id = id)` the first
label selects formal 1 and the second selects formal 0. The two `id` tokens
navigate to the parent field and child parameter respectively. Renaming
`Base.count` invalidates the old label in the unchanged child document.
Updating the child restores its signature, references and definition link.

For an unfinished `new Base(` or `extends Base(`, the fixture reads a provisional
primary signature from `IncompleteCallIndex`. The active parameter follows the
written label while parser diagnostics remain visible. The stdio test renames a
provider parameter, repairs the label and closes the list. The final definition
link comes from the newly checked revision.


Structural types in retained signatures come from `SourceTypeKind`. The client
formats named types, nested applications, unions, intersections and type
parameter references locally. Generic declaration hovers render the ordered
parameters and both semantic bounds. The structural-type stdio regression checks
`Box[Int]`, `Int | Boolean`, an intersection parameter and `identity[T]`, then
edits the same file to `Box[Boolean]`. Hover and ordinary call signature help
refresh in both position encodings with an emoji before the call.


Completed generic calls use `ResolvedMemberIndex::call_instantiation_at` for
hover and `ResolvedCallSignature::instantiation` for signature help. The fixture
renders `id[Int](x: Int): Int` at a use while the definition still displays
`id[T >: Nothing <: Any](x: T): T`. The copied type arguments, clause types and
result come from the typer's committed substitution, including inferred arguments;
the client does not infer them again. A separate use of `id[Boolean]` keeps its own
view. The stdio regression changes one use from Int to Boolean and checks that
another use remains Int, in UTF-8 and UTF-16. Further regressions cover explicit
call navigation/references, a selected generic overload, several value lists,
explicit `using`, and precise argument/bound errors that disappear after repair.
The fixture chooses the bound-error message by matching the original typed
error; the library's error remains an ADT, including when it has no stable code.

Unfinished method calls also retain all value clauses and known generic type
arguments. The fixture renders the full signature while `active_clause` and its
optional local formal choose the flat LSP index. Empty clauses send no parameter
highlight. A completed prefix such as `keep(7)(` obtains `T = Int` from the typer;
`keep[Int](` uses explicit evidence. An unfinished first generic clause does not
infer type arguments. The stdio regressions edit a four-argument call through
ordinary and explicit contextual lists, revisit earlier and nested completed
calls, and close the final list to switch to the checked view. They also edit
known generic arguments from Int to Boolean and reject invalid completed
prefixes, in UTF-8/UTF-16 with an emoji and CRLF documents. Parser diagnostics
remain visible throughout recovery and clear after a successful repair. These
owned provisional snapshots never become checked hover/navigation targets.

For bounded unfinished calls in intact method bodies, the fixture now uses
`ParsedSource::prepare_classes_recovering_calls`. The file enters the normal
header/member phases once, with its original parser diagnostics and canonical
recovery records. A declared result can remain available while the body is
withheld; an inferred result has the typed `BodyUnavailable` cause and its
waiters retain the provider identity. The fixture publishes the original syntax
findings rather than a second marker for that availability cause.
`ClassBodyWork` skips withheld bodies, checks independent siblings and retains
partial committed mappings. The checked index and provisional call index share
those original named sources. A partial class cannot supply a complete body for
backend planning, even when its only syntax defect is a missing closing `)`.

Two stdio regressions edit a method in a CRLF document through clean input,
unfinished application and repair. Hover, definition and references for methods
before and after the edit stay available, and a third document continues to
resolve the class and its good method. Another case with an inferred result
keeps the original syntax diagnostics and an independent argument-type error
without adding missing-class or dependency markers. Both cases run in UTF-8 and
UTF-16 with emoji. All previous provisional-call/constructor tests remain in the
protocol suite. Lexer findings, damaged headers, missing enclosing class closers
and unrelated syntax recovery retain the conservative path; this is a bounded
source-recovery API, not acceptance of arbitrary malformed input.

For generic class receivers, hover first uses `member_type_at` to obtain the
receiver-adapted field or method signature. A method's own type application then
uses `call_instantiation_at`; checked signature help combines both substitutions.
`symbol_info_at` keeps the declaration's original type parameters. The protocol
test covers two files with simultaneous `Box[Int]` and `Box[Boolean]` uses,
field reads/writes, explicit and inferred method type arguments, definition and
references, and edits through a type error and repair. It runs in UTF-8/UTF-16
with emoji and CRLF text; message rendering stays in this fixture client.

Provisional method candidates now retain receiver-specific signatures too.
Editing `Box[Int].keep(7,1)` through `keep(` and `keep(7,` keeps concrete `Int`
parameters and result. The fixture's existing signature renderer consumes the
shared typed clauses without implementing receiver substitution. The protocol
regressions cover changing the receiver to `Box[Boolean]`, inherited methods,
explicit and inferred method arguments, later/`using` clauses, four-parameter
overloads differing at the third formal, parser diagnostics, and typed argument
or bound errors followed by repair. They run in UTF-8/UTF-16 with emoji and CRLF.
Successful siblings retain hover and navigation; unfinished candidates never
become committed definition/reference sites. Closing the edited call selects
the checked view with the same concrete signature.

Generic primary constructors now use the same typed frontend evidence across
files. Checked signature help reads `construction_signature_at`; unfinished
explicit allocations read `primary_constructor_at`. The fixture renders copied
concrete parameters and applied instance types without substituting class or
constructor binders. Protocol tests exercise both URI orders, explicit and
inferred instantiation, definition/references, concrete field hover, four
parameter positions, Int-to-Boolean edits, UTF-8/UTF-16, emoji and CRLF. Failed
value, bound and explicit type-arity checks retain typed diagnostics with exact
ranges and clear after repair. Raw generic unfinished calls provide no help;
provisional allocations contribute no committed definition or references.
Constructor diagnostic wording belongs to this fixture, not the semantic ADT.


Field and ordinary method-local value annotations use the same typed occurrence
API as method signatures. The stdio regression changes `Box[Item]` to
`Box[Other]` on a field and local variable, checks hover/definition/reference
updates, introduces a missing local type, repairs it, and then rejects the field
initializer while retaining its completed annotation. It runs in both URI orders
and negotiated encodings with CRLF and non-BMP text. A second regression follows
a local `T` annotation to the shadowing method's type parameter and keeps its
references distinct from the class parameter. Message rendering and protocol
position conversion stay in this fixture.

Written unqualified and package-qualified types use
`ResolvedMemberIndex::type_reference_at`.
Hover formats the retained applied type (`class Box[Item]`) without repeating
resolution. Type parameters use `type_parameter_at` for canonical ownership,
completed lower/upper bounds and exact declaration tokens, including backticks.
A class parameter's executable constructor copy targets the original class
parameter, while a method parameter of the same name remains separate. Builtins
such as `Int` have typed hover and references but no fabricated source definition.
Definition and references share canonical identities with written annotations,
explicit bounds and authenticated checked method/constructor type arguments.
Each token appears once; inferred arguments create no written occurrence.

The stdio regressions cover both source orders and UTF-8/UTF-16 with emoji,
CRLF and backquoted names. They check all ten `Item` references in two files,
class/method parameter shadowing, bounds, builtin absence, annotation edits,
body failure/repair, failed signatures and recovered calls. A provisional call
can supply signature help while its type arguments have no checked hover or
references; closing the call publishes the authenticated view. Formatting and
protocol conversion remain in this test fixture, outside the library.


Explicit overloaded calls now share the typer's candidate preparation with
unfinished signature help. The fixture consumes the same checked instantiation
and owned provisional signatures as the compiler client; it performs no overload
selection or generic substitution. Protocol regressions cover four parameters,
overloads differing at the third, generic receivers, both URI orders, UTF-8/16,
emoji and CRLF. Edits through complete calls, missing operands, a different
selected overload, wrong arguments and repair refresh hover, definition,
references and signature help while retaining a successful sibling.

Wrong type arity, bounds and ambiguous applications retain typed library errors
and produce document diagnostics with exact source ranges. A deferred standalone
overloaded type application also has a source span, so it is published in the
document rather than only as a log message. Without its original source tree it
still has no invented location. All diagnostic wording stays in this fixture.

The generic field-initializer protocol regression checks explicitly typed and
inferred class-body fields, nested `Cell[Cell[A]]` inference, and writes from a
second source file. Hover uses the concrete receiver arguments while definition
and references keep the original field. An invalid `B` initializer for an `A`
field publishes `typer.expected_expression_conformance_unsupported` at the exact
initializer token and retains the independent generic method's navigation.
Repair clears the error; changing the receiver from `Box[Int, Boolean]` to
`Box[Boolean, Int]` refreshes all field types. Both URI orders and UTF-8/UTF-16
with CRLF and emoji run over the real stdio interface. This fixture remains
integration-test infrastructure rather than a production LSP implementation.

The qualified-type stdio regression checks complete nested annotations, explicit
method and primary-allocation type arguments, and backquoted `Café` tokens.
The terminal class token supplies hover, definition and references; package
prefixes and dots supply none. The test runs both URI orders and UTF-8/UTF-16,
including emoji, comments and CRLF. A missing local type removes the failed
method's body occurrences while completed signatures and independent fields
remain. A rejected explicit generic call contributes no argument occurrence.
Repair restores the views, and editing a qualifier to a second package selects
its same-named class instead of retaining the old target. This consumes existing
`dotty` typing evidence and the parser's exact tokens without client-side name
resolution. Allocation and parent names retain their existing query subsets.

The compound-type regression uses the same queries for parenthesized unions and
intersections. Each written named operand has its own canonical target and exact
token range; operators and type parentheses have no symbol. Hover on the enclosing
applied constructor or value retains the structural type. The test edits an
unused annotated parameter from a union to an intersection of same-named classes
in another package, then checks definitions and references against that package.
Unsupported intersection bound checks in explicit method and constructor arguments
publish distinct codes and the complete written argument range, keeping completed
signature occurrences while removing failed body evidence. Repair restores the
views. Both URI orders, UTF-8/UTF-16, backquoted Unicode, CRLF and emoji run over
stdio. This is coverage of public library contracts through a test client;
it does not extend intersection subtyping or add a production server.

Function and tuple component navigation also consumes `type_reference_at`.
The stdio regression checks named operands, their containing applied type and
checked generic signature help, without manufacturing references at arrows,
commas or implicit constructors. It covers four ordinary function parameters,
contextual signatures, nested tuples/functions, constructor and local annotations,
explicit calls/allocations, and a contextual-function-to-four-tuple edit targeting
a second package. A wrong operand or missing local result type removes failed
body evidence while retaining signatures; repair restores the views. Both URI
orders and UTF-8/UTF-16 include backquoted Unicode, CRLF and emoji. The small
source `scala.FunctionN`/`TupleN` declarations provide nominal identities for
this isolated API fixture; the pinned Scala oracle uses the real standard
library. This fixture does not add function or tuple JVM code generation.


By-name and repeated method parameters use owned typed signatures rather than
client-side reconstruction. Method formals keep `ByName` wrappers or an element
type with `varargs`; parameter-symbol hover keeps the exact `Repeated` marker.
The client formats these as `=> T` and `T*`, with no thunk or sequence model.
Protocol regressions check leaf definition inside both annotations, absence of
operator hover, four-slot checked and unfinished positional by-name help, and
absence of unfinished repeated-call help. Consumer edits exercise wrong by-name
operands, repeated-call and polymorphic-shape errors with exact codes/ranges,
repair and a surviving independent method. Provider edits change both modes,
reject a repeated read while retaining declaration hover, then repair it. Both
URI orders and negotiated encodings include backquoted Unicode, CRLF and emoji.
Shared diagnostic ADTs/codes/locations come from `dotty`; these cases use its
optional default messages. Label formatting and LSP conversion remain here.


Literal singleton signatures use `SourceTypeKind::Literal` / `SourceLiteral`
through the same public queries as the compiler fixture. The client formats
Boolean, UTF-16 Char, Int, Long, floating bits and decoded UTF-8 String values;
formatting and escaping are local presentation choices. Protocol tests retain
`Box[1]` hover and its canonical class definition while assigning no symbol to
`1`. Checked calls select the right overload when its third literal differs;
unfinished four-slot help filters exact completed values using the typer's
expected-type adaptation rather than client-side widening. Wrong calls and
results keep their existing typed codes/ranges. The client formats retained
`TypeMismatchTypes` for direct argument, body/result and field-initializer errors,
and for individual `ArgumentNonConformance` overload rejections. It can therefore
report `Expected 1, found 2` and nested `Expected Box[1], found Box[2]` even after
the failed attempt rolls back. If a side cannot be projected, the existing
optional descriptions remain the fallback. The library's default literal
description is still `<literal type>`; the concrete wording is client policy.

Consumer edits cover errors, repair, distinct selected overloads and unfinished
lists. Provider edits change literal parameters, results, applied arguments and
String annotations, reject a body while preserving declaration hover and an
independent client call, then restore the original data. Both URI orders and
UTF-8/UTF-16 run over stdio with CRLF, emoji and decoded String escapes. These
are library integration tests; String annotation snapshots do not supply a
runtime String implementation or expand JVM literal lowering.

The owned-mismatch stdio tests also check separate comparisons for rejected
overloads, a bad field and result in the provider, declaration hover and a
surviving independent call, and nested literal argument mismatches. Repairs and
annotation edits clear the old diagnostics in both URI orders and encodings.
The compiler fixture's `owned_mismatch_api` additionally releases stores and
error objects before reading copied types, validates canonical applied-type
constructors, and observes typed unsupported/over-budget evidence without
erasing the other side. Neither client reconstructs types from discarded IDs.

The same API covers specialized `if`/`while` conditions, explicit or bare
`return`, and local `val`/`var` initializer mismatches. The fixture reads their
stable codes and retained views to choose messages such as
`Expected Boolean, found Int` or `Expected Int, found Unit`. Existing argument
and expected-expression wording remains unchanged. A projection failure keeps
the default fallback; unsupported relations retain their separate typed cause.
The stdio tests check all four categories and assignment RHS errors through
consumer edits and repairs, plus provider errors, partial repair, changing a
`Box[2]` parameter to `Box[1]`, declaration hover and a surviving independent
call. Both URI orders and UTF-8/UTF-16 include CRLF, emoji and an accented local
name. Formatting and LSP conversion remain test-client responsibilities.

Indecisive argument, expected-expression, condition, return and local-initializer
checks use `ReportedTyperError::compared_types()` and the outcome-neutral
`TypeComparisonTypes` alias. The original error ADT and `TypeRelationError`
distinguish an unavailable check from a proven mismatch. The fixture chooses
`Cannot check whether T conforms to Int` (or `B` to `A` for the generic field
annotation regression) without parsing diagnostic strings or resolving old IDs.
If either type view is unavailable, its presentation fallback is
`Cannot check this type comparison`. Library default messages remain optional.

The protocol tests change consumer signatures from unsupported generic relations
to proven mismatches and then valid code. They cover direct, reordered named
and later-clause operands, expected bodies, conditions, explicit/bare returns
and local `val`/`var` initializers. Provider signature edits exercise the same
transition for return and initializer errors while retaining declaration hover
and an independent call. All checks use both URI orders, UTF-8/UTF-16, CRLF and
emoji; provider locals include an accented name. Exact codes and ranges follow
each revision. These tests consume public library data and add no compiler
conformance rule or production LSP server.

The analysis worker now consumes `AnalysisControl` through the public constructor,
header/member phase and class-body APIs. Each accepted revision receives a fresh
shared token. A later edit/close or shutdown cancels earlier work; interrupted
results never enter diagnostic/navigation publication. Completed old results
still face the revision check. Individual `$/cancelRequest` notifications affect
the request only. The client keeps its existing bound of one queued rebuild.

Deterministic worker tests interrupt two analyses and inspect the third revision's
selected signature. A stdio regression sends rapid provider edits and checks the
latest parameter name, diagnostic cleanup and definition target in both URI
orders and UTF-8/UTF-16 with CRLF and emoji. Controlled scanning, parsing and
recovered-call indexing now cooperate internally; individual helpers, blocking
resolver IO and callbacks must return before the next checkpoint. Project scheduling and publication
remain in this fixture, outside the compiler library. See
[the cancellation contract and measurements](../../../docs/cooperative-analysis-cancellation.md).


Checked navigation and provisional signature-help indexes now use the same
revision control internally. The fixture uses
`ResolvedMemberIndex::build_with_headers_controlled` and
`IncompleteCallIndex::build_controlled`; interrupted builders publish no partial
index. Probes inherit control while typing lexical prefixes, method operands
and parent arguments. Successful earlier probe operations may retain allocations
in the disposable session, which is dropped on interruption.

A deterministic worker test interrupts two revisions at the final provisional
index check, then reads fourth-parameter Boolean help from the completed third
revision. The stdio regression sends rapid unfinished receiver/overload edits,
checks current syntax diagnostics and signature help, and repairs the call to
restore checked hover/definition. Both URI orders and encodings include CRLF
and emoji. Individual naming helpers and the recovered-call convenience
preparation's post-commit projection complete between checks;
source parsing has the separate controlled entries described below. No
cancellation deadline is implied.


The revision token now enters `dotty::parse_source_controlled` before binding
worker-local names. Interruption during raw scanning, contextual construction or
parsing returns no file and never becomes a lexer/parser problem. Completed
malformed files still publish their original typed syntax findings normally.
Worker tests interrupt long comment scans and publish only a fresh revision.
A stdio regression edits a provider through a long unclosed comment and repair,
then checks cleared diagnostics, the current signature and exact definition
range in both URI orders and UTF-8/UTF-16 with CRLF and emoji. Individual
line-index/allocation, parser lookahead/feedback, sorting and name-remapping
helpers still run to completion between checkpoints.

The same revision control now reaches `DetachedSource::bind_controlled` and
`ParsedSource::prepare_classes_recovering_calls_controlled`, including the legacy
unfinished-file naming route in `IncompleteCallIndex`. Interrupted binding drops
syntax/reports while retaining harmless interned names. Interrupted naming rolls
back its transaction; prior named units remain valid. Clean files now separate
`name_controlled` from `ClassPreparation::from_named_controlled`, observing control
during post-commit class projection too. Interrupted disposable revisions drop
the retained named unit with their session. The recovered-call convenience path
keeps its existing post-commit boundary. Both interruption handling and the
revision publication guard stay necessary. A deterministic worker test derives
budgets from the actual file, interrupts binding, the final naming check, class
projection, declaration indexing and the final source-collection check, then
publishes only the current revision's symbol data. This fixture remains a protocol integration test, not a
production server shipped as part of the library.

`NamedClassSources::new_controlled` receives the same revision token before
header/member/body work. Its original validation failures remain typed
`Problem::Sources` findings; operational interruption aborts that revision.
Legacy unfinished-call analysis also uses controlled source collections.
Already named files and prior indexes remain unchanged by interrupted indexing;
the fixture still discards obsolete sessions and checks revision publication.

The legacy/admitted-recovery decision now calls
`ParsedSource::supports_call_recovery_controlled` with the revision token.
`prepare_classes_recovering_calls_controlled` also controls classification before
naming. `Ok(false)` preserves the normal ineligible route and original typed
syntax findings; `AnalysisCancelled` drops the revision. The classifier indexes
diagnostic/application provenance once and walks each eligible method once,
retaining its existing ownership/depth/work limits. A worker test interrupts both
the preliminary query and preparation's classification, then publishes only a
fresh revision. Existing protocol tests keep their UTF-8/UTF-16, CRLF/non-BMP,
diagnostic, navigation and signature-help coverage.

Controlled checked/provisional indexes also use
`NamedClassSource::navigation_controlled` for requested lazy navigation data.
Interrupted preparation never caches cancellation; completed per-file caches can
remain after an outer analysis stops. A worker regression interrupts every
observed checkpoint of a two-file analysis with cold caches, then publishes only
the edited revision's complete signature and source target. See the
[source navigation contract](../../../docs/source-navigation-cancellation.md).

Class projection can also return its original `NamedSource` for a caller that
retains the session and wants to retry without renaming. See the
[projection and ownership contract](../../../docs/source-projection-cancellation.md).
