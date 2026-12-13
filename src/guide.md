# Dotty compiler libraries

The `dotty-rs` Cargo package exposes the Rust library `dotty`: experimental
Scala **3.9.0** compiler infrastructure. It is a collection of components and
bounded integration helpers, with evolving pre-1.0 APIs. It does not provide a
general source compiler, compiler session/driver, or source-compilation CLI.

## Choose an entry point

| Task | Public API |
| --- | --- |
| Cooperatively stop signature/body work while keeping typed failures separate | [`AnalysisControl`], [`CancellationToken`], [`AnalysisError`], [`typer::SourceTyper::controlled`] |
| Parse a source and collect typed lexer/parser diagnostics | [`parse_source`], [`DetachedSource::bind`], [`ParsedSource`], [`SyntaxDiagnostic`] |
| Cooperatively bind and name a source in its session | [`DetachedSource::bind_controlled`], [`ParsedSource::name_controlled`], [`ParsedSource::name_recovering_calls_controlled`] |
| Cooperatively index already named classes and files | [`SourceDeclarationIndex::from_classes_controlled`], [`NamedClassSources::new_controlled`] |
| Control scanning and parsing separately | [`lexer::ContextualScanner`], [`parser::parse_compilation_unit`], [`parser::DetachedParse`] |
| Prepare one bound file and retain typed diagnostics | [`ParsedSource::prepare_classes`], [`ClassPreparation`], [`PreparationDiagnostic`] |
| Name a bound file and inspect its declarations | [`ParsedSource::name`], [`NamedSource::into_classes`], [`NamedSource::project_classes`], [`NamedSource::project_classes_controlled`] |
| Track constructor failures, header attempts and ready classes across files | [`ClassHeaderPhase`], [`ClassHeaderReport`] |
| Prepare primary constructors and attempt class headers by class symbol | [`NamedClassSources::complete_constructor_signature`], [`NamedClassSources::try_complete_class_header_reported`], [`ClassHeaderBindings`] |
| Select ready classes and track member signatures, retries and failures | [`NamedClassSources::member_signatures`], [`MemberSignaturePhase`], [`MemberSignatureReport`] |
| Resolve source symbols and attempt signatures across files | [`NamedClassSources`], [`NamedClassSources::declaration`], [`NamedClassSources::try_complete_member_signature`] |
| Retain checked bodies for source navigation and JVM planning | [`CheckedClassBodies::record`], [`NamedClassSources::definition_at`], [`CheckedClassBodies::complete`] |
| Resolve a checked call or field access and find its uses | [`NamedClassSources::resolved_call_at`], [`NamedClassSources::resolved_field_at`], [`ResolvedMemberIndex`] |
| Inspect written type names, applied arguments and type parameter bounds | [`ResolvedMemberIndex::type_reference_at`], [`ResolvedMemberIndex::type_parameter_at`] |
| Prepare direct-call navigation for an ordinary class file | [`NamedClassSource::navigation`], [`NamedClassSource::navigation_controlled`], [`SourceFileCalls::definition_at`] |
| Check bodies of signature-ready members | [`MemberSignaturePhase::finish_with_body_work`], [`ClassBodyWork::members`], [`ClassBodyWork::check`] |
| Type or check an ordinary class by symbol | [`NamedClassSources::type_class_body`], [`NamedClassSources::check_class_body`], [`ClassBodyCheck::into_parts`] |
| Complete signatures and type expressions/methods | [`typer::SourceTyper`], [`try_complete_member_signature`], [`check_class_body`] |
| Collect direct diagnostics from ordinary class phases | [`SemanticDiagnostic`], [`ClassHeaderFailure::into_semantic_diagnostic`], [`MemberSignatureFailure::into_semantic_diagnostic`], [`ClassBodyReport::into_semantic_diagnostics`] |
| Keep a typed failure and its original byte range for later publication | [`ReportedTyperError`], [`ClassBodyError::into_reported_error`], [`MemberSignatureError::into_reported_error`] |
| Plan source methods and classes for the JVM | [`jvm_method_plan`], [`jvm_class_plan`], [`jvm`] |
| Read or write structural TASTy | [`tasty::TastyFile`], [`tasty::TastyFileBuilder`] |
| Project decoded TASTy into shared semantics | [`tasty_unpickler`] |
| Read/write class files or load classpaths | [`classfile`], [`classloader`] |
| Validate/emit the audited paired JVM/TASTy subset | [`jvm_tasty_plan`], [`jvm_tasty_artifacts`] |

Paired output supports same-type Int/Boolean/Unit/Long/Float/Double expression
ascriptions within the bounded value/control-flow subset. It preserves original
TASTy TYPED nodes and exact JVM primitive kinds without runtime conversion.

Semantic TASTy pickling is available directly from the separate
[`dotty_tasty_pickler`] crate. Structural validation, semantic completion, JVM
emission, and Scala interoperability are distinct guarantees. A successful
parse does not imply that naming, typing, or either producer accepts the source.

## Parse and bind one source

Parsing can run with worker-local names. Bind each detached result into the
session's interner in a stable source order. The resulting trees and diagnostics
use that interner's names; source positions remain UTF-8 byte ranges.

```rust
use dotty::core::{NameInterner, SourceId};
use dotty::parse_source;
use dotty::parser::ParserFeatures;

let mut names = NameInterner::new();
let detached = parse_source(
    SourceId::from_index(0),
    "class Answer { def value: Int = 42 }",
    ParserFeatures::default(),
)?;
let parsed = detached.bind(&mut names);
assert!(parsed.diagnostics.is_empty());
// The original AST and package root are in parsed.syntax.
# Ok::<(), Box<dyn std::error::Error>>(())
```

`Err` from [`parse_source`] means the source could not be represented or scanned.
Recoverable syntax failures still return trees. Inspect [`ParsedSource::diagnostics`]
before naming; it contains **both** lexer and parser reports, sorted by starting
byte offset. Equal offsets keep lexer reports first. Checking only
`parsed.syntax.diagnostics` misses lexer failures:

```rust
use dotty::core::{NameInterner, SourceId};
use dotty::lexer::LexerIssue;
use dotty::{SyntaxDiagnostic, parse_source};
use dotty::parser::ParserFeatures;

let mut names = NameInterner::new();
let parsed = parse_source(
    SourceId::from_index(1),
    "class Broken {} /* unclosed comment",
    ParserFeatures::default(),
)?
.bind(&mut names);
assert!(parsed.syntax.diagnostics.is_empty());
assert_eq!(parsed.diagnostics.len(), 1);
let diagnostic = &parsed.diagnostics[0];
assert!(matches!(
    diagnostic,
    SyntaxDiagnostic::Lexer { diagnostic, .. }
        if matches!(diagnostic.issue(), LexerIssue::UnterminatedBlockComment)
));
assert_eq!(diagnostic.location().source(), SourceId::from_index(1));
let report = diagnostic.render();
assert_eq!(report.code, Some("lexer.unterminated_block_comment"));
# Ok::<(), Box<dyn std::error::Error>>(())
```

[`DetachedSource::bind`] returns `ParsedSource<SyntaxDiagnostic>` without
formatting messages. Match the original lexer/parser payload for machine
decisions and call [`SyntaxDiagnostic::render`] at the presentation boundary.
For clients that only need formatted reports, [`DetachedSource::into_session`]
binds and eagerly renders them as `ParsedSource<SourceDiagnostic>`.

[`SourceDiagnostic`] carries an optional stable phase code, severity, owned
message, and optional location. Codes can be absent for typer/adapter failures;
message wording is for presentation. Keep the original source text when
converting byte ranges to line/column coordinates for an editor.

## Prepare ordinary classes for a compiler or editor

Call [`ParsedSource::prepare_classes`] after binding each detached parse to the
session interner. The caller chooses how to schedule parsing and in which order
to bind the results. A [`ClassPreparation::Prepared`] outcome may carry
diagnostics. Even a file consisting entirely of omitted traits has a prepared
view with zero classes. A [`ClassPreparation::Rejected`] carries its file ID and
diagnostics. Scanning failures returned by [`parse_source`] precede this step.

This client keeps the valid classes and gives an unsupported declaration its
own message. It can still identify the parser rejection from a different file.

```rust
use dotty::{NamedClassSources, PreparationDiagnostic, SyntaxDiagnostic, parse_source};
use dotty::core::{Packages, SemanticStore, SourceId};
use dotty::source_declarations::DeclarationError;

let mut store = SemanticStore::new();
let mut packages = Packages::new();
let mut files = Vec::new();
let mut messages = Vec::new();
for (index, filename, text) in [
    (7, "Model.scala", "class A; trait T; class B"),
    (3, "Broken.scala", "class Broken { val n: Int 1 }"),
] {
    let source = SourceId::from_index(index);
    let parsed = parse_source(source, text, Default::default())?.bind(&mut store.names);
    let (file, reports) = parsed.prepare_classes(filename, &mut store, &mut packages).into_parts();
    files.extend(file);
    for report in reports {
        let message = match &report {
            PreparationDiagnostic::Declaration(d)
                if matches!(d.error, DeclarationError::Unsupported { .. }) => {
                    let range = report.location().ok_or("expected a declaration position")?.span().range();
                    format!("Skipped {}", &text[range.start() as usize..range.end() as usize])
                }
            PreparationDiagnostic::Syntax(SyntaxDiagnostic::Parser(_)) => {
                assert_eq!(report.code(), Some("parser.declaration.expected_value_equals"));
                report.render().message
            }
            _ => return Err("unexpected preparation diagnostic".into()),
        };
        messages.push((report.source(), message));
    }
}
assert_eq!(messages[0], (SourceId::from_index(7), "Skipped trait T".to_owned()));
assert_eq!(messages[1].0, SourceId::from_index(3));
let sources = NamedClassSources::new(&files, &store)?;
assert_eq!(sources.files().count(), 1);
assert_eq!(sources.classes().count(), 2);
# Ok::<(), Box<dyn std::error::Error>>(())
```

Preparation reports retain their payloads, codes and original byte ranges after
the session ends. Resolve IDs only in their originating session and apply a range
to the corresponding document version. For a recovered tree on syntax rejection,
call [`ParsedSource::name`] and match [`NameSourceError::Syntax`]. To require
complete coverage after successful naming, use [`NamedSource::into_classes`].

## Select ordinary classes from a mixed source file

After naming, choose [`NamedSource::into_classes`] when every top-level declaration
must be supported. Choose [`NamedSource::project_classes`] to inspect the supported
classes alongside typed reasons for omitting their siblings. For example, a
source client can keep navigating to methods in classes on either side of a trait.

```rust
use dotty::{NamedClassSources, parse_source};
use dotty::core::{Packages, SemanticStore, SourceId};
use dotty::source_declarations::DeclarationError;

let text = "class A; trait T; class B { def value(): Int = 7 }";
let mut store = SemanticStore::new();
let source = SourceId::from_index(7);
let named = parse_source(source, text, Default::default())?.bind(&mut store.names)
    .name("Model.scala", &mut store, &mut Packages::new())?;
// A caller that initially requires full coverage still owns the named file on failure.
let strict = named.into_classes(&store).expect_err("trait outside the ordinary-class subset");
let projection = strict.named.project_classes(&store)?;
let [report] = projection.rejections.as_slice() else { return Err("expected one omission".into()) };
assert_eq!(report.error, strict.error);
assert!(matches!(report.error, DeclarationError::Unsupported { .. }));
let location = report.location.ok_or("expected a declaration position")?;
assert_eq!(location.source(), source);
let range = location.span().range();
assert_eq!(&text[range.start() as usize..range.end() as usize], "trait T");

let files = NamedClassSources::new([&projection.file], &store)?;
let [_, b] = projection.file.classes() else { return Err("expected A and B".into()) };
let value = b.methods().next().ok_or("expected B.value")?;
let (_, declaration) = files.declaration(value.symbol).ok_or("missing projected method")?;
assert_eq!(declaration.class, b.symbol);
# Ok::<(), Box<dyn std::error::Error>>(())
```

Call `project_classes` directly when partial coverage is intended. It records
the first unsupported tree in each omitted top-level statement. An unsupported
class member excludes its enclosing class. An encountered inconsistent binding
rejects the projection and returns the original named file. A file containing
only unsupported declarations produces an empty class view with rejections.

The original naming index and semantic store still contain symbols for omitted
declarations. [`NamedClassSources::declaration`] indexes only the selected classes
and their declarations. Clients decide how to report omissions and whether
independent classes should proceed to typing or emission. Reports retain byte
ranges for the original document version. Use their tree IDs with that parse.

## Follow a signature dependency into another source file

[`NamedClassSources`] borrows [`NamedClassSource`] files from one session and owns one
declaration index. File order comes from the input iterator. IDs can be sparse.
If two files have the same ID, construction returns [`NamedClassSourcesError::DuplicateSource`].
Construction leaves the store available for typing. Each file prepares its call
index on demand. Build a new collection for the files in each analysis session.

This client asks for a field in `B.scala`. The typer identifies the field it
needs from `A.scala`, so the client can complete that declaration and retry.
The same lookup supplies the original AST for a diagnostic in either file.

```rust
use dotty::core::{AstArena, Definitions, Packages, SemanticStore, SourceId, Typed};
use dotty::ClassHeaderBindings;
use dotty::typer::SignatureCompletion;
use dotty::{NamedClassSources, parse_source};

let mut store = SemanticStore::new();
let defs = Definitions::bootstrap(&mut store);
let mut packages = Packages::new();
let mut files = Vec::new();
for (id, name, text) in [
    (42, "B.scala", "class B(a: A) { val answer = a.seed }"),
    (7, "A.scala", "class A { val seed = 40 }"),
] {
    files.push(parse_source(SourceId::from_index(id), text, Default::default())?
        .bind(&mut store.names)
        .name(name, &mut store, &mut packages)?
        .into_classes(&store)?);
}
let sources = NamedClassSources::new(&files, &store)?;
let mut arena = AstArena::<Typed>::new();
let mut bindings = ClassHeaderBindings::default();
for (_, class) in sources.classes() {
    sources.complete_constructor_signature(class.symbol, &mut store, defs, &packages)?;
}
for (_, class) in sources.classes() {
    let outcome = sources.try_complete_class_header_reported(
        class.symbol, &mut store, defs, &packages, &mut arena, &mut bindings,
    )?;
    assert!(matches!(outcome, SignatureCompletion::Complete(_)));
}

let answer = files[0].classes()[0].fields().next().unwrap().symbol;
let mut attempt = |symbol| sources.try_complete_member_signature(symbol, &mut store, defs, &packages);
let SignatureCompletion::BlockedOn(seed) = attempt(answer)? else {
    return Err("expected a dependency on A.seed".into());
};
let (file, declaration) = sources.declaration(seed).ok_or("missing provider")?;
assert_eq!(file.source(), SourceId::from_index(7));
assert_eq!(declaration.class, files[1].classes()[0].symbol);
assert_eq!(attempt(seed)?, SignatureCompletion::Complete(defs.int));
assert_eq!(attempt(answer)?, SignatureCompletion::Complete(defs.int));
# Ok::<(), Box<dyn std::error::Error>>(())
```

Clients choose the order of attempts and which failures to report. Use
[`SignatureDependencies`] to track multiple waiters and cycles. All semantic
IDs, including supplied symbols, must come from the store used to name the
files. Preserve the same typed arena and header bindings for later planning.

## Check members of ready classes after header completion

[`ClassHeaderPhase::prepare`] checks the constructors of the selected sources.
An editor can call [`ClassHeaderPhase::complete_all`] and
[`MemberSignaturePhase::complete_all`] to process independent declarations and
retain the original errors and cycle reports. A compiler can instead use
[`ClassHeaderPhase::try_prepare`] and pass its ordered roots to
[`ClassHeaderPhase::try_complete_roots`] or [`MemberSignaturePhase::try_complete_roots`].
These operations follow dependencies immediately and return a [`SignatureRunError`]
on the first rejection or cycle. The single-attempt API also supports custom scheduling.

```rust
use dotty::core::{AstArena, Definitions, Packages, SemanticStore, SourceId};
use dotty::typer::TyperError;
use dotty::{MemberSignatureFailure, MemberSignaturePhase};
use dotty::{ClassHeaderBindings, ClassHeaderError, ClassHeaderPhase, NamedClassSources, parse_source};

let mut store = SemanticStore::new();
let defs = Definitions::bootstrap(&mut store);
let mut packages = Packages::new();
let mut files = Vec::new();
for (i, name, text) in [
    (8, "Children.scala", "class Good(x: Int) extends Base(x) { def value() = 7; val broken = value(1); def f(implicit i: Int): Int = i; def call(): Int = f(1) }; class Bad(y: Missing)"),
    (2, "Base.scala", "class Base(seed: Int)"),
] {
    let parsed = parse_source(SourceId::from_index(i), text, Default::default())?
        .bind(&mut store.names);
    let (file, diagnostics) = parsed.prepare_classes(name, &mut store, &mut packages).into_parts();
    assert!(diagnostics.is_empty());
    files.push(file.expect("named ordinary classes"));
}

let sources = NamedClassSources::new(&files, &store)?;
let mut arena = AstArena::new();
let mut bindings = ClassHeaderBindings::default();
let mut phase = ClassHeaderPhase::prepare(&sources, &mut store, defs, &packages, &mut arena, &mut bindings);
phase.complete_all();
let report = phase.finish();
let good = &files[0].classes()[0];
assert_eq!(report.ready, [good.symbol, files[1].classes()[0].symbol]);
assert!(report.blockages.is_empty() && report.remaining.is_empty());
let [failure] = report.failures.as_slice() else { panic!("expected the Bad constructor") };
assert_eq!(failure.source, Some(files[0].source()));
assert!(matches!(&failure.error, ClassHeaderError::Typing(e)
    if matches!(e.error(), TyperError::TypeNameNotFound { .. })));

let selection = sources.member_signatures(report.ready, &store)?;
let mut signatures = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
signatures.complete_all(dotty::core::NoResolver);
let (signatures, bodies) = signatures.finish_with_body_work();
let value = good.methods().next().unwrap();
assert!(signatures.ready.contains(&value.symbol));
let [MemberSignatureFailure::Typing { declaration, report }] = signatures.failures.as_slice()
    else { panic!("expected one rejected field signature") };
assert_eq!(declaration.class, good.symbol);
assert!(matches!(report.error(), TyperError::ApplicationArityMismatch { expected: 0, actual: 1, .. }));
assert_eq!(report.location().unwrap().source(), files[0].source());

let broken = good.fields().next().unwrap();
assert!(bodies.members(good.symbol).unwrap().any(|(id, reason)|
    id == broken.symbol && reason == Some(&dotty::BodySkipReason::Rejected)));
let (body, body_report) = bodies.check(good.symbol, &mut store, defs, &packages,
    &mut arena, dotty::core::NoResolver);
let dotty::CheckedClassBody::Partial(partial) = body else { panic!("skipped field") };
assert!(body_report.errors.is_empty());
assert!(partial.bindings().get(files[0].source(), value.tree).is_some());
assert!(partial.bindings().get(files[0].source(), broken.tree).is_none());
let [(source, warning)] = body_report.diagnostics.as_slice() else { panic!("one committed warning") };
assert_eq!(*source, files[0].source());
assert_eq!(warning.issue(), &dotty::typer::TyperWarning::ImplicitClauseWithoutUsing);
assert!(bindings.get(files[0].source(), good.parents[0]).is_some());

let base = &files[1].classes()[0];
let (body, report) = bodies.check(base.symbol, &mut store, defs, &packages,
    &mut arena, dotty::core::NoResolver);
assert!(report.errors.is_empty());
let dotty::CheckedClassBody::Complete(body) = body else { panic!("complete Base") };
let plan = dotty::jvm_class_plan::JvmClassPlanner::new(&store, files[1].ast(), files[1].index())
    .with_header_bindings(&arena, &bindings).plan_typed_class(base, &arena, &body)?;
assert_eq!(plan.class, base.symbol);
# Ok::<(), Box<dyn std::error::Error>>(())
```

The selection includes constructor fields and all declared body fields and methods.
[`MemberSignatureSelection::field_roots`] gives a compiler its ordered field pass
before its caller-chosen method roots. Before emitting a class, complete the
remaining signatures as well, including private fields. An editor may finish
earlier and use the retained bindings from ready members for navigation. Cross-file retries target missing eligible
providers within the selection. An unavailable field outside it retains the
original typer error. An editor can keep independent members of a class available
when another signature fails. Inspect `blockages` for the provider of a failed
chain or its cycle and `remaining` for work that still needs an attempt.

Keep the same typed arena and bindings for subsequent body typing and JVM
planning. A header can recursively complete another class in its file. The phase
includes these successes and wakes observed waiters. Blockages describe actual
dependencies reported by the typer. When same-file recursive typing returns
the original error directly for two requested classes, both attempts retain it.
Clients choose how to publish these errors. Start a fresh session with new IDs,
bindings and phase state after an edit. A retained error range refers to the
source version that produced it.

## Prepare constructors, retry a header and retain an error

Call [`NamedClassSources::complete_constructor_signature`] for each eligible
class first. A child header can still need its parent's class information.
Here two classes in the same file extend a base declared in a second file.
The client retries a blocked child and retains the other child's rejected
parent argument for publication after the session ends.

```rust
use dotty::{ClassHeaderBindings, ClassHeaderError, NamedClassSources, parse_source};
use dotty::core::{AstArena, Definitions, Packages, SemanticStore, SourceId};
use dotty::typer::{SignatureCompletion, TyperError};

let text = "class Good(x: Int) extends Base(x); class Bad(start: Boolean) extends Base(start)";
let source = SourceId::from_index(7);
let report = {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let mut files = Vec::new();
    for (id, name, content) in [(source, "Children.scala", text),
                                (SourceId::from_index(42), "Base.scala", "class Base(seed: Int)")] {
        files.push(parse_source(id, content, Default::default())?.bind(&mut store.names)
            .name(name, &mut store, &mut packages)?.into_classes(&store)?);
    }
    let sources = NamedClassSources::new(&files, &store)?;
    for (_, class) in sources.classes() {
        sources.complete_constructor_signature(class.symbol, &mut store, defs, &packages)?;
    }
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut attempt = |class| sources.try_complete_class_header_reported(
        class, &mut store, defs, &packages, &mut arena, &mut bindings,
    );
    let good = files[0].classes()[0].symbol;
    let SignatureCompletion::BlockedOn(parent) = attempt(good)? else {
        return Err("expected a dependency on Base".into());
    };
    assert_eq!(parent, files[1].classes()[0].symbol);
    assert!(matches!(attempt(parent)?, SignatureCompletion::Complete(_)));
    assert!(matches!(attempt(good)?, SignatureCompletion::Complete(_)));
    match attempt(files[0].classes()[1].symbol) {
        Err(ClassHeaderError::Typing(report)) => report,
        other => return Err(format!("expected a parent argument failure, got {other:?}").into()),
    }
};

assert!(matches!(report.error(), TyperError::ApplicationArgumentTypeMismatch { argument_index: 0, .. }));
let location = report.location().ok_or("expected a parent argument location")?;
assert_eq!(location.source(), source);
let range = location.span().range();
let argument = &text[range.start() as usize..range.end() as usize];
assert_eq!(format!("Check the type of {argument}"), "Check the type of start");
assert_eq!(report.render().message, "Expected Int, found Boolean");
# Ok::<(), Box<dyn std::error::Error>>(())
```

An invalid class selection yields [`ClassHeaderError::InvalidClass`]. A
[`ClassHeaderError::Typing`] report identifies the requested class. Constructor
failures also identify its primary constructor. Use the report's location to
find the failing expression when a parent is completed recursively.
A lower-level typer caller can use [`ReportedTyperError::from_class`] directly.

### Supply compiled dependencies during signature completion

After naming all source files, create a [`classloader::ClasspathSymbolResolver`]
using the same definitions and a snapshot of the source package registry.
A client can borrow an already-open [`classloader::CompositeClassPath`] across
revisions. Each new semantic store needs a fresh loading session and resolver.
A successful binary lookup can then share canonical symbols between constructor
parameters, method signatures and bodies in that revision.

The example uses an empty classpath to inspect the typed failure without a
JDK. A Java client classpath can contain a [`classloader::DirectoryClassPath`]
for compiled dependencies and a [`classloader::JmodClassPath`] for
`java.base.jmod`, which supplies `java/lang/Object` and its dependencies.

```rust
use dotty::{ClassHeaderError, ClassHeaderPhase, NamedClassSources, parse_source};
use dotty::classloader::{ClasspathSymbolResolver, CompositeClassPath, LoadingSession};
use dotty::core::{Definitions, Packages, SemanticStore, SourceId};
use dotty::typer::TyperError;

let text = "package demo\nclass Holder(x: External)";
# let source = SourceId::from_index(0);
# let mut store = SemanticStore::new();
# let defs = Definitions::bootstrap(&mut store);
# let mut packages = Packages::new();
# let file = parse_source(source, text, Default::default())?.bind(&mut store.names)
#     .name("Holder.scala", &mut store, &mut packages)?.into_classes(&store)?;
let sources = NamedClassSources::new([&file], &store)?;
let path = CompositeClassPath::new(vec![]);
let mut resolver = ClasspathSymbolResolver::new(
    &path, defs, LoadingSession::with_packages(packages.snapshot()),
);
let mut arena = Default::default();
let mut bindings = Default::default();
let failure = ClassHeaderPhase::try_prepare_with_constructor_resolver(
    &sources, &mut store, defs, &packages, &mut arena, &mut bindings, &mut resolver,
).expect_err("demo.External is missing");
let ClassHeaderError::Typing(report) = failure.error else { panic!("expected a type error") };
assert!(matches!(report.error(), TyperError::TypeNameNotFound { .. }));
let range = report.location().ok_or("missing type location")?.span().range();
assert_eq!(&text[range.start() as usize..range.end() as usize], "External");
# Ok::<(), Box<dyn std::error::Error>>(())
```

[`ClassHeaderPhase::prepare_with_constructor_resolver`] keeps constructor
failures while processing independent siblings. Both preparation policies borrow
the resolver for constructor signatures. When checking selected members, pass it
again to [`MemberSignaturePhase::attempt_with_resolver`] and
[`ClassBodyWork::check`]. [`ResolvedMemberIndex`] reports source targets in
the selected files. A class loaded from bytecode has no defining source range
there.

## Report a semantic diagnostic after analysis

The compiler can stop at the first rejected constructor and inspect the same
[`SemanticDiagnostic`] an editor obtains from a collected header failure.
This example keeps the report and its source text after dropping the named
files, semantic store and arenas.

```rust
use dotty::core::{Definitions, Packages, SemanticStore, SourceId};
use dotty::typer::TyperError;
use dotty::{ClassHeaderPhase, NamedClassSources, SemanticIssue, SemanticPhase, parse_source};

let text = "class Broken(start: Missing)";
let source = SourceId::from_index(7);
let report = {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let file = parse_source(source, text, Default::default())?.bind(&mut store.names)
        .name("Broken.scala", &mut store, &mut packages)?.into_classes(&store)?;
    let sources = NamedClassSources::new([&file], &store)?;
    let mut arena = Default::default();
    let mut headers = Default::default();
    let failure = ClassHeaderPhase::try_prepare(
        &sources, &mut store, defs, &packages, &mut arena, &mut headers,
    ).expect_err("unknown constructor parameter type");
    failure.into_semantic_diagnostic()
};

assert_eq!(report.phase, SemanticPhase::Constructor);
assert_eq!(report.owner_source, Some(source));
assert!(report.class.is_some() && report.member().is_some());
let location = report.location().ok_or("missing type name range")?;
assert_eq!(location.source(), source);
let range = location.span().range();
let spelling = &text[range.start() as usize..range.end() as usize];
let message = match &report.issue {
    SemanticIssue::Typing(e) if matches!(e.error(), TyperError::TypeNameNotFound { .. }) =>
        format!("No type named {spelling}"),
    other => return Err(format!("unexpected constructor diagnostic: {other:?}").into()),
};
assert_eq!(message, "No type named Missing");
# Ok::<(), Box<dyn std::error::Error>>(())
```

[`SemanticDiagnostic::source`] gives the file to route the diagnostic to. The
captured site can differ from the declaration's file; an unavailable range
still permits logging the typed issue. Symbols belong to the original session,
and failed attempts may roll back type slots. Apply byte ranges only to the
document version checked and convert them to editor positions at publication.

For signatures use [`MemberSignatureError::into_semantic_diagnostic`] on a
direct rejection or [`MemberSignatureFailure::into_semantic_diagnostic`] on
a collected failure. For bodies, [`ClassBodyReport::into_semantic_diagnostics`]
yields committed warnings followed by direct errors. Each warning retains its
original [`typer::TyperDiagnostic`]. Consuming the report leaves the separately
returned [`CheckedClassBody`] available for navigation or planning. Dependencies
and cycles remain available in the signature phase reports.

## Type named methods and retain a call error

Bootstrap primitive definitions once per semantic store. Parse into that store's
interner, name the source, and preserve the returned source semantic index.
The example types a successful call, inspects its warning, then checks a
sibling method and retains its rejected argument for later reporting.

```rust
use dotty::core::{Definitions, Packages, SemanticStore, SourceId, TreeKind};
use dotty::parse_source;
use dotty::parser::ParserFeatures;
use dotty::typer::{SourceTyper, TyperError, TyperWarning};
use dotty::{CallDiagnostic, SourceDiagnostic};

let source = SourceId::from_index(0);
let mut store = SemanticStore::new();
let definitions = Definitions::bootstrap(&mut store);
let mut packages = Packages::new();
let text = "class Answer { def f(implicit n: Int): Int = n; def value: Int = f(42); def bad: Int = f(false) }";
let named = parse_source(source, text, ParserFeatures::default())?
    .bind(&mut store.names)
    .name("Answer.scala", &mut store, &mut packages)?;
let file = named.into_classes(&store)?;
let class = file.classes().first().ok_or("expected a supported source class")?;
let mut methods = class.methods();
let f = methods.next().ok_or("expected f")?;
let value = methods.next().ok_or("expected value")?;
let bad = methods.next().ok_or("expected bad")?;
let mut typer = SourceTyper::new(
    file.ast(), file.source(), file.index(), &mut store, definitions, &packages,
);
typer.complete_symbol(f.symbol)?;
let typed_method = typer.type_method_definition(value.tree)?;
assert!(matches!(typer.typed_ast().get(typed_method).kind, TreeKind::DefDef(_)));
let [warning] = typer.diagnostics() else { return Err("expected one warning".into()) };
assert_eq!(warning.issue(), &TyperWarning::ImplicitClauseWithoutUsing);
let report = SourceDiagnostic::from_typer_warning(source, warning);
assert_eq!(report.code, Some("typer.implicit_clause_without_using"));

let failure = typer.type_method_definition(bad.tree).expect_err("Boolean passed to f");
let call = CallDiagnostic::from_typer(failure, Some(bad.symbol), |id| {
    (id == source).then_some(file.ast())
})?;
assert!(matches!(call.error(), TyperError::ApplicationArgumentTypeMismatch {
    argument_index: 0, ..
}));
assert!(call.identity(&definitions).is_some());
let range = call.location().ok_or("expected an argument position")?.span().range();
assert_eq!(&text[range.start() as usize..range.end() as usize], "false");
let report = call.render();
assert_eq!(report.code, Some("typer.application_argument_type_mismatch"));
assert_eq!(report.message, "Expected Int, found Boolean");
# Ok::<(), Box<dyn std::error::Error>>(())
```

[`ParsedSource::name`] takes the bound parse by value and uses its original source ID.
On a syntax rejection, [`NameSourceError::Syntax`] returns the recovered tree and all
lexer/parser diagnostics. A rejected naming transaction rolls back symbols, scope
insertions and packages. The earlier `bind` operation has already interned names.

For a rejected overload set, [`ReportedTyperError::overload_candidates`] borrows
the original reasons together with their source evidence. The primary location
is the complete call. A nonconforming named operand points to its value; an
unknown or duplicate name points to the written label. Ambiguous alternatives
have declaration locations but no rejection. An omitted provider removes its
location while preserving the candidate and reason.

```rust
use dotty::{NamedClassSources, ReportedTyperError, parse_source};
use dotty::core::{Definitions, Packages, SemanticStore, SourceId};
use dotty::typer::{OverloadRejection, SourceTyper};

let text = "class A { def pick(right: Int): Int = right; def pick(flag: Boolean): Int = 1; def bad(): Int = pick(right = true) }";
let mut store = SemanticStore::new();
let defs = Definitions::bootstrap(&mut store);
let mut packages = Packages::new();
let id = SourceId::from_index(3);
let file = parse_source(id, text, Default::default())?.bind(&mut store.names)
    .name("A.scala", &mut store, &mut packages)?.into_classes(&store)?;
let sources = NamedClassSources::new([&file], &store)?;
let methods: Vec<_> = file.classes()[0].methods().collect();
let mut typer = SourceTyper::new(file.ast(), id, file.index(), &mut store, defs, &packages);
for method in &methods { typer.complete_symbol(method.symbol)?; }
let error = typer.type_method_definition(methods[2].tree).unwrap_err();
let report = ReportedTyperError::from_typer(error, |_| Some(file.ast())).with_named_sources(&sources);
let first = report.overload_candidates().next().ok_or("missing alternative")?;
assert!(matches!(first.reason, Some(OverloadRejection::ArgumentNonConformance {
    actual_description, expected_description, ..
}) if &**actual_description == "Boolean" && &**expected_description == "Int"));
assert_eq!(first.target.and_then(|t| t.parameter).unwrap().method, methods[0].symbol);
# Ok::<(), Box<dyn std::error::Error>>(())
```

A successful [`NamedSource`] owns its syntax and index for this analysis.
[`NamedSource::into_classes`] reads the existing semantic store. If a file contains
a `trait`, that strict projection returns [`ClassProjectionError`] with the
original named file and the rejected tree. To locate the declaration, call
[`source_declarations::DeclarationError::location`] with that file's AST. For files
in the supported subset, [`NamedClassSource::navigation`] builds the call index
once on demand. Edits produce a new parse and a new analysis with its own IDs.

[`MemberSignatureError::into_call_diagnostic`] and
[`ClassBodyError::into_call_diagnostic`] supply the enclosing member automatically.
Both return the original wrapper on an unsupported error. Keep matching
[`CallErrorIdentity`] keys only within the current analysis of unchanged files.
Discard the keys on reanalysis. If a key is unavailable, keep the report.
An absent AST removes the location and key, while the payload, source and code
remain available.

For supported ordinary class bodies, [`type_class_body`] retains the exact
source-to-typed bindings required by [`jvm_class_plan::JvmClassPlanner`].
[`check_class_body`] additionally presents a source rejection as diagnostics.
Neither helper is a general Scala compiler. An external [`core::SymbolResolver`]
can provide symbols not already in the source session; classpath/JDK discovery
belongs in [`classloader`], not in the source frontend.

## Use class bodies for planning and navigation

After signature completion, look up classes by symbol in [`NamedClassSources`].
Choose [`NamedClassSources::type_class_body`] to stop at the first bad member,
or [`NamedClassSources::check_class_body`] to check every member. Both accept
a borrowed session resolver or [`core::NoResolver`]. Each failed member
rolls back its own typing attempt. Keep the typed arena and store because
successful members have committed their trees and bindings there.

This client plans a valid class and reports a rejected call in another class
from the same source file. Moving the typed error into a report leaves the
successful sibling's definition link available.

```rust
use dotty::{CheckedBodyError, CheckedClassBodies, ClassBodyError, NamedClassSources, parse_source};
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
use dotty::ClassHeaderBindings;
use dotty::jvm_class_plan::JvmClassPlanner;
use dotty::typer::{SignatureCompletion, TyperError};

# let mut store = SemanticStore::new();
# let defs = Definitions::bootstrap(&mut store);
# let mut packages = Packages::new();
let text = "class A { def only(x: Int): Int = x }; class B { var count: Int = 0; def bad(a: A): Int = a.only(false); def good(a: A): Int = a.only(7); def copy(b: B): Unit = b.count = b.count; private var current: Int = 0; def set(current: Int): Unit = this.current = current; def value(): Int = current }";
let id = SourceId::from_index(42);
let file = parse_source(id, text, Default::default())?.bind(&mut store.names)
    .name("Example.scala", &mut store, &mut packages)?.into_classes(&store)?;
let sources = NamedClassSources::new([&file], &store)?;
let mut arena = AstArena::new();
# let mut headers = ClassHeaderBindings::default();
# for (_, class) in sources.classes() {
#     sources.complete_constructor_signature(class.symbol, &mut store, defs, &packages)?;
# }
# for (_, class) in sources.classes() {
#     assert!(matches!(sources.try_complete_class_header_reported(class.symbol, &mut store, defs, &packages, &mut arena, &mut headers)?, SignatureCompletion::Complete(_)));
#     for method in class.methods().chain(class.fields()) {
#         assert!(matches!(sources.try_complete_member_signature(method.symbol, &mut store, defs, &packages)?, SignatureCompletion::Complete(_)));
#     }
# }
let a = file.classes()[0].symbol;
let b = file.classes()[1].symbol;
let mut bodies = CheckedClassBodies::default();
for symbol in [b, a] {
    let (body, report) = sources.check_class_body(symbol, &mut store, defs, &packages, &mut arena, NoResolver)
        .into_parts();
    bodies.record(body)?;
    if symbol == a {
        assert!(report.errors.is_empty());
        continue;
    }
    let mut errors = report.errors.into_iter();
    assert!(matches!(errors.next(), Some(ClassBodyError::Member {
        error: TyperError::ApplicationArgumentTypeMismatch { .. }, ..
    })));
    assert!(errors.next().is_none());
}
assert_eq!(bodies.complete(b).unwrap_err(), CheckedBodyError::Partial(b));
let (owner, class) = sources.class(a).ok_or("missing class")?;
let plan = JvmClassPlanner::new(&store, owner.ast(), owner.index())
    .with_header_bindings(&arena, &headers).plan_typed_class(class, &arena, bodies.complete(a)?)?;
assert_eq!(plan.class, a);

let offset = text.find("only(7)").ok_or("missing caller")? as u32;
let call = sources.resolved_call_at(id, offset, &bodies, &arena, &store)?
    .ok_or("missing call")?;
assert_eq!(call.target.name.start() as usize, text.find("only(x").unwrap());

let write = text.find("b.count").unwrap() as u32 + 2;
let field = sources.resolved_field_at(id, write, &bodies, &arena, &store)?.unwrap();
assert_eq!(field.kind, dotty::FieldAccessKind::Write);
let index = dotty::ResolvedMemberIndex::build(&sources, &bodies, &arena, &store);
assert!(index.diagnostics().is_empty());
drop((bodies, arena, store));
let (count, _) = index.member_at(id, field.target.name.start()).unwrap();
let sites = index.references_to(count);
assert_eq!(sites.len(), 2);
assert_eq!(sites[0], field.origin);
let read = index.field_at(id, sites[1].span().range().start()).unwrap();
assert_eq!((read.field, read.kind), (count, dotty::FieldAccessKind::Read));
let private_name = text.find("var current").unwrap() as u32 + 4;
let (current, _) = index.member_at(id, private_name).unwrap();
let write = text.find("this.current").unwrap() as u32 + 5;
let read = text.rfind("current").unwrap() as u32;
let sites: Vec<_> = index.references_to(current).iter().map(|s| s.span().range().start()).collect();
assert_eq!(sites, [write, read]);
let parameter_use = text.find("= current;").unwrap() as u32 + 2;
assert!(index.member_at(id, parameter_use).is_none());
let (method, _) = index.method_at(id, call.target.name.start()).ok_or("missing declaration")?;
assert_eq!(method, call.method);
let (site, info) = index.symbol_info_at(id, offset).ok_or("missing signature")?;
assert_eq!(site.symbol, call.method);
let dotty::SourceSymbolSignature::Method { clauses, result, .. } = &info.signature
    else { panic!("ordinary method expected") };
let params = &clauses[0].parameters;
assert_eq!((&*params[0].name, &*params[0].ty.as_named().unwrap().name, &*result.as_named().unwrap().name), ("x", "Int", "Int"));
let cursor = offset + "only(".len() as u32;
let signature = index.call_signature_at(id, cursor).ok_or("missing positional call")?;
assert_eq!(signature.call.method, call.method);
assert_eq!(signature.active_parameter, Some(0));
assert_eq!(signature.parameters[0].ty.as_named().unwrap().name.as_ref(), "Int");
let arguments = index.call_arguments_at(id, offset).ok_or("missing checked call")?;
let [argument] = &*arguments.written else { panic!("expected one argument") };
assert_eq!(argument.ordinal, 0);
assert_eq!(argument.parameter.method, call.method);
assert_eq!(argument.label, None);
assert_eq!(index.references_to(method), &[call.origin]);
assert!(index.call_at(id, text.find("only(false)").unwrap() as u32).is_none());
# Ok::<(), Box<dyn std::error::Error>>(())
```

[`ResolvedMemberIndex::symbol_info_at`] follows the same declaration or committed
usage as navigation. At a call it returns the selected overload's declaration
signature, including parameter order and inferred results. Clients can render
the retained names after releasing the arenas, or inspect the type and symbol
IDs in the original session. The projection covers named class and trait types,
including builtins, and methods with ordered ordinary, implicit and contextual
value clauses. An unfinished signature or a type outside the retained projection
yields `None`; the separate
navigation query can still resolve its declaration.

Use [`ResolvedMemberIndex::call_arguments_at`] on the callee name to inspect
the first written clause's arguments in evaluation order and omitted parameters
with their selected getters. Use [`ResolvedMemberIndex::call_clause_arguments_at`]
inside any complete written clause to inspect its declaration ordinal. Each
argument identifies the canonical source parameter on the selected
overload. Argument and label ranges belong to the caller; parameter declaration
ranges belong to its defining file. In `o.diff(right = right)`, [`ResolvedMemberIndex::symbol_at`]
on the label resolves the formal, and the operand resolves its own lexical symbol.
[`ResolvedMemberIndex::references_to`] includes the written label alongside reads
of that formal. An implicit default has no source reference in the caller.

For an ordinary call with named arguments, [`ResolvedMemberIndex::call_signature_at`]
returns the active formal of the selected overload. Each formal exposes its
registered default getter, and the checked signature lists the getters actually
used for omitted arguments. For `diff(left: Int = 9, right: Int = 4)`,
`diff(right = 4)` selects formal 1 at the operand and uses the getter for
formal 0. `diff()` supplies both defaults and has no active written operand. In an unfinished call,
[`IncompleteCallIndex::at`] returns one [`ActiveCallSignature`] per viable
overload. For example, `pick(right = ` can highlight formal 1 in
`pick(left: Int, right: Boolean)` and formal 0 in `pick(right: Boolean, n: Int)`.
A written label can therefore narrow the candidates before its value is complete.

For a single lookup, [`NamedClassSources::resolved_call_at`] returns the written
name, selected method symbol and source definition together. To collect one
file's calls in source order, use [`NamedClassSources::resolved_calls_in`].
[`NamedClassSources::resolved_field_at`] returns the canonical field symbol and
distinguishes a read from a direct assignment. Public body and constructor
fields support explicit selections and bare uses in the declaring class.
Ordinary private body fields support bare uses and `this.field` in that class.
A parameter or local that shadows the field has its own symbol and contributes
no field reference. For repeated queries across files, build
one [`ResolvedMemberIndex`] per checked revision and inspect its diagnostics.
[`ResolvedMemberIndex::references_to`] returns committed usages in input file
order and then byte order. [`ResolvedMemberIndex::member_at`] accepts both
usage and declaration name tokens, including fields without usages.
[`ResolvedCallIndex`] remains available for existing direct-call clients.

A complete check contains [`CheckedClassBody::Complete`] with its planning
body. [`CheckedClassBody::Partial`] holds committed source-to-typed
mappings and ordinary local declarations from successful members.
[`CheckedClassBody::local_bindings`] borrows those declarations in typed order.
[`CheckedClassBody::Invalid`] carries the requested symbol when validation
rejects it before typing. [`CheckedClassBody::class`] returns the symbol
for each outcome. [`ClassBodyReport`] owns member errors and committed warnings.
The collection borrows neither the report nor the arenas. Keep it with its original
named files, semantic store and typed arena. After an edit, build a fresh
collection and navigation indices from the new session. Numeric IDs and byte
ranges from the previous version cannot identify declarations in the new one.

### Resolve a name after an edit

[`ResolvedMemberIndex::symbol_at`] returns the symbol kind, canonical ID,
declaration and optional usage token for methods, fields, ordinary named
method parameters across value clauses, and simple method-local `val` and `var`
declarations. [`ResolvedMemberIndex::value_access_at`] distinguishes reads
from direct assignment targets. A local enters the index when its method
commits, even if a sibling method fails. [`ResolvedMemberIndex::parameter_at`]
also gives the owning method, clause index and clause-local parameter ordinal.
Both work after the semantic arenas are released.
The compiler can compare the parameter IDs with its method plan in the same
session. An editor rebuilds the index for each revision.

Two edits change first the parameter name and then the local name. The final
`count` stays at the same offset while its target moves from field to parameter
to local. Undoing the edits restores the preceding targets.

```rust
use dotty::{ResolvedMemberIndex, core::{SourceId, SymbolKind}};
# use dotty::{CheckedClassBodies, ClassHeaderBindings, NamedClassSources, parse_source};
# use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore};
# use dotty::typer::SignatureCompletion;
# fn check(id: SourceId, text: &str) -> Result<ResolvedMemberIndex, Box<dyn std::error::Error>> {
#     let mut store = SemanticStore::new();
#     let defs = Definitions::bootstrap(&mut store);
#     let mut packages = Packages::new();
#     let file = parse_source(id, text, Default::default())?.bind(&mut store.names)
#         .name("A.scala", &mut store, &mut packages)?.into_classes(&store)?;
#     let sources = NamedClassSources::new([&file], &store)?;
#     let mut arena = AstArena::new();
#     let class = &file.classes()[0];
#     sources.complete_constructor_signature(class.symbol, &mut store, defs, &packages)?;
#     assert!(matches!(sources.try_complete_class_header_reported(class.symbol, &mut store, defs, &packages, &mut arena, &mut ClassHeaderBindings::default())?, SignatureCompletion::Complete(_)));
#     for member in class.methods().chain(class.fields()) {
#         assert!(matches!(sources.try_complete_member_signature(member.symbol, &mut store, defs, &packages)?, SignatureCompletion::Complete(_)));
#     }
#     let (body, report) = sources.check_class_body(class.symbol, &mut store, defs, &packages, &mut arena, NoResolver).into_parts();
#     assert!(report.errors.is_empty());
#     let mut bodies = CheckedClassBodies::default();
#     bodies.record(body)?;
#     Ok(ResolvedMemberIndex::build(&sources, &bodies, &arena, &store))
# }
let id = SourceId::from_index(0);
let original = "class A { val count: Int = 1; def read(other: Int): Int = { val spare = 2; count } }";
let parameter = original.replace("other", "count");
let local = parameter.replace("spare", "count");
let offset = original.rfind("count").unwrap() as u32;
for (text, kind, declaration) in [
    (original, SymbolKind::Field, "count:"),
    (parameter.as_str(), SymbolKind::Parameter, "count: Int)"),
    (local.as_str(), SymbolKind::Local, "count = 2"),
    (parameter.as_str(), SymbolKind::Parameter, "count: Int)"),
    (original, SymbolKind::Field, "count:"),
] {
    let index = check(id, text)?;
    let site = index.symbol_at(id, offset).ok_or("missing read")?;
    assert_eq!(site.kind, kind);
    let (_, info) = index.symbol_info_at(id, offset).ok_or("missing type")?;
    let dotty::SourceSymbolSignature::Value(ty) = &info.signature else { panic!("value expected") };
    assert_eq!((&*info.name, &*ty.as_named().unwrap().name), ("count", "Int"));
    assert_eq!(site.target.name.start(), text.find(declaration).unwrap() as u32);
    assert_eq!(index.references_to(site.symbol), &[site.usage.unwrap()]);
}
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Follow a superclass and its constructor argument

[`ResolvedMemberIndex::build_with_headers`] includes parent argument reads
from the supplied [`ClassHeaderBindings`]. The body-only builder remains
available for clients that retain just body results. A plain primary
constructor parameter has one written declaration and two symbols. Use
[`SourceConstructorParameter::parameter`] for source references and
[`SourceConstructorParameter::formal`] to compare with the constructor plan.
For a public constructor `val` or `var`, the class-owned symbol is the field.
Its references include named argument labels, reads and writes in source order.
Use [`ResolvedMemberIndex::value_access_at`] to distinguish reads and writes.
A label binds a formal and has no value access kind.
[`ResolvedMemberIndex::primary_constructor_arguments_at`] includes both explicit allocations
and checked direct superclass calls. Match [`SourceConstructorUse`] to distinguish
them. In `extends Base(count = initial, id = id)`, the labels refer to the base
class parameters and the values refer to the child constructor parameters.

[`ResolvedMemberIndex::parent_at`] uses the same completed class information
as the JVM planner for both `extends Base` and `extends Base(left)`. The
[`ResolvedSourceParent`] gives the child, superclass and both source locations.
Class references include these parents, simple parameter annotations in completed
constructors and methods, explicit method result types, and construction sites in checked bodies.

The example indexes a header before checking any class bodies. Changing
`Base(left)` to `Peer(left)` redirects the superclass reference. Changing the
argument to `next` redirects the parameter read. Undo restores both targets.

```rust
use dotty::{CheckedClassBodies, ClassHeaderBindings, NamedClassSources, ResolvedMemberIndex, parse_source};
use dotty::core::{AstArena, Definitions, Packages, SemanticStore, SourceId};
use dotty::typer::SignatureCompletion;

let original = "class Base(seed: Int); class Peer(seed: Int); class Derived(left: Int, next: Int) extends Base(left)";
let peer = original.replace("Base(left)", "Peer(left)");
let edit = peer.replace("Peer(left)", "Peer(next)");
let parent_pos = original.rfind("Base").unwrap() as u32;
let arg = original.rfind("left").unwrap() as u32;
for (text, base, selected, unused) in [
    (original, "Base", "left:", "next:"),
    (peer.as_str(), "Peer", "left:", "next:"),
    (edit.as_str(), "Peer", "next:", "left:"),
    (original, "Base", "left:", "next:"),
] {
    let source = SourceId::from_index(0);
#   let mut store = SemanticStore::new();
#   let defs = Definitions::bootstrap(&mut store);
#   let mut packages = Packages::new();
#   let file = parse_source(source, text, Default::default())?.bind(&mut store.names)
#       .name("Example.scala", &mut store, &mut packages)?.into_classes(&store)?;
#   let sources = NamedClassSources::new([&file], &store)?;
#   let mut arena = AstArena::new();
    let mut headers = ClassHeaderBindings::default();
#   for (_, class) in sources.classes() {
#       sources.complete_constructor_signature(class.symbol, &mut store, defs, &packages)?;
#   }
#   for (_, class) in sources.classes() {
#       assert!(matches!(sources.try_complete_class_header_reported(class.symbol, &mut store, defs, &packages, &mut arena, &mut headers)?, SignatureCompletion::Complete(_)));
#   }
    let index = ResolvedMemberIndex::build_with_headers(&sources, &CheckedClassBodies::default(), &headers, &arena, &store);
    let relation = index.parent_at(source, parent_pos).ok_or("missing superclass")?;
    let declaration = index.symbol_at(source, text.find(base).unwrap() as u32).unwrap();
    assert_eq!(relation.parent, declaration.symbol);
    assert_eq!(index.references_to(relation.parent), &[relation.origin]);

    let signature = index.primary_constructor_signature_at(source, arg).ok_or("missing signature")?;
    assert_eq!(signature.active_parameter, Some(0));
    assert_eq!(signature.construction.usage, dotty::SourceConstructorUse::DirectParent { child: relation.child });
    let p = index.constructor_parameter_at(source, arg).ok_or("missing parent argument")?;
    assert_eq!(p.target.name.start() as usize, text.find(selected).unwrap());
    assert_ne!(p.parameter, p.formal);
    let site = index.symbol_at(source, arg).unwrap();
    assert_eq!(index.references_to(p.parameter), &[site.usage.unwrap()]);
    let other = index.constructor_parameter_at(source, text.find(unused).unwrap() as u32).unwrap();
    assert!(index.references_to(other.parameter).is_empty());
}
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Navigate from a construction to the class and its constructor

Use [`ResolvedMemberIndex::construction_at`] on the class token of a
simple explicit `new`. Its [`ResolvedSourceConstruction`] identifies the
constructed class and the selected primary constructor separately. Use the
class symbol for references. A neighboring argument or method selection has
its own target. Inside a checked primary constructor list,
[`ResolvedMemberIndex::construction_arguments_at`] pairs each written operand
with its class-owned parameter or field and its constructor-owned formal.
The checked signature exposes those declarations in formal order, including the
source distinction between a plain parameter, a public `val`, and a public `var`.
Rebuild the index against the new revision after editing.

```rust
use dotty::{CheckedClassBodies, ClassHeaderBindings, NamedClassSources, ResolvedMemberIndex, parse_source};
use dotty::core::{AstArena, Definitions, Packages, SemanticStore, SourceId, NoResolver};
# use dotty::typer::SignatureCompletion;

let original = "class Base(val n: Int) { def read(): Int = n }; class Peer(var n: Int) { def read(): Int = n }; class Factory { def build(start: Int): Int = new Base(n = start).read() }";
let edited = original.replace("new Base", "new Peer");
let offset = original.find("new Base").unwrap() as u32 + 4;
for (text, selected) in [(original, 0), (edited.as_str(), 1), (original, 0)] {
    let id = SourceId::from_index(0);
#   let mut store = SemanticStore::new();
#   let defs = Definitions::bootstrap(&mut store);
#   let mut packages = Packages::new();
#   let file = parse_source(id, text, Default::default())?.bind(&mut store.names)
#       .name("Example.scala", &mut store, &mut packages)?.into_classes(&store)?;
#   let sources = NamedClassSources::new([&file], &store)?;
#   let mut arena = AstArena::new();
#   let mut headers = ClassHeaderBindings::default();
#   for (_,class) in sources.classes() {
#       sources.complete_constructor_signature(class.symbol,&mut store,defs,&packages)?;
#       assert!(matches!(sources.try_complete_class_header_reported(class.symbol,&mut store,defs,&packages,&mut arena,&mut headers)?, SignatureCompletion::Complete(_)));
#       for method in class.methods() {
#           assert!(matches!(sources.try_complete_member_signature(method.symbol,&mut store,defs,&packages)?, SignatureCompletion::Complete(_)));
#       }
#   }
#   let (body,report) = sources.check_class_body(file.classes()[2].symbol,&mut store,defs,&packages,&mut arena,NoResolver).into_parts();
#   assert!(report.errors.is_empty());
#   let mut bodies = CheckedClassBodies::default();
#   bodies.record(body)?;
    let index = ResolvedMemberIndex::build(&sources, &bodies, &arena, &store);
    let site = index.construction_at(id, offset).ok_or("missing construction")?;
    let args = index.construction_arguments_at(id, offset + 5).unwrap();
    assert_eq!(args.written[0].ordinal, 0);
    assert_eq!(args.written[0].parameter.constructor, site.constructor);
    assert_eq!(args.written[0].label.unwrap().start(), offset + 5);
    let signature = index.construction_signature_at(id, offset + 5).unwrap();
    assert_eq!(signature.active_parameter, Some(0));
    assert_eq!(signature.declarations[0], args.written[0].parameter);
    let kind = [dotty::ConstructorParameterKind::Val, dotty::ConstructorParameterKind::Var][selected];
    assert_eq!(signature.declarations[0].kind, kind);
    assert_eq!(&*signature.parameters[0].ty.as_named().unwrap().name, "Int");
    let expected = &file.classes()[selected];
    assert_eq!((site.class, site.constructor), (expected.symbol, expected.constructor));
    assert_eq!(index.references_to(site.class), &[site.origin]);
}
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Resolve a class type in a primary constructor

After [`NamedClassSources::complete_constructor_signature`] succeeds, the
two written uses of `Base` below are already available to an editor.
[`ResolvedMemberIndex::constructor_type_at`] identifies the class-owned
parameter or field and the constructor-owned formal for each use. A compiler
can compare the latter with the corresponding JVM constructor parameter.
A rejected constructor contributes no annotation sites. A later failure in
a method body preserves the successful constructor's sites.

```rust
use dotty::{CheckedClassBodies, NamedClassSources, ResolvedMemberIndex, parse_source};
use dotty::core::{AstArena, Definitions, Packages, SemanticStore, SourceId};

let text = "class Base; class Holder(seed: Base, val first: Base)";
# let source = SourceId::from_index(0);
# let mut store = SemanticStore::new();
# let defs = Definitions::bootstrap(&mut store);
# let mut packages = Packages::new();
# let file = parse_source(source, text, Default::default())?.bind(&mut store.names)
#     .name("Holder.scala", &mut store, &mut packages)?.into_classes(&store)?;
let sources = NamedClassSources::new([&file], &store)?;
let holder = &file.classes()[1];
sources.complete_constructor_signature(holder.symbol, &mut store, defs, &packages)?;
let index = ResolvedMemberIndex::build(&sources, &CheckedClassBodies::default(), &AstArena::new(), &store);
let offset = text.rfind("Base").unwrap() as u32;
let site = index.constructor_type_at(source, offset).ok_or("missing type annotation")?;
assert_eq!(site.class, file.classes()[0].symbol);
assert_eq!(site.parameter, holder.constructor_fields[0]);
assert_eq!(store.symbols.get(site.formal).owner, Some(holder.constructor));
assert_eq!(index.references_to(site.class).len(), 2);
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Navigate through a completed method signature

[`ResolvedMemberIndex::method_type_at`] returns the canonical method, the
referenced class and a [`MethodTypeRole`] for each supported written type.
A parameter site identifies the exact formal. Both parameter and result
sites are available as soon as the method signature succeeds, including when
its body later fails. An unfinished signature supplies no annotation sites.
The query covers unqualified class names, including nested applied arguments,
in supported completed method signatures with up to 64 value lists. For typed
data, type parameter references and builtins without a source definition, use
[`ResolvedMemberIndex::type_reference_at`].

In this example the parameter changes from `Base` to `Peer` while the result
and the allocation still refer to `Base`. Undo restores the first revision.

```rust
use dotty::{CheckedClassBodies, MethodTypeRole, ResolvedMemberIndex};
# use dotty::{ClassHeaderBindings, NamedClassSources, parse_source};
# use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
# use dotty::typer::SignatureCompletion;

let original = "class Base; class Peer; class Use { def copy(x: Base): Base = new Base() }";
let edit = original.replace("x: Base", "x: Peer");
let input = original.find("Base)").unwrap() as u32;
let result = original.find("Base =").unwrap() as u32;
for (text, param_class) in [(original, 0), (edit.as_str(), 1), (original, 0)] {
#   let source = SourceId::from_index(0);
#   let mut store = SemanticStore::new();
#   let defs = Definitions::bootstrap(&mut store);
#   let mut packages = Packages::new();
#   let file = parse_source(source, text, Default::default())?.bind(&mut store.names)
#       .name("Example.scala", &mut store, &mut packages)?.into_classes(&store)?;
#   let sources = NamedClassSources::new([&file], &store)?;
#   let mut arena = AstArena::new();
#   let mut headers = ClassHeaderBindings::default();
#   for (_, class) in sources.classes() {
#       sources.complete_constructor_signature(class.symbol, &mut store, defs, &packages)?;
#       assert!(matches!(sources.try_complete_class_header_reported(class.symbol, &mut store, defs, &packages, &mut arena, &mut headers)?, SignatureCompletion::Complete(_)));
#   }
#   let owner = file.classes()[2].symbol;
#   let method = file.classes()[2].methods().next().unwrap().symbol;
#   assert!(matches!(sources.try_complete_member_signature(method, &mut store, defs, &packages)?, SignatureCompletion::Complete(_)));
    let mut bodies = CheckedClassBodies::default();
    let signatures = ResolvedMemberIndex::build(&sources, &bodies, &arena, &store);
    let arg = signatures.method_type_at(source, input).unwrap();
    let ret = signatures.method_type_at(source, result).unwrap();
    assert!(matches!(arg.role, MethodTypeRole::Parameter(_)));
    assert_eq!((ret.method, ret.role), (arg.method, MethodTypeRole::Result));
    assert_eq!(arg.class, file.classes()[param_class].symbol);
    assert_eq!(ret.class, file.classes()[0].symbol);

    let (body, report) = sources.check_class_body(owner, &mut store, defs, &packages, &mut arena, NoResolver).into_parts();
    assert!(report.errors.is_empty());
    bodies.record(body)?;
    let checked = ResolvedMemberIndex::build(&sources, &bodies, &arena, &store);
    let allocation = checked.construction_at(source, text.rfind("Base()").unwrap() as u32).unwrap();
    assert_eq!(allocation.class, ret.class);
    assert_eq!(checked.references_to(ret.class).len(), if arg.class == ret.class { 3 } else { 2 });
}
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Retain structured types and polymorphic declarations

The type fields of [`SourceSignatureParameter`], [`SourceSymbolSignature::Value`]
and method results use [`SourceType`]. Match [`SourceType::kind`] to read
simple named references, ordered type applications such as `Box[Box[Int]]`,
unions, intersections, literal singleton values, by-name/repeated parameter wrappers, canonical class-owned
type parameters, or polymorphic method parameter references. [`SourceType::as_named`] exposes the
[`SourceNamedType`] leaf for clients using the simple named subset.
Constructor instance views also use `SourceType`. Consumers previously reading
`.name` or `.symbol` directly can use `as_named()` for a named leaf or match
`kind`. Method patterns can inspect `type_parameters` or use `..`.
Each view retains its original `TypeId`. Copied names and structure outlive
the arenas, while IDs remain meaningful only within the original revision.

A method signature's `type_parameters` preserves the leading `Poly` binder,
parameter order, variance metadata, and lower and upper bounds. A reference
to `T` keeps the exact binder and ordinal. Two methods declaring `T` therefore
keep separate identities. Declaration queries can expose `def keep[T](x: T): T`.
The ordered `clauses` array preserves each `MethodKind` and its exact `TypeId`
binder, including empty lists. An empty array denotes a parameterless method;
`()` has one empty clause and `()()` has two. Matching `Method` now uses `clauses`
in place of the former optional `parameters` field. Capturing a declaration
allows at most 64 value clauses and 256 total value parameters. A by-name formal
keeps its `SourceTypeKind::ByName` wrapper. A repeated formal keeps its element
type with `SourceSignatureParameter::varargs == true`; its parameter symbol
separately keeps `SourceTypeKind::Repeated`. Neither view supplies thunk or
runtime sequence semantics.

For complete checked calls, [`ResolvedMemberIndex::call_signature_at`] exposes
all clauses after any type substitution, the active clause and its clause-local
active parameter.
Its `parameters` alias borrows the active clause's formals. `defaulted` contains
[`ResolvedDefaultArgument`] values, including canonical parameter identities,
local ordinals and getter symbols. Argument bindings authenticate each written
application against its exact typed callee; implicitly inserted contextual
applications do not create written argument lists. Queries retain only committed
members, so a failed sibling does not erase a successful member's navigation.

[`ResolvedMemberIndex::call_instantiation_at`] retains the selected method's
leading type substitution for each written call. `id(42)` and `id(true)` therefore
share a declaration but have separate [`ResolvedCallInstantiation`] values. The
`binder` identifies the original `Poly`; `type_arguments`, `callable`, `clauses`
and `result` describe the completed substitution. The shared
[`core::TypeArgumentOrigin`] distinguishes written and inferred arguments.
`symbol_info_at` keeps the original declaration, including `T` and its bounds.
`ResolvedCallSignature::ty` is the actual callable type and its `instantiation`
borrows the same retained view. Canonical value parameters still belong to the
original method, with clause-local positions.

The typer records this evidence when it completes the existing supported
application semantics. The index authenticates the source callee and the typed
reference, then projects the exact result read-only. Queries perform no
inference or substitution. Missing evidence, rejected members and types outside
the owned projection have no instantiation view. Capturing supports at most 256
type arguments, 64 value clauses and 256 total value parameters, with the
existing per-type projection budgets. Rebuild the index after an edit; session
IDs and source ranges remain tied to their originating revision.

The following example distinguishes empty value clauses and two uses of a
generic method with reordered named arguments after releasing the analysis arenas:

```rust
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
use dotty::{CheckedClassBodies, ClassHeaderBindings, ClassHeaderPhase,
    MemberSignaturePhase, NamedClassSources, ResolvedMemberIndex, parse_source};
let source = SourceId::from_index(1);
let text = "class C { def keep()()(x: Int): Int = x; def id[T](first: T, last: Int): T = first; def run(): Int = keep()()(7); def int(): Int = id[Int](last = 4, first = 42); def bool(): Boolean = id(last = 4, first = true) }";
let mut store = SemanticStore::new();
let defs = Definitions::bootstrap(&mut store);
let mut packages = Packages::new();
let unit = parse_source(source, text, Default::default())?.bind(&mut store.names)
    .name("C.scala", &mut store, &mut packages)?.into_classes(&store)?;
let sources = NamedClassSources::new([&unit], &store)?;
let mut arena = AstArena::new();
let mut headers = ClassHeaderBindings::default();
let mut phase = ClassHeaderPhase::prepare(&sources, &mut store, defs, &packages,
    &mut arena, &mut headers);
phase.complete_all();
let report = phase.finish();
assert!(report.failures.is_empty() && report.blockages.is_empty());
let selection = sources.member_signatures(report.ready.iter().copied(), &store)?;
let mut phase = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
phase.complete_all(NoResolver);
let (signatures, work) = phase.finish_with_body_work();
assert!(signatures.failures.is_empty() && signatures.blockages.is_empty());
let mut bodies = CheckedClassBodies::default();
for class in report.ready {
    let (body, report) = work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
    assert!(report.errors.is_empty());
    bodies.record(body)?;
}
let index = ResolvedMemberIndex::build(&sources, &bodies, &arena, &store);
drop((bodies, arena, store));
let cursor = text.rfind("keep()()").unwrap() as u32;
let empty = index.call_signature_at(source, cursor + 7).unwrap();
assert_eq!((empty.active_clause, empty.active_parameter), (1, None));
let value = index.call_signature_at(source, cursor + 9).unwrap();
assert_eq!((value.active_clause, value.active_parameter), (2, Some(0)));
assert_eq!(value.clauses.len(), 3);
assert_eq!(value.parameters[0].name.as_ref(), "x");
let int = text.find("id[Int](last = 4, first = 42)").unwrap() as u32;
let boolean = text.find("id(last = 4, first = true)").unwrap() as u32;
let concrete = index.call_instantiation_at(source, int).unwrap();
let other = index.call_instantiation_at(source, boolean).unwrap();
assert_eq!(concrete.call.method, other.call.method);
assert_eq!(concrete.origin, dotty::core::TypeArgumentOrigin::Explicit);
assert_eq!(other.origin, dotty::core::TypeArgumentOrigin::Inferred);
assert_eq!(concrete.type_arguments[0].as_named().unwrap().name.as_ref(), "Int");
assert_eq!(other.result.as_named().unwrap().name.as_ref(), "Boolean");
let last = int + text[int as usize..].find("last =").unwrap() as u32;
let help = index.call_signature_at(source, last).unwrap();
assert_eq!(help.active_parameter, Some(1));
let arguments = index.call_arguments_at(source, int).unwrap();
assert_eq!(arguments.written.iter().map(|a| a.ordinal).collect::<Vec<_>>(), [1, 0]);
let label = arguments.written[0].label.unwrap();
assert_eq!(index.symbol_at(source, label.start()).unwrap().symbol,
    arguments.written[0].parameter.parameter);
assert_eq!(help.ty, concrete.callable);
assert!(std::ptr::eq(help.instantiation.unwrap(), concrete));
assert_eq!(help.parameters[0].ty.as_named().unwrap().name.as_ref(), "Int");
let (_, original) = index.symbol_info_at(source, int).unwrap();
let dotty::SourceSymbolSignature::Method { ty, result, .. } = &original.signature
    else { panic!("expected declaration") };
assert_eq!(*ty, concrete.binder);
assert!(matches!(result.kind, dotty::SourceTypeKind::Parameter { binder, .. }
    if binder == concrete.binder));
# Ok::<(), Box<dyn std::error::Error>>(())
```

Complete generic call views cover source methods with a leading polymorphic
clause, in application forms already accepted by the typer, including curried
ordinary and explicit contextual clauses. They do not broaden type inference,
overload selection or backend lowering. Failed type bounds, wrong operands and
ambiguous calls keep their existing typed `TyperError` payload and validated
source span; successful sibling methods retain their call views.

Unfinished call help retains every supported value clause, including empty and
explicit contextual lists. Generic arguments must be explicit or already
inferred from a completed earlier clause; an unfinished first generic clause
does not drive inference. Named arguments or defaults in later clauses remain
outside this contract. Other unsupported application forms retain their typer
rejection.
Primary constructor queries retain their single plain required-parameter clause
subset. The JVM backend's supported lowering subset is a separate contract.

[`SourceType::capture`] projects an exact semantic type read-only and returns
[`SourceTypeError`] for unsupported, unavailable, cyclic or over-budget data.
Expansion allows at most 64 levels and 256 visited nodes per view, counting
repeated structural children. [`SourceTypeParameter::capture_all`] shares
that node budget across all parameters and their bounds. Binder references
retain identity without recursively expanding the binder, so recursive bounds
can be represented. Index queries retain their existing optional behavior for
types outside this projection's subset. Clients choose how to render all
these typed values, including parentheses and parameter bounds.

## Follow signature dependencies between source files

A compiler following one provider can query [`SignatureDependencies::blockage`]
after each blocked attempt. The query follows the recorded path from that symbol
and leaves the retry order intact. An editor that finishes the phase can use
[`ClassHeaderReport::blockage_report`] or [`MemberSignatureReport::blockage_report`]
to retain the causes and source positions together.

This example retries `Leaf` after its base completes, then reports a separate
two-file cycle after releasing the semantic store.

```rust
use dotty::{ClassHeaderBindings, ClassHeaderPhase, NamedClassSources, SignatureBlockage};
use dotty::core::{AstArena, Definitions, Packages, SemanticStore, SourceId};
use dotty::typer::SignatureCompletion;

let report = {
    let files = [
        ("Leaf.scala", "class Leaf(x: Int) extends Base(x)"),
        ("Base.scala", "class Base(x: Int)"),
        ("A.scala", "class A(x: Int) extends B(x)"),
        ("B.scala", "class B(x: Int) extends A(x)"),
    ];
#     let mut store = SemanticStore::new();
#     let defs = Definitions::bootstrap(&mut store);
#     let mut packages = Packages::new();
#     let mut units = Vec::new();
#     for (i, (filename, text)) in files.into_iter().enumerate() {
#         let source = SourceId::from_index(i as u32);
#         let parsed = dotty::parse_source(source, text, Default::default())?.bind(&mut store.names);
#         let file = parsed.name(filename, &mut store, &mut packages)?.into_classes(&store)?;
#         units.push(file);
#     }
    let sources = NamedClassSources::new(&units, &store)?;
#     let mut arena = AstArena::new();
#     let mut bindings = ClassHeaderBindings::default();
    let phase = ClassHeaderPhase::try_prepare(
        &sources, &mut store, defs, &packages, &mut arena, &mut bindings,
    )?;
    let [leaf, base, a, b] = [0, 1, 2, 3].map(|i| units[i].classes()[0].symbol);

    let mut attempts = Vec::new();
    let mut phase = phase.try_complete_roots([leaf], |id, result| attempts.push((id, result)))?;
    assert!(matches!(attempts.as_slice(), [(l, SignatureCompletion::BlockedOn(p)),
        (b, SignatureCompletion::Complete(_)), (retry, SignatureCompletion::Complete(_))]
        if (*l, *p, *b, *retry) == (leaf, base, base, leaf)));
    phase.attempt(a).unwrap();
    phase.attempt(b).unwrap();
    let Some(SignatureBlockage::CycleMember(cycle)) = phase.dependencies().blockage(a) else {
        return Err("expected a header cycle".into());
    };
    assert_eq!(cycle.path(), [a, b, a]);

    phase.finish().blockage_report(sources.declarations(), &store)
};

assert_eq!(report.waiters().len(), 2);
let mut cycles = report.cycles();
let (cycle, participants) = cycles.next().unwrap();
assert!(cycles.next().is_none());
assert_eq!(cycle.code(), "signature.header_cycle");
let sites: Vec<_> = participants.map(|site| (site.name.as_deref(), site.location.unwrap().source())).collect();
assert_eq!(sites, [(Some("A"), SourceId::from_index(2)), (Some("B"), SourceId::from_index(3))]);
# Ok::<(), Box<dyn std::error::Error>>(())
```

Finishing a phase classifies waiting roots together, sharing traversal of
common paths. Capturing the report uses those results, visits each distinct
cycle once and copies each referenced declaration's spelling once. The
[`SignatureBlockageReport::cycles`] iterator visits each participant once per
cycle. Its closed symbol path is shared with the waiter causes.
[`SignatureBlockageReport::waiters`] distinguishes cycle participants, downstream
waiters, pending providers and failed providers. For a failed provider, publish
the direct diagnostic retained by the phase. A missing position supplies no
source range. Retained positions refer to the captured document versions and
symbol IDs belong to the original session.

Clients driving the lower-level completion APIs directly can record each
outcome in [`SignatureDependencies`] and each direct rejection with
[`SignatureDependencies::record_failure`]. Use one tracker for each phase and
set of named files.

## Preserve one-session identity and failure contracts

- Keep all names, symbols, types, scopes, source indexes and typed roots in the
  same canonical session. [`core::SemanticStore`] owns semantic arenas; syntax
  and typed arenas and [`core::Packages`] are supplied separately. Allocate a
  distinct [`core::SourceId`] for each source in the session.
- Arena IDs identify slots, not originating stores. A same-slot ID from another
  store can appear valid. Do not reconstruct identity from spelling, allocation
  order, or independently rebuilt stores.
- Preserve declaration/parameter order and source-to-typed bindings when building
  backend or pickler plans. Retain the exact typed arena alongside
  [`jvm_class_plan::TypedClassBodies`].
- Naming rolls back its changes on failure. Individual typer transactions roll
  back failed attempts. A class-body pass can retain earlier successful members
  when a later member fails; inspect [`type_class_body`]'s contract before retrying.
  IDs allocated after a rolled-back checkpoint must not be reused as live handles.
- Errors from unsupported or ambiguous input are part of the API contract. Do
  not invent missing semantic information to bypass a rejection. Checked arena
  access and validation are appropriate at input boundaries; unchecked getters
  rely on callers preserving valid IDs.

## Validate and round-trip structural TASTy

[`tasty::TastyFile`] borrows its input bytes; builders and encoded outputs own
their data. The following minimal **structural container** has no declarations
or typed body. It demonstrates binary validation and a byte-for-byte raw round
trip, not a semantic pickler output or a Scala-consumable compilation unit.

```rust
use dotty::tasty::{EncodedSection, Header, NameTableBuilder, RawName, TastyFile, TastyFileBuilder};

let header = Header {
    major_version: 28,
    minor_version: 9,
    experimental_version: 0,
    tooling_version: "dotty-rs API example".into(),
    uuid: [0; 16],
};
let mut names = NameTableBuilder::new();
let asts = names.intern(RawName::Utf8("ASTs".into()))?;
let builder = TastyFileBuilder::new(header, names.finish()?)
    .with_section(EncodedSection::raw(asts, Vec::new()));
let bytes = builder.encode_validated()?;
let file = TastyFile::parse_and_validate_scala_3_9(&bytes)?;
assert_eq!(file.header().minor_version, 9);
assert_eq!(file.encode()?, bytes);
assert!(TastyFile::parse_and_validate_scala_3_9(b"malformed").is_err());
# Ok::<(), Box<dyn std::error::Error>>(())
```

The Scala-specific reader and semantic pickler target TASTy **28.9.0**. Older
fixture versions require the explicit compatible-version APIs. Structural
relocation and semantic re-emission have different guarantees from the raw
round trip above. Use the codec's explicit limits when processing untrusted
input with a tighter resource budget.

## JVM output and paired artifacts

The bounded multi-class producer also preserves ordinary Int/Boolean/Long/Float/Double
local `val`/`var` bindings through both JVM and TASTy output, including the existing
primitive assignments, control flow and expected-Unit adaptation. Existing
primitive pattern binders retain their own symbols, case scopes and exact typed
case roots, including supported guards and nested matches. See
[`jvm_tasty_artifacts::emit_paired_jvm_tasty_batch`] for a runnable example and the
session-scoped [`jvm_tasty_plan::with_paired_jvm_tasty_batch_plan`] for borrowed
plans. Existing constructor operands and reference-local proofs remain bounded.

[`jvm`] accepts already-typed borrowed plans; it does not assemble the frontend.
The current backend emits class-file major **65** (Java 21). This is independent
of the broader structural class-file codec's supported versions.

[`jvm_tasty_plan`] and [`jvm_tasty_artifacts`] coordinate specific audited source
shapes in one session. Some planning APIs use callbacks so borrowed plans cannot
outlive their stores. Owned artifact bytes can survive the callback; filesystem
publication is the caller's responsibility. These bounded pairs/batches do not
establish general Scala ABI compatibility or a combined compiler API.

The parsing, typing, and TASTy examples above need no JDK or Scala installation.
External JVM verification and pinned Scala-consumer oracle checks are separate
validation steps for the supported producer shapes.

### Inspect an unfinished call in an editor revision

Keep the normal parse diagnostics and run [`IncompleteCallIndex::build`] as the
last operation on the editor's semantic store. A candidate remains provisional
even when the prefix leaves only one overload. Once the call is closed and
checked, use [`ResolvedMemberIndex::call_signature_at`] for the selected method.
Bare calls use the nearest binding, including a parameter or local that shadows
a method. Explicit receivers use the access rules at the call site. A private
method can therefore be offered inside its declaring class.

Each [`CallSignatureCandidate`] owns all its [`SourceSignatureClause`] values.
[`ActiveCallSignature::active_clause`] chooses the list at the cursor;
`parameters` aliases that clause and `active_parameter` is its local formal
ordinal. It is `None` inside an empty clause. The containing
[`CallSignatureCandidates::active_parameter`] remains the raw written slot.
Presentation clients can sum the sizes of preceding clauses to obtain a flat
parameter index. Labels and LSP fields are the client's responsibility.

The probe checks completed earlier clauses and only the complete written
operands preceding the cursor in the current clause. A bad or ambiguous earlier
clause suppresses help for a later one. Earlier clauses and nested completed
calls actually typed during inspection remain queryable in the recovered
revision, without publishing any provisional target in the checked member
index. Applications are followed by canonical tree identity, within the shared
64-application spine limit. Nested operand and receiver calls do not add clauses.

```rust
use dotty::{IncompleteCallIndex, NamedClassSources, parse_source};
use dotty::core::{Definitions, Packages, SemanticStore, SourceId};

let mut store = SemanticStore::new();
let defs = Definitions::bootstrap(&mut store);
let providers = NamedClassSources::new([], &store)?;
let id = SourceId::from_index(0);
let text = "class Ops { def pick(i: Int, b: Boolean): Int = i }; class Use { def run(o: Ops): Int = { val receiver = o; var first = 1; val result = receiver.pick(first, ";
let parsed = parse_source(id, text, Default::default())?.bind(&mut store.names);
assert!(!parsed.diagnostics.is_empty());
let pending = IncompleteCallIndex::build(&providers, [("Use.scala", parsed)], store, defs, Packages::new());
let help = pending.at(id, text.len() as u32).unwrap();
assert_eq!(help.active_parameter, 1);
assert_eq!(help.candidates[0].active_parameter, Some(1));
assert_eq!(help.candidates[0].parameters[1].ty.as_named().unwrap().name.as_ref(), "Boolean");
# Ok::<(), Box<dyn std::error::Error>>(())
```

Known generic substitutions retain concrete parameter/result types and the type
argument origin. `declaration_ty` keeps the original signature; `receiver_ty`
keeps its type after class receiver substitution, before a method's own type
arguments; `ty` keeps the callable after any known method substitution. These
IDs can differ even for a monomorphic method of a generic class. The views use
the typer's exact receiver adaptation and method-instantiation evidence. No
inference is performed by the retained view. The owned
signature remains readable after the consumed store is released; IDs keep their
meaning only in that original session. For an empty clause, omit an active
formal in the client's presentation instead of selecting a later parameter.

```rust
use dotty::{IncompleteCallIndex, NamedClassSources, parse_source};
use dotty::core::{Definitions, Packages, SemanticStore, SourceId, TypeArgumentOrigin};

let mut store = SemanticStore::new();
let defs = Definitions::bootstrap(&mut store);
let providers = NamedClassSources::new([], &store)?;
let id = SourceId::from_index(0);
let text = "class Ops { def keep[T](a: T)(b: T)(using c: Int): T = a }; class Use { def run(o: Ops): Int = o.keep(7)(";
let parsed = parse_source(id, text, Default::default())?.bind(&mut store.names);
assert!(!parsed.diagnostics.is_empty());
let pending = IncompleteCallIndex::build(&providers, [("Use.scala", parsed)], store, defs, Packages::new());
let help = pending.at(id, text.len() as u32).ok_or("missing signature")?;
let candidate = &help.candidates[0];
assert_eq!((candidate.active_clause, candidate.active_parameter), (1, Some(0)));
assert_eq!(candidate.type_argument_origin, Some(TypeArgumentOrigin::Inferred));
assert_eq!(candidate.clauses.len(), 3);
assert_eq!(candidate.parameters[0].ty.as_named().unwrap().name.as_ref(), "Int");
assert_eq!(candidate.result.as_named().unwrap().name.as_ref(), "Int");
let first = text.find("keep(7)").unwrap() as u32 + 5;
assert_eq!(pending.at(id, first).unwrap().candidates[0].active_clause, 0);
# Ok::<(), Box<dyn std::error::Error>>(())
```

For an unfinished source allocation or direct superclass clause, use
[`IncompleteCallIndex::primary_constructor_at`]. The candidate carries
the class and its primary constructor, formal types, source declarations
and field roles. A named label can select a formal before its value exists.
Once the list closes, query the new revision with
[`ResolvedMemberIndex::primary_constructor_signature_at`]. Compare unchanged
source locations across edits. Symbol IDs belong to a single naming session.

```rust
use dotty::{IncompleteCallIndex, NamedClassSources, parse_source};
use dotty::core::{Definitions, Packages, SemanticStore, SourceId};

let mut store = SemanticStore::new();
let defs = Definitions::bootstrap(&mut store);
let providers = NamedClassSources::new([], &store)?;
let id = SourceId::from_index(0);
let text = "class Base(val id: Int, var count: Int); class Child(x: Int) extends Base(count = x, id = ";
let parsed = parse_source(id, text, Default::default())?.bind(&mut store.names);
assert!(!parsed.diagnostics.is_empty());
let pending = IncompleteCallIndex::build(&providers, [("Classes.scala", parsed)], store, defs, Packages::new());
let sig = pending.primary_constructor_at(id, text.len() as u32).ok_or("missing parent signature")?;
assert_eq!((sig.active_parameter, sig.parameters[0].name.as_ref()), (0, "id"));
assert_eq!(sig.declarations[1].kind, dotty::ConstructorParameterKind::Var);
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Admit bounded call recovery explicitly

`prepare_classes` requires clean syntax. An editor or diagnostic compiler can
opt into [`ParsedSource::prepare_classes_recovering_calls`] for unfinished calls
inside intact ordinary class methods. Original syntax findings remain typed and
precede naming/projection findings. Recovery is attributed by canonical tree
identity, even when its diagnostic points at the following declaration. Each
[`RecoveredMethodBody`] identifies the unavailable body; admission is not a
successful body check. Missing enclosing class closers, lexer findings, damaged
headers and unattributed recovery retain the strict syntax rejection.

```rust
use dotty::{ClassPreparation, parse_source};
use dotty::core::{Packages, SemanticStore, SourceId};
let mut store = SemanticStore::new();
let mut packages = Packages::new();
let text = "class A { def good(): Int = 7; def editing(): Int = add( }";
let parsed = parse_source(SourceId::from_index(0), text, Default::default())?.bind(&mut store.names);
assert!(parsed.supports_call_recovery());
let ClassPreparation::Prepared { file, diagnostics } =
    parsed.prepare_classes_recovering_calls("A.scala", &mut store, &mut packages)
else { return Err("recovery rejected".into()) };
assert_eq!(file.classes()[0].methods().count(), 2);
assert_eq!(file.recovered_bodies().len(), 1);
assert!(diagnostics.iter().all(|d| matches!(d, dotty::PreparationDiagnostic::Syntax(_))));
# Ok::<(), Box<dyn std::error::Error>>(())
```


[`ParsedSource::supports_call_recovery_controlled`] checks the same admission
read-only and returns `AnalysisCancelled` when interrupted, distinct from
`Ok(false)` for ordinary ineligible syntax. Diagnostics retain their original
ADT payloads and byte ranges. Retry the same unmodified bound parse with a fresh
control. Ownership uses canonical application/tree provenance, not diagnostic
positions: findings can point at the next method declaration. The classifier
indexes that provenance once and traverses each eligible method once for all
requested applications, preserving the 64-level/4096-node body limits.
`prepare_classes_recovering_calls_controlled` uses this controlled classification
before entering naming. Its later naming and post-commit projection keep their
separate state guarantees; cancellation is not whole-session rollback.

```rust
use dotty::{parse_source, AnalysisCancelled, CancellationToken, ClassPreparation};
use dotty::core::{Packages, SemanticStore, SourceId};
let mut store = SemanticStore::new();
let mut packages = Packages::new();
let parsed = parse_source(SourceId::from_index(7),
    "class A { def editing(): Int = add( }", Default::default())?.bind(&mut store.names);
let reports = parsed.diagnostics.clone();
let stopped = CancellationToken::new();
stopped.cancel();
assert_eq!(parsed.supports_call_recovery_controlled(&stopped), Err(AnalysisCancelled));
assert_eq!(parsed.diagnostics, reports);
let fresh = CancellationToken::new();
assert!(parsed.supports_call_recovery_controlled(&fresh)?);
let ClassPreparation::Prepared { file, diagnostics } = parsed
    .prepare_classes_recovering_calls_controlled("A.scala", &mut store, &mut packages, &fresh)?
else { return Err("recovery rejected".into()) };
assert_eq!(file.recovered_bodies().len(), 1);
assert!(diagnostics.iter().all(|d| matches!(d, dotty::PreparationDiagnostic::Syntax(_))));
# Ok::<(), Box<dyn std::error::Error>>(())
```


Recovered methods with explicit intact result types can still complete their
signatures. Inference from a withheld body returns the typed
`MemberSignatureError::BodyUnavailable` cause; the signature report and
`SemanticIssue::BodyUnavailable` retain the original method identity. This is
not a new typer error or a second syntax diagnostic. Dependencies remain tied to
that provider, including same-file dependencies. Publish the original source
preparation findings and inspect the availability cause separately.


Use `MemberSignaturePhase::finish_with_body_work` for recovered sources.
`BodySkipReason::UnavailableBody` suppresses a secondary body error while keeping
successful siblings' committed mappings. A skipped body makes the class
`CheckedClassBody::Partial`, including when the body report has no errors;
`CheckedClassBodies::complete` cannot supply it for planning. Direct method/body
checking also rejects a withheld body with `TyperError::SourceBodyUnavailable`,
even if all operands exist and only the closing parenthesis is missing.
After building the checked member index, call
[`IncompleteCallIndex::from_named_sources`] as the final store-consuming step.
Both retained views use the original named files; no source is named twice.

The full recovered-source workflow uses the same canonical files throughout:

```rust
use dotty::{
    ClassPreparation, NamedClassSources, ClassHeaderBindings, ClassHeaderPhase,
    MemberSignaturePhase, CheckedClassBodies, CheckedBodyError, ResolvedMemberIndex,
    IncompleteCallIndex, parse_source,
};
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
let mut store = SemanticStore::new();
let defs = Definitions::bootstrap(&mut store);
let mut packages = Packages::new();
let id = SourceId::from_index(0);
let text = "class A { def add(a: Int)(b: Int): Int = a + b; def good(): Int = 7; def editing(): Int = add(1)( }";
let parsed = parse_source(id, text, Default::default())?.bind(&mut store.names);
let ClassPreparation::Prepared { file, diagnostics } =
    parsed.prepare_classes_recovering_calls("A.scala", &mut store, &mut packages)
else { return Err("recovery rejected".into()) };
assert!(!diagnostics.is_empty()); // keep these original typed syntax findings
let class = file.classes()[0].symbol;
let good = file.classes()[0].methods().nth(1).unwrap();
let sources = NamedClassSources::new([&file], &store)?;
let mut arena = AstArena::new();
let mut headers = ClassHeaderBindings::default();
let mut phase = ClassHeaderPhase::prepare(&sources, &mut store, defs, &packages, &mut arena, &mut headers);
phase.complete_all();
let report = phase.finish();
assert!(report.failures.is_empty() && report.blockages.is_empty());
let selection = sources.member_signatures(report.ready, &store)?;
let mut phase = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
phase.complete_all(NoResolver);
let (signatures, work) = phase.finish_with_body_work();
assert!(signatures.failures.is_empty());
let (body, report) = work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
assert!(report.errors.is_empty()); // the unavailable body was skipped
let mut bodies = CheckedClassBodies::default();
bodies.record(body)?;
assert_eq!(bodies.complete(class).unwrap_err(), CheckedBodyError::Partial(class));
assert!(bodies.bindings(class).unwrap().get(id, good.tree).is_some());
let checked = ResolvedMemberIndex::build_with_headers(&sources, &bodies, &headers, &arena, &store);
assert!(checked.symbol_info_at(id, text.find("good").unwrap() as u32).is_some());
let pending = IncompleteCallIndex::from_named_sources(&sources, store, defs, packages);
let cursor = text.find("add(1)(").unwrap() as u32 + 7;
assert_eq!(pending.at(id, cursor).unwrap().candidates[0].active_clause, 1);
# Ok::<(), Box<dyn std::error::Error>>(())
```

A successful signature still does not make an unavailable body suitable for
planning. A real signature error retains precedence over the body-availability
skip reason. After an edit, rebuild all these session-bound objects; do not
reuse symbol/tree IDs against the new parse. If an editor also keeps unsupported
recovery files for the older disposable probe, `IncompleteCallIndex::build`
combines those files with admitted recovered providers without renaming the
providers. Its original disjoint-source-ID obligations still apply.

### Read a member type through its concrete receiver

[`ResolvedMemberIndex::symbol_info_at`] describes the original declaration.
[`ResolvedMemberIndex::member_type_at`] describes a committed use after the
receiver's class arguments have been substituted. Thus `Box[Int].keep` and
`Box[Boolean].keep` share a symbol and definition, but have different signatures.
The latter query returns [`ResolvedMemberType`] with owned names and structural
types. It reads the typer's retained evidence without repeating lookup,
substitution or inference. Missing evidence and rejected uses yield no view.

```rust
use dotty::{parse_source, NamedClassSources, ClassHeaderBindings, ClassHeaderPhase,
    MemberSignaturePhase, CheckedClassBodies, ResolvedMemberIndex, SourceSymbolSignature};
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};

let text = "class Box[T] { def keep(x: T): T = x }; class Use { def run(b: Box[Int]): Int = b.keep(7) }";
let source = SourceId::from_index(0);
let mut store = SemanticStore::new();
let defs = Definitions::bootstrap(&mut store);
let mut packages = Packages::new();
let parsed = parse_source(source, text, Default::default())?.bind(&mut store.names);
assert!(parsed.diagnostics.is_empty());
let file = parsed.name("Use.scala", &mut store, &mut packages)?.into_classes(&store)?;
let sources = NamedClassSources::new([&file], &store)?;
let mut arena = AstArena::new();
let mut headers = ClassHeaderBindings::default();
let mut phase = ClassHeaderPhase::prepare(
    &sources, &mut store, defs, &packages, &mut arena, &mut headers,
);
phase.complete_all();
let report = phase.finish();
assert!(report.failures.is_empty() && report.blockages.is_empty());
let selection = sources.member_signatures(report.ready.iter().copied(), &store)?;
let mut phase = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
phase.complete_all(NoResolver);
let (signatures, work) = phase.finish_with_body_work();
assert!(signatures.failures.is_empty() && signatures.blockages.is_empty());
let mut bodies = CheckedClassBodies::default();
for class in report.ready {
    let (body, report) = work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
    assert!(report.errors.is_empty());
    bodies.record(body)?;
}
let index = ResolvedMemberIndex::build_with_headers(&sources, &bodies, &headers, &arena, &store);
let position = text.find("keep(7)").unwrap() as u32;
let usage = index.member_type_at(source, position).ok_or("missing member use")?;
let SourceSymbolSignature::Method { clauses, result, .. } = &usage.info.signature else { unreachable!() };
assert_eq!(clauses[0].parameters[0].ty.as_named().unwrap().name.as_ref(), "Int");
assert_eq!(result.as_named().unwrap().name.as_ref(), "Int");
let (_, declaration) = index.symbol_info_at(source, position).unwrap();
let SourceSymbolSignature::Method { ty, result, .. } = &declaration.signature else { unreachable!() };
assert_eq!(usage.declaration, *ty);
assert!(matches!(result.kind, dotty::SourceTypeKind::TypeParameter { .. }));
assert_eq!(index.call_signature_at(source, position + 5).unwrap().result.as_named().unwrap().name.as_ref(), "Int");
# Ok::<(), Box<dyn std::error::Error>>(())
```

This applies to the bounded source field/method subset, including inherited
receiver arguments across files. The source naming session retains ordered
[`core::ClassTypeParameter`] records; source scopes and name spelling are not
used to reconstruct parameter order. Headers and member signatures must still
be completed through their normal phases. It does not extend constructor
inference, higher-kinded typing or generic JVM emission.

A method's own leading type parameters remain in `member_type_at`. For
`Box[Int].choose[Boolean]`, [`ResolvedMemberIndex::call_instantiation_at`]
additionally supplies the method substitution. Its `binder` is the exact
receiver-adapted `Poly` used by the typer and may differ from the original
declaration binder. [`ResolvedMemberIndex::call_signature_at`] combines both
substitutions for checked signature help. Definition and reference queries
continue to use the original declaration symbol. After an edit, build a new
revision; retained names and structural types are readable after arena release,
but numeric IDs must never be compared across sessions.

### Keep concrete receiver types while editing a call

The provisional method API also adapts generic source receivers, including
inherited source members. A receiver `Box[Int]` keeps `Int` in the candidate's
parameters and result after opening a value list or typing a complete operand
before a comma. Overload filtering uses those adapted types in source lookup
order. The receiver is authenticated by normal typing and member lookup;
clients do not substitute class parameters themselves.

```rust
use dotty::{IncompleteCallIndex, NamedClassSources, parse_source};
use dotty::core::{Definitions, Packages, SemanticStore, SourceId, TypeArgumentOrigin};

let mut store = SemanticStore::new();
let defs = Definitions::bootstrap(&mut store);
let providers = NamedClassSources::new([], &store)?;
let source = SourceId::from_index(0);
let expression = "b.choose[Boolean](7,true)(";
let text = format!("class Box[T] {{ def choose[U](x: T, y: U)(z: Int): T = x }}; class Use {{ def run(b: Box[Int]): Int = {expression}\n}}");
let parsed = parse_source(source, &text, Default::default())?.bind(&mut store.names);
assert!(!parsed.diagnostics.is_empty());
let pending = IncompleteCallIndex::build(
    &providers, [("Use.scala", parsed)], store, defs, Packages::new(),
);
let cursor = text.find(expression).unwrap() + expression.len();
let help = pending.at(source, cursor as u32).ok_or("missing candidate")?;
let candidate = &help.candidates[0];
assert_eq!((candidate.active_clause, candidate.active_parameter), (1, Some(0)));
assert_eq!(candidate.type_argument_origin, Some(TypeArgumentOrigin::Explicit));
assert_eq!(candidate.clauses[0].parameters[0].ty.as_named().unwrap().name.as_ref(), "Int");
assert_eq!(candidate.type_arguments[0].as_named().unwrap().name.as_ref(), "Boolean");
assert_eq!(candidate.result.as_named().unwrap().name.as_ref(), "Int");
assert_ne!(candidate.declaration_ty, candidate.receiver_ty);
assert_ne!(candidate.receiver_ty, candidate.ty);
# Ok::<(), Box<dyn std::error::Error>>(())
```

A completed prefix such as `choose(7,true)(` may infer the method argument
`U = Boolean` while preserving `T = Int` from the receiver. An unfinished first
clause cannot infer `U`. Explicit arguments still undergo the typer's ordinary
arity and substituted-bound checks; invalid or ambiguous completed prefixes
produce no candidate for a later list. Named later lists retain the ordinary
typer's existing unsupported boundary. Empty and contextual clauses retain their
order and binding mode. Completed nested calls keep their own retained signatures.

During disposable inspection the facade reads receiver projections from the
live type cache and method evidence from the source-to-typed index. Extracted
checked bodies provide the same projection evidence through their retained
index. Both paths authenticate the exact source reference and adapted binder;
capturing a signature does not rerun inference or rewrite the declaration.

Even a sole candidate remains provisional. It supplies neither a committed
hover/definition target nor a backend body for the unfinished enclosing method.
Keep the original parser diagnostics and successful sibling bodies. Closing the
call in a new revision switches to `call_signature_at`; concrete signature types
agree for the supported completed call. The original declaration remains
queryable with its class type parameters. Owned names and structural types can
outlive the disposable store, but IDs must not be compared between revisions.

## Retain concrete generic constructor signatures across files

Name all providers in one semantic session, complete headers and member
signatures, then retain the checked construction index. A generic use keeps
its original class/constructor/formal identities alongside its own concrete
substitution. Explicit arguments and inference from complete operands work
across source units, independently of their input order.

```rust
use dotty::{parse_source, ClassHeaderBindings, ClassHeaderPhase, MemberSignaturePhase,
    NamedClassSources, CheckedClassBodies, ResolvedMemberIndex, SourceTypeKind};
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore,
    SourceId, TypeArgumentOrigin};

let provider = SourceId::from_index(7);
let caller = SourceId::from_index(2);
let text = "class Use { def make(): Box[Int] = new Box[Int](7); def read(): Int = new Box(8).value }";
let index = {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let mut units = Vec::new();
    for (source, filename, input) in [(caller, "Use.scala", text),
        (provider, "Box.scala", "class Box[T](val value: T)")] {
        let parsed = parse_source(source, input, Default::default()).unwrap().bind(&mut store.names);
        assert!(parsed.diagnostics.is_empty());
        units.push(parsed.name(filename, &mut store, &mut packages).unwrap().into_classes(&store).unwrap());
    }
    let sources = NamedClassSources::new(&units, &store).unwrap();
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut headers = ClassHeaderPhase::prepare(&sources, &mut store, defs, &packages,
        &mut arena, &mut bindings);
    headers.complete_all();
    let headers = headers.finish();
    assert!(headers.failures.is_empty() && headers.blockages.is_empty());
    let selection = sources.member_signatures(headers.ready.iter().copied(), &store).unwrap();
    let mut signatures = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    signatures.complete_all(NoResolver);
    let (report, work) = signatures.finish_with_body_work();
    assert!(report.failures.is_empty() && report.blockages.is_empty());
    let mut bodies = CheckedClassBodies::default();
    for class in headers.ready {
        let (body, report) = work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
        assert!(report.errors.is_empty());
        bodies.record(body).unwrap();
    }
    ResolvedMemberIndex::build_with_headers(&sources, &bodies, &bindings, &arena, &store)
}; // All semantic and syntax arenas have been released.
let name = text.find("new Box").unwrap() as u32 + 4;
let view = index.construction_instantiation_at(caller, name).unwrap();
assert_eq!(view.origin, TypeArgumentOrigin::Explicit);
assert_eq!(view.type_arguments[0].as_named().unwrap().name.as_ref(), "Int");
let cursor = text.find("(7)").unwrap() as u32 + 1;
let help = index.construction_signature_at(caller, cursor).unwrap();
assert_eq!(help.parameters[0].ty.as_named().unwrap().name.as_ref(), "Int");
assert_eq!(help.declarations[0].target.source, provider);
assert!(matches!(help.instance.kind, SourceTypeKind::Applied { .. }));
```

The retained view supports public source primary constructors with one ordinary
list of required parameters, including public `val`/`var` declarations, and
positional value operands for generic allocations. `symbol_info_at` keeps original declaration
parameter types. Each construction query uses exact source-to-typed callee and
allocation bindings; missing or foreign evidence supplies no generic result.
Names and structural types are owned, while IDs and byte ranges still belong
only to the originating session and source revision.

For an unfinished `new Box[Int](`, use
[`IncompleteCallIndex::primary_constructor_at`]. Its concrete parameters,
instance, original binder, callable and explicit arguments come from the typer's
prefix inspection. Complete preceding operands constrain every parameter slot.
An open raw `new Box(` does not infer a type argument from the unfinished list.
No provisional construction becomes a checked definition/reference target.

Value, bound and written type-arity errors remain typed `TyperError` variants.
Their source ranges are resolved only against the original tree; message
wording and protocol encoding belong to the client. This contract does not add
generic JVM erasure, expected-type constructor inference, auxiliary-constructor
selection, defaults, multiple value lists or named generic operands to these
construction queries.


## Check generic field initializers

A generic field initializer can use the class's primary-constructor parameters.
The checked RHS preserves executable formal identities. An inferred field
signature instead uses the canonical class parameter so a later applied receiver
can specialize it. Both representations stay in the original semantic session.

```rust
use dotty::{parse_source, SourceType, SourceTypeKind};
use dotty::core::{Definitions, Packages, SemanticStore, SourceId, TermRefTarget, Type};
use dotty::typer::SourceTyper;

let source = SourceId::from_index(7);
let mut store = SemanticStore::new();
let defs = Definitions::bootstrap(&mut store);
let mut packages = Packages::new();
let file = parse_source(source,
    "class Box[T](x: T) { val value: T = x; val inferred = x }", Default::default())?
    .bind(&mut store.names).name("Box.scala", &mut store, &mut packages)?
    .into_classes(&store)?;
let class = &file.classes()[0];
let parameter = store.source_class_type_parameters(class.symbol).unwrap()[0].symbol;
let mut typer = SourceTyper::new(file.ast(), source, file.index(), &mut store, defs, &packages);
let mut fields = class.fields();
let value = fields.next().ok_or("expected value field")?.symbol;
let inferred_field = fields.next().ok_or("expected inferred field")?.symbol;
let rhs = typer.type_field_initializer(value)?;
let Type::TermRef { target: TermRefTarget::Symbol(formal), .. } =
    typer.store().types.get(typer.typed_ast().get(rhs).ty) else {
    return Err("expected the executable constructor formal".into());
};
assert_eq!(typer.store().symbols.owner(*formal), Some(class.constructor));
let inferred = typer.complete_symbol(inferred_field)?;
let signature = SourceType::capture(typer.store(), inferred)?;
assert!(matches!(signature.kind, SourceTypeKind::TypeParameter { symbol, .. }
    if symbol == parameter));
# Ok::<(), Box<dyn std::error::Error>>(())
```

The correspondence uses registered parameter order. Other class parameters and
shadowing method parameters retain their distinct identities. Unsupported
comparisons retain `TyperError::ExpectedExpressionConformanceUnsupported` and
its nested typed cause, with a separate diagnostic code and an authenticated
initializer span when available. [`ReportedTyperError`] can retain that ADT
and span after rollback; clients can match it or request its default rendering.
The existing [`ResolvedMemberIndex::member_type_at`] query exposes the concrete
field type at a committed receiver use. This typing contract does not establish
generic JVM emission support.

## Inspect written types without resolving them again

[`ResolvedMemberIndex::type_reference_at`] pairs each supported written type-name
token with a [`ResolvedTypeReference`]: canonical symbol, semantic owner, exact
UTF-8 range, optional source target, [`TypeReferenceRole`] and owned [`SourceType`].
For `Box[Box[Item]]`, both `Box` tokens and `Item` have separate occurrences. A
constructor token carries its entire applied type; its children carry their own
types. Builtins retain real symbols and types even when `target` is `None`.
Clients choose how to render these values and whether they can navigate to an
external definition. The library does not fabricate a source location.

This example uses only `dotty` and retains all fifteen written `Item` uses after
releasing the session. Headers, signatures and checked bodies supply the evidence;
the index neither resolves names nor repeats inference.

```rust
use dotty::{parse_source, ClassHeaderBindings, ClassHeaderPhase, MemberSignaturePhase,
    NamedClassSources, CheckedClassBodies, ResolvedMemberIndex, SourceTypeKind,
    TypeReferenceRole};
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};

let provider = SourceId::from_index(7);
let caller = SourceId::from_index(2);
let text = "package model\nclass Use(input: Item) { val field: model.Item = input; def id[U](x: U): U = x; def plain(i: Item): Item = i; def applied(b: Box[Item]): Box[Item] = b; def make(i: Item): Box[Item] = new Box[Item](i); def invoke(i: Item): Item = id[Item](i); def copy(i: Item): Item = { var saved: model.Item = i; saved } }";
let index = {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let mut units = Vec::new();
    for (source, filename, input) in [(caller, "Use.scala", text),
        (provider, "Model.scala", "package model\nclass Item; class Box[T](val value: T)")] {
        let parsed = parse_source(source, input, Default::default())?.bind(&mut store.names);
        assert!(parsed.diagnostics.is_empty());
        units.push(parsed.name(filename, &mut store, &mut packages)?.into_classes(&store)?);
    }
    let sources = NamedClassSources::new(&units, &store)?;
    let mut arena = AstArena::new();
    let mut bindings = ClassHeaderBindings::default();
    let mut headers = ClassHeaderPhase::prepare(&sources, &mut store, defs, &packages,
        &mut arena, &mut bindings);
    headers.complete_all();
    let headers = headers.finish();
    assert!(headers.failures.is_empty() && headers.blockages.is_empty());
    let selection = sources.member_signatures(headers.ready.iter().copied(), &store)?;
    let mut signatures = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
    signatures.complete_all(NoResolver);
    let (report, work) = signatures.finish_with_body_work();
    assert!(report.failures.is_empty() && report.blockages.is_empty());
    let mut bodies = CheckedClassBodies::default();
    for class in headers.ready {
        let (body, report) = work.check(class, &mut store, defs, &packages, &mut arena, NoResolver);
        assert!(report.errors.is_empty());
        bodies.record(body)?;
    }
    ResolvedMemberIndex::build(&sources, &bodies, &arena, &store)
};
let item_at = text.find("i: Item").unwrap() as u32 + 3;
let item = index.type_reference_at(caller, item_at).ok_or("missing Item")?;
assert_eq!(item.target.unwrap().source, provider);
assert_eq!(index.references_to(item.symbol).len(), 15);
let box_at = text.find("Box[Item]").unwrap() as u32;
assert!(matches!(index.type_reference_at(caller, box_at).unwrap().ty.kind,
    SourceTypeKind::Applied { .. }));
let explicit = text.find("id[Item]").unwrap() as u32 + 3;
assert!(matches!(index.type_reference_at(caller, explicit).unwrap().role,
    TypeReferenceRole::MethodTypeArgument { ordinal: 0, .. }));
let u_at = text.find("id[U]").unwrap() as u32 + 3;
let parameter = index.type_parameter_at(caller, u_at).ok_or("missing U")?;
assert_eq!(index.references_to(parameter.symbol).len(), 2);
let field = text.find("field: model.Item").unwrap() as u32;
let field_type = index.type_reference_at(caller, field + 13).unwrap();
assert!(index.type_reference_at(caller, field + 7).is_none()); // package qualifier
assert!(matches!(field_type.role, TypeReferenceRole::Field { field: id, .. }
    if id == index.symbol_at(caller, field).unwrap().symbol));
let saved = text.find("saved: model.Item").unwrap() as u32;
assert!(matches!(index.type_reference_at(caller, saved + 13).unwrap().role,
    TypeReferenceRole::Local { local, .. }
    if local == index.symbol_at(caller, saved).unwrap().symbol));
# Ok::<(), Box<dyn std::error::Error>>(())
```

[`ResolvedMemberIndex::type_parameter_at`] also accepts a type parameter's
declaration token and returns its completed bounds, original owner and declared
variance. Class and method parameters with the same spelling remain distinct.
Constructor-owned executable copies navigate to the canonical class parameter;
the contextual type still retains its original binder. Implicit default bounds
have no written references. Parser name metadata preserves backticks and excludes
variance markers and comments.

Written unions and intersections expose each named operand through the same
query, preserving the containing role and each operand's own type. Parentheses,
`|` and `&` have no symbol occurrence. The complete structural type remains in
`symbol_info_at`; the index does not create operator declarations or repeat
conformance checks.

```rust
use dotty::{parse_source, NamedClassSources, ResolvedMemberIndex,
    SourceSymbolSignature, SourceTypeKind};
use dotty::core::{AstArena, Definitions, Packages, SemanticStore, SourceId};
use dotty::typer::SourceTyper;

let source = SourceId::from_index(7);
let text = "class A; class B; class Use { def count(x: (A | B)): Int = 1 }";
let index = {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let file = parse_source(source, text, Default::default())?.bind(&mut store.names)
        .name("Use.scala", &mut store, &mut packages)?.into_classes(&store)?;
    let method = file.classes()[2].methods().next().ok_or("expected count")?;
    SourceTyper::new(file.ast(), source, file.index(), &mut store, defs, &packages)
        .complete_symbol(method.symbol)?;
    let sources = NamedClassSources::new([&file], &store)?;
    ResolvedMemberIndex::build(&sources, &Default::default(), &AstArena::new(), &store)
};
let a = text.find("(A | B)").unwrap() as u32 + 1;
let b = a + 4;
let left = index.type_reference_at(source, a).ok_or("expected A")?;
let right = index.type_reference_at(source, b).ok_or("expected B")?;
assert_eq!(left.role, right.role);
assert_eq!(left.ty.as_named().unwrap().name.as_ref(), "A");
assert_eq!(right.ty.as_named().unwrap().name.as_ref(), "B");
assert!(index.type_reference_at(source, a + 2).is_none()); // `|`
let (_, method) = index.symbol_info_at(source, text.find("count").unwrap() as u32)
    .ok_or("expected method info")?;
let SourceSymbolSignature::Method { clauses, .. } = &method.signature else {
    return Err("expected a method signature".into());
};
assert!(matches!(clauses[0].parameters[0].ty.kind, SourceTypeKind::Union { .. }));
# Ok::<(), Box<dyn std::error::Error>>(())
```

The supported occurrence subset includes unqualified and package-qualified
named/applied types, unions, intersections, parentheses, function components and
tuple elements in completed
method and single ordinary primary-constructor signatures, completed class-body
field annotations, committed ordinary method-local `val`/`var` annotations, explicit class/method
parameter bounds, and explicit arguments of authenticated checked method calls
and primary allocations. Each annotation is captured atomically with a 64-level,
256-node traversal budget and the existing owned-type projection limits. Qualifier
segments count against these budgets. For a package-qualified type, only the terminal
class/trait token is projected; package names and dots have no occurrence. Exact
parser metadata supplies the token, while the completed type supplies identity.
Aliased, non-package, higher-kinded or other unsupported syntax contributes no
partial prefix.
Inferred arguments have no source tokens. Deferred or failed calls, including the
`OverloadedTypeApplicationDeferred` boundary for standalone overloaded type
applications without a value call, do not produce checked argument references. This does not change
the typer's supported language subset.

`TypeReferenceRole::Field` carries the declaring class and canonical field;
`TypeReferenceRole::Local` carries the owning method and exact committed local.
Nested type tokens keep that containing role. Field annotations are available
independently of checking the initializer, while local annotations require a
successful method transaction and its original typed bindings. Both expose the
same structural types and canonical type-parameter identities as signatures,
including shadowed method parameters. Inferred placeholders have no tokens;
locals in field initializers, local methods and pattern binders are outside this
projection. Failed or unsupported annotations publish no partial occurrences.

[`ResolvedMemberIndex::symbol_at`] and [`ResolvedMemberIndex::references_to`] use
the same canonical identities. References exclude declarations, keep input file
order followed by byte order and contain each written token once, including a
generic allocation's class name. A failed body preserves its completed signature
references; a failed signature supplies none. Recovered unfinished calls retain
only authenticated signatures and independent successful bodies. Rebuild the
index after an edit; copied names and structure outlive arenas, but IDs and byte
ranges cannot be compared between sessions or source revisions.


## Explicit type arguments on unfinished overloads

`IncompleteCallIndex` uses `typer::SourceTyper::explicit_type_application_candidates`
to prepare every accessible source overload after the written type arguments.
The facade copies the exact receiver-adapted binder, substituted clauses, result
and explicit arguments into each provisional candidate. It performs no method
substitution itself and creates no checked `MethodInstantiation` for a candidate.
A completed value prefix filters candidates at the cursor; four-parameter
methods can remain tied through the second formal and separate at the third.
Earlier cursor positions keep all compatible alternatives. Invalid type arity,
bounds or completed operands remove candidates. A completed first clause can
continue into the existing later/plain/contextual clause inspection path.
Even one surviving candidate remains provisional until body checking commits.


The following self-contained example retains two explicit overload candidates
at the third argument. Both concrete signatures come from the typer, including
the method substitution; the client only reads the owned result.

```rust
use dotty::{parse_source, NamedClassSources, IncompleteCallIndex};
use dotty::core::{Definitions, Packages, SemanticStore, SourceId, TypeArgumentOrigin};
let mut store = SemanticStore::new();
let defs = Definitions::bootstrap(&mut store);
let providers = NamedClassSources::new([], &store)?;
let source = SourceId::from_index(0);
let expression = "o.choose[Int](7,1,";
let text = format!("class Ops {{ def choose[T](value: T, left: Int, flag: Boolean, last: Int): T = value; def choose[T](value: T, left: Int, flag: Int, last: Int): T = value }}; class Use {{ def run(o: Ops): Int = {expression}\n}}");
let parsed = parse_source(source, &text, Default::default())?.bind(&mut store.names);
assert!(!parsed.diagnostics.is_empty());
let index = IncompleteCallIndex::build(&providers, [("Use.scala", parsed)], store, defs, Packages::new());
let cursor = (text.find(expression).unwrap() + expression.len()) as u32;
let help = index.at(source, cursor).ok_or("missing overload candidates")?;
assert_eq!(help.candidates.len(), 2);
for candidate in help.candidates {
    assert_eq!(candidate.active_parameter, Some(2));
    assert_eq!(candidate.parameters.len(), 4);
    assert_eq!(candidate.type_argument_origin, Some(TypeArgumentOrigin::Explicit));
    assert_eq!(candidate.type_arguments[0].as_named().unwrap().name.as_ref(), "Int");
    assert_eq!(candidate.result.as_named().unwrap().name.as_ref(), "Int");
}
# Ok::<(), Box<dyn std::error::Error>>(())
```

On completion, the same source overload is available through
`ResolvedMemberIndex::call_instantiation_at`, `call_signature_at`, `symbol_at`
and `type_reference_at`. Explicit value calls share the ordinary applicability
and specificity ranking; the selected reference and its leading type application
retain exact source-to-typed bindings. Generic receiver arguments are adapted
before method arguments. Type arguments are resolved once per overload set and
shared among provisional candidates; value operands are typed once for checked
selection. When all candidates reject the explicit type arguments, the typer
reports their reasons before inspecting value operands.

`OverloadRejection::NotPolymorphic` and `TypeArgumentArityMismatch` distinguish
method-type failures from value-argument arity. Existing bound and argument
rejections, ambiguity and no-applicable errors keep their ADTs and source
candidate targets, including generic value-parameter name ranges. Deferred
standalone overloaded type applications now have an authenticated source span
when their original TypeApply is available. Missing or foreign source trees
retain the typed error without a fabricated position. Message wording belongs
to the consuming compiler/LSP.

The supported checked subset uses bare or stable selected method references,
a leading Poly binder and positional or named operands in the first strict required
ordinary clause. Standalone overloaded method
values still require separate eta-expansion support. No generic JVM emission is
implied by successful source typing. Rebuild snapshots after edits; all IDs and
byte ranges remain scoped to their original semantic revision.


Named generic method calls use each candidate's declared formal slots for both
explicit substitution and operand-driven inference. In the first strict required
ordinary clause, reordered labels preserve written evaluation order, while
`call_arguments_at` and `call_signature_at` expose declaration ordinals and exact
parameter identities. Labels and same-spelled operand variables are distinct
occurrences. A failed call publishes no committed call view; successful sibling
methods stay available. Unsupported overload inference keeps its original typed
candidate and uses the whole call as its diagnostic location when the original
source tree is available.

With explicit method types, unfinished named calls filter provisional candidates
by the entered labels and completed operands. Closing a valid call exposes the
same selected declaration through the checked views, also when the final call
infers its types. An unfinished first generic clause still does not infer type
arguments. This contract does not add named generic constructors, later named
clauses, defaults, by-name adaptation or generic JVM lowering.

## Written function and tuple components

`ResolvedMemberIndex::type_reference_at` also traverses already-completed
ordinary/contextual function and tuple annotations. Each written component keeps
its exact token, canonical symbol, own type and the role of its containing
annotation. This includes nested applications, union/intersection operands,
parentheses, named function parameters and explicit checked call/allocation
arguments. Function arities 0–22 and tuple arities 2–22 follow the typer's
existing subset. Named function parameters introduce no navigation declaration
in this view; their written type components remain observable.

The complete retained type is an ordinary `SourceTypeKind::Applied` with its
canonical `FunctionN`, `ContextFunctionN` or `TupleN` constructor and ordered
arguments. Clients can format this data for their interface. Arrows, commas,
parentheses and implicit constructors have no written symbol occurrence.

This self-contained example supplies small source declarations for the nominal
Scala class identities as test inputs. A compiler integration loads the actual
Scala library through its configured resolver. These declarations demonstrate
the query contract; they do not supply standard-library implementations.

```rust
use dotty::{parse_source, NamedClassSources, ResolvedMemberIndex,
    SourceSymbolSignature, SourceTypeKind};
use dotty::core::{AstArena, Definitions, Packages, SemanticStore, SourceId};
use dotty::typer::SourceTyper;

let source = SourceId::from_index(2);
let text = "package model\nclass Use { def accept(f: A => B, pair: (A, B)): Int = 1 }";
let index = {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let mut files = Vec::new();
    for (id, name, input) in [
        (9, "Shapes.scala", "package scala\nclass Function1[A, R]; class Tuple2[A, B]"),
        (7, "Model.scala", "package model\nclass A; class B"),
        (2, "Use.scala", text),
    ] {
        files.push(parse_source(SourceId::from_index(id), input, Default::default())?
            .bind(&mut store.names).name(name, &mut store, &mut packages)?
            .into_classes(&store)?);
    }
    let file = &files[2];
    let method = file.classes()[0].methods().next().ok_or("expected accept")?;
    SourceTyper::new(file.ast(), source, file.index(), &mut store, defs, &packages)
        .complete_symbol(method.symbol)?;
    let sources = NamedClassSources::new(&files, &store)?;
    ResolvedMemberIndex::build(&sources, &Default::default(), &AstArena::new(), &store)
};
let a = text.find("A => B").unwrap() as u32;
let b = a + 5;
let left = index.type_reference_at(source, a).ok_or("expected A")?;
let right = index.type_reference_at(source, b).ok_or("expected B")?;
assert_eq!(left.role, right.role);
assert_eq!(left.target.unwrap().source, SourceId::from_index(7));
assert_eq!(right.ty.as_named().unwrap().name.as_ref(), "B");
assert!(index.type_reference_at(source, a + 2).is_none()); // `=>`
let (_, method) = index.symbol_info_at(source, text.find("accept").unwrap() as u32)
    .ok_or("expected method info")?;
let SourceSymbolSignature::Method { clauses, .. } = &method.signature else {
    return Err("expected a method".into());
};
for (parameter, expected) in clauses[0].parameters.iter().zip(["Function1", "Tuple2"]) {
    let SourceTypeKind::Applied { constructor, arguments } = &parameter.ty.kind else {
        return Err("expected an application".into());
    };
    assert_eq!(constructor.as_named().unwrap().name.as_ref(), expected);
    assert_eq!(arguments.len(), 2);
}
# Ok::<(), Box<dyn std::error::Error>>(())
```

Projection borrows completed semantic types read-only and validates the selected
Scala constructor, argument order, original child positions and shared traversal
budgets. An inconsistent shape supplies no partial annotation. Erased, impure,
annotated and other unsupported function modifiers remain outside this occurrence
view. The same source-session and revision obligations as other index queries
apply after arena release.

Checked function/tuple type arguments and ordinary local annotations retain one
original source/typed root. Their reification requires the exact entry already
produced by the typer's `SourceTypeIndex`; it performs no additional lookup.
Failed enclosing members contribute no local or call-argument occurrences while
completed signatures remain queryable. Contextual-value evaluation retains the
existing contextual argument search, including `MissingContextualArgument` when
no required value is available. These navigation queries do not extend that
search, function/tuple conformance, or JVM emission.


## Retain parameter modes without implementing adaptation in clients

Completed method declarations expose `=> T` as `SourceTypeKind::ByName { result }`.
A `T*` method formal exposes the element type and `varargs == true`, following
its canonical `MethodParam`; the parameter symbol instead retains the exact
`SourceTypeKind::Repeated { element }` marker. These are different semantic
identities. For generic methods, use the method formal's original `Poly` binder
and `ParamRef` ordinal; do not reconstruct it from the symbol marker or a name.

Written components inside these two method parameter annotations use
`type_reference_at` with the containing `MethodParameter` role. Nested applied,
qualified, union/intersection and type-parameter components retain their existing
projection rules. The `=>` and `*` tokens have no symbol occurrence. The wrapper
counts against the shared traversal budget, and inconsistent parameter markers
and method flags produce no partial annotation.

This example retains both forms after dropping the semantic session. It needs
only the library and performs no JVM emission or external resource loading:

```rust
use dotty::{parse_source, NamedClassSources, ResolvedMemberIndex,
    SourceSymbolSignature, SourceTypeKind};
use dotty::core::{AstArena, Definitions, Packages, SemanticStore, SourceId};
use dotty::typer::SourceTyper;

let source = SourceId::from_index(7);
let text = "class Item; class Ops { def force(value: => Item): Item = value; def many(values: Item*): Int = 1 }";
let index = {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let file = parse_source(source, text, Default::default())?.bind(&mut store.names)
        .name("Modes.scala", &mut store, &mut packages)?.into_classes(&store)?;
    for method in file.classes()[1].methods() {
        SourceTyper::new(file.ast(), source, file.index(), &mut store, defs, &packages)
            .complete_symbol(method.symbol)?;
    }
    let files = [file];
    let sources = NamedClassSources::new(&files, &store)?;
    ResolvedMemberIndex::build(&sources, &Default::default(), &AstArena::new(), &store)
};
let force = index.symbol_info_at(source, text.find("force(").unwrap() as u32)
    .ok_or("expected force")?.1;
let SourceSymbolSignature::Method { clauses, .. } = &force.signature else {
    return Err("expected a method".into());
};
assert!(!clauses[0].parameters[0].varargs);
let SourceTypeKind::ByName { result } = &clauses[0].parameters[0].ty.kind else {
    return Err("expected a by-name formal".into());
};
assert_eq!(result.as_named().unwrap().name.as_ref(), "Item");
let many = index.symbol_info_at(source, text.find("many(").unwrap() as u32)
    .ok_or("expected many")?.1;
let SourceSymbolSignature::Method { clauses, .. } = &many.signature else {
    return Err("expected a method".into());
};
assert!(clauses[0].parameters[0].varargs);
assert_eq!(clauses[0].parameters[0].ty.as_named().unwrap().name.as_ref(), "Item");
let parameter = index.symbol_info_at(source, text.find("values:").unwrap() as u32)
    .ok_or("expected parameter")?.1;
let SourceSymbolSignature::Value(marker) = &parameter.signature else {
    return Err("expected a parameter type".into());
};
let SourceTypeKind::Repeated { element } = &marker.kind else {
    return Err("expected the original repeated marker".into());
};
assert_eq!(**element, clauses[0].parameters[0].ty);
let written = text.find("Item*").unwrap() as u32;
assert_eq!(index.type_reference_at(source, written).ok_or("expected Item")?
    .ty.as_named().unwrap().name.as_ref(), "Item");
assert!(index.type_reference_at(source, written + 4).is_none());
# Ok::<(), Box<dyn std::error::Error>>(())
```

Already-checked positional non-polymorphic by-name calls retain signature help
and exact written argument bindings, including multiple value lists. For
unfinished calls, the supported unique method uses completed operands against
the by-name result type while presenting the wrapper. Named by-name calls,
first-clause generic by-name inference and overload buckets containing
unsupported modes retain their existing limitations. A generic later-clause
query needs an actual checked substitution from an earlier clause. Repeated
applications are not advertised by unfinished help merely because their
completed declaration is now queryable.

Repeated calls, repeated-parameter reads and unsupported polymorphic application
shapes retain their original typed `TyperError` values. Their shared diagnostic
codes are `typer.varargs_application_parameter_deferred`,
`typer.varargs_parameter_reference_deferred` and
`typer.unsupported_polymorphic_application_shape`. Given the matching original
source tree, the location is the whole call or the parameter read; without that
tree, no range is invented. Optional default rendering is available, and clients
can choose their own wording from the ADT. Failed bodies contribute no checked
call occurrences, while independent members and completed declarations remain
queryable. Rebuild indexes after edits; IDs still belong only to their original
session. This API increment adds no thunk, sequence, overload inference or JVM
lowering implementation.

## Retain exact literal singleton types

`SourceTypeKind::Literal` contains a typed `SourceLiteral` payload for Boolean,
Char, Int, Long, Float, Double and UTF-8-representable String singleton types.
The original `TypeId` stays on `SourceType`; its owned value remains readable
after the type arena and name table are released. `Char` retains one UTF-16 code
unit, floating values retain their IEEE-754 bits, and strings retain decoded
text rather than quotes or escape spelling. Equality of these snapshots is
bitwise for floating values; it does not implement Scala type conformance.
Clients choose their own labels and escape rules.

This signature-only example does not need a JDK or source bodies to be checked:

```rust
use dotty::{parse_source, NamedClassSources, ResolvedMemberIndex,
    SourceLiteral, SourceSymbolSignature, SourceTypeKind};
use dotty::core::{AstArena, Definitions, Packages, SemanticStore, SourceId};
use dotty::typer::SourceTyper;
let source = SourceId::from_index(7);
let text = r#"class Ops { def take(a: 1, b: true, c: 1L, d: 'a'): Int = 1; def label(value: "Café\n😀"): Int = 1 }"#;
let index = {
    let mut store = SemanticStore::new();
    let defs = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let file = parse_source(source, text, Default::default())?.bind(&mut store.names)
        .name("Literals.scala", &mut store, &mut packages)?.into_classes(&store)?;
    for method in file.classes()[0].methods() {
        SourceTyper::new(file.ast(), source, file.index(), &mut store, defs, &packages)
            .complete_symbol(method.symbol)?;
    }
    let files = [file];
    let sources = NamedClassSources::new(&files, &store)?;
    ResolvedMemberIndex::build(&sources, &Default::default(), &AstArena::new(), &store)
};
let method = |name| index.symbol_info_at(source, text.find(name).unwrap() as u32)
    .map(|(_, info)| info);
let SourceSymbolSignature::Method { clauses, .. } = &method("take(")
    .ok_or("expected take")?.signature else { return Err("expected a method".into()); };
assert_eq!(clauses[0].parameters[0].ty.kind, SourceTypeKind::Literal(SourceLiteral::Int(1)));
assert_eq!(clauses[0].parameters[1].ty.kind, SourceTypeKind::Literal(SourceLiteral::Boolean(true)));
assert_eq!(clauses[0].parameters[2].ty.kind, SourceTypeKind::Literal(SourceLiteral::Long(1)));
assert_eq!(clauses[0].parameters[3].ty.kind, SourceTypeKind::Literal(SourceLiteral::Char(0x61)));
let SourceSymbolSignature::Method { clauses, .. } = &method("label(")
    .ok_or("expected label")?.signature else { return Err("expected a method".into()); };
assert_eq!(clauses[0].parameters[0].ty.kind,
    SourceTypeKind::Literal(SourceLiteral::String("Café\n😀".into())));
# Ok::<(), Box<dyn std::error::Error>>(())
```

Completed fields, locals, method signatures and checked call/constructor
instantiations use the same literal views, including nested applications and
unions. The existing per-view depth/node limits and read-only capture contract
still apply. Unsupported semantic constants (Unit, Null, Byte, Short, Class and
UTF-16-only String), or an unavailable interned string, return a typed
`SourceTypeError`. Source `Unit` and `Null` annotations remain ordinary named
types. Stable path singletons such as `x.type` retain their existing unsupported
owned-projection boundary.

Written annotations such as `Box[1]` retain the canonical `Box` occurrence with
its full applied type. A literal component authenticates its exact decoded
payload and counts against the shared syntax traversal budget. It contributes
no symbol, definition or reference occurrence of its own. Named siblings in
functions, tuples, unions, bounds, value annotations and checked explicit type
arguments keep their existing identities and containing roles. A mismatch
suppresses the complete annotation rather than publishing partial references.

For unfinished calls, the typer's
[`typer::SourceTyper::expression_type_for_expected`] selects between an
expression's exact constant and its normal widened type. It performs no
conformance check; a caller can pass its result to `SourceTyper::conforms`.
The facade uses this operation when checking completed operands against each
candidate, including explicit generic types, later clauses, by-name result
types and supported primary constructors. It can therefore distinguish
four-slot overloads that differ at the third literal without reconstructing
adaptation in the client. An unfinished generic list still drives no inference.
Shared negative union searches are reused at the same depth; deeper reuse
retains the original normalization limit and typed failure. Failed adaptation
restores symbol completion, semantic allocations, resolver state and type caches.

Literal query data does not broaden value typing or runtime support. In
particular, typing String values still needs the canonical `java.lang.String`
identity through the existing resolution path. Mismatches retain their original
typed error, code and validated source range. Optional default argument descriptions
retain the generic `<literal type>` label. The retained mismatch evidence below
lets a client present the observed values without rereading discarded allocations. Independent
members and completed declarations remain queryable after a body error. Rebuild
indexes after edits and keep IDs within their originating semantic session.

## Retaining types from failed comparisons

[`ReportedTyperError::mismatched_types`] and
[`typer::TyperError::mismatched_types`] return a borrowed [`TypeMismatchTypes`]
for `ApplicationArgumentTypeMismatch`, `ExpectedExpressionTypeMismatch`,
`IfConditionTypeMismatch`, `WhileConditionTypeMismatch`,
`ReturnExpressionTypeMismatch` and `LocalValueTypeMismatch`.
The typer captures the original actual and expected types before rollback.
Each side independently contains an owned [`SourceType`] or a typed
[`SourceTypeError`]; the latter describes the quality of that evidence, not
a replacement cause of the typing failure. Names, literal values and supported
nested shapes remain readable after the original error and store are released.
The IDs inside them still belong to that original session and can be invalid
or refer to reused slots after rollback. Preserve data before discarding state;
do not reconstruct the evidence using an error's old IDs.

For `OverloadApplicationNoApplicable`, inspect each candidate's
[`typer::OverloadRejection::mismatched_types`] instead. The whole error returns
`None` because it has no unique comparison. Candidate identity and written/formal
argument indices stay in their existing ADTs. Other rejection variants,
assignment-target failures and branch joins return `None`. An indecisive relation
returns `None` from `mismatched_types()`; the broader `compared_types()` below
retains its evidence. A supported mismatch can return `Some` even when one side's
projection fails. Each side keeps the existing 64-level/256-node projection
limits; no partial type view is published.

The owning definitions of `SourceType`, `SourceTypeKind`, `SourceTypeError`,
`SourceTypeParameter`, `SourceNamedType` and `SourceLiteral` live in `dotty-core`.
Their existing `dotty::…` paths re-export the same types. `TypeMismatchTypes`
lives in the typer and is also re-exported by the facade. When manually building
a supported mismatch ADT, including the four specialized variants, supply its
`types` field with
`Box::new(TypeMismatchTypes::capture(&store, actual, expected))` before any
rollback. The API does no symbol resolution, normalization or conformance check.

This self-contained example retains the exact failure even after the typing
transaction and its arenas have ended:

```rust
use dotty::{parse_source, SourceLiteral, SourceTypeKind};
use dotty::core::{Definitions, Packages, SemanticStore, SourceId};
use dotty::typer::SourceTyper;

let retained = {
    let mut store = SemanticStore::new();
    let definitions = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let source = SourceId::from_index(4);
    let file = parse_source(source, "class A { def bad(): 1 = return 2 }", Default::default())?
        .bind(&mut store.names).name("A.scala", &mut store, &mut packages)?
        .into_classes(&store)?;
    let method = file.classes()[0].methods().next().ok_or("missing method")?;
    let mut typer = SourceTyper::new(file.ast(), source, file.index(),
        &mut store, definitions, &packages);
    let error = typer.type_method_definition(method.tree).expect_err("2 does not conform to 1");
    assert!(matches!(&error, dotty::typer::TyperError::ReturnExpressionTypeMismatch { .. }));
    assert_eq!(error.diagnostic_code(), Some("typer.return_expression_type_mismatch"));
    error.mismatched_types().ok_or("missing comparison")?.clone()
};
assert_eq!(retained.actual?.kind, SourceTypeKind::Literal(SourceLiteral::Int(2)));
assert_eq!(retained.expected?.kind, SourceTypeKind::Literal(SourceLiteral::Int(1)));
# Ok::<(), Box<dyn std::error::Error>>(())
```

Formatting remains client policy. The LSP fixture uses these typed values for
`Expected 1, found 2`, `Expected Box[1], found Box[2]` and individual overload
reasons, with existing optional descriptions as a fallback. Library default
messages, error categories, codes and source-location validation stay available.

Conditions, explicit returns and local initializers also expose stable codes:

| Error | Code | Validated source site |
| --- | --- | --- |
| `IfConditionTypeMismatch` | `typer.if_condition_type_mismatch` | Condition |
| `WhileConditionTypeMismatch` | `typer.while_condition_type_mismatch` | Condition |
| `ReturnExpressionTypeMismatch` | `typer.return_expression_type_mismatch` | Value, or the bare `return` tree |
| `LocalValueTypeMismatch` | `typer.local_value_type_mismatch` | Initializer of the local `val` or `var` |

These errors preserve the comparison from before rollback. A bare return compares
canonical `Unit` with the declared result; an initializer retains its adapted
type and annotation. Assignment RHS failures continue to use
`ExpectedExpressionTypeMismatch`. The getters and codes need no AST. A valid
location still requires the original positioned tree from the same source;
an absent or wrong-source tree removes the location without removing the ADT,
owned evidence or code. Keep the original text revision for interpreting ranges.
The LSP fixture chooses `Expected Boolean, found Int`, `Expected Int, found Unit`
and local applied-type messages from these views, including after failed bodies
and provider/consumer edits. No source-language or conformance rule is added.

## Retaining types when conformance cannot be decided

[`TypeComparisonTypes`] is an outcome-neutral alias for [`TypeMismatchTypes`],
not an additional representation. [`ReportedTyperError::compared_types`] and
[`typer::TyperError::compared_types`] borrow the same evidence for the proven
mismatches above and for the six indecisive variants below. Match the original
ADT and inspect its [`typer::TypeRelationError`] cause to distinguish these
outcomes. A successfully copied view does not prove a mismatch or conformance;
a per-side [`SourceTypeError`] describes only the quality of that projection.
`mismatched_types()` keeps its narrower meaning and returns `None` for every
indecisive relation. [`typer::OverloadRejection::compared_types`] borrows its
existing `ArgumentNonConformance` pair; a whole overload failure has no unique
comparison. No pair is manufactured for other rejection reasons.

| Indecisive error | Code | Validated source site |
| --- | --- | --- |
| `ApplicationArgumentConformanceUnsupported` | `typer.application_argument_conformance_unsupported` | Recorded written argument value |
| `ExpectedExpressionConformanceUnsupported` | `typer.expected_expression_conformance_unsupported` | Expected expression |
| `IfConditionConformanceUnsupported` | `typer.if_condition_conformance_unsupported` | Condition |
| `WhileConditionConformanceUnsupported` | `typer.while_condition_conformance_unsupported` | Condition |
| `ReturnExpressionConformanceUnsupported` | `typer.return_expression_conformance_unsupported` | Value, or the bare `return` tree |
| `LocalValueConformanceUnsupported` | `typer.local_value_conformance_unsupported` | Local `val` or `var` initializer |

These errors own evidence captured before rollback with the same independent
64-level/256-node limits per side. Conditions and explicit returns move an
already captured pair; bare returns compare `Unit` to the declared result;
initializers retain the adapted type and annotation. No getter rereads arenas,
allocates, formats, retries or performs a conformance check. Names and structural
data remain readable after slot reuse or store release. Original symbols and
binders still refer only to their originating session, even when a discarded
slot now contains an unrelated value.

All six variants require a `types` field when constructed manually. Use
`Box::new(TypeComparisonTypes::capture(&store, actual, expected))` before any
rollback. The argument variant also requires `argument_tree`, identifying the
exact original value tree (without a named-argument wrapper). Its index is the
written index in the current argument list, including reordered named operands.
The facade checks this link against the original call before publishing a span.
For an extension receiver, `argument_tree` is `None` and the existing ordinal
zero does not identify a written argument: no location is guessed from it.

Codes and comparisons remain available without a source tree. With a missing,
unpositioned, inconsistent or wrong-source AST, reports retain the failure but
omit its range. Callers must preserve the original same-session AST and source
revision; same-slot IDs from a foreign arena cannot be authenticated. These
indecisive errors do not acquire a call identity or become proven call failures.

This example keeps both the typed relation cause and a readable comparison
without treating the unavailable check as a proven mismatch:

```rust
use dotty::{parse_source, SourceTypeKind, TypeComparisonTypes};
use dotty::core::{Definitions, Packages, SemanticStore, SourceId};
use dotty::typer::{SourceTyper, TyperError};

let retained: TypeComparisonTypes = {
    let mut store = SemanticStore::new();
    let definitions = Definitions::bootstrap(&mut store);
    let mut packages = Packages::new();
    let source = SourceId::from_index(4);
    let file = parse_source(source, "class A { def bad[T](value: T): Int = value }", Default::default())?
        .bind(&mut store.names).name("A.scala", &mut store, &mut packages)?
        .into_classes(&store)?;
    let method = file.classes()[0].methods().next().ok_or("missing method")?;
    let mut typer = SourceTyper::new(file.ast(), source, file.index(),
        &mut store, definitions, &packages);
    let error = typer.type_method_definition(method.tree).expect_err("relation is unsupported");
    assert!(matches!(&error, TyperError::ExpectedExpressionConformanceUnsupported { .. }));
    assert_eq!(error.diagnostic_code(), Some("typer.expected_expression_conformance_unsupported"));
    assert!(error.mismatched_types().is_none());
    error.compared_types().ok_or("missing comparison")?.clone()
};
assert!(matches!(retained.actual?.kind, SourceTypeKind::TypeParameter { name, .. } if &*name == "T"));
assert!(matches!(retained.expected?.kind, SourceTypeKind::Named(named) if &*named.name == "Int"));
# Ok::<(), Box<dyn std::error::Error>>(())
```

The LSP fixture chooses `Cannot check whether T conforms to Int` from these
ADTs, while a later proven mismatch uses `Expected Int, found Boolean`.
Formatting and projection-failure fallbacks remain client policy. Consumer and
provider edits refresh the error category and range, and a repaired source
clears the marker without losing independent successfully typed members.

## Cooperatively cancel an obsolete analysis

Share one [`CancellationToken`] through `Arc` for one analysis and call `cancel()`
when its inputs become obsolete. [`AnalysisControl`] accepts a nonblocking
custom policy too. Cancellation is monotonic; create a fresh control for retry.
The caller owns document revisions, scheduling and publication of results.

[`ClassHeaderPhase::begin`] separates phase creation from cancellable constructor
preparation. [`ClassHeaderPhase::prepare_constructors_controlled`] and the two
phases' `complete_all_controlled` methods return [`AnalysisCancelled`] while
retaining the phase. Individual `attempt_controlled` methods distinguish
[`AnalysisError::Cancelled`] from a borrowed original failure. A cancelled attempt
restores its transaction without entering a failure cache or marking a provider
failed. Existing waits and earlier commits remain valid. Repeating with a fresh
control revisits unready roots and released waiters in input order.

```rust
use std::sync::Arc;
use dotty::{parse_source_controlled, AnalysisCancelled, CancellationToken, CheckedClassBodies,
    ClassHeaderBindings, ClassHeaderPhase, MemberSignaturePhase, NamedClassSources};
use dotty::core::{AstArena, Definitions, NoResolver, Packages, SemanticStore, SourceId};
let mut store = SemanticStore::new();
let defs = Definitions::bootstrap(&mut store);
let mut packages = Packages::new();
let token = Arc::new(CancellationToken::new());
let file = parse_source_controlled(SourceId::from_index(1),
    "class C { def value(): Int = 40 }", Default::default(), token.clone())?
    .bind_controlled(&mut store.names, token.as_ref())?
    .name_controlled("C.scala", &mut store, &mut packages, token.as_ref())?
    .into_classes(&store)?;
let sources = NamedClassSources::new_controlled([&file], &store, token.as_ref())?;
let mut arena = AstArena::new();
let mut bindings = ClassHeaderBindings::default();
let mut headers = ClassHeaderPhase::begin(&sources, &mut store, defs,
    &packages, &mut arena, &mut bindings);
headers.prepare_constructors_controlled(NoResolver, token.clone())?;
headers.complete_all_controlled(token.clone())?;
let selection = sources.member_signatures(headers.finish().ready, &store)?;
let mut signatures = MemberSignaturePhase::new(&selection, &mut store, defs, &packages);
token.cancel();
assert_eq!(signatures.complete_all_controlled(NoResolver, token), Err(AnalysisCancelled));
let retry = Arc::new(CancellationToken::new());
signatures.complete_all_controlled(NoResolver, retry.clone())?;
let (report, work) = signatures.finish_with_body_work();
assert!(report.failures.is_empty());
let check = work.check_controlled(file.classes()[0].symbol, &mut store,
    defs, &packages, &mut arena, NoResolver, retry.clone())?;
let (body, report) = check.into_parts();
assert!(report.errors.is_empty());
let mut bodies = CheckedClassBodies::default();
bodies.record(body)?;
assert!(bodies.complete(file.classes()[0].symbol).is_ok());
let previous = dotty::ResolvedMemberIndex::build_with_headers_controlled(
    &sources, &bodies, &bindings, &arena, &store, retry.as_ref())?;
let stopped = CancellationToken::new();
stopped.cancel();
assert!(matches!(dotty::ResolvedMemberIndex::build_with_headers_controlled(
    &sources, &bodies, &bindings, &arena, &store, &stopped), Err(AnalysisCancelled)));
// Provisional capture consumes the disposable semantic session. Checked views
// remain owned and readable after its stores have been released.
let unfinished = dotty::IncompleteCallIndex::from_named_sources_controlled(
    &sources, store, defs, packages, retry)?;
let at = "class C { def value(): Int = 40 }".find("value").unwrap() as u32;
assert_eq!(&*previous.symbol_info_at(SourceId::from_index(1), at).unwrap().1.name,
    "value");
assert!(unfinished.at(SourceId::from_index(1), at).is_none());
# Ok::<(), Box<dyn std::error::Error>>(())
```

[`ClassBodyWork::check_controlled`] returns [`InterruptedClassBody`] on
interruption. Its boxed `partial` retains earlier committed members, warnings
and ordinary errors, while the interrupted member rolls back. Its mappings
refer to the supplied arena, which is returned on every outcome. This partial
result cannot supply a complete body for backend planning. A new class check
starts a new body pass and may allocate new local/typed identities; keep one
selected result per class rather than mixing mappings from two passes.

Lower-level clients can wrap a [`typer::SourceTyper`] with `controlled`.
Operations return `AnalysisError::Cancelled` or `AnalysisError::Failed` with the
original typer ADT. They restore store/resolver state, diagnostics, local state
and typed bindings for an interrupted transaction. Read committed state through
`state()`, or use `into_uncontrolled()` to install a fresh control for retry.
All IDs keep their original session/arena obligations.

Checkpoints cover recursive signature work, type syntax, expression traversal
and transaction entry/commit. Controlled signature publication snapshots its
binding destination and restores it even when cancellation is observed after
merging; the ordinary API keeps its existing publication path. Checks cannot
preempt a blocking resolver or caller callback and provide no wall-clock
deadline or stable poll count.

[`ResolvedMemberIndex::build_controlled`] and
[`ResolvedMemberIndex::build_with_headers_controlled`] borrow the canonical
inputs read-only and discard an interrupted index, preserving older owned
views. Their control is borrowed for synchronous projection.
[`IncompleteCallIndex::build_controlled`] and
[`IncompleteCallIndex::from_named_sources_controlled`] consume the disposable
store/packages and share an `Arc` control with temporary typing drivers.
Interruption returns no partial index; retry uses a fresh semantic session.
Both paths keep the ordinary builders' result ordering and supported subsets.
Their controlled navigation preparation checks between classes/members on a cold
cache. Complete per-file caches may remain after the outer index is interrupted;
unfinished navigation and cancellation are never cached.

The controlled typer's inspection methods inherit control in lexical prefixes,
parent constructor contexts and callback typing. They report interruption even
if a callback handles a nested typing error. Each internal operation retains
its transaction behavior; a successful earlier prefix or callback operation can
leave allocations in the disposable session. Whole inspection is not atomic.
Only copy owned data out of its temporary contexts/trees, and discard that
revision after interruption. The LSP fixture uses controlled checked/provisional
index construction and publishes only completed current revisions.
[`parse_source_controlled`] now carries the same control through raw lexical
runs, contextual scanner construction and detached parsing. Recoverable lexer/
parser issues retain their ADTs on successful completion. Interrupted parses
return `AnalysisError::Cancelled` and no partial tree, issues or local names.
Session names change only when the caller binds a completed detached result.
[`DetachedSource::bind_controlled`] checks while interning names and remapping
syntax and typed reports. Interruption drops that parse; names already interned
remain valid. Reparse to retry with a fresh control in the same session.
[`ParsedSource::name_controlled`] restores its naming transaction on interruption,
including packages, scopes, declaration metadata and companion links, preserving
earlier units. Ordinary typed errors stay in `AnalysisError::Failed`.
[`ParsedSource::prepare_classes_controlled`] and
[`ParsedSource::prepare_classes_recovering_calls_controlled`] use the same naming
transaction and return original typed preparation findings on normal rejection.
Successful naming commits before projection; subsequent read-only projection
and recovery-record construction complete without another check or rollback.
Guard publication against obsolete revisions even after successful preparation.
Individual line-index/allocation, lookahead/feedback, sorting, node remapping,
package-entry and synthesis helpers, the consuming preparation methods' post-commit
projection and backend emission still complete between checks. For controlled
projection after naming, use [`NamedSource::project_classes_controlled`] or
[`ClassPreparation::from_named_controlled`] as a separate step. No latency bound, incremental invalidation or
cross-session identity is implied by cancellation support.

## Cancel indexing without naming the sources again

[`SourceDeclarationIndex::from_classes_controlled`] and
[`NamedClassSources::new_controlled`] build read-only views of already named
classes. Interruption drops the new index; the borrowed files, store and previous
views remain available. Retry with those exact inputs and a fresh control, without
parsing, binding or naming again. No partially built collection escapes.
Validation errors remain `AnalysisError::Failed` with the original
[`SourceDeclarationIndexError`] or [`NamedClassSourcesError`], including duplicate
empty files. File order and validation precedence match the ordinary builders.
The final check precedes returning either a complete collection or a rejection.
Iterator callbacks and individual allocation/lookup helpers finish between
checks; their external side effects cannot be undone. Navigation stays lazy.
All inputs and IDs still require the same session and unmodified source revision;
cancellation neither invalidates old indexes nor makes them current after edits.

```rust
use dotty::{parse_source, AnalysisError, CancellationToken, NamedClassSources,
    NamedClassSourcesError, SourceDeclarationIndex};
use dotty::core::{Definitions, Packages, SemanticStore, SourceId};
let mut store = SemanticStore::new();
let _defs = Definitions::bootstrap(&mut store);
let mut packages = Packages::new();
let file = parse_source(SourceId::from_index(7),
    "class A(val seed: Int); class B(val seed: Int)", Default::default())?
    .bind(&mut store.names).name("Both.scala", &mut store, &mut packages)?
    .into_classes(&store)?;
let previous = NamedClassSources::new([&file], &store)?;
let stopped = CancellationToken::new();
stopped.cancel();
assert!(matches!(NamedClassSources::new_controlled([&file], &store, &stopped),
    Err(AnalysisError::Cancelled(_))));
let fresh = CancellationToken::new();
let retry = NamedClassSources::new_controlled([&file], &store, &fresh)?;
let declarations = SourceDeclarationIndex::from_classes_controlled(
    &store, retry.classes().map(|(_, class)| class), &fresh)?;
for class in file.classes() {
    let field = class.constructor_fields[0];
    assert_eq!(declarations.get(field), previous.declarations().get(field));
    assert_eq!(declarations.get(field).unwrap().class, class.symbol);
}
assert_eq!(NamedClassSources::new_controlled([&file, &file], &store, &fresh)
    .unwrap_err(), AnalysisError::Failed(NamedClassSourcesError::DuplicateSource(file.source())));
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Cancel lazy navigation and retry the same named source

[`NamedClassSource::navigation_controlled`] preserves
[`source_declarations::DeclarationError`] in [`AnalysisError::Failed`] and returns cancellation separately. A cold traversal
checks between classes and members; a warm query also checks before returning.
An interrupted attempt publishes no cache entry. Retrying the same unchanged
source needs a fresh control and retains the original parsed tokens and arena.
Complete structural failures are cached just like complete successes.

```rust
use dotty::{parse_source, AnalysisCancelled, AnalysisError, CancellationToken};
use dotty::core::{Packages, SemanticStore, SourceId};

let text = "class A { def value(): Int = 40 }";
let mut store = SemanticStore::new();
let file = parse_source(SourceId::from_index(7), text, Default::default())?
    .bind(&mut store.names)
    .name("A.scala", &mut store, &mut Packages::new())?
    .into_classes(&store)?;
let cancelled = CancellationToken::new();
cancelled.cancel();
assert!(matches!(file.navigation_controlled(&cancelled),
    Err(AnalysisError::Cancelled(AnalysisCancelled))));
let calls = file.navigation_controlled(&CancellationToken::new())?;
let method = file.classes()[0].methods().next().unwrap();
assert_eq!(calls.call_names().method_name(method.tree).unwrap().start(),
    text.find("value").unwrap() as u32);
assert!(std::ptr::eq(calls, file.navigation()?));
// A warm query still observes cancellation without deleting the cached result.
assert!(matches!(file.navigation_controlled(&cancelled),
    Err(AnalysisError::Cancelled(AnalysisCancelled))));
assert!(std::ptr::eq(calls, file.navigation_controlled(&CancellationToken::new())?));
# Ok::<(), Box<dyn std::error::Error>>(())
```

Concurrent cold readers may duplicate preparation and then share the first
published complete result. Cancellation does not erase another reader's result.
Controlled checked/provisional indexes use this API internally; complete file
caches may remain after an interrupted outer operation. Provisional builders
still consume their disposable semantic session, requiring a fresh session to
retry. Unused provisional providers remain lazy.

For independently assembled navigation metadata, [`SourceFileCalls::new_controlled`]
consumes the supplied names on every outcome and borrows canonical same-session
classes, naming index and AST. Neither API adds an incremental invalidation or
cross-session identity guarantee. Use a new named source for an edited revision
and retain the caller's publication version check. Allocations, individual
lookups and cache publication complete between checks; there is no deadline or
stable poll count.

## Cancel class projection after naming has committed

Use [`NamedSource::into_classes_controlled`] for strict ordinary classes, or
[`NamedSource::project_classes_controlled`] to keep supported siblings and typed
omission reports. Their [`ClassProjectionError`] retains the original named
unit on both rejection and interruption; `error` distinguishes
[`AnalysisError::Failed`] from [`AnalysisError::Cancelled`]. Retry the retained
unit in its unchanged naming session without repeating naming.

[`ClassPreparation::from_named_controlled`] additionally assembles original
naming diagnostics and projection findings in phase order. Normal rejections
are typed [`ClassPreparation`] values; only cancellation returns an error, with
[`AnalysisCancelled`] and the entire named unit. No partial findings escape.

```rust
use dotty::{parse_source, AnalysisCancelled, AnalysisError, CancellationToken,
    ClassPreparation, PreparationDiagnostic};
use dotty::core::{Packages, SemanticStore, SourceId};
use dotty::source_declarations::DeclarationError;

let text = "class A; trait Unsupported; class B";
let mut store = SemanticStore::new();
let named = parse_source(SourceId::from_index(7), text, Default::default())?
    .bind(&mut store.names)
    .name("Models.scala", &mut store, &mut Packages::new())?;
let committed = store.checkpoint();
let cancelled = CancellationToken::new();
cancelled.cancel();
let interrupted = named.project_classes_controlled(&store, &cancelled).unwrap_err();
assert_eq!(interrupted.error, AnalysisError::Cancelled(AnalysisCancelled));
assert_eq!(store.checkpoint(), committed);
let prepared = ClassPreparation::from_named_controlled(
    *interrupted.named, &store, &CancellationToken::new())?;
let ClassPreparation::Prepared { file, diagnostics } = prepared else {
    return Err("expected supported siblings".into());
};
assert_eq!(file.classes().len(), 2);
let [PreparationDiagnostic::Declaration(report)] = diagnostics.as_slice() else {
    return Err("expected one typed omission".into());
};
assert!(matches!(report.error, DeclarationError::Unsupported { .. }));
let range = report.location.unwrap().span().range();
assert_eq!(&text[range.start() as usize..range.end() as usize], "trait Unsupported");
assert_eq!(store.checkpoint(), committed);
# Ok::<(), Box<dyn std::error::Error>>(())
```

For borrowed inputs, [`source_declarations::source_classes_controlled`] reads
canonical AST/index/store data and returns owned class views. Separate readers
can share immutable inputs while using independent controls. Checks occur at
nodes and constructor clauses/parameters, parents and members, and before the
projection outcome. Individual allocation, copying and report-assembly helpers
finish between checks; there is no latency bound or stable poll count.

The older consuming `ParsedSource::prepare_classes_*_controlled` methods retain
their naming rollback contract and complete their post-commit projection without
another check. The staged workflow above provides post-commit interruption with
ownership recovery. Neither workflow makes a whole session atomic or transfers
IDs across edits/sessions. Keep the caller's document-version publication guard.

## Keep recovered naming separate from retryable projection

[`ParsedSource::name_recovering_calls_controlled`] names clean input or intact
headers around admitted unfinished calls. It uses the same bounded admission as
[`ParsedSource::supports_call_recovery_controlled`], without requiring a separate
query. The returned [`NamedSource`] keeps original typed findings in
[`NamedSource::syntax_diagnostics`] and marks recovered canonical bodies
unavailable before exposing its index. Declared headers remain usable.

On normal rejection, [`RecoveredNameSourceError`] retains the original
[`NameSourceError`] and any earlier admitted syntax findings. Ineligible syntax
keeps its entire parse in `NameSourceError::Syntax`; cancellation stays separate
in [`AnalysisError::Cancelled`]. Naming interruption rolls back its transaction;
the parse is consumed, so retry naming by reparsing/rebinding with a fresh control.
After naming commit, canonical recovery binding and diagnostic copying finish
without another check, before publishing a fully marked index.

```rust
use dotty::{parse_source, AnalysisCancelled, CancellationToken, ClassPreparation,
    PreparationDiagnostic};
use dotty::core::{Packages, SemanticStore, SourceId};

let text = "class C { def take(a: Int, b: Int): Int = a;\n \
    def editing(): Int = take(7,\n def good(): Int = 40\n}";
let mut store = SemanticStore::new();
let named = parse_source(SourceId::from_index(7), text, Default::default())?
    .bind(&mut store.names)
    .name_recovering_calls_controlled("C.scala", &mut store, &mut Packages::new(),
        &CancellationToken::new())?;
let reports = named.syntax_diagnostics().to_vec();
assert!(!reports.is_empty());
let committed = store.checkpoint();
let cancelled = CancellationToken::new();
cancelled.cancel();
let stopped = ClassPreparation::from_named_controlled(named, &store, &cancelled)
    .unwrap_err();
assert_eq!(stopped.error, AnalysisCancelled);
assert_eq!(stopped.named.syntax_diagnostics(), reports);
let ClassPreparation::Prepared { file, diagnostics } =
    ClassPreparation::from_named_controlled(*stopped.named, &store,
        &CancellationToken::new())? else { return Err("expected a recovered class".into()); };
let [body] = file.recovered_bodies() else { return Err("expected one recovered body".into()); };
assert!(file.index().body_is_unavailable(body.declaration.symbol));
assert_eq!(diagnostics.iter().filter_map(|d| match d {
    PreparationDiagnostic::Syntax(d) => Some(d.clone()), _ => None,
}).collect::<Vec<_>>(), reports);
assert_eq!(store.checkpoint(), committed);
# Ok::<(), Box<dyn std::error::Error>>(())
```

Controlled strict/tolerant projection checks recovery-record selection as well as
class reading. Cancellation returns all original reports and marks with the named
unit. Selection matches canonical symbol/tree pairs and retains only records of
included classes. Individual record copies and report assembly complete between
checks; publication still needs a document-version guard. All data belongs to
one unchanged session. The consuming `prepare_classes_*` convenience methods
retain their documented cancellation boundary.
