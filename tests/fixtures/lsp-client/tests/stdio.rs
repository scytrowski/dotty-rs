use lsp_server::{Message, Notification, Request};
use serde_json::{Value, json};
use std::{
    io::BufReader,
    process::{Child, ChildStdin, Command, Stdio},
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};

const A: &str = "file:///fixture/A.scala";
const B: &str = "file:///fixture/B.scala";
const TIMEOUT: Duration = Duration::from_secs(10);
const INT_METHOD: &str = "  def take(n: Int): Int = n";
const BOOL_METHOD: &str = "  def take(b: Boolean): Int = 7";

struct Client {
    child: Child,
    stdin: Option<ChildStdin>,
    incoming: Receiver<Message>,
    next_id: i32,
    initially_clean: Vec<&'static str>,
}

impl Client {
    fn start(encoding: &str, initially_clean: Vec<&'static str>) -> Self {
        Self::start_with_options(encoding, initially_clean, Value::Null)
    }

    fn start_with_options(
        encoding: &str,
        initially_clean: Vec<&'static str>,
        options: Value,
    ) -> Self {
        Self::start_configured(encoding, initially_clean, options, false)
    }

    fn start_configured(
        encoding: &str,
        initially_clean: Vec<&'static str>,
        options: Value,
        related: bool,
    ) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_dotty-lsp"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("start the fixture");
        let stdin = child.stdin.take();
        let mut stdout = BufReader::new(child.stdout.take().unwrap());
        let (sender, incoming) = mpsc::channel();
        thread::spawn(move || {
            while let Some(message) = Message::read(&mut stdout).expect("read LSP message") {
                if sender.send(message).is_err() {
                    break;
                }
            }
        });
        let mut client = Self {
            child,
            stdin,
            incoming,
            next_id: 1,
            initially_clean,
        };
        let init = client.request(
            "initialize",
            json!({
                "processId": null, "rootUri": null, "initializationOptions": options,
                "capabilities": {
                    "general": {"positionEncodings": [encoding]},
                    "textDocument": {
                        "definition": {"linkSupport": true},
                        "signatureHelp": {"signatureInformation":{"activeParameterSupport":true}},
                        "publishDiagnostics": {"versionSupport": true, "relatedInformation": related}
                    }
                }
            }),
        );
        assert_eq!(init["capabilities"]["positionEncoding"], encoding);
        assert_eq!(init["capabilities"]["definitionProvider"], true);
        assert_eq!(init["capabilities"]["hoverProvider"], true);
        assert_eq!(
            init["capabilities"]["signatureHelpProvider"]["triggerCharacters"],
            json!(["(", ","])
        );
        assert_eq!(init["capabilities"]["referencesProvider"], true);
        assert_eq!(init["capabilities"]["textDocumentSync"]["change"], 2);
        client.notify("initialized", json!({}));
        client
    }

    fn receive(&self) -> Message {
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .expect("LSP timeout");
            let message = self
                .incoming
                .recv_timeout(remaining)
                .expect("expected an LSP message");
            // A rebuild can republish clean documents opened at version one.
            if let Message::Notification(n) = &message
                && n.method == "textDocument/publishDiagnostics"
                && n.params["version"] == 1
                && n.params["uri"]
                    .as_str()
                    .is_some_and(|uri| self.initially_clean.contains(&uri))
            {
                assert_eq!(n.params["diagnostics"], json!([]));
                continue;
            }
            return message;
        }
    }

    fn send(&mut self, msg: impl Into<Message>) {
        msg.into().write(self.stdin.as_mut().unwrap()).unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = lsp_server::RequestId::from(self.next_id);
        self.next_id += 1;
        self.send(Request::new(id.clone(), method.into(), params));
        let Message::Response(reply) = self.receive() else {
            panic!("expected response to {method}")
        };
        assert_eq!(reply.id, id);
        assert!(reply.error.is_none(), "{method}: {:?}", reply.error);
        reply.result.unwrap_or(Value::Null)
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(Notification::new(method.into(), params));
    }

    fn open(&mut self, uri: &str, text: &str) {
        self.notify(
            "textDocument/didOpen",
            json!({"textDocument": {
                "uri": uri, "version": 1, "languageId":"scala", "text":text
            }}),
        );
    }

    fn edit(&mut self, uri: &str, version: i32, range: Value, text: &str) {
        self.notify(
            "textDocument/didChange",
            json!({
                "textDocument": {"uri": uri, "version": version},
                "contentChanges": [{"range":range, "text":text}]
            }),
        );
    }

    fn diagnostics(&self, uri: &str, version: i32, diagnostics: Value) {
        let Message::Notification(n) = self.receive() else {
            panic!("expected diagnostics for {uri} version {version}")
        };
        assert_eq!(n.method, "textDocument/publishDiagnostics");
        assert_eq!(n.params["uri"], uri);
        assert_eq!(n.params["version"], version);
        assert_eq!(
            n.params["diagnostics"], diagnostics,
            "{uri} version {version}"
        );
    }

    fn hover(&mut self, uri: &str, line: usize, character: usize) -> Value {
        self.request(
            "textDocument/hover",
            json!({
                "textDocument": {"uri":uri}, "position":{"line":line,"character":character}
            }),
        )
    }

    fn signature_help(&mut self, uri: &str, line: usize, character: usize) -> Value {
        self.request(
            "textDocument/signatureHelp",
            json!({"textDocument":{"uri":uri},"position":{"line":line,"character":character}}),
        )
    }

    fn references(
        &mut self,
        uri: &str,
        line: usize,
        column: usize,
        include_declaration: bool,
    ) -> Value {
        self.request(
            "textDocument/references",
            json!({
                "textDocument":{"uri":uri}, "position":{"line":line,"character":column},
                "context":{"includeDeclaration":include_declaration}
            }),
        )
    }

    fn definition(&mut self, origin: usize, target_line: usize, declaration: &str) {
        let reply = self.request(
            "textDocument/definition",
            json!({
                "textDocument":{"uri": B}, "position":{"line":1, "character":origin + 1}
            }),
        );
        assert_eq!(
            reply,
            json!([{
                "originSelectionRange":range(1, origin, origin + 4),
                "targetUri": A,
                "targetSelectionRange":range(target_line, 6, 10),
                "targetRange":range(target_line, 2, declaration.len())
            }])
        );
    }

    fn shutdown(mut self) {
        assert_eq!(self.request("shutdown", Value::Null), Value::Null);
        self.notify("exit", Value::Null);
        drop(self.stdin.take());
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                assert!(status.success(), "{status}");
                return;
            }
            assert!(Instant::now() < deadline, "server did not exit");
            thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        // Reap the process even when a protocol assertion panics.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn range(line: usize, start: usize, end: usize) -> Value {
    json!({"start":{"line":line, "character":start}, "end":{"line":line, "character":end}})
}

fn exercise(encoding: &str, take_column: usize) {
    let mut client = Client::start(encoding, vec![A]);
    client.open(
        A,
        &format!("class A {{\r\n{INT_METHOD}\r\n{BOOL_METHOD}\r\n}}\r\n"),
    );
    client.open(
        B,
        concat!(
            "class B {\r\n",
            "  def good(a: A): Int = /* 😀 */ a.take(42)\r\n",
            "  def only(n: Int): Int = n\r\n",
            "  def bad(): Int = only(1)\r\n",
            "  def keep(a: A): Int = a.take(9)\r\n",
            "}\r\n"
        ),
    );
    client.diagnostics(B, 1, json!([]));
    client.definition(take_column, 1, INT_METHOD);

    let signature = |line, start, end, label: &str| {
        json!({
            "range":range(line, start, end), "contents":{"kind":"plaintext", "value":label}
        })
    };
    let integer_hover = signature(1, take_column, take_column + 4, "def take(n: Int): Int");
    let boolean_hover = signature(1, take_column, take_column + 4, "def take(b: Boolean): Int");
    assert_eq!(client.hover(B, 1, take_column + 1), integer_hover);
    assert_eq!(client.hover(B, 1, take_column + 4), Value::Null);
    assert_eq!(
        client.hover(A, 2, 6),
        signature(2, 6, 10, "def take(b: Boolean): Int")
    );
    assert_eq!(client.hover(A, 2, 11), signature(2, 11, 12, "b: Boolean"));
    assert_eq!(
        client.hover(B, 1, take_column - 2),
        signature(1, take_column - 2, take_column - 1, "a: A")
    );
    assert_eq!(client.hover(A, 0, 6), signature(0, 6, 7, "class A"));
    let caller = json!({"uri": B, "range":range(1,take_column,take_column+4)});
    let stable_start = "  def keep(a: A): Int = a.".len();
    let stable = json!({"uri": B, "range":range(4,stable_start,stable_start+4)});
    let boolean = json!({"uri": A, "range":range(2,6,10)});
    let integer = json!({"uri": A, "range":range(1,6,10)});
    assert_eq!(
        client.references(B, 1, take_column + 1, false),
        json!([caller, stable])
    );
    assert_eq!(
        client.references(A, 1, 7, true),
        json!([integer, caller, stable])
    );
    assert_eq!(client.references(A, 2, 7, false), json!([]));
    assert_eq!(client.references(B, 1, take_column + 4, true), Value::Null);

    client.edit(B, 2, range(1, take_column + 5, take_column + 7), "false");
    client.diagnostics(B, 2, json!([]));
    client.definition(take_column, 2, BOOL_METHOD);
    assert_eq!(client.hover(B, 1, take_column), boolean_hover);
    assert_eq!(client.references(A, 1, 7, false), json!([stable]));
    assert_eq!(
        client.references(B, 1, take_column + 1, true),
        json!([boolean, caller])
    );

    let only_hover = signature(3, 19, 23, "def only(n: Int): Int");
    assert_eq!(client.hover(B, 3, 20), only_hover);
    client.edit(B, 3, range(3, 24, 25), "false");
    client.diagnostics(
        B,
        3,
        json!([{
            "range":range(3, 24, 29), "severity":1, "source":"dotty",
            "code":"typer.application_argument_type_mismatch", "message":"Expected Int, found Boolean"
        }]),
    );
    client.definition(take_column, 2, BOOL_METHOD);
    assert_eq!(client.hover(B, 1, take_column), boolean_hover);
    assert_eq!(client.references(A, 1, 7, false), json!([stable]));
    assert_eq!(
        client.references(B, 1, take_column + 1, true),
        json!([boolean, caller])
    );

    let only_position = json!({"textDocument": {"uri": B}, "position": {"line":3, "character":20}});
    assert_eq!(
        client.request("textDocument/definition", only_position.clone()),
        Value::Null
    );
    assert_eq!(client.hover(B, 3, 20), Value::Null);
    client.edit(B, 4, range(3, 24, 29), "1");
    client.diagnostics(B, 4, json!([]));
    assert_eq!(client.hover(B, 3, 20), only_hover);
    client.definition(take_column, 2, BOOL_METHOD);
    assert_eq!(client.hover(B, 1, take_column), boolean_hover);
    assert_eq!(
        client.request("textDocument/definition", only_position),
        json!([{ "originSelectionRange":range(3,19,23), "targetUri": B,
            "targetSelectionRange":range(2,6,10), "targetRange":range(2,2,"  def only(n: Int): Int = n".len()) }])
    );
    client.shutdown();
}

#[test]
fn overload_navigation_and_diagnostics_utf8() {
    exercise("utf-8", 37);
}

#[test]
fn overload_navigation_and_diagnostics_utf16() {
    exercise("utf-16", 35);
}

#[test]
fn inferred_field_reports_one_call_error_and_clears_it_in_either_file_order() {
    let initial = "class Consumer {}";
    let broken = "class Consumer(provider: Provider) { val answer = provider.value(1) }";
    let provider_text = "class Provider { def value() = 40 }";
    let start = broken.find("provider.value(1)").unwrap();

    // Opening order and URI sort order both change, so analysis also visits the files in reverse.
    for provider_first in [false, true] {
        let (provider, consumer) = if provider_first {
            (
                "file:///first/Provider.scala",
                "file:///second/Consumer.scala",
            )
        } else {
            (
                "file:///second/Provider.scala",
                "file:///first/Consumer.scala",
            )
        };
        let mut client = Client::start("utf-16", vec![provider, consumer]);
        if provider_first {
            client.open(provider, provider_text);
            client.open(consumer, initial);
        } else {
            client.open(consumer, initial);
            client.open(provider, provider_text);
        }
        client.edit(consumer, 2, range(0, 0, initial.len()), broken);
        client.diagnostics(
            consumer,
            2,
            json!([{
                "range": range(0, start, start + "provider.value(1)".len()),
                "severity":1, "source":"dotty", "code":"typer.application_arity_mismatch", "message":"Expected 0 arguments, got 1"
            }]),
        );
        let arg = start + "provider.value(".len();
        client.edit(consumer, 3, range(0, arg, arg + 1), "");
        client.diagnostics(consumer, 3, json!([]));
        client.shutdown();
    }
}

#[test]
fn parent_argument_diagnostic_tracks_an_unsaved_type_edit_in_either_file_order() {
    let initial = "class Derived(start: Boolean)";
    let parent_clause = " extends Base(start)";
    let base_text = "class Base(seed: Int)";
    // The URI order controls analysis order, independently of notification timing.
    for (base, derived) in [
        ("file:///first/Base.scala", "file:///second/Derived.scala"),
        ("file:///second/Base.scala", "file:///first/Derived.scala"),
    ] {
        let mut client = Client::start("utf-16", vec![base, derived]);
        let mut docs = [(base, base_text), (derived, initial)];
        docs.sort_by_key(|(uri, _)| *uri);
        for (uri, text) in docs {
            client.open(uri, text);
        }
        client.edit(
            derived,
            2,
            range(0, initial.len(), initial.len()),
            parent_clause,
        );
        let argument = initial.len() + parent_clause.find("start").unwrap();
        client.diagnostics(
            derived,
            2,
            json!([{
                "range": range(0, argument, argument + "start".len()),
                "severity": 1, "source": "dotty", "code":"typer.application_argument_type_mismatch", "message": "Expected Int, found Boolean"
            }]),
        );
        let annotation = initial.find("Boolean").unwrap();
        client.edit(
            derived,
            3,
            range(0, annotation, annotation + "Boolean".len()),
            "Int",
        );
        client.diagnostics(derived, 3, json!([]));
        client.shutdown();
    }
}

#[test]
fn unsupported_expression_marker_clears_after_repair_in_both_encodings() {
    let text =
        "class A:\n  def bad(): Int = /* 😀 */ try 1 finally ()\n  def good(x: Int): Int = x";
    for (encoding, start) in [("utf-8", 30), ("utf-16", 28)] {
        let mut client = Client::start(encoding, vec![]);
        client.open(A, text);
        let Message::Notification(notification) = client.receive() else {
            panic!("expected a document diagnostic");
        };
        assert_eq!(notification.method, "textDocument/publishDiagnostics");
        assert_eq!(notification.params["uri"], A);
        assert_eq!(notification.params["version"], 1);
        let [diagnostic] = notification.params["diagnostics"]
            .as_array()
            .unwrap()
            .as_slice()
        else {
            panic!("expected one unsupported expression diagnostic");
        };
        let site = range(1, start, start + "try 1 finally ()".len());
        assert_eq!(diagnostic["range"], site);
        assert_eq!(diagnostic["severity"], 1);
        assert_eq!(client.hover(A, 2, 26)["contents"]["value"], "x: Int");
        let definition = client.request(
            "textDocument/definition",
            json!({"textDocument":{"uri":A},"position":{"line":2,"character":26}}),
        );
        assert_eq!(definition[0]["targetUri"], A);
        assert_eq!(definition[0]["targetSelectionRange"], range(2, 11, 12));

        client.edit(A, 2, site, "good(42)");
        client.diagnostics(A, 2, json!([]));
        assert_eq!(
            client.hover(A, 1, start)["contents"]["value"],
            "def good(x: Int): Int"
        );
        client.shutdown();
    }
}

#[test]
fn repairing_an_unknown_type_clears_the_marker_and_preserves_overload_navigation() {
    let uri = "file:///fixture/Broken.scala";
    let broken = "class Broken(/* 😀 */ start: Missing)";
    for encoding in ["utf-8", "utf-16"] {
        let mut client = Client::start(encoding, vec![A, B]);
        client.open(A, &format!("class A {{\n{INT_METHOD}\n{BOOL_METHOD}\n}}"));
        let caller = "  def good(a: A): Int = a.take(false)";
        client.open(B, &format!("class B {{\n{caller}\n}}"));
        client.open(uri, broken);
        let prefix = broken.split_once("Missing").unwrap().0;
        let start = if encoding == "utf-8" {
            prefix.len()
        } else {
            prefix.encode_utf16().count()
        };
        let location = range(0, start, start + "Missing".len());
        let unknown = json!([{"range":location,"severity":1,"source":"dotty","code":"typer.type_name_not_found","message":"Unknown type name"}]);
        client.diagnostics(uri, 1, unknown.clone());
        let child = "file:///fixture/Child.scala";
        let child_text = format!("class Child(start: Int) extends Broken(start) {{\n{caller}\n}}");
        client.open(child, &child_text);
        client.diagnostics(uri, 1, unknown);
        client.diagnostics(child, 1, json!([]));
        let column = caller.find("take").unwrap();
        let position =
            json!({"textDocument":{"uri":child},"position":{"line":1,"character":column + 1}});
        assert_eq!(
            client.request("textDocument/definition", position.clone()),
            Value::Null
        );
        client.definition(column, 2, BOOL_METHOD);

        client.edit(uri, 2, location.clone(), "Int");
        client.diagnostics(uri, 2, json!([]));
        client.diagnostics(child, 1, json!([]));
        let resolved = client.request("textDocument/definition", position.clone());
        assert_eq!(
            resolved,
            json!([{
                "originSelectionRange":range(1,column,column+4),
                "targetUri":A, "targetSelectionRange":range(2,6,10),
                "targetRange":range(2,2,BOOL_METHOD.len())
            }])
        );
        client.definition(column, 2, BOOL_METHOD);

        client.edit(uri, 3, range(0, start, start + 3), "Missing");
        client.diagnostics(
            uri,
            3,
            json!([{"range":location,"severity":1,"source":"dotty",
            "code":"typer.type_name_not_found","message":"Unknown type name"}]),
        );
        client.diagnostics(child, 1, json!([]));
        assert_eq!(
            client.request("textDocument/definition", position),
            Value::Null
        );
        client.definition(column, 2, BOOL_METHOD);
        client.shutdown();
    }
}

#[test]
fn adding_and_repairing_a_trait_keeps_a_later_class_navigable() {
    let prefix = "/* 😀 */ ";
    for (encoding, column) in [
        ("utf-8", prefix.len()),
        ("utf-16", prefix.encode_utf16().count()),
    ] {
        let mut client = Client::start(encoding, vec![A, B]);
        client.open(
            A,
            &format!("class First\n{prefix}\nclass A {{\n{INT_METHOD}\n{BOOL_METHOD}\n}}"),
        );
        let caller = "  def read(a: A): Int = a.take(false)";
        client.open(B, &format!("class B {{\n{caller}\n}}"));
        let take = caller.find("take").unwrap();
        client.definition(take, 4, BOOL_METHOD);

        client.edit(A, 2, range(1, column, column), "trait T");
        client.diagnostics(A, 2, json!([{
            "source": "dotty", "severity": 1, "range": range(1, column, column + 7),
            "code": "declaration.unsupported", "message": "Unsupported declaration in the ordinary-class view"
        }]));
        client.definition(take, 4, BOOL_METHOD);

        client.edit(A, 3, range(1, column, column + 5), "class");
        client.diagnostics(A, 3, json!([]));
        client.definition(take, 4, BOOL_METHOD);
        client.shutdown();
    }
}

#[test]
fn parser_then_namer_diagnostics_track_unsaved_edits_in_both_encodings() {
    // This document sorts between A and B. While it is rejected, B is the
    // third open document but only the second file in the semantic batch.
    let uri = "file:///fixture/ARejected.scala";
    for (encoding, literal, qualifier) in [("utf-8", 46, 21), ("utf-16", 44, 19)] {
        let mut client = Client::start(encoding, vec![A, B]);
        client.open(A, &format!("class A {{\n{INT_METHOD}\n{BOOL_METHOD}\n}}"));
        let caller_line = "  def good(a: A): Int = /* 😀 */ a.take(false)";
        client.open(B, &format!("class B {{\n{caller_line}\n}}"));
        let take = if encoding == "utf-8" { 37 } else { 35 };
        client.open(
            uri,
            "class Outer {\n  /* 😀 */ private[Missing] val hidden: Int 1\n}",
        );
        client.diagnostics(
            uri,
            1,
            json!([
                {
                    "source": "dotty", "severity": 1, "range": range(1, literal, literal + 1),
                    "code": "parser.declaration.expected_value_equals",
                    "message": "Expected '=' before the initializer"
                }
            ]),
        );
        client.definition(take, 2, BOOL_METHOD);
        client.edit(uri, 2, range(1, literal, literal), "= ");
        client.diagnostics(uri, 2, json!([{
            "source": "dotty", "severity": 1, "range": range(1, qualifier, qualifier + 7),
            "code": "namer.visibility.invalid_qualifier",
            "message": "Invalid 'private' qualifier 'Missing': expected an enclosing class, object or package"
        }]));
        client.definition(take, 2, BOOL_METHOD);
        client.edit(uri, 3, range(1, qualifier - 1, qualifier + 8), "");
        client.diagnostics(uri, 3, json!([]));
        client.definition(take, 2, BOOL_METHOD);
        // A separate, complete declaration on the same line still needs a separator.
        client.edit(uri, 4, range(2, 0, 0), "  val next = 2 val tail = 3\n");
        client.diagnostics(
            uri,
            4,
            json!([{
                "source": "dotty", "severity": 1, "range": range(2, 15, 18),
                "code": "parser.template.expected_member_separator",
                "message": "Parser diagnostic (parser.template.expected_member_separator)"
            }]),
        );
        client.edit(uri, 5, range(2, 15, 15), "; ");
        client.diagnostics(uri, 5, json!([]));
        client.shutdown();
    }
}

#[test]
fn a_document_recovers_navigation_when_preparation_first_yields_classes() {
    let caller = "  def good(): Int = a.take(false)";
    let header = "class B(a: A) {";
    let take = caller.find("take").unwrap();
    let lookup = json!({"textDocument":{"uri":B}, "position":{"line":1,"character":take+1}});
    let unknown = header.find('A').unwrap();
    let missing_class = json!([{"source":"dotty", "severity":1, "range":range(0,unknown,unknown+1),
        "code":"typer.type_name_not_found", "message":"Unknown type name"}]);
    for (encoding, literal, qualifier, trait_col) in [("utf-8", 46, 21, 11), ("utf-16", 44, 19, 9)]
    {
        let mut client = Client::start(encoding, vec![A]);
        client.open(A, &format!("class A {{\n{INT_METHOD}\n{BOOL_METHOD}\n}}"));
        client.open(B, &format!("{header}\n{caller}\n}}"));
        client.diagnostics(B, 1, json!([]));
        client.definition(take, 2, BOOL_METHOD);

        client.edit(
            A,
            2,
            range(3, 1, 1),
            "\n/* 😀 */ trait T\nclass Outer {\n  /* 😀 */ private[Missing] val hidden: Int 1\n}",
        );
        client.diagnostics(A, 2, json!([{"source":"dotty","severity":1,"range":range(6,literal,literal+1),
            "code":"parser.declaration.expected_value_equals","message":"Expected '=' before the initializer"}]));
        client.diagnostics(B, 1, missing_class.clone());
        assert_eq!(
            client.request("textDocument/definition", lookup.clone()),
            Value::Null
        );

        client.edit(A, 3, range(6, literal, literal), "= ");
        client.diagnostics(A, 3, json!([{"source":"dotty","severity":1,"range":range(6,qualifier,qualifier+7),
            "code":"namer.visibility.invalid_qualifier","message":"Invalid 'private' qualifier 'Missing': expected an enclosing class, object or package"}]));
        client.diagnostics(B, 1, missing_class.clone());
        assert_eq!(
            client.request("textDocument/definition", lookup.clone()),
            Value::Null
        );

        client.edit(A, 4, range(6, qualifier - 1, qualifier + 8), "");
        client.diagnostics(A, 4, json!([{"source":"dotty","severity":1,"range":range(4,trait_col,trait_col+7),
            "code":"declaration.unsupported","message":"Unsupported declaration in the ordinary-class view"}]));
        client.diagnostics(B, 1, json!([]));
        client.definition(take, 2, BOOL_METHOD);

        client.edit(A, 5, range(4, trait_col, trait_col + 5), "class");
        client.diagnostics(A, 5, json!([]));
        client.diagnostics(B, 1, json!([]));
        client.definition(take, 2, BOOL_METHOD);
        client.shutdown();
    }
}

#[test]
fn lexer_and_parser_markers_clear_independently_after_unsaved_edits() {
    let uri = "file:///fixture/Broken.scala";
    for (encoding, literal, comment) in [("utf-8", 42, 46), ("utf-16", 40, 44)] {
        let mut client = Client::start(encoding, vec![]);
        let parser = json!({
            "source":"dotty", "severity":1, "range": range(0, literal, literal + 1),
            "code":"parser.declaration.expected_value_equals", "message":"Expected '=' before the initializer"
        });
        let unterminated = |start| {
            json!({
                "source":"dotty", "severity":1, "range": range(0, start, start + "/* open".len()),
                "code":"lexer.unterminated_block_comment", "message":"Unterminated block comment"
            })
        };
        client.open(uri, "/* 😀 */ class Broken { val hidden: Int 1 } /* open");
        client.diagnostics(uri, 1, json!([parser, unterminated(comment)]));
        let end = comment + "/* open".len();
        client.edit(uri, 2, range(0, end, end), "*/");
        client.diagnostics(uri, 2, json!([parser]));
        client.edit(uri, 3, range(0, literal, literal), "= ");
        client.diagnostics(uri, 3, json!([]));

        // Reopen the trailing comment with otherwise valid syntax.
        client.edit(uri, 4, range(0, end + 2, end + 4), "");
        client.diagnostics(uri, 4, json!([unterminated(comment + 2)]));
        client.shutdown();
    }
}

#[test]
fn numeric_edits_update_the_message_and_range_for_the_same_code() {
    let uri = "file:///fixture/A.scala";
    for (encoding, start) in [("utf-8", 40), ("utf-16", 38)] {
        let mut client = Client::start(encoding, vec![]);
        let marker = |len, message: &str| {
            json!([{
                "source": "dotty", "severity": 1, "range": range(1, start, start + len),
                "code": "lexer.numeric.missing_digits", "message": message
            }])
        };
        client.open(
            uri,
            "package demo\n/* 😀 */ class A { def value(): Int = 0x }",
        );
        client.diagnostics(
            uri,
            1,
            marker(2, "Expected a base-16 digit after the prefix"),
        );
        client.edit(uri, 2, range(1, start, start + 2), "1e+");
        client.diagnostics(uri, 2, marker(3, "Expected a digit in the exponent"));
        client.edit(uri, 3, range(1, start, start + 3), "40");
        client.diagnostics(uri, 3, json!([]));
        client.shutdown();
    }
}

#[test]
fn implicit_clause_warning_survives_repair_of_an_independent_error() {
    let uri = "file:///fixture/C.scala";
    let text = concat!(
        "class C {\n",
        "  def f(implicit x: Int): Int = x\n",
        "  def only(n: Int): Int = n\n",
        "  def use(): Int = /* 😀 */ f(1)\n",
        "  def bad(): Int = /* 😀 */ only(false)\n",
        "}",
    );
    for (encoding, one, boolean) in [("utf-8", 32, 35), ("utf-16", 30, 33)] {
        let mut client = Client::start(encoding, vec![]);
        let warning = json!({
            "range": range(3, one, one + 1), "severity": 2, "source": "dotty",
            "code": "typer.implicit_clause_without_using",
            "message": "Implicit parameters should be provided with a `using` clause."
        });
        let error = json!({
            "range": range(4, boolean, boolean + 5), "severity": 1, "source": "dotty",
            "code":"typer.application_argument_type_mismatch", "message": "Expected Int, found Boolean"
        });
        let lookup = json!({"textDocument":{"uri":uri}, "position":{"line":3,"character":one-2}});
        let target = json!([{"originSelectionRange":range(3,one-2,one-1),"targetUri":uri,
            "targetSelectionRange":range(1,6,7), "targetRange":range(1,2,"  def f(implicit x: Int): Int = x".len())}]);
        client.open(uri, text);
        client.diagnostics(uri, 1, json!([warning, error]));
        assert_eq!(
            client.request("textDocument/definition", lookup.clone()),
            target
        );
        client.edit(uri, 2, range(4, boolean, boolean + 5), "42");
        client.diagnostics(uri, 2, json!([warning]));
        assert_eq!(client.request("textDocument/definition", lookup), target);
        client.edit(uri, 3, range(3, one, one), "using ");
        client.diagnostics(uri, 3, json!([]));
        client.shutdown();
    }
}

#[test]
fn identical_call_errors_clear_independently_across_edits_and_encodings() {
    let uri = "file:///fixture/Consumer.scala";
    let text = concat!(
        "class Consumer {\n",
        "  def take(n: Int): Int = n\n",
        "  val first = /* 😀 */ take(false)\n",
        "  val other = /* 😀 */ take(false)\n",
        "}",
    );
    for (encoding, column) in [("utf-8", 30), ("utf-16", 28)] {
        let diagnostic = |line| {
            json!({
                "range": range(line, column, column + 5), "severity": 1, "source": "dotty",
                "code":"typer.application_argument_type_mismatch", "message":"Expected Int, found Boolean"
            })
        };
        let mut client = Client::start(encoding, vec![]);
        client.open(uri, text);
        client.diagnostics(uri, 1, json!([diagnostic(2), diagnostic(3)]));
        client.edit(uri, 2, range(2, column, column + 5), "1");
        client.diagnostics(uri, 2, json!([diagnostic(3)]));
        client.edit(uri, 3, range(3, column, column + 5), "2");
        client.diagnostics(uri, 3, json!([]));
        client.shutdown();
    }
}

#[test]
fn repairing_a_cross_file_header_cycle_clears_only_its_participants() {
    let leaf = "file:///fixture/Leaf.scala";
    let prefix = "/* 😀 */ ";
    let a = "class A(x: Int)";
    let b = "class B(x: Int)";
    let parent_a = " extends A(x)";
    let parent_b = " extends B(x)";
    let sibling = "class Other { def value(): Int = 7; def bad(): Int = value(1) }";
    for (encoding, start) in [
        ("utf-8", prefix.len()),
        ("utf-16", prefix.encode_utf16().count()),
    ] {
        let mut client = Client::start(encoding, vec![]);
        let bad = sibling.find("value(1)").unwrap();
        let independent = json!({
            "range": range(1, bad, bad + "value(1)".len()), "severity":1, "source":"dotty",
            "code":"typer.application_arity_mismatch", "message":"Expected 0 arguments, got 1"
        });
        let cycle = |end| {
            json!({
                "range":range(0, start, end), "severity":1,"source":"dotty",
                "code":"signature.header_cycle","message":"Cyclic class header dependency"
            })
        };
        client.open(A, &format!("{prefix}{a}"));
        client.diagnostics(A, 1, json!([]));
        client.open(B, &format!("{prefix}{b}{parent_a}"));
        client.diagnostics(A, 1, json!([]));
        client.diagnostics(B, 1, json!([]));

        client.open(leaf, &format!("class Leaf(x: Int) extends A(x)\n{sibling}"));
        client.diagnostics(A, 1, json!([]));
        client.diagnostics(B, 1, json!([]));
        client.diagnostics(leaf, 1, json!([independent]));

        let end = start + a.len();
        client.edit(A, 2, range(0, end, end), parent_b);
        client.diagnostics(A, 2, json!([cycle(end + parent_b.len())]));
        client.diagnostics(B, 1, json!([cycle(start + b.len() + parent_a.len())]));
        client.diagnostics(leaf, 1, json!([independent]));
        let end = start + b.len();
        client.edit(B, 2, range(0, end, end + parent_a.len()), "");
        client.diagnostics(A, 2, json!([]));
        client.diagnostics(B, 2, json!([]));
        client.diagnostics(leaf, 1, json!([independent]));
        client.shutdown();
    }
}

#[test]
fn repairing_a_provider_restores_the_dependent_call_and_keeps_a_sibling_error() {
    let seeds = "file:///fixture/Seeds.scala";
    let prefix = "  /* 😀 */ val seed = ";
    let middle_method = "  def take() = seeds.seed";
    let caller = "  def read(m: Middle) = m.take()";
    let bad = "  def bad(): Int = only(1)";
    let only = "  def only(): Int = 7";
    let good = "  def good(): Int = pick(true)";
    let overload = "  def pick(b: Boolean): Int = 7";
    let origin = good.find("pick").unwrap();
    let sibling_lookup =
        json!({"textDocument":{"uri":B}, "position":{"line":4,"character":origin+1}});
    let sibling_link = json!([{
        "originSelectionRange":range(4,origin,origin+4), "targetUri":B,
        "targetSelectionRange":range(6,6,10), "targetRange":range(6,2,overload.len())
    }]);
    let call = caller.find("take").unwrap();
    let lookup = json!({"textDocument":{"uri":B}, "position":{"line":1,"character":call+1}});
    let link = json!([{
        "originSelectionRange":range(1,call,call+4), "targetUri":A,
        "targetSelectionRange":range(1,6,10), "targetRange":range(1,2,middle_method.len())
    }]);
    let arity = |line, start, end| {
        json!([{"range":range(line,start,end), "severity":1,
        "source":"dotty","code":"typer.application_arity_mismatch","message":"Expected 0 arguments, got 1"}])
    };
    let independent = arity(3, bad.find("only").unwrap(), bad.len());
    for (encoding, start) in [
        ("utf-8", prefix.len()),
        ("utf-16", prefix.encode_utf16().count()),
    ] {
        let mut client = Client::start(encoding, vec![A, seeds]);
        client.open(
            seeds,
            &format!("class Seeds {{\n  def value(): Int = 40\n{prefix}value()\n}}"),
        );
        client.open(
            A,
            &format!("class Middle(seeds: Seeds) {{\n{middle_method}\n}}"),
        );
        client.open(
            B,
            &format!("class Consumer {{\n{caller}\n{only}\n{bad}\n{good}\n  def pick(n: Int): Int = n\n{overload}\n}}"),
        );
        client.diagnostics(B, 1, independent.clone());
        assert_eq!(
            client.request("textDocument/definition", sibling_lookup.clone()),
            sibling_link
        );
        assert_eq!(
            client.request("textDocument/definition", lookup.clone()),
            link
        );

        let argument = start + "value(".len();
        client.edit(seeds, 2, range(2, argument, argument), "1");
        client.diagnostics(B, 1, independent.clone());
        client.diagnostics(seeds, 2, arity(2, start, start + "value(1)".len()));
        assert_eq!(
            client.request("textDocument/definition", sibling_lookup.clone()),
            sibling_link
        );
        assert_eq!(
            client.request("textDocument/definition", lookup.clone()),
            Value::Null
        );

        client.edit(seeds, 3, range(2, argument, argument + 1), "");
        client.diagnostics(B, 1, independent.clone());
        client.diagnostics(seeds, 3, json!([]));
        assert_eq!(
            client.request("textDocument/definition", sibling_lookup.clone()),
            sibling_link
        );
        assert_eq!(
            client.request("textDocument/definition", lookup.clone()),
            link
        );
        client.shutdown();
    }
}

fn token_column(encoding: &str, line: &str, token: &str) -> usize {
    let prefix = &line[..line.find(token).unwrap()];
    if encoding == "utf-8" {
        prefix.len()
    } else {
        prefix.encode_utf16().count()
    }
}

#[test]
fn public_fields_navigate_from_reads_writes_and_declarations_in_both_encodings() {
    let providers = "/* 😀 */ class A(var count: Int)\nclass B { var count: Int = 2 }";
    let read = "  def read(a: A): Int = /* 😀 */ a.count";
    let write = "  def set(b: A): Unit = /* 😀 */ b.count = 1";
    for encoding in ["utf-8", "utf-16"] {
        let column = |line: &str, token: &str| token_column(encoding, line, token);
        let mut client = Client::start(encoding, vec![A]);
        client.open(A, providers);
        client.open(B, &format!("class Use {{\n{read}\n{write}\n}}"));
        client.diagnostics(B, 1, json!([]));
        let target = column(providers, "count");
        let name = range(0, target, target + 5);
        let decl = json!({"uri":A,"range":name});
        let r = column(read, "count");
        let w = column(write, "count");
        let read_site = json!({"uri":B,"range":range(1,r,r+5)});
        let write_site = json!({"uri":B,"range":range(2,w,w+5)});
        for (uri, line, col) in [(A, 0, target), (B, 1, r), (B, 2, w)] {
            assert_eq!(
                client.references(uri, line, col, true),
                json!([decl, read_site, write_site])
            );
            assert_eq!(
                client.references(uri, line, col, false),
                json!([read_site, write_site])
            );
        }
        for (line, col) in [(1, r), (2, w)] {
            assert_eq!(
                client.request(
                    "textDocument/definition",
                    json!({"textDocument":{"uri":B},"position":{"line":line,"character":col+1}})
                ),
                json!([{"originSelectionRange":range(line,col,col+5),"targetUri":A,"targetSelectionRange":name,"targetRange":range(0,target-4,target+10)}])
            );
        }
        let other = column(providers.lines().nth(1).unwrap(), "count");
        assert_eq!(client.references(A, 1, other, false), json!([]));
        let receiver = column(write, "A");
        client.edit(B, 2, range(2, receiver, receiver + 1), "B");
        client.diagnostics(B, 2, json!([]));
        assert_eq!(client.references(A, 0, target, false), json!([read_site]));
        assert_eq!(client.references(A, 1, other, false), json!([write_site]));
        let write_position = json!({"textDocument":{"uri":B},"position":{"line":2,"character":w}});
        assert_eq!(
            client.request("textDocument/definition", write_position.clone()),
            json!([{"originSelectionRange":write_site["range"],"targetUri":A,"targetSelectionRange":range(1,other,other+5),"targetRange":range(1,other-4,other+"count: Int = 2".len())}])
        );

        let rhs = column(write, "1");
        client.edit(B, 3, range(2, rhs, rhs + 1), "false");
        client.diagnostics(B,3,json!([{"range":range(2,rhs,rhs+5),"severity":1,"source":"dotty",
            "code":"typer.expected_expression_type_mismatch","message":"Expression does not conform to the expected type"}]));
        assert_eq!(client.references(A, 1, other, false), json!([]));
        assert_eq!(
            client.request("textDocument/definition", write_position),
            Value::Null
        );
        assert_eq!(client.references(B, 1, r, true), json!([decl, read_site]));

        client.shutdown();
    }
}

#[test]
fn own_and_external_field_navigation_share_declarations_in_both_encodings() {
    let lines = [
        "class A {",
        "  var count: Int = 0",
        "  private var hidden: Int = 1",
        "  def read(other: Int): Int = /* 😀 */ count",
        "  def keep(): Int = this.count",
        "  def copy(): Unit = /* 😀 */ this.hidden = hidden",
        "}",
    ];
    let external = "class B { def get(a: A): Int = a.count }";
    for encoding in ["utf-8", "utf-16"] {
        let mut client = Client::start(encoding, vec![A, B]);
        client.open(A, &lines.join("\n"));
        client.open(B, external);
        let col = |line: usize, token: &str| token_column(encoding, lines[line], token);
        let loc = |uri: &str, line: usize, col: usize, len: usize| json!({"uri":uri,"range":range(line,col,col+len)});
        let count = loc(A, 1, col(1, "count"), 5);
        let read = loc(A, 3, col(3, "count"), 5);
        let keep = loc(A, 4, col(4, "count"), 5);
        let get = loc(B, 0, token_column(encoding, external, "count"), 5);
        assert_eq!(
            client.references(A, 3, col(3, "count"), true),
            json!([count, read, keep, get])
        );
        assert_eq!(
            client.references(B, 0, token_column(encoding, external, "count"), false),
            json!([read, keep, get])
        );
        let private = loc(A, 2, col(2, "hidden"), 6);
        let write = col(5, "hidden");
        let rhs = col(5, "= hidden") + 2;
        assert_eq!(
            client.references(A, 5, rhs, true),
            json!([private, loc(A, 5, write, 6), loc(A, 5, rhs, 6)])
        );
        let lookup = |line, character| json!({"textDocument":{"uri":A}, "position":{"line":line,"character":character}});
        for (line, name, len, decl_line, decl_name) in [
            (3, col(3, "count"), 5, 1, col(1, "count")),
            (5, write, 6, 2, col(2, "hidden")),
        ] {
            assert_eq!(
                client.request("textDocument/definition", lookup(line, name)),
                json!([{
                    "originSelectionRange":range(line,name,name+len), "targetUri":A,
                    "targetSelectionRange":range(decl_line,decl_name,decl_name+len),
                    "targetRange":range(decl_line,2,lines[decl_line].len())
                }])
            );
        }
        let parameter = col(3, "other");
        let use_site = col(3, "count");
        let formal = loc(A, 3, parameter, 5);
        assert_eq!(client.references(A, 3, parameter, true), json!([formal]));
        // Equal-length replacement keeps the written usage at exactly the same position.
        for (version, replacement) in [(2, "count"), (3, "other")] {
            client.edit(A, version, range(3, parameter, parameter + 5), replacement);
            client.diagnostics(A, version, json!([]));
            let parameter_sites = if version == 2 {
                json!([formal, read])
            } else {
                json!([formal])
            };
            assert_eq!(client.references(A, 3, parameter, true), parameter_sites);
            let (expected_sites, expected_definition) = if version == 2 {
                (
                    json!([keep, get]),
                    json!([{
                        "originSelectionRange":read["range"], "targetUri":A,
                        "targetSelectionRange":range(3, parameter, parameter+5), "targetRange":range(3,parameter,parameter+"count: Int".len())
                    }]),
                )
            } else {
                (
                    json!([read, keep, get]),
                    json!([{
                        "originSelectionRange":read["range"], "targetUri":A,
                        "targetSelectionRange":count["range"], "targetRange":range(1,2,lines[1].len())
                    }]),
                )
            };
            assert_eq!(
                client.references(A, 4, col(4, "count"), false),
                expected_sites
            );
            assert_eq!(
                client.request("textDocument/definition", lookup(3, use_site)),
                expected_definition
            );
        }
        client.shutdown();
    }
}

#[test]
fn overloaded_method_parameters_navigate_by_symbol_in_both_encodings() {
    let lines = [
        "class A {",
        "  def pick(/* 😀 */ x: Int): Int = x + x",
        "  def pick(/* 😀 */ x: Boolean): Boolean = x",
        "}",
    ];
    for encoding in ["utf-8", "utf-16"] {
        let mut client = Client::start(encoding, vec![A]);
        client.open(A, &lines.join("\n"));
        for (line, formal) in [(1, "x: Int"), (2, "x: Boolean")] {
            let col = |token| token_column(encoding, lines[line], token);
            let decl = col(formal);
            let read = col("= x") + 2;
            let location = |x| json!({"uri":A,"range":range(line,x,x+1)});
            let mut uses = vec![location(read)];
            if line == 1 {
                uses.push(location(col("+ x") + 2));
            }
            let mut all = vec![location(decl)];
            all.extend_from_slice(&uses);
            for pos in [decl, read] {
                assert_eq!(client.references(A, line, pos, true), json!(all));
                assert_eq!(client.references(A, line, pos, false), json!(uses));
            }
            assert_eq!(
                client.request(
                    "textDocument/definition",
                    json!({"textDocument":{"uri":A},"position":{"line":line,"character":read}})
                ),
                json!([{"originSelectionRange":range(line,read,read+1),"targetUri":A,
                "targetRange":range(line,decl,decl+formal.len()),"targetSelectionRange":range(line,decl,decl+1)}])
            );
        }
        client.shutdown();
    }
}

#[test]
fn nested_locals_keep_distinct_references_when_a_sibling_body_fails() {
    let lines = [
        "class A {",
        "  def read(): Int = { /* 😀 */ val x = 1;",
        "    val before = x;",
        "    { /* 😀 */ val x = 2; x };",
        "    before + x }",
        "  def only(i: Int): Int = i",
        "  def bad(): Int = { val lost = 4; only(lost) }",
        "}",
    ];
    for encoding in ["utf-8", "utf-16"] {
        let mut client = Client::start(encoding, vec![A]);
        client.open(A, &lines.join("\n"));
        let col = |line: usize, token: &str| token_column(encoding, lines[line], token);
        let location = |line, col| json!({"uri":A,"range":range(line,col,col+1)});
        let lost = col(6, "lost =");
        let arg = col(6, "only(") + 5;
        assert_eq!(
            client.references(A, 6, lost, false),
            json!([{"uri":A,"range":range(6,arg,arg+4)}])
        );
        for version in [1, 2] {
            if version == 2 {
                client.edit(A, 2, range(6, arg, arg + 4), "false");
                client.diagnostics(A,2,json!([{"range":range(6,arg,arg+5),"source":"dotty","severity":1,
                    "code":"typer.application_argument_type_mismatch","message":"Expected Int, found Boolean"}]));
                assert_eq!(client.references(A, 6, lost, true), Value::Null);
            }
            for (decl_line, read_sites) in [
                (1, vec![(2, col(2, "x;")), (4, col(4, "x }"))]),
                (3, vec![(3, col(3, "x }"))]),
            ] {
                let decl = col(decl_line, "x =");
                let reads: Vec<_> = read_sites.iter().map(|&(l, c)| location(l, c)).collect();
                let mut all = vec![location(decl_line, decl)];
                all.extend_from_slice(&reads);
                for (line, c) in read_sites {
                    assert_eq!(client.references(A, line, c, false), json!(reads));
                    assert_eq!(client.references(A, line, c, true), json!(all));
                    assert_eq!(
                        client.request(
                            "textDocument/definition",
                            json!({"textDocument":{"uri":A},"position":{"line":line,"character":c}})
                        ),
                        json!([{"originSelectionRange":range(line,c,c+1),"targetUri":A,
                        "targetRange":range(decl_line,decl-4,decl+5),"targetSelectionRange":range(decl_line,decl,decl+1)}])
                    );
                }
            }
        }
        client.shutdown();
    }
}

#[test]
fn renaming_a_local_redirects_the_same_read_from_its_parameter_and_back() {
    let line = "class A { def read(count: Int): Int = { /* 😀 */ val other = 1; count } }";
    for encoding in ["utf-8", "utf-16"] {
        let mut client = Client::start(encoding, vec![A]);
        client.open(A, line);
        let col = |t| token_column(encoding, line, t);
        let param = col("count:");
        let local = col("other");
        let read = col("count }");
        let loc = |c| json!({"uri":A,"range":range(0,c,c+5)});
        for (version, replacement) in [(1, "other"), (2, "count"), (3, "other")] {
            if version != 1 {
                client.edit(A, version, range(0, local, local + 5), replacement);
                client.diagnostics(A, version, json!([]));
            }
            let (name, declaration, param_uses, local_uses) = if replacement == "count" {
                (
                    local,
                    range(0, local - 4, local + 9),
                    json!([]),
                    json!([loc(read)]),
                )
            } else {
                (
                    param,
                    range(0, param, param + "count: Int".len()),
                    json!([loc(read)]),
                    json!([]),
                )
            };
            assert_eq!(client.references(A, 0, param, false), param_uses);
            assert_eq!(client.references(A, 0, local, false), local_uses);
            assert_eq!(
                client.references(A, 0, read, true),
                json!([loc(name), loc(read)])
            );
            assert_eq!(
                client.request(
                    "textDocument/definition",
                    json!({"textDocument":{"uri":A},"position":{"line":0,"character":read}})
                ),
                json!([{"originSelectionRange":loc(read)["range"],"targetUri":A,"targetRange":declaration,
                "targetSelectionRange":loc(name)["range"]}])
            );
        }
        client.shutdown();
    }
}

#[test]
fn constructor_parameters_navigate_across_headers_and_bodies_in_both_encodings() {
    let base = "class Base(/* 😀 */ left: Int) { val initial: Int = left }";
    let child = "class Derived(/* 😀 */ left: Int, next: Int) extends Base(/* 😀 */ left) { val own: Int = left }";
    for encoding in ["utf-8", "utf-16"] {
        let mut client = Client::start(encoding, vec![A, B]);
        client.open(A, base);
        client.open(B, child);
        let col = |line, token| token_column(encoding, line, token);
        let base_decl = col(base, "left:");
        let base_read = col(base, "left }");
        let child_decl = col(child, "left:");
        let parent_arg = col(child, "left)");
        let child_read = col(child, "left }");
        let loc = |uri: &str, c| json!({"uri":uri,"range":range(0,c,c+4)});
        for (uri, decl, uses) in [
            (A, base_decl, vec![base_read]),
            (B, child_decl, vec![parent_arg, child_read]),
        ] {
            let reads: Vec<_> = uses.iter().map(|&c| loc(uri, c)).collect();
            let mut all = vec![loc(uri, decl)];
            all.extend_from_slice(&reads);
            assert_eq!(client.references(uri, 0, decl, true), json!(all));
            for pos in uses {
                assert_eq!(client.references(uri, 0, pos, false), json!(reads));
                assert_eq!(
                    client.request(
                        "textDocument/definition",
                        json!({"textDocument":{"uri":uri},"position":{"line":0,"character":pos}})
                    ),
                    json!([{"originSelectionRange":range(0,pos,pos+4),"targetUri":uri,
                    "targetRange":range(0,decl,decl+"left: Int".len()),"targetSelectionRange":range(0,decl,decl+4)}])
                );
            }
        }
        let next_decl = col(child, "next:");
        assert_eq!(client.references(B, 0, next_decl, false), json!([]));
        for (version, replacement) in [(2, "next"), (3, "left")] {
            client.edit(
                B,
                version,
                range(0, parent_arg, parent_arg + 4),
                replacement,
            );
            client.diagnostics(B, version, json!([]));
            let (target, left_reads, next_reads) = if replacement == "next" {
                (
                    next_decl,
                    json!([loc(B, child_read)]),
                    json!([loc(B, parent_arg)]),
                )
            } else {
                (
                    child_decl,
                    json!([loc(B, parent_arg), loc(B, child_read)]),
                    json!([]),
                )
            };
            assert_eq!(client.references(B, 0, child_decl, false), left_reads);
            assert_eq!(client.references(B, 0, next_decl, false), next_reads);
            assert_eq!(
                client.references(A, 0, base_decl, false),
                json!([loc(A, base_read)])
            );
            assert_eq!(
                client.request(
                    "textDocument/definition",
                    json!({"textDocument":{"uri":B},"position":{"line":0,"character":parent_arg}})
                ),
                json!([{"originSelectionRange":range(0,parent_arg,parent_arg+4),"targetUri":B,
                "targetRange":range(0,target,target+"next: Int".len()),"targetSelectionRange":range(0,target,target+4)}])
            );
        }
        client.shutdown();
    }
}

#[test]
fn superclass_navigation_separates_the_parent_type_from_its_argument() {
    let base = "/* 😀 */ class Base(n: Int)";
    let peer = "/* 😀 */ class Peer(n: Int)";
    let kept = "class Kept(n: Int) extends Base(n)";
    let child = "class Child(/* 😀 */ start: Int) extends /* 😀 */ Base(start)";
    for encoding in ["utf-8", "utf-16"] {
        let col = |line, token| token_column(encoding, line, token);
        let mut client = Client::start(encoding, vec![A]);
        client.open(A, &[base, peer, kept].join("\n"));
        client.open(B, child);
        client.diagnostics(B, 1, json!([]));
        let use_pos = col(child, "Base");
        let arg_pos = col(child, "start)");
        let arg_decl = col(child, "start:");
        let loc = |uri: &str, line, c| json!({"uri":uri,"range":range(line,c,c+4)});
        let parent_use = loc(B, 0, use_pos);
        let kept_use = loc(A, 2, col(kept, "Base"));
        let query = |pos| json!({"textDocument":{"uri":B},"position":{"line":0,"character":pos}});
        for (version, name, line, provider) in [
            (1, "Base", 0, base),
            (2, "Peer", 1, peer),
            (3, "Base", 0, base),
        ] {
            if version > 1 {
                client.edit(B, version, range(0, use_pos, use_pos + 4), name);
                client.diagnostics(B, version, json!([]));
            }
            let decl = col(provider, name);
            let (base_refs, peer_refs, all) = if name == "Base" {
                (
                    json!([kept_use, parent_use]),
                    json!([]),
                    json!([loc(A, 0, decl), kept_use, parent_use]),
                )
            } else {
                (
                    json!([kept_use]),
                    json!([parent_use]),
                    json!([loc(A, 1, decl), parent_use]),
                )
            };
            assert_eq!(client.references(A, 0, col(base, "Base"), false), base_refs);
            assert_eq!(client.references(A, 1, col(peer, "Peer"), false), peer_refs);
            assert_eq!(client.references(B, 0, use_pos, true), all);
            assert_eq!(
                client.request("textDocument/definition", query(use_pos)),
                json!([{
                    "originSelectionRange":parent_use["range"],"targetUri":A,
                    "targetRange":range(line,col(provider,"class"),decl+"Base(n: Int)".len()),
                    "targetSelectionRange":range(line,decl,decl+4)
                }])
            );
            assert_eq!(
                client.request("textDocument/definition", query(arg_pos)),
                json!([{
                    "originSelectionRange":range(0,arg_pos,arg_pos+5),"targetUri":B,
                    "targetRange":range(0,arg_decl,arg_decl+"start: Int".len()),
                    "targetSelectionRange":range(0,arg_decl,arg_decl+5)
                }])
            );
        }
        client.shutdown();
    }
}

#[test]
fn construction_class_argument_and_method_have_independent_definition_links() {
    let base = "/* 😀 */ class Base(n: Int) { def read(): Int = n }";
    let peer = "/* 😀 */ class Peer(n: Int) { def read(): Int = n }";
    let kept = "class Kept(n: Int) extends Base(n)";
    let factory =
        "class Factory { def build(/* 😀 */ start: Int): Int = /* 😀 */ new Base(start).read() }";
    for encoding in ["utf-8", "utf-16"] {
        let mut client = Client::start(encoding, vec![A]);
        client.open(A, &[base, peer, kept].join("\n"));
        client.open(B, factory);
        client.diagnostics(B, 1, json!([]));
        let col = |line, t| token_column(encoding, line, t);
        let use_pos = col(factory, "Base");
        let arg = col(factory, "start)");
        let read = col(factory, "read()");
        let arg_decl = col(factory, "start:");
        let loc = |uri: &str, line, c| json!({"uri":uri,"range":range(line,c,c+4)});
        let parent = loc(A, 2, col(kept, "Base"));
        let allocation = loc(B, 0, use_pos);
        for (version, name, line, provider) in [
            (1, "Base", 0, base),
            (2, "Peer", 1, peer),
            (3, "Base", 0, base),
        ] {
            if version > 1 {
                client.edit(B, version, range(0, use_pos, use_pos + 4), name);
                client.diagnostics(B, version, json!([]));
            }
            let decl = col(provider, name);
            let (base_refs, peer_refs, all) = if name == "Base" {
                (
                    json!([parent, allocation]),
                    json!([]),
                    json!([loc(A, 0, decl), parent, allocation]),
                )
            } else {
                (
                    json!([parent]),
                    json!([allocation]),
                    json!([loc(A, 1, decl), allocation]),
                )
            };
            assert_eq!(client.references(A, 0, col(base, "Base"), false), base_refs);
            assert_eq!(client.references(A, 1, col(peer, "Peer"), false), peer_refs);
            assert_eq!(client.references(B, 0, use_pos, true), all);
            let method_decl = col(provider, "def read");
            for (pos, len, uri, line, declaration, name) in [
                (
                    use_pos,
                    4,
                    A,
                    line,
                    range(line, col(provider, "class"), col(provider, "}") + 1),
                    decl,
                ),
                (
                    arg,
                    5,
                    B,
                    0,
                    range(0, arg_decl, arg_decl + "start: Int".len()),
                    arg_decl,
                ),
                (
                    read,
                    4,
                    A,
                    line,
                    range(line, method_decl, method_decl + "def read(): Int = n".len()),
                    col(provider, "read"),
                ),
            ] {
                assert_eq!(
                    client.request(
                        "textDocument/definition",
                        json!({"textDocument":{"uri":B},"position":{"line":0,"character":pos}})
                    ),
                    json!([{"originSelectionRange":range(0,pos,pos+len),"targetUri":uri,"targetRange":declaration,"targetSelectionRange":range(line,name,name+len)}])
                );
            }
        }
        client.shutdown();
    }
}

#[test]
fn method_type_annotations_link_to_the_class_and_share_its_references() {
    let base = "/* 😀 */ class Base";
    let peer = "/* 😀 */ class Peer";
    let factory = "class Factory { def copy(/* 😀 */ x: Base): Base = new Base() }";
    for encoding in ["utf-8", "utf-16"] {
        let mut client = Client::start(encoding, vec![A]);
        client.open(A, &[base, peer].join("\n"));
        client.open(B, factory);
        client.diagnostics(B, 1, json!([]));
        let col = |text, token| token_column(encoding, text, token);
        let input = col(factory, "Base)");
        let result = col(factory, "Base =");
        let allocation = col(factory, "Base()");
        let loc = |uri: &str, line, column| json!({"uri":uri,"range":range(line,column,column+4)});
        for (version, param_type) in [(1, "Base"), (2, "Peer"), (3, "Base")] {
            if version > 1 {
                client.edit(B, version, range(0, input, input + 4), param_type);
                client.diagnostics(B, version, json!([]));
            }
            let mut base_uses = vec![loc(B, 0, result), loc(B, 0, allocation)];
            let mut peer_uses = Vec::new();
            if param_type == "Base" {
                base_uses.insert(0, loc(B, 0, input));
            } else {
                peer_uses.push(loc(B, 0, input));
            }
            assert_eq!(
                client.references(A, 0, col(base, "Base"), false),
                json!(base_uses)
            );
            assert_eq!(
                client.references(A, 1, col(peer, "Peer"), false),
                json!(peer_uses)
            );
            for pos in [input, result, allocation] {
                let (line, provider, class, uses) = if pos == input && param_type == "Peer" {
                    (1, peer, "Peer", &peer_uses)
                } else {
                    (0, base, "Base", &base_uses)
                };
                let name = col(provider, class);
                let mut all = vec![loc(A, line, name)];
                all.extend_from_slice(uses);
                assert_eq!(client.references(B, 0, pos, false), json!(uses));
                assert_eq!(client.references(B, 0, pos, true), json!(all));
                assert_eq!(
                    client.request(
                        "textDocument/definition",
                        json!({"textDocument":{"uri":B},"position":{"line":0,"character":pos}})
                    ),
                    json!([{"originSelectionRange":range(0,pos,pos+4),"targetUri":A,
                        "targetRange":range(line,col(provider,"class"),name+4),"targetSelectionRange":range(line,name,name+4)}])
                );
            }
        }
        client.shutdown();
    }
}

#[test]
fn constructor_type_annotations_link_to_the_class_and_share_its_references() {
    let model = ["/* 😀 */ class Base", "/* 😀 */ class Peer"];
    let holder = "class Holder(/* 😀 */ seed: Base, val first: Base, var next: Peer)";
    for encoding in ["utf-8", "utf-16"] {
        let mut client = Client::start(encoding, vec![A]);
        client.open(A, &model.join("\n"));
        client.open(B, holder);
        client.diagnostics(B, 1, json!([]));
        let col = |text, token| token_column(encoding, text, token);
        let positions = [
            col(holder, "Base, val"),
            col(holder, "Base, var"),
            col(holder, "Peer)"),
        ];
        // The edit moves only the middle token between the two ordered reference lists.
        for (version, first_type, split) in [(1, "Base", 2), (2, "Peer", 1), (3, "Base", 2)] {
            if version > 1 {
                client.edit(
                    B,
                    version,
                    range(0, positions[1], positions[1] + 4),
                    first_type,
                );
                client.diagnostics(B, version, json!([]));
            }
            for (line, class, offsets) in [
                (0, "Base", &positions[..split]),
                (1, "Peer", &positions[split..]),
            ] {
                let name = col(model[line], class);
                let name_range = range(line, name, name + class.len());
                let target_range = range(line, col(model[line], "class"), name + class.len());
                let uses: Vec<_> = offsets
                    .iter()
                    .map(|&pos| json!({"uri":B,"range":range(0,pos,pos+class.len())}))
                    .collect();
                assert_eq!(client.references(A, line, name, false), json!(uses));
                let mut all = vec![json!({"uri":A,"range":name_range})];
                all.extend_from_slice(&uses);
                for &pos in offsets {
                    assert_eq!(client.references(B, 0, pos, true), json!(all));
                    assert_eq!(
                        client.request(
                            "textDocument/definition",
                            json!({"textDocument":{"uri":B},"position":{"line":0,"character":pos}})
                        ),
                        json!([{"targetUri":A,"targetRange":target_range,"targetSelectionRange":name_range,"originSelectionRange":range(0,pos,pos+class.len())}])
                    );
                }
            }
        }
        client.shutdown();
    }
}

#[path = "../../external-dependency/fixture.rs"]
mod external_fixture;

#[test]
fn removing_a_compiled_dependency_reports_its_exact_type_token() {
    use dotty::core::DocumentText;
    use dotty::{SemanticIssue, SemanticPhase, typer::TyperError};
    use dotty_lsp::analysis::{Document, Problem, analyze_with_classpath};
    let fixture = external_fixture::ExternalDependency::compile();
    let path = fixture.classpath();
    let line = "class Holder(/* 😀 */ x: External) { def value(): External = x }";
    let text = format!("package demo\n{line}");
    let docs = [(
        B.to_owned(),
        Document {
            version: 1,
            text: std::sync::Arc::new(DocumentText::new(text.clone()).unwrap()),
        },
    )]
    .into();
    assert!(
        analyze_with_classpath(&docs, Some(&path)).files[B]
            .problems
            .is_empty()
    );
    let clients: Vec<_> = ["utf-8", "utf-16"]
        .into_iter()
        .map(|encoding| {
            let mut client = Client::start_with_options(
                encoding,
                vec![],
                json!({"classDirectory":fixture.directory}),
            );
            client.open(B, &text);
            client.diagnostics(B, 1, json!([]));
            let declaration = token_column(encoding, line, "x:");
            let usage = token_column(encoding, line, "= x") + 2;
            let definition = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":B},"position":{"line":1,"character":usage}}),
            );
            assert_eq!(
                definition,
                json!([{
                    "originSelectionRange": range(1, usage, usage + 1),
                    "targetUri": B,
                    "targetRange": range(1, declaration, declaration + "x: External".len()),
                    "targetSelectionRange": range(1, declaration, declaration + 1)
                }])
            );
            (encoding, client)
        })
        .collect();
    fixture.remove_external();
    let analysis = analyze_with_classpath(&docs, Some(&path));
    let [Problem::Semantic(issue)] = analysis.files[B].problems.as_slice() else {
        panic!("one semantic diagnostic")
    };
    assert_eq!(issue.phase, SemanticPhase::Constructor);
    let SemanticIssue::Typing(report) = &issue.issue else {
        panic!("typed error")
    };
    assert!(
        matches!(report.error(),TyperError::TypeNameNotFound {source,..} if Some(*source)==analysis.source(B))
    );
    let location = report.location().unwrap();
    assert_eq!(Some(location.source()), analysis.source(B));
    let range_bytes = location.span().range();
    assert_eq!(
        &text[range_bytes.start() as usize..range_bytes.end() as usize],
        "External"
    );
    for (encoding, mut client) in clients {
        // Reopen the same text to trigger fresh analysis in the running server.
        client.notify("textDocument/didClose", json!({"textDocument":{"uri":B}}));
        let Message::Notification(closed) = client.receive() else {
            panic!("close diagnostic")
        };
        assert_eq!(closed.method, "textDocument/publishDiagnostics");
        assert_eq!(closed.params, json!({"uri":B,"diagnostics":[]}));
        client.open(B, &text);
        let col = token_column(encoding, line, "External");
        client.diagnostics(B, 1, json!([{
            "range": range(1, col, col + "External".len()), "severity": 1,
            "source": "dotty", "code": "typer.type_name_not_found", "message": "Unknown type name"
        }]));
        client.shutdown();
    }
}

#[test]
fn signature_help_tracks_the_active_formal_and_selected_overload_across_edits() {
    let methods = "class Ops { def pick(n: Int, b: Boolean): Int = n; def pick(b: Boolean, n: Int): Int = n; def empty(): Int = 0 }";
    let line = "  def run(o: Ops): Int = /* 😀 */ o.pick(42, false)";
    let nested = "  def nested(o: Ops): Int = o.pick(o.empty(), false)";
    let expected = |first: &str, second: &str, active| {
        json!({
            "signatures":[{"label":format!("def pick({first}, {second}): Int"),
                "parameters":[{"label":first},{"label":second}]}],
            "activeSignature":0, "activeParameter":active,
        })
    };
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![A]);
        client.open(A, methods);
        client.open(B, &format!("class Use {{\r\n{line}\r\n{nested}\r\n  def only(n: Int): Int = n\r\n  def bad(): Int = only(1)\r\n}}"));
        client.diagnostics(B, 1, json!([]));
        let query = |client: &mut Client, line: usize, character: usize| {
            client.request(
                "textDocument/signatureHelp",
                json!({"textDocument":{"uri":B},"position":{"line":line,"character":character}}),
            )
        };
        let start = token_column(enc, line, "42");
        for (delta, active) in [(0, 0), (2, 0), (3, 1), (4, 1)] {
            assert_eq!(
                query(&mut client, 1, start + delta),
                expected("n: Int", "b: Boolean", active)
            );
        }
        assert_eq!(query(&mut client, 1, start - 1), Value::Null);
        assert_eq!(
            query(&mut client, 2, token_column(enc, nested, "empty()") + 6),
            json!({
                "signatures":[{"label":"def empty(): Int","parameters":[]}], "activeSignature":0
            })
        );
        assert_eq!(
            query(&mut client, 2, token_column(enc, nested, ", false") + 1),
            expected("n: Int", "b: Boolean", 1)
        );
        client.edit(B, 2, range(1, start, start + "42, false".len()), "true, 7");
        client.diagnostics(B, 2, json!([]));
        assert_eq!(
            query(&mut client, 1, start + 5),
            expected("b: Boolean", "n: Int", 1)
        );
        client.edit(B, 3, range(4, 24, 25), "false");
        client.diagnostics(B, 3, json!([{
            "range":range(4,24,29), "severity":1, "source":"dotty",
            "code":"typer.application_argument_type_mismatch", "message":"Expected Int, found Boolean"
        }]));
        assert_eq!(query(&mut client, 4, 24), Value::Null);
        assert_eq!(
            query(&mut client, 1, start),
            expected("b: Boolean", "n: Int", 0)
        );
        client.shutdown();
    }
}

const PICK_OVERLOADS: &str = "class Ops { def pick(a: Int, b: Boolean, n: Int, tail: Boolean): Int = n; def pick(a: Int, b: Boolean, flag: Boolean, tail: Int): Int = tail }";

fn pick_signature(third: &str, tail: &str) -> Value {
    json!({
        "label":format!("def pick(a: Int, b: Boolean, {third}, {tail}): Int"),
        "parameters":[{"label":"a: Int"},{"label":"b: Boolean"},{"label":third},{"label":tail}]
    })
}

fn expect_missing_argument(client: &mut Client, version: i32) {
    expect_syntax_diagnostic(client, version, "parser.expression.missing_argument")
}

fn expect_syntax_diagnostic(client: &mut Client, version: i32, code: &str) {
    let Message::Notification(n) = client.receive() else {
        panic!("syntax diagnostics")
    };
    assert_eq!(n.method, "textDocument/publishDiagnostics");
    assert_eq!(n.params["uri"], B);
    assert_eq!(n.params["version"], version);
    assert!(
        n.params["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["code"] == code)
    );
}

#[test]
fn incomplete_signature_help_narrows_at_the_third_argument_and_commits_after_closing() {
    let line = "  def run(o: Ops): Int = /* 😀 */ o.pick(";
    let first = pick_signature("n: Int", "tail: Boolean");
    let second = pick_signature("flag: Boolean", "tail: Int");
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![A]);
        client.open(A, PICK_OVERLOADS);
        client.open(B, &format!("class Use {{\r\n{line}\r\n}}"));
        let start = token_column(enc, line, "pick(") + 5;
        let mut previous = "";
        for (i, (args, slot, options)) in [
            ("", 0, vec![&first, &second]),
            ("1, ", 1, vec![&first, &second]),
            ("1, true, ", 2, vec![&first, &second]),
            ("1, true, 2, ", 3, vec![&first]),
            ("1, true, false, ", 3, vec![&second]),
            ("true, ", 1, vec![]),
            ("1, true, 2, false)", 3, vec![&first]),
        ]
        .into_iter()
        .enumerate()
        {
            if i != 0 {
                client.edit(
                    B,
                    i as i32 + 1,
                    range(1, start, start + previous.len()),
                    args,
                );
            }
            let closed = args.ends_with(')');
            if closed {
                client.diagnostics(B, i as i32 + 1, json!([]));
            } else {
                expect_missing_argument(&mut client, i as i32 + 1);
            }
            let pos = start + args.len() - usize::from(closed);
            let help = client.request(
                "textDocument/signatureHelp",
                json!({"textDocument":{"uri":B},"position":{"line":1,"character":pos}}),
            );
            let expected = if options.is_empty() {
                Value::Null
            } else if closed {
                json!({"signatures":options,"activeParameter":slot,"activeSignature":0})
            } else {
                json!({"signatures":options,"activeParameter":slot})
            };
            assert_eq!(help, expected, "{enc} at {args:?}");
            let hover = client.hover(B, 1, start - 3);
            assert_eq!(hover.is_null(), !closed);
            previous = args;
        }
        client.shutdown();
    }
}

#[test]
fn editing_a_local_initializer_changes_signature_help_at_the_unchanged_call() {
    let local = "    /* 😀 */ val third = 2";
    for enc in ["utf-8", "utf-16"] {
        for (call, completion) in [
            ("    /* 😀 */ ops.pick(1, true, third, ", "false)"),
            (
                "    /* 😀 */ val result = ops.pick(1, true, third, ",
                "false); result",
            ),
        ] {
            let mut client = Client::start(enc, vec![A]);
            client.open(A, PICK_OVERLOADS);
            client.open(
                B,
                &format!(
                    "class Use {{
  def run(actual: Ops): Int = {{
    val ops = actual
{local}
{call}
  }}
}}"
                ),
            );
            let edit_start = token_column(enc, local, "2");
            let cursor = token_column(enc, call, "third, ") + "third, ".len();
            for (version, edit, expected) in [
                (1, None, pick_signature("n: Int", "tail: Boolean")),
                (
                    2,
                    Some(("2", "false")),
                    pick_signature("flag: Boolean", "tail: Int"),
                ),
                (
                    3,
                    Some(("false", "2")),
                    pick_signature("n: Int", "tail: Boolean"),
                ),
            ] {
                if let Some((old, new)) = edit {
                    client.edit(
                        B,
                        version,
                        range(3, edit_start, edit_start + old.len()),
                        new,
                    );
                }
                expect_missing_argument(&mut client, version);
                let help = client.request(
                    "textDocument/signatureHelp",
                    json!({"textDocument":{"uri":B},"position":{"line":4,"character":cursor}}),
                );
                assert_eq!(
                    help,
                    json!({"signatures":[expected],"activeParameter":3}),
                    "{enc}, revision {version}"
                );
            }
            client.edit(B, 4, range(4, cursor, cursor), completion);
            client.diagnostics(B, 4, json!([]));
            let end = cursor + "false".len();
            let committed = client.request(
                "textDocument/signatureHelp",
                json!({"textDocument":{"uri":B},"position":{"line":4,"character":end}}),
            );
            assert_eq!(
                committed,
                json!({
                    "signatures": [pick_signature("n: Int", "tail: Boolean")],
                    "activeParameter": 3,
                    "activeSignature": 0
                }),
                "{enc}: {call}"
            );
            client.shutdown();
        }
    }
}

#[test]
fn shadowing_a_bare_call_removes_signature_help_until_undo() {
    let methods = PICK_OVERLOADS.strip_suffix('}').unwrap();
    let prefix = "    /* 😀 */ val third = 2";
    let shadow = "; val pick = 0";
    let call = "    /* 😀 */ val result = pick(1, true, third, ";
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![]);
        client.open(
            B,
            &format!(
                "{methods}
  def run: Int = {{
{prefix}
{call}
  }}
}}"
            ),
        );
        let edit = token_column(enc, prefix, "2") + 1;
        let cursor = token_column(enc, call, "third, ") + "third, ".len();
        let expected =
            json!({"signatures":[pick_signature("n: Int", "tail: Boolean")],"activeParameter":3});
        expect_missing_argument(&mut client, 1);
        assert_eq!(client.signature_help(B, 3, cursor), expected);
        client.edit(B, 2, range(2, edit, edit), shadow);
        expect_missing_argument(&mut client, 2);
        assert_eq!(client.signature_help(B, 3, cursor), Value::Null);
        client.edit(B, 3, range(2, edit, edit + shadow.len()), "");
        expect_missing_argument(&mut client, 3);
        assert_eq!(client.signature_help(B, 3, cursor), expected);
        client.edit(B, 4, range(3, cursor, cursor), "false); result");
        client.diagnostics(B, 4, json!([]));
        assert_eq!(
            client.signature_help(B, 3, cursor + "false".len()),
            json!({"signatures":[pick_signature("n: Int", "tail: Boolean")],"activeParameter":3,"activeSignature":0})
        );
        client.shutdown();
    }
}

#[test]
fn changing_provider_visibility_refreshes_signature_help_in_an_unedited_document() {
    const OPS: &str = "file:///fixture/Ops.scala";
    let methods = format!("/* 😀 */ {PICK_OVERLOADS}");
    let line = "  def run(ops: Ops): Int = /* 😀 */ ops.pick(1, true, 2, ";
    let first = pick_signature("n: Int", "tail: Boolean");
    let second = pick_signature("flag: Boolean", "tail: Int");
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![OPS]);
        client.open(OPS, &methods);
        client.open(B, &format!("class Use {{\n{line}\n}}"));
        let edit = token_column(enc, &methods, "def pick");
        let before_third = token_column(enc, line, "true,") + "true,".len();
        let cursor = token_column(enc, line, "2, ") + "2, ".len();
        for version in 1..=3 {
            match version {
                2 => client.edit(OPS, version, range(0, edit, edit), "private "),
                3 => client.edit(OPS, version, range(0, edit, edit + "private ".len()), ""),
                _ => {}
            }
            expect_missing_argument(&mut client, 1);
            if version > 1 {
                client.diagnostics(OPS, version, json!([]));
            }
            let accessible = if version == 2 {
                vec![&second]
            } else {
                vec![&first, &second]
            };
            assert_eq!(
                client.signature_help(B, 1, before_third),
                json!({"signatures":accessible,"activeParameter":2})
            );
            let expected = if version == 2 {
                Value::Null
            } else {
                json!({"signatures":[&first],"activeParameter":3})
            };
            assert_eq!(
                client.signature_help(B, 1, cursor),
                expected,
                "{enc}, provider version {version}"
            );
        }
        client.shutdown();
    }
}

#[test]
fn named_signature_help_tracks_each_overload_through_edit_close_and_undo() {
    let methods = "class Ops { def pick(left: Int, right: Boolean): Int = left; def pick(right: Boolean, n: Int): Int = n }";
    let line = "  def run(o: Ops): Int = /* 😀 */ o.pick(";
    let signature = |a: &str, b: &str| json!({"label":format!("def pick({a}, {b}): Int"), "parameters":[{"label":a},{"label":b}]});
    let a = signature("left: Int", "right: Boolean");
    let b = signature("right: Boolean", "n: Int");
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![A]);
        client.open(A, methods);
        let mut previous = "right = ";
        client.open(B, &format!("class Use {{\r\n{line}{previous}\r\n}}"));
        let start = token_column(enc, line, "pick(") + 5;
        let mut named_a = a.clone();
        named_a["activeParameter"] = json!(1);
        let mut named_b = b.clone();
        named_b["activeParameter"] = json!(0);
        let alternatives = json!({"signatures":[named_a,named_b]});
        for (i, (args, expected)) in [
            ("right = ", alternatives.clone()),
            ("missing = ", Value::Null),
            ("right = ", alternatives.clone()),
            (
                "right = true, n = ",
                json!({"signatures":[b],"activeParameter":1}),
            ),
            (
                "right = true, left = ",
                json!({"signatures":[a],"activeParameter":0}),
            ),
            (
                "right = true, left = 9)",
                json!({"signatures":[a],"activeParameter":0,"activeSignature":0}),
            ),
            ("right = ", alternatives),
        ]
        .into_iter()
        .enumerate()
        {
            let version = i as i32 + 1;
            if i > 0 {
                client.edit(B, version, range(1, start, start + previous.len()), args);
            }
            let closed = args.ends_with(')');
            if closed {
                client.diagnostics(B, version, json!([]));
            } else {
                let Message::Notification(n) = client.receive() else {
                    panic!("expected diagnostics")
                };
                assert_eq!(n.method, "textDocument/publishDiagnostics");
                assert_eq!(n.params["uri"], B);
                assert_eq!(n.params["version"], version);
                assert!(
                    n.params["diagnostics"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .any(|d| d["code"] == "parser.expression.missing_assignment_rhs"),
                    "{}",
                    n.params
                );
            }
            let cursor = start + args.len() - usize::from(closed);
            assert_eq!(
                client.signature_help(B, 1, cursor),
                expected,
                "{enc}: {args}"
            );
            assert_eq!(client.hover(B, 1, start - 3).is_null(), !closed);
            previous = args;
        }
        client.shutdown();
    }
}

#[test]
fn removing_a_provider_default_invalidates_the_unchanged_named_call_until_undo() {
    const OPS: &str = "file:///fixture/Ops.scala";
    let method = "  /* 😀 */ def diff(left: Int = 9, right: Int = 4): Int = left - right";
    let use_site = "  def run(o: Ops): Int = /* 😀 */ o.diff(right = 4)";
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![OPS]);
        client.open(OPS, &format!("class Ops {{\r\n{method}\r\n}}"));
        client.open(B, &format!("class Use {{\r\n{use_site}\r\n}}"));
        client.diagnostics(B, 1, json!([]));
        let cursor = token_column(enc, use_site, "right = 4") + 8;
        let call = token_column(enc, use_site, "o.diff");
        let edit = token_column(enc, method, " = 9");
        let help = json!({"activeSignature":0,"activeParameter":1,"signatures":[{"label":"def diff(left: Int = …, right: Int = …): Int","parameters":[{"label":"left: Int = …"},{"label":"right: Int = …"}]}]});
        assert_eq!(client.signature_help(B, 1, cursor), help);
        client.edit(OPS, 2, range(1, edit, edit + 4), "");
        client.diagnostics(B,1,json!([{"range":range(1,call,call+"o.diff(right = 4)".len()),"severity":1,"source":"dotty","code":"typer.missing_required_argument","message":"Missing argument for parameter left"}]));
        client.diagnostics(OPS, 2, json!([]));
        assert_eq!(client.signature_help(B, 1, cursor), Value::Null);
        client.edit(OPS, 3, range(1, edit, edit), " = 9");
        client.diagnostics(B, 1, json!([]));
        client.diagnostics(OPS, 3, json!([]));
        assert_eq!(client.signature_help(B, 1, cursor), help);
        client.shutdown();
    }
}

#[test]
fn editing_the_operand_retargets_only_the_named_argument_label() {
    let provider = [
        "class A {",
        "  def pick(/* 😀 */ right: Int): Int = right",
        "  def pick(n: Int = 9, /* 😀 */ right: Boolean): Int = if (right) n else 0",
        "}",
    ];
    let caller = [
        "class B {",
        "  def run(a: A): Int = { /* 😀 */ val right = 4;",
        "    /* 😀 */ a.pick(right = right) }",
        "}",
    ];
    for encoding in ["utf-8", "utf-16"] {
        let mut client = Client::start(encoding, vec![A]);
        client.open(A, &provider.join("\n"));
        client.open(B, &caller.join("\n"));
        let col = |line: &str, token: &str| token_column(encoding, line, token);
        let local = col(caller[1], "right =");
        let init = col(caller[1], "4;");
        let label = col(caller[2], "right =");
        let rhs = col(caller[2], "right)");
        for (version, ty, literal, prev_len) in [
            (1, "Int", "4", 0),
            (2, "Boolean", "true", 1),
            (3, "Int", "4", 4),
        ] {
            if version != 1 {
                client.edit(B, version, range(1, init, init + prev_len), literal);
            }
            client.diagnostics(B, version, json!([]));
            for (line, formal_type, read) in [(1, "Int", "= right"), (2, "Boolean", "(right)")] {
                let decl = col(provider[line], "right:");
                let body = col(provider[line], read) + read.find("right").unwrap();
                let mut sites = vec![json!({"uri":A,"range":range(line,body,body+5)})];
                if formal_type == ty {
                    sites.push(json!({"uri":B,"range":range(2,label,label+5)}));
                    assert_eq!(client.references(B, 2, label, false), json!(sites));
                    let definition = client.request(
                        "textDocument/definition",
                        json!({"textDocument":{"uri":B},"position":{"line":2,"character":label+1}}),
                    );
                    assert_eq!(
                        definition,
                        json!([{"originSelectionRange":range(2,label,label+5),
                        "targetUri":A,"targetRange":range(line,decl,decl+7+ty.len()),
                        "targetSelectionRange":range(line,decl,decl+5)}])
                    );
                }
                assert_eq!(client.references(A, line, decl, false), json!(sites));
            }
            let definition = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":B},"position":{"line":2,"character":rhs+1}}),
            );
            assert_eq!(
                definition,
                json!([{"originSelectionRange":range(2,rhs,rhs+5),
                "targetUri":B,"targetRange":range(1,local-4,init+literal.len()),
                "targetSelectionRange":range(1,local,local+5)}])
            );
            let local_uses = json!([{"uri":B,"range":range(2,rhs,rhs+5)}]);
            assert_eq!(client.references(B, 1, local, false), local_uses);
            assert_eq!(client.references(B, 2, rhs, false), local_uses);
            for start in [label, rhs] {
                assert_eq!(
                    client.hover(B, 2, start),
                    json!({"range":range(2,start,start+5),
                    "contents":{"kind":"plaintext","value":format!("right: {ty}")}})
                );
            }
        }
        client.shutdown();
    }
}

#[test]
fn rejected_overloads_publish_one_diagnostic_with_negotiated_candidate_locations() {
    let provider = [
        "class A {",
        "  def pick(/* 😀 */ right: Int): Int = right",
        "  def pick(/* 😀 */ flag: Boolean): Int = if (flag) 1 else 0",
        "}",
    ];
    let caller = "class B { def run(o: A): Int = /* 😀 */ o.pick(right = true) }";
    for (encoding, related) in [("utf-8", true), ("utf-16", true), ("utf-16", false)] {
        let mut client = Client::start_configured(encoding, vec![A], Value::Null, related);
        client.open(A, &provider.join("\n"));
        client.open(B, caller);
        let col = |line: &str, token: &str| token_column(encoding, line, token);
        let start = col(caller, "o.pick");
        let label = col(caller, "right =");
        let rhs = col(caller, "true");
        let int = col(provider[1], "right:");
        let flag = col(provider[2], "flag:");
        let pick = col(provider[2], "pick");
        let mut diagnostic = json!({"severity":1,"source":"dotty","code":"typer.no_applicable_overload","message":"No overload accepts these arguments","range":range(0,start,rhs+5)});
        if related {
            let location = |uri, line, start, len, msg| json!({"location":{"uri":uri,"range":range(line,start,start+len)},"message":msg});
            diagnostic["relatedInformation"] = json!([
                location(B, 0, rhs, 4, "Expected Int, found Boolean"),
                location(A, 1, int, 5, "Expected Int, found Boolean"),
                location(B, 0, label, 5, "Unknown parameter right"),
                location(A, 2, pick, 4, "Unknown parameter right"),
            ]);
        }
        let jump = json!({"textDocument":{"uri":B},"position":{"line":0,"character":label+1}});
        client.diagnostics(B, 1, json!([diagnostic]));
        assert_eq!(
            client.request("textDocument/definition", jump.clone()),
            Value::Null
        );
        client.edit(B, 2, range(0, label, label + 5), "flag");
        client.diagnostics(B, 2, json!([]));
        assert_eq!(
            client.request("textDocument/definition", jump.clone()),
            json!([{
            "originSelectionRange":range(0,label,label+4),"targetUri":A,
            "targetRange":range(2,flag,flag+13),"targetSelectionRange":range(2,flag,flag+4)}])
        );
        client.edit(B, 3, range(0, label, label + 4), "right");
        client.diagnostics(B, 3, json!([diagnostic]));
        assert_eq!(client.request("textDocument/definition", jump), Value::Null);
        client.shutdown();
    }
}

#[test]
fn named_constructor_signature_and_definition_survive_duplicate_label_repair() {
    let provider = "class Pair(left: Int, /* 😀 */ right: Int)";
    let text =
        "class Use { def make(right: Int): Pair = /* 😀 */ new Pair(right = right, left = 9) }";
    for encoding in ["utf-8", "utf-16"] {
        let mut client = Client::start(encoding, vec![A]);
        client.open(A, provider);
        client.open(B, text);
        client.diagnostics(B, 1, json!([]));
        let col = |s| token_column(encoding, text, s);
        let first = col("right =");
        let second = col("left =");
        let rhs = col("right,");
        let formal = token_column(encoding, provider, "right:");
        for version in [1, 3] {
            if version == 3 {
                client.edit(B, 3, range(0, first, first + 4), "right");
                client.diagnostics(B, 3, json!([]));
            }
            for (cursor, active) in [(first, 1), (rhs, 1), (second, 0)] {
                assert_eq!(
                    client.signature_help(B, 0, cursor),
                    json!({
                        "signatures":[{"label":"new Pair(left: Int, right: Int)",
                        "parameters":[{"label":"left: Int"},{"label":"right: Int"}]}],
                        "activeSignature":0,"activeParameter":active
                    })
                );
            }
            for (cursor, target, start) in [(first, A, formal), (rhs, B, col("right:"))] {
                let def = client.request(
                    "textDocument/definition",
                    json!({"textDocument":{"uri":B},"position":{"line":0,"character":cursor}}),
                );
                assert_eq!(def[0]["targetUri"], target);
                assert_eq!(def[0]["targetSelectionRange"], range(0, start, start + 5));
            }
            assert_eq!(client.hover(B, 0, first)["contents"]["value"], "right: Int");
            assert_eq!(
                client.references(A, 0, formal, false),
                json!([{"uri":B,"range":range(0,first,first+5)}])
            );
            if version == 1 {
                client.edit(B, 2, range(0, first, first + 5), "left");
                client.diagnostics(B, 2, json!([{"range":range(0,second-1,second+3),
                    "severity":1,"source":"dotty","code":"typer.duplicate_named_argument","message":"Parameter supplied twice"}]));
                assert_eq!(client.signature_help(B, 0, first), Value::Null);
                assert_eq!(client.references(A, 0, formal, false), json!([]));
            }
        }
        client.shutdown();
    }
}

#[test]
fn editing_a_constructor_field_to_val_preserves_named_allocation_and_reads() {
    const PROVIDER: &str = "class Counter(seed: Int, val id: Int, /* 😀 */ var count: Int)";
    let lines = [
        "class Use {",
        "  def make(count: Int): Counter = /* 😀 */ new Counter(count = count, seed = 9, id = 2)",
        "  def read(c: Counter): Int = /* 😀 */ c.count",
        "  def write(c: Counter): Unit = /* 😀 */ c.count = 7",
        "}",
    ];
    for encoding in ["utf-8", "utf-16"] {
        let mut client = Client::start(encoding, vec![]);
        client.open(A, PROVIDER);
        client.diagnostics(A, 1, json!([]));
        client.open(B, &lines.join("\n"));
        let col = |line, token| token_column(encoding, line, token);
        let modifier = col(PROVIDER, "var");
        let decl = col(PROVIDER, "count:");
        let first = col(lines[1], "count =");
        let rhs = col(lines[1], "count,");
        let read = col(lines[2], "c.count") + 2;
        let write = col(lines[3], "c.count") + 2;
        for (version, keyword) in [(1, "var"), (2, "val"), (3, "var")] {
            if version > 1 {
                client.edit(A, version, range(0, modifier, modifier + 3), keyword);
            }
            client.diagnostics(A, version, json!([]));
            let mutable = keyword == "var";
            let problems = if mutable {
                json!([])
            } else {
                json!([{
                    "range":range(3,write-2,write+5),"severity":1,"source":"dotty",
                    "message":"Cannot assign to an immutable value"
                }])
            };
            client.diagnostics(B, 1, problems);
            for (cursor, active) in [
                (first, 2),
                (col(lines[1], "seed ="), 0),
                (col(lines[1], "id ="), 1),
            ] {
                let sig = client.signature_help(B, 1, cursor);
                assert_eq!(sig["activeParameter"], active);
                assert_eq!(
                    sig["signatures"][0]["label"],
                    format!("new Counter(seed: Int, val id: Int, {keyword} count: Int)")
                );
            }
            for (line, cursor, uri, start) in [
                (1, first, A, decl),
                (2, read, A, decl),
                (1, rhs, B, col(lines[1], "count:")),
            ] {
                let def = client.request(
                    "textDocument/definition",
                    json!({"textDocument":{"uri":B},"position":{"line":line,"character":cursor}}),
                );
                assert_eq!(def[0]["targetUri"], uri);
                assert_eq!(
                    def[0]["targetSelectionRange"],
                    range(if uri == A { 0 } else { 1 }, start, start + 5)
                );
            }
            let mut uses = vec![
                json!({"uri":B,"range":range(1,first,first+5)}),
                json!({"uri":B,"range":range(2,read,read+5)}),
            ];
            if mutable {
                uses.push(json!({"uri":B,"range":range(3,write,write+5)}));
            }
            assert_eq!(client.references(A, 0, decl, false), json!(uses));
        }
        client.shutdown();
    }
}

const PARENT: &str = "class Base(val id: Int, /* 😀 */ var count: Int)";
const CHILD: &str =
    "class Child(id: Int, initial: Int) extends /* 😀 */ Base(count = initial, id = id)";

#[test]
fn parent_signature_and_definitions_follow_formals_in_both_encodings() {
    for encoding in ["utf-8", "utf-16"] {
        let mut client = Client::start(encoding, vec![A]);
        client.open(A, PARENT);
        client.open(B, CHILD);
        client.diagnostics(B, 1, json!([]));
        let col = |text, token| token_column(encoding, text, token);
        for (cursor, ordinal) in [(col(CHILD, "count ="), 1), (col(CHILD, "id ="), 0)] {
            assert_eq!(
                client.signature_help(B, 0, cursor),
                json!({
                    "signatures":[{"label":"extends Base(val id: Int, var count: Int)",
                    "parameters":[{"label":"val id: Int"},{"label":"var count: Int"}]}],
                    "activeSignature":0,"activeParameter":ordinal
                })
            );
        }
        for (cursor, uri, start) in [
            (col(CHILD, "id ="), A, col(PARENT, "id:")),
            (col(CHILD, "id)"), B, col(CHILD, "id:")),
        ] {
            let def = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":B},"position":{"line":0,"character":cursor}}),
            );
            assert_eq!(def[0]["targetUri"], uri);
            assert_eq!(def[0]["targetSelectionRange"], range(0, start, start + 2));
            assert_eq!(
                client.references(uri, 0, start, false),
                json!([{"uri": B, "range": range(0, cursor, cursor + 2)}])
            );
        }
        client.shutdown();
    }
}

#[test]
fn parent_label_diagnostic_tracks_a_provider_rename_and_consumer_repair() {
    for encoding in ["utf-8", "utf-16"] {
        let mut client = Client::start(encoding, vec![A]);
        client.open(A, PARENT);
        client.open(B, CHILD);
        client.diagnostics(B, 1, json!([]));
        let formal = token_column(encoding, PARENT, "count:");
        let label = token_column(encoding, CHILD, "count =");
        let definition = json!({"textDocument":{"uri":B},"position":{"line":0,"character":label}});
        client.edit(A, 2, range(0, formal, formal + 5), "total");
        client.diagnostics(A, 2, json!([]));
        client.diagnostics(
            B,
            1,
            json!([{
                "severity":1,"source":"dotty","code":"typer.unknown_named_argument",
                "message":"The selected clause has no parameter with this name.",
                "range":range(0,label,label+5)
            }]),
        );
        assert_eq!(client.signature_help(B, 0, label), Value::Null);
        assert_eq!(
            client.request("textDocument/definition", definition.clone()),
            Value::Null
        );
        assert_eq!(client.references(A, 0, formal, false), json!([]));

        client.edit(B, 2, range(0, label, label + 5), "total");
        client.diagnostics(A, 2, json!([]));
        client.diagnostics(B, 2, json!([]));
        let sig = client.signature_help(B, 0, label);
        assert_eq!(sig["activeParameter"], 1);
        assert_eq!(
            sig["signatures"][0]["label"],
            "extends Base(val id: Int, var total: Int)"
        );
        let def = client.request("textDocument/definition", definition);
        assert_eq!(def[0]["targetUri"], A);
        assert_eq!(def[0]["targetSelectionRange"], range(0, formal, formal + 5));
        assert_eq!(
            client.references(A, 0, formal, false),
            json!([{"uri": B, "range":range(0,label,label+5)}])
        );
        client.shutdown();
    }
}

#[test]
fn unfinished_constructor_help_tracks_label_provider_and_repaired_call() {
    for encoding in ["utf-8", "utf-16"] {
        for (prefix, use_name, close) in [
            (
                "class Use { def make(id: Int, initial: Int): Base = /* 😀 */ new Base(",
                "new",
                ") }",
            ),
            (
                "class Child(id: Int, initial: Int) extends /* 😀 */ Base(",
                "extends",
                ")",
            ),
        ] {
            let mut client = Client::start(encoding, vec![A]);
            client.open(A, PARENT);
            client.open(B, prefix);
            expect_missing_argument(&mut client, 1);
            let start = token_column(encoding, prefix, "Base(") + 5;
            let expected = |name, slot| {
                json!({
                    "signatures":[{"label":format!("{use_name} Base(val id: Int, var {name}: Int)"),
                        "parameters":[{"label":"val id: Int"},{"label":format!("var {name}: Int")}]}],
                    "activeParameter":slot
                })
            };
            assert_eq!(client.signature_help(B, 0, start), expected("count", 0));
            let label = "count = ";
            let end = start + label.len();
            client.edit(B, 2, range(0, start, start), label);
            expect_syntax_diagnostic(&mut client, 2, "parser.expression.missing_assignment_rhs");
            assert_eq!(client.signature_help(B, 0, end), expected("count", 1));
            let formal = token_column(encoding, PARENT, "count:");
            client.edit(A, 2, range(0, formal, formal + 5), "total");
            client.diagnostics(A, 2, json!([]));
            expect_syntax_diagnostic(&mut client, 2, "parser.expression.missing_assignment_rhs");
            assert_eq!(client.signature_help(B, 0, end), Value::Null);
            client.edit(B, 3, range(0, start, start + 5), "total");
            client.diagnostics(A, 2, json!([]));
            expect_syntax_diagnostic(&mut client, 3, "parser.expression.missing_assignment_rhs");
            assert_eq!(client.signature_help(B, 0, end), expected("total", 1));
            let jump = json!({"textDocument":{"uri":B},"position":{"line":0,"character":start}});
            assert_eq!(
                client.request("textDocument/definition", jump.clone()),
                Value::Null
            );
            client.edit(
                B,
                4,
                range(0, end, end),
                &format!("initial, id = id{close}"),
            );
            client.diagnostics(A, 2, json!([]));
            client.diagnostics(B, 4, json!([]));
            let mut checked = expected("total", 1);
            checked["activeSignature"] = json!(0);
            assert_eq!(client.signature_help(B, 0, start), checked);
            let target = client.request("textDocument/definition", jump);
            assert_eq!(target[0]["targetUri"], A);
            assert_eq!(
                target[0]["targetSelectionRange"],
                range(0, formal, formal + 5)
            );
            client.shutdown();
        }
    }
}

#[test]
fn structural_type_hovers_and_signature_help_follow_source_edits_in_both_encodings() {
    let lines = [
        "class Box[T]",
        "class Ops {",
        "  def keep(x: Box[Int]): Box[Int] = x",
        "  def identity[T](x: T): T = x",
        "  def choose(flag: Boolean): Int | Boolean = if flag then 1 else false",
        "  def meet(x: Box[Int] & Ops): Int = 0",
        "  def run(x: Box[Int]): Box[Int] = /* 😀 */ keep(x)",
        "}",
    ];
    for encoding in ["utf-8", "utf-16"] {
        let mut client = Client::start(encoding, vec![]);
        client.open(
            A,
            &lines.join(
                "
",
            ),
        );
        client.diagnostics(A, 1, json!([]));
        assert_eq!(
            client.hover(A, 3, 6)["contents"]["value"],
            "def identity[T >: Nothing <: Any](x: T): T"
        );
        assert_eq!(
            client.hover(A, 4, 6)["contents"]["value"],
            "def choose(flag: Boolean): (Int | Boolean)"
        );
        assert_eq!(
            client.hover(A, 5, 6)["contents"]["value"],
            "def meet(x: (Box[Int] & Ops)): Int"
        );
        for (version, argument) in [(1, "Int"), (2, "Boolean")] {
            let current: Vec<_> = lines
                .iter()
                .map(|line| line.replace("Box[Int]", &format!("Box[{argument}]")))
                .collect();
            if version == 2 {
                client.edit(
                    A,
                    2,
                    json!({"start":{"line":0,"character":0},"end":{"line":7,"character":1}}),
                    &current.join(
                        "
",
                    ),
                );
                client.diagnostics(A, 2, json!([]));
            }
            let start = token_column(encoding, &current[6], "keep");
            let hover = client.hover(A, 6, start);
            assert_eq!(hover["range"], range(6, start, start + 4));
            let label = format!("def keep(x: Box[{argument}]): Box[{argument}]");
            assert_eq!(hover["contents"]["value"], label);
            let signature = client.signature_help(A, 6, start + 5);
            assert_eq!(signature["signatures"][0]["label"], label);
            assert_eq!(
                signature["signatures"][0]["parameters"][0]["label"],
                format!("x: Box[{argument}]")
            );
            assert_eq!(signature["activeParameter"], 0);
        }
        client.shutdown();
    }
}

#[test]
fn multi_clause_signatures_navigation_and_edits_use_the_selected_overload_in_both_encodings() {
    let methods = [
        "class A {",
        "  def add(a: Int)(b: Int, c: Int)(using d: Int): Int = a + b + c + d",
        "  def add(a: Boolean)(b: Int, c: Int)(using d: Int): Int = b + c + d",
        "  def empty()()(x: Int): Int = x",
        "}",
    ];
    let run = "  def run(a: A): Int = /* 😀 */ a.add(1)(2, 3)(using 4)";
    let nested = "  def nested(a: A): Int = a.add(1)(a.empty()()(2), 3)(using 4)";
    let bad = "  def bad(a: A): Int = a.add(1)(false, 3)(using 4)";
    let expected = |first: &str, active| {
        json!({
            "signatures":[{
                "label":format!("def add(a: {first})(b: Int, c: Int)(using d: Int): Int"),
                "parameters":[{"label":format!("a: {first}")},{"label":"b: Int"},{"label":"c: Int"},{"label":"d: Int"}]
            }], "activeSignature":0,"activeParameter":active
        })
    };
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![A]);
        client.open(A, &methods.join("\n"));
        client.open(B, &format!("class B {{\n{run}\n{nested}\n{bad}\n}}"));
        let bad_start = token_column(enc, bad, "false");
        client.diagnostics(B, 1, json!([{
            "range":range(3,bad_start,bad_start+5),"severity":1,"source":"dotty",
            "code":"typer.application_argument_type_mismatch","message":"Expected Int, found Boolean"
        }]));
        for (token, active) in [("1)", 0), ("2,", 1), ("3)", 2), ("4)", 3)] {
            assert_eq!(
                client.signature_help(B, 1, token_column(enc, run, token)),
                expected("Int", active)
            );
        }
        assert_eq!(client.signature_help(B, 3, bad_start), Value::Null);
        assert_eq!(
            client.hover(B, 1, token_column(enc, run, "add"))["contents"]["value"],
            "def add(a: Int)(b: Int, c: Int)(using d: Int): Int"
        );
        for (line, formal, read_token) in [(1, "d: Int", "+ d"), (2, "d: Int", "+ d")] {
            let declaration = token_column(enc, methods[line], formal);
            let read = token_column(enc, methods[line], read_token) + 2;
            assert_eq!(
                client.references(A, line, read, true),
                json!([
                    {"uri":A,"range":range(line,declaration,declaration+1)},
                    {"uri":A,"range":range(line,read,read+1)}
                ])
            );
            assert_eq!(
                client.request(
                    "textDocument/definition",
                    json!({
                        "textDocument":{"uri":A},"position":{"line":line,"character":read}
                    })
                ),
                json!([{
                    "originSelectionRange":range(line,read,read+1),"targetUri":A,
                    "targetRange":range(line,declaration,declaration+formal.len()),
                    "targetSelectionRange":range(line,declaration,declaration+1)
                }])
            );
        }
        let empty = token_column(enc, nested, "empty()()");
        for offset in [6, 8] {
            // No later parameter is highlighted while the cursor is inside `()`.
            assert_eq!(
                client.signature_help(B, 2, empty + offset),
                json!({
                    "signatures":[{"label":"def empty()()(x: Int): Int","parameters":[]}],"activeSignature":0
                })
            );
        }
        assert_eq!(
            client.signature_help(B, 2, empty + 10),
            json!({
                "signatures":[{"label":"def empty()()(x: Int): Int","parameters":[{"label":"x: Int"}]}],
                "activeSignature":0,"activeParameter":0
            })
        );
        assert_eq!(
            client.signature_help(B, 2, token_column(enc, nested, ", 3") + 2),
            expected("Int", 2)
        );
        client.edit(B, 2, range(3, bad_start, bad_start + 5), "2");
        client.diagnostics(B, 2, json!([]));
        assert_eq!(client.signature_help(B, 3, bad_start), expected("Int", 1));
        let first = token_column(enc, run, "1)");
        client.edit(B, 3, range(1, first, first + 1), "true");
        client.diagnostics(B, 3, json!([]));
        let edited = run.replace("add(1)", "add(true)");
        assert_eq!(
            client.hover(B, 1, token_column(enc, &edited, "add"))["contents"]["value"],
            "def add(a: Boolean)(b: Int, c: Int)(using d: Int): Int"
        );
        assert_eq!(
            client.signature_help(B, 1, token_column(enc, &edited, "4)")),
            expected("Boolean", 3)
        );
        client.shutdown();
    }
}

#[test]
fn generic_call_hover_and_signature_help_keep_each_use_concrete_across_edits() {
    let methods = [
        "class Ops {",
        "  def id[T](x: T): T = x",
        "  def keep[T](a: T)(b: Int, c: Int)(using d: Int): T = a",
        "  def choose[T <: Int](x: T): T = x",
        "  def choose(x: Boolean): Int = 0",
        "}",
    ];
    let run = "  def run(o: Ops): Int = /* 😀 */ o.id(42)";
    let explicit = "  def explicit(o: Ops): Int = o.id[Int](7)";
    let curried = "  def curried(o: Ops): Int = o.keep(8)(2, 3)(using 4)";
    let chosen = "  def chosen(o: Ops): Int = o.choose(9)";
    let other = "  def other(o: Ops): Int = o.choose(true)";
    let id_help = |ty: &str| {
        json!({"signatures":[{
        "label":format!("def id[{ty}](x: {ty}): {ty}"),"parameters":[{"label":format!("x: {ty}")}]
    }],"activeSignature":0,"activeParameter":0})
    };
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![A]);
        client.open(A, &methods.join("\n"));
        client.open(
            B,
            &format!("class Use {{\n{run}\n{explicit}\n{curried}\n{chosen}\n{other}\n}}"),
        );
        client.diagnostics(B, 1, json!([]));
        assert_eq!(
            client.hover(A, 1, 6)["contents"]["value"],
            "def id[T >: Nothing <: Any](x: T): T"
        );
        let column = token_column(enc, run, "id(42)");
        assert_eq!(
            client.hover(B, 1, column),
            json!({"range":range(1,column,column+2),"contents":{"kind":"plaintext","value":"def id[Int](x: Int): Int"}})
        );
        assert_eq!(
            client.signature_help(B, 1, token_column(enc, run, "42")),
            id_help("Int")
        );
        assert_eq!(
            client.signature_help(B, 2, token_column(enc, explicit, "7)")),
            id_help("Int")
        );
        let written = token_column(enc, explicit, "id[Int]");
        assert_eq!(
            client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":B},"position":{"line":2,"character":written}})
            ),
            json!([{
                "originSelectionRange":range(2,written,written+2),"targetUri":A,"targetSelectionRange":range(1,6,8),"targetRange":range(1,2,methods[1].len())
            }])
        );
        assert_eq!(
            client.references(A, 1, 6, true),
            json!([
                {"uri":A,"range":range(1,6,8)},
                {"uri":B,"range":range(1,column,column+2)},
                {"uri":B,"range":range(2,written,written+2)}
            ])
        );
        for (token, active) in [("8)", 0), ("2,", 1), ("3)", 2), ("4)", 3)] {
            assert_eq!(
                client.signature_help(B, 3, token_column(enc, curried, token)),
                json!({
                    "signatures":[{"label":"def keep[Int](a: Int)(b: Int, c: Int)(using d: Int): Int", "parameters":[{"label":"a: Int"},{"label":"b: Int"},{"label":"c: Int"},{"label":"d: Int"}]}],"activeSignature":0,"activeParameter":active
                })
            );
        }
        assert_eq!(
            client.hover(B, 4, token_column(enc, chosen, "choose"))["contents"]["value"],
            "def choose[Int](x: Int): Int"
        );
        assert_eq!(
            client.hover(B, 5, token_column(enc, other, "choose"))["contents"]["value"],
            "def choose(x: Boolean): Int"
        );
        let start = token_column(enc, run, "Int =");
        let end = if enc == "utf-8" {
            run.len()
        } else {
            run.encode_utf16().count()
        };
        client.edit(B, 2, range(1, start, end), "Boolean = /* 😀 */ o.id(true)");
        client.diagnostics(B, 2, json!([]));
        let edited = run.replace("Int =", "Boolean =").replace("42)", "true)");
        let column = token_column(enc, &edited, "id(true)");
        assert_eq!(
            client.hover(B, 1, column)["contents"]["value"],
            "def id[Boolean](x: Boolean): Boolean"
        );
        assert_eq!(
            client.signature_help(B, 1, token_column(enc, &edited, "true)")),
            id_help("Boolean")
        );
        assert_eq!(
            client.signature_help(B, 2, token_column(enc, explicit, "7)")),
            id_help("Int")
        );
        assert_eq!(
            client.hover(A, 1, 6)["contents"]["value"],
            "def id[T >: Nothing <: Any](x: T): T"
        );
        client.shutdown();
    }
}

#[test]
fn generic_argument_and_bound_diagnostics_disappear_after_repair_in_both_encodings() {
    let methods = "class Ops { def id[T](x: T): T = x; def only[T <: Int](x: T): T = x }";
    let good = "  def good(o: Ops): Int = o.id(7)";
    for (expression, repair, site, message, code) in [
        (
            "o.id[Int](false)",
            "o.id[Int](42)",
            "false",
            "Expected Int, found Boolean",
            Some("typer.application_argument_type_mismatch"),
        ),
        (
            "o.only[Boolean](false)",
            "o.only[Int](42)",
            "Boolean",
            "Type argument violates its declared bound",
            None,
        ),
    ] {
        for enc in ["utf-8", "utf-16"] {
            let mut client = Client::start(enc, vec![A]);
            let bad = format!("  def bad(o: Ops): Int = /* 😀 */ {expression}");
            client.open(A, methods);
            client.open(B, &format!("class Use {{\n{good}\n{bad}\n}}"));
            let start = token_column(enc, &bad, site);
            let mut diagnostic = json!({"range":range(2,start,start+site.len()),"severity":1,"source":"dotty","message":message});
            if let Some(code) = code {
                diagnostic["code"] = json!(code);
            }
            client.diagnostics(B, 1, json!([diagnostic]));
            let method = token_column(
                enc,
                &bad,
                if expression.contains("only") {
                    "only["
                } else {
                    "id["
                },
            );
            assert_eq!(client.hover(B, 2, method), Value::Null);
            let argument = token_column(enc, &bad, "false");
            assert_eq!(client.signature_help(B, 2, argument), Value::Null);
            assert_eq!(
                client.hover(B, 1, token_column(enc, good, "id(7)"))["contents"]["value"],
                "def id[Int](x: Int): Int"
            );
            let edit = token_column(enc, &bad, expression);
            let end = if enc == "utf-8" {
                bad.len()
            } else {
                bad.encode_utf16().count()
            };
            client.edit(B, 2, range(2, edit, end), repair);
            client.diagnostics(B, 2, json!([]));
            let repaired = bad.replace(expression, repair);
            let result = client.signature_help(B, 2, token_column(enc, &repaired, "42)"));
            assert_eq!(result["activeParameter"], 0);
            assert_eq!(
                result["signatures"][0]["parameters"],
                json!([{"label":"x: Int"}])
            );
            assert_eq!(
                client.hover(B, 2, method)["contents"]["value"],
                if expression.contains("only") {
                    "def only[Int](x: Int): Int"
                } else {
                    "def id[Int](x: Int): Int"
                }
            );
            client.shutdown();
        }
    }
}

#[test]
fn unfinished_chains_keep_full_signatures_and_revisit_completed_arguments_across_edits() {
    let methods = "class Ops { def add(a: Int)(b: Int, c: Int)(using d: Int): Int = a + b + c + d; def add(a: Boolean)(b: Int, c: Int)(using d: Int): Int = b + c + d; def value(n: Int): Int = n; def empty()()(x: Int): Int = x }";
    let add = |first: &str| {
        json!({
            "label":format!("def add(a: {first})(b: Int, c: Int)(using d: Int): Int"),
            "parameters":[{"label":format!("a: {first}")},{"label":"b: Int"},{"label":"c: Int"},{"label":"d: Int"}]
        })
    };
    let int = add("Int");
    let boolean = add("Boolean");
    let nested = json!({"label":"def value(n: Int): Int","parameters":[{"label":"n: Int"}]});
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![A]);
        client.open(A, methods);
        let mut previous = String::new();
        for (i, (expression, slot, options)) in [
            ("o.add(", Some(0), vec![&int, &boolean]),
            ("o.add(1)(", Some(1), vec![&int]),
            ("o.add(1)(2, ", Some(2), vec![&int]),
            ("o.add(1)(2,3)(using ", Some(3), vec![&int]),
            ("o.add(o.value(7))(2, ", Some(2), vec![&int]),
            ("o.add(1,2)(", None, vec![]),
            ("o.add(1)(2,3)(using 4)", Some(3), vec![&int]),
        ]
        .into_iter()
        .enumerate()
        {
            let line = format!("  def run(o: Ops): Int = /* 😀 */ {expression}");
            if i == 0 {
                client.open(B, &format!("class Use {{\r\n{line}\r\n}}"));
            } else {
                let length = if enc == "utf-8" {
                    previous.len()
                } else {
                    previous.encode_utf16().count()
                };
                client.edit(B, i as i32 + 1, range(1, 0, length), &line);
            }
            let closed = i == 6;
            if closed {
                client.diagnostics(B, i as i32 + 1, json!([]));
            } else {
                expect_missing_argument(&mut client, i as i32 + 1);
            }
            let start = token_column(enc, &line, expression);
            let cursor = start + expression.len() - usize::from(closed);
            let expected = if options.is_empty() {
                Value::Null
            } else if closed {
                json!({"signatures":options,"activeParameter":slot,"activeSignature":0})
            } else {
                json!({"signatures":options,"activeParameter":slot})
            };
            assert_eq!(
                client.signature_help(B, 1, cursor),
                expected,
                "{enc}: {expression}"
            );
            if i > 0 && i != 5 {
                let earlier = start + expression.find('(').unwrap() + 1;
                let mut expected = json!({"signatures":[int],"activeParameter":0});
                if closed {
                    expected["activeSignature"] = json!(0);
                }
                assert_eq!(client.signature_help(B, 1, earlier), expected);
            }
            if i == 4 {
                assert_eq!(
                    client.signature_help(B, 1, start + expression.find("7)").unwrap()),
                    json!({"signatures":[nested],"activeParameter":0})
                );
            }
            assert_eq!(client.hover(B, 1, start + 2).is_null(), !closed);
            previous = line;
        }
        client.shutdown();
    }
}

#[test]
fn unfinished_empty_lists_do_not_highlight_a_parameter_from_a_later_clause() {
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![A]);
        client.open(A, "class Ops { def empty()()(x: Int): Int = x }");
        let mut previous = String::new();
        for (i, expression) in ["o.empty(", "o.empty()(", "o.empty()()(", "o.empty()()(7)"]
            .into_iter()
            .enumerate()
        {
            let line = format!("  def run(o: Ops): Int = /* 😀 */ {expression}");
            if i == 0 {
                client.open(B, &format!("class Use {{\r\n{line}\r\n}}"));
            } else {
                let length = if enc == "utf-8" {
                    previous.len()
                } else {
                    previous.encode_utf16().count()
                };
                client.edit(B, i as i32 + 1, range(1, 0, length), &line);
            }
            let closed = i == 3;
            if closed {
                client.diagnostics(B, i as i32 + 1, json!([]));
            } else {
                expect_missing_argument(&mut client, i as i32 + 1);
            }
            let cursor =
                token_column(enc, &line, expression) + expression.len() - usize::from(closed);
            let mut expected =
                json!({"signatures":[{"label":"def empty()()(x: Int): Int","parameters":[]}]});
            if i >= 2 {
                expected["signatures"][0]["parameters"] = json!([{"label":"x: Int"}]);
                expected["activeParameter"] = json!(0);
            }
            if closed {
                expected["activeSignature"] = json!(0);
            }
            assert_eq!(
                client.signature_help(B, 1, cursor),
                expected,
                "{enc}: {expression}"
            );
            previous = line;
        }
        client.shutdown();
    }
}

#[test]
fn known_generic_prefixes_refresh_provisional_and_checked_signatures_in_both_encodings() {
    let methods = "class Ops { def keep[T](a: T)(b: T)(using c: Int): T = a; def id[T](x: T): T = x; def bounded[T <: Int](x: T): T = x }";
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![A]);
        client.open(A, methods);
        let mut previous = String::new();
        for (i, (expression, argument, active)) in [
            ("o.id[Int](", "Int", Some(0)),
            ("o.keep[Int](7)(", "Int", Some(1)),
            ("o.keep(7)(", "Int", Some(1)),
            ("o.keep(7)(8)(using ", "Int", Some(2)),
            ("o.keep(7)(8)(using 4)", "Int", Some(2)),
            ("o.keep(true)(false)(using 4)", "Boolean", Some(2)),
            ("o.keep[Int](false)(", "Int", None),
            ("o.bounded[Boolean](", "Boolean", None),
            ("o.keep(", "Int", None),
        ]
        .into_iter()
        .enumerate()
        {
            let line = format!("  def run(o: Ops): Any = /* 😀 */ {expression}");
            if i == 0 {
                client.open(B, &format!("class Use {{\r\n{line}\r\n}}"));
            } else {
                let length = if enc == "utf-8" {
                    previous.len()
                } else {
                    previous.encode_utf16().count()
                };
                client.edit(B, i as i32 + 1, range(1, 0, length), &line);
            }
            let closed = i == 4 || i == 5;
            if closed {
                client.diagnostics(B, i as i32 + 1, json!([]));
            } else {
                expect_missing_argument(&mut client, i as i32 + 1);
            }
            let cursor =
                token_column(enc, &line, expression) + expression.len() - usize::from(closed);
            let expected = if let Some(active) = active {
                let info = if i == 0 {
                    json!({"label":"def id[Int](x: Int): Int","parameters":[{"label":"x: Int"}]})
                } else {
                    json!({"label":format!("def keep[{argument}](a: {argument})(b: {argument})(using c: Int): {argument}"),"parameters":[{"label":format!("a: {argument}")},{"label":format!("b: {argument}")},{"label":"c: Int"}]})
                };
                let mut help = json!({"signatures":[info],"activeParameter":active});
                if closed {
                    help["activeSignature"] = json!(0);
                }
                help
            } else {
                Value::Null
            };
            assert_eq!(
                client.signature_help(B, 1, cursor),
                expected,
                "{enc}: {expression}"
            );
            // Rebuilding a recovered file must not lose the provider's typed declaration.
            assert_eq!(
                client.hover(A, 0, methods.find("keep").unwrap())["contents"]["value"],
                "def keep[T >: Nothing <: Any](a: T)(b: T)(using c: Int): T"
            );
            previous = line;
        }
        client.shutdown();
    }
}

fn recovered_call_reports(client: &mut Client, version: i32, extra: Vec<Value>) {
    let mut reports: Vec<_> = [
        "parser.expression.missing_argument",
        "parser.expected_token",
        "parser.template.expected_member_separator",
    ]
    .into_iter()
    .map(|code| {
        json!({
            "range":range(3,2,5),"severity":1,"source":"dotty","code":code,
            "message":format!("Parser diagnostic ({code})")
        })
    })
    .collect();
    reports.extend(extra);
    client.diagnostics(B, version, json!(reports));
}

#[test]
fn recovered_bodies_keep_sibling_navigation_and_the_third_document_across_edits() {
    const C: &str = "file:///fixture/C.scala";
    let value = "  def value(n: Int): Int = n";
    let provider =
        format!("class Ops {{\r\n{value}\r\n  def add(a: Int)(b: Int): Int = a + b\r\n}}");
    let before = "  def before(o: Ops): Int = /* 😀 */ o.value(7)";
    let after = "  def after(o: Ops): Int = /* 😀 */ o.value(8)";
    let caller = "  def read(u: Use, o: Ops): Int = /* 😀 */ u.before(o)";
    let line = "  def editing(o: Ops): Int = /* 😀 */ o.add(1)(2)";
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![A, C]);
        client.open(A, &provider);
        client.open(
            B,
            &format!("class Use {{\r\n{before}\r\n{line}\r\n{after}\r\n}}"),
        );
        client.diagnostics(B, 1, json!([]));
        client.open(C, &format!("class Entry {{\r\n{caller}\r\n}}"));
        client.diagnostics(B, 1, json!([]));
        let mut previous = line.to_owned();
        for (i, current) in [line.to_owned(), line.replace("(2)", "("), line.to_owned()]
            .into_iter()
            .enumerate()
        {
            if i > 0 {
                let length = if enc == "utf-8" {
                    previous.len()
                } else {
                    previous.encode_utf16().count()
                };
                client.edit(B, i as i32 + 1, range(2, 0, length), &current);
                if i == 1 {
                    recovered_call_reports(&mut client, 2, vec![]);
                } else {
                    client.diagnostics(B, 3, json!([]));
                }
            }
            for (row, text) in [(1, before), (3, after)] {
                let column = token_column(enc, text, "value");
                let hover = client.hover(B, row, column);
                assert_eq!(hover["contents"]["value"], "def value(n: Int): Int");
                assert_eq!(hover["range"], range(row, column, column + 5));
                let definition = client.request(
                    "textDocument/definition",
                    json!({"textDocument":{"uri":B},"position":{"line":row,"character":column}}),
                );
                let declaration = token_column(enc, value, "value");
                assert_eq!(definition[0]["targetUri"], A);
                assert_eq!(
                    definition[0]["targetSelectionRange"],
                    range(1, declaration, declaration + 5)
                );
                assert_eq!(
                    definition[0]["originSelectionRange"],
                    range(row, column, column + 5)
                );
            }
            assert_eq!(
                client.references(A, 1, token_column(enc, value, "value"), false),
                json!([
                    {"uri":B,"range":range(1,token_column(enc,before,"value"),token_column(enc,before,"value")+5)},
                    {"uri":B,"range":range(3,token_column(enc,after,"value"),token_column(enc,after,"value")+5)}
                ])
            );
            assert_eq!(
                client.hover(C, 1, token_column(enc, caller, "Use"))["contents"]["value"],
                "class Use"
            );
            let target=client.request("textDocument/definition",json!({"textDocument":{"uri":C},"position":{"line":1,"character":token_column(enc,caller,"before")}}));
            let before_name = token_column(enc, before, "before");
            assert_eq!(target[0]["targetUri"], B);
            assert_eq!(
                target[0]["targetSelectionRange"],
                range(1, before_name, before_name + 6)
            );
            let end = if enc == "utf-8" {
                current.len()
            } else {
                current.encode_utf16().count()
            };
            let mut help = json!({"signatures":[{"label":"def add(a: Int)(b: Int): Int","parameters":[{"label":"a: Int"},{"label":"b: Int"}]}],"activeParameter":1});
            if i != 1 {
                help["activeSignature"] = json!(0);
            }
            assert_eq!(client.signature_help(B, 2, end - usize::from(i != 1)), help);
            previous = current;
        }
        client.shutdown();
    }
}

#[test]
fn unavailable_inference_keeps_its_syntax_marker_and_an_independent_typer_error() {
    const C: &str = "file:///fixture/C.scala";
    let provider = "class Ops { def value(n: Int): Int = n; def add(a: Int)(b: Int): Int = a + b }";
    let before = "  def before(o: Ops): Int = o.value(7)";
    let editing = "  def editing(o: Ops) = /* 😀 */ o.add(1)(2)";
    let after = "  def after(o: Ops): Int = /* 😀 */ o.value(false)";
    let entry = "class Entry { def wait(u: Use, o: Ops) = u.editing(o); def read(u: Use, o: Ops): Int = u.before(o) }";
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![A, C]);
        client.open(A, provider);
        client.open(
            B,
            &format!("class Use {{\r\n{before}\r\n{editing}\r\n{after}\r\n}}"),
        );
        let bad = token_column(enc, after, "false");
        let independent = json!({"range":range(3,bad,bad+5),"severity":1,"source":"dotty","code":"typer.application_argument_type_mismatch","message":"Expected Int, found Boolean"});
        client.diagnostics(B, 1, json!([independent]));
        client.open(C, entry);
        client.diagnostics(B, 1, json!([independent]));
        let mut previous = editing.to_owned();
        for (i, current) in [editing.replace("(2)", "("), editing.to_owned()]
            .into_iter()
            .enumerate()
        {
            let length = if enc == "utf-8" {
                previous.len()
            } else {
                previous.encode_utf16().count()
            };
            client.edit(B, i as i32 + 2, range(2, 0, length), &current);
            if i == 0 {
                recovered_call_reports(&mut client, 2, vec![independent.clone()]);
            } else {
                client.diagnostics(B, 3, json!([independent]));
            }
            assert_eq!(
                client.hover(B, 1, token_column(enc, before, "value"))["contents"]["value"],
                "def value(n: Int): Int"
            );
            assert_eq!(
                client.hover(C, 0, entry.find("u.before").unwrap() + 2)["contents"]["value"],
                "def before(o: Ops): Int"
            );
            let hover = client.hover(C, 0, entry.find("u.editing").unwrap() + 2);
            assert_eq!(hover.is_null(), i == 0);
            previous = current;
        }
        client.shutdown();
    }
}

#[test]
fn generic_receiver_types_refresh_hover_signatures_and_diagnostics_without_losing_identity() {
    let methods = [
        "class Box[T](var value: T) {",
        "  def keep(x: T): T = x",
        "  def choose[U](x: T, y: U)(z: Int): T = x",
        "}",
    ];
    let number = "  def number(b: Box[Int]): Int = /* 😀 */ b.keep(7)";
    let truth = "  def truth(b: Box[Boolean]): Boolean = b.keep(true)";
    let explicit = "  def explicit(b: Box[Int]): Int = b.choose[Boolean](7,true)(1)";
    let inferred = "  def inferred(b: Box[Int]): Int = b.choose(7,true)(1)";
    let read = "  def read(b: Box[Int]): Int = b.value";
    let write = "  def write(b: Box[Int]): Unit = b.value = 8";
    let help = |ty: &str| json!({"signatures":[{"label":format!("def keep(x: {ty}): {ty}"),"parameters":[{"label":format!("x: {ty}")}]}],"activeSignature":0,"activeParameter":0});
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![A]);
        client.open(A, &methods.join("\r\n"));
        client.open(
            B,
            &[
                "class Use {",
                number,
                truth,
                explicit,
                inferred,
                read,
                write,
                "}",
            ]
            .join("\r\n"),
        );
        client.diagnostics(B, 1, json!([]));
        assert_eq!(
            client.hover(A, 1, 6)["contents"]["value"],
            "def keep(x: T): T"
        );
        assert_eq!(
            client.hover(A, 0, methods[0].find("value").unwrap())["contents"]["value"],
            "value: T"
        );
        for (line, text, ty, arg) in [(1, number, "Int", "7)"), (2, truth, "Boolean", "true)")] {
            let column = token_column(enc, text, "keep");
            assert_eq!(
                client.hover(B, line, column),
                json!({"contents":{"kind":"plaintext","value":format!("def keep(x: {ty}): {ty}")},"range":range(line,column,column+4)})
            );
            assert_eq!(
                client.signature_help(B, line, token_column(enc, text, arg)),
                help(ty)
            );
        }
        for (line, text) in [(3, explicit), (4, inferred)] {
            assert_eq!(
                client.hover(B, line, token_column(enc, text, "choose"))["contents"]["value"],
                "def choose[Boolean](x: Int, y: Boolean)(z: Int): Int"
            );
            assert_eq!(
                client.signature_help(B, line, token_column(enc, text, "true"))["signatures"][0]["label"],
                "def choose[Boolean](x: Int, y: Boolean)(z: Int): Int"
            );
        }
        for (line, text) in [(5, read), (6, write)] {
            assert_eq!(
                client.hover(B, line, token_column(enc, text, "value"))["contents"]["value"],
                "value: Int"
            );
        }
        let column = token_column(enc, number, "keep");
        assert_eq!(
            client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":B},"position":{"line":1,"character":column}})
            ),
            json!([{"originSelectionRange":range(1,column,column+4),"targetUri":A,"targetSelectionRange":range(1,6,10),"targetRange":range(1,2,methods[1].len())}])
        );
        let refs = json!([{"uri":A,"range":range(1,6,10)},{"uri":B,"range":range(1,column,column+4)},{"uri":B,"range":range(2,token_column(enc,truth,"keep"),token_column(enc,truth,"keep")+4)}]);
        assert_eq!(client.references(A, 1, 6, true), refs);
        let edited = number
            .replace("Box[Int]", "Box[Boolean]")
            .replace("): Int", "): Boolean")
            .replace("keep(7)", "keep(true)");
        let end = if enc == "utf-8" {
            number.len()
        } else {
            number.encode_utf16().count()
        };
        client.edit(B, 2, range(1, 0, end), &edited);
        client.diagnostics(B, 2, json!([]));
        assert_eq!(
            client.hover(B, 1, token_column(enc, &edited, "keep"))["contents"]["value"],
            "def keep(x: Boolean): Boolean"
        );
        assert_eq!(
            client.signature_help(B, 1, token_column(enc, &edited, "true)")),
            help("Boolean")
        );
        assert_eq!(
            client.hover(B, 5, token_column(enc, read, "value"))["contents"]["value"],
            "value: Int"
        );
        let changed_column = token_column(enc, &edited, "keep");
        assert_eq!(
            client.references(A, 1, 6, true),
            json!([
                {"uri":A,"range":range(1,6,10)},
                {"uri":B,"range":range(1,changed_column,changed_column+4)},
                {"uri":B,"range":range(2,token_column(enc,truth,"keep"),token_column(enc,truth,"keep")+4)}
            ])
        );
        let bad = number.replace("keep(7)", "keep(false)");
        let end = if enc == "utf-8" {
            edited.len()
        } else {
            edited.encode_utf16().count()
        };
        client.edit(B, 3, range(1, 0, end), &bad);
        let start = token_column(enc, &bad, "false");
        client.diagnostics(B,3,json!([{"range":range(1,start,start+5),"severity":1,"source":"dotty","message":"Expected Int, found Boolean","code":"typer.application_argument_type_mismatch"}]));
        assert_eq!(
            client.hover(B, 1, token_column(enc, &bad, "keep")),
            Value::Null
        );
        assert_eq!(client.signature_help(B, 1, start), Value::Null);
        assert_eq!(
            client.hover(B, 2, token_column(enc, truth, "keep"))["contents"]["value"],
            "def keep(x: Boolean): Boolean"
        );
        let end = if enc == "utf-8" {
            bad.len()
        } else {
            bad.encode_utf16().count()
        };
        client.edit(B, 4, range(1, 0, end), &edited);
        client.diagnostics(B, 4, json!([]));
        assert_eq!(
            client.signature_help(B, 1, token_column(enc, &edited, "true)")),
            help("Boolean")
        );
        assert_eq!(
            client.hover(A, 1, 6)["contents"]["value"],
            "def keep(x: T): T"
        );
        client.shutdown();
    }
}

#[test]
fn unfinished_generic_receivers_keep_concrete_signatures_through_the_full_edit_cycle() {
    let methods = [
        "class Box[T] {",
        "  def keep(x: T, y: Int): T = x",
        "  def choose[U](x: T, y: U)(z: Int)(using n: Int): T = x",
        "  def bounded[U <: T](x: U, y: T): T = y",
        "}",
        "class Leaf extends Box[Int]",
    ];
    let good = "  def good(b: Box[Int]): Int = b.keep(7,1)";
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![A]);
        client.open(A, &methods.join("\r\n"));
        let mut previous = String::new();
        for (i, (receiver, expression, argument, active, closed)) in [
            ("Box[Int]", "b.keep(7,1)", None, Some(1), true),
            ("Box[Int]", "b.keep(", None, Some(0), false),
            ("Box[Int]", "b.keep(7,", None, Some(1), false),
            ("Box[Boolean]", "b.keep(", None, Some(0), false),
            ("Box[Boolean]", "b.keep(true,", None, Some(1), false),
            ("Leaf", "b.keep(", None, Some(0), false),
            (
                "Box[Int]",
                "b.choose[Boolean](",
                Some("Boolean"),
                Some(0),
                false,
            ),
            (
                "Box[Int]",
                "b.choose[Boolean](7,true)(",
                Some("Boolean"),
                Some(2),
                false,
            ),
            (
                "Box[Int]",
                "b.choose(7,true)(",
                Some("Boolean"),
                Some(2),
                false,
            ),
            (
                "Box[Boolean]",
                "b.choose[Int](true,7)(1)(using ",
                Some("Int"),
                Some(3),
                false,
            ),
            (
                "Box[Boolean]",
                "b.choose(true,7)(1)(using ",
                Some("Int"),
                Some(3),
                false,
            ),
            (
                "Box[Boolean]",
                "b.choose(true,7)(1)(using 4)",
                Some("Int"),
                Some(3),
                true,
            ),
            ("Box[Int]", "b.bounded[Boolean](", None, None, false),
            ("Box[Int]", "b.choose(", None, None, false),
            ("Box[Int]", "b.keep(false,", None, None, false),
            ("Box[Int]", "b.keep(7,1)", None, Some(1), true),
        ]
        .into_iter()
        .enumerate()
        {
            let line = format!("  def run(b: {receiver}): Any = /* 😀 */ {expression}");
            if i == 0 {
                client.open(B, &format!("class Use {{\r\n{good}\r\n{line}\r\n}}"));
            } else {
                let end = if enc == "utf-8" {
                    previous.len()
                } else {
                    previous.encode_utf16().count()
                };
                client.edit(B, i as i32 + 1, range(2, 0, end), &line);
            }
            if closed {
                client.diagnostics(B, i as i32 + 1, json!([]));
            } else {
                expect_missing_argument(&mut client, i as i32 + 1);
            }
            let result = if receiver == "Box[Boolean]" {
                "Boolean"
            } else {
                "Int"
            };
            let start = token_column(enc, &line, expression);
            let cursor = start + expression.len() - usize::from(closed);
            let expected = if let Some(active) = active {
                let info = if let Some(argument) = argument {
                    json!({"label":format!("def choose[{argument}](x: {result}, y: {argument})(z: Int)(using n: Int): {result}"),"parameters":[{"label":format!("x: {result}")},{"label":format!("y: {argument}")},{"label":"z: Int"},{"label":"n: Int"}]})
                } else {
                    json!({"label":format!("def keep(x: {result}, y: Int): {result}"),"parameters":[{"label":format!("x: {result}")},{"label":"y: Int"}]})
                };
                let mut help = json!({"signatures":[info],"activeParameter":active});
                if closed {
                    help["activeSignature"] = json!(0);
                }
                help
            } else {
                Value::Null
            };
            assert_eq!(
                client.signature_help(B, 2, cursor),
                expected,
                "{enc}: {expression}"
            );
            if expression.contains(")(") && active.is_some() {
                let mut earlier = expected.clone();
                earlier["activeParameter"] = json!(0);
                assert_eq!(
                    client.signature_help(B, 2, start + expression.find('(').unwrap() + 1),
                    earlier
                );
            }
            assert_eq!(client.hover(B, 2, start + 2).is_null(), !closed);
            assert_eq!(
                client.hover(B, 1, token_column(enc, good, "keep"))["contents"]["value"],
                "def keep(x: Int, y: Int): Int"
            );
            assert_eq!(
                client.hover(A, 1, 6)["contents"]["value"],
                "def keep(x: T, y: Int): T"
            );
            let good_column = token_column(enc, good, "keep");
            let mut references = vec![json!({"uri":B,"range":range(1,good_column,good_column+4)})];
            if closed && expression.contains("keep") {
                references.push(json!({"uri":B,"range":range(2,start+2,start+6)}));
            }
            assert_eq!(
                client.references(A, 1, 6, false),
                json!(references),
                "provisional candidates are not committed references"
            );
            let target = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":B},"position":{"line":2,"character":start+2}}),
            );
            assert_eq!(target.is_null(), !closed);
            previous = line;
        }
        client.shutdown();
    }
}

#[test]
fn provisional_generic_receiver_overloads_narrow_at_the_third_of_four_arguments() {
    let provider = "class Box[T] { def pick(a: T, b: Int, n: Int, tail: Boolean): T = a; def pick(a: T, b: Int, flag: Boolean, tail: Int): T = a }";
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![A]);
        client.open(A, provider);
        let mut previous = String::new();
        for (i, (receiver, expression, slot, selected, closed)) in [
            ("Int", "b.pick(", 0, None, false),
            ("Int", "b.pick(7,1,", 2, None, false),
            ("Int", "b.pick(7,1,true,", 3, Some(true), false),
            ("Int", "b.pick(7,1,8,", 3, Some(false), false),
            ("Boolean", "b.pick(true,1,false,", 3, Some(true), false),
            ("Boolean", "b.pick(true,1,false,9)", 3, Some(true), true),
        ]
        .into_iter()
        .enumerate()
        {
            let line = format!("  def run(b: Box[{receiver}]): Any = /* 😀 */ {expression}");
            if i == 0 {
                client.open(B, &format!("class Use {{\r\n{line}\r\n}}"));
            } else {
                let end = if enc == "utf-8" {
                    previous.len()
                } else {
                    previous.encode_utf16().count()
                };
                client.edit(B, i as i32 + 1, range(1, 0, end), &line);
            }
            if closed {
                client.diagnostics(B, i as i32 + 1, json!([]));
            } else {
                expect_missing_argument(&mut client, i as i32 + 1);
            }
            let info = |boolean| {
                let (third, tail) = if boolean {
                    ("flag: Boolean", "tail: Int")
                } else {
                    ("n: Int", "tail: Boolean")
                };
                json!({"label":format!("def pick(a: {receiver}, b: Int, {third}, {tail}): {receiver}"),"parameters":[{"label":format!("a: {receiver}")},{"label":"b: Int"},{"label":third},{"label":tail}]})
            };
            let signatures = selected.map_or_else(
                || vec![info(false), info(true)],
                |boolean| vec![info(boolean)],
            );
            let mut expected = json!({"signatures":signatures,"activeParameter":slot});
            if closed {
                expected["activeSignature"] = json!(0);
            }
            let start = token_column(enc, &line, expression);
            assert_eq!(
                client.signature_help(B, 1, start + expression.len() - usize::from(closed)),
                expected
            );
            assert_eq!(client.hover(B, 1, start + 2).is_null(), !closed);
            previous = line;
        }
        client.shutdown();
    }
}

#[test]
fn receiver_adapted_argument_and_bound_diagnostics_clear_after_repair() {
    let provider =
        "class Box[T] { def keep(x: T, y: Int): T = x; def bounded[U <: T](x: U, y: T): T = y }";
    for enc in ["utf-8", "utf-16"] {
        for (expression, repair, token, message, code) in [
            (
                "b.keep(false,1)",
                "b.keep(7,1)",
                "false",
                "Expected Int, found Boolean",
                Some("typer.application_argument_type_mismatch"),
            ),
            (
                "b.bounded[Boolean](false,7)",
                "b.bounded[Int](7,7)",
                "Boolean",
                "Type argument violates its declared bound",
                None,
            ),
        ] {
            let mut client = Client::start(enc, vec![A]);
            client.open(A, provider);
            let line = format!("  def run(b: Box[Int]): Any = /* 😀 */ {expression}");
            client.open(B, &format!("class Use {{\r\n{line}\r\n}}"));
            let at = token_column(enc, &line, token);
            let mut diagnostic = json!({"range":range(1,at,at+token.len()),"severity":1,"source":"dotty","message":message});
            if let Some(code) = code {
                diagnostic["code"] = json!(code);
            }
            client.diagnostics(B, 1, json!([diagnostic]));
            let start = token_column(enc, &line, expression);
            assert_eq!(
                client.signature_help(B, 1, start + expression.len() - 1),
                Value::Null
            );
            assert_eq!(client.hover(B, 1, start + 2), Value::Null);
            client.edit(B, 2, range(1, start, start + expression.len()), repair);
            client.diagnostics(B, 2, json!([]));
            let help = client.signature_help(B, 1, start + repair.len() - 1);
            assert_eq!(help["activeSignature"], 0);
            assert!(
                help["signatures"][0]["label"]
                    .as_str()
                    .unwrap()
                    .ends_with(": Int")
            );
            client.shutdown();
        }
    }
}

#[test]
fn generic_constructor_signatures_navigation_and_inference_refresh_in_both_orders() {
    let provider = "class Box[T](val value: T)";
    for enc in ["utf-8", "utf-16"] {
        for (box_uri, use_uri) in [
            ("file:///first/Box.scala", "file:///second/Use.scala"),
            ("file:///second/Box.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![box_uri, use_uri]);
            let mut docs = [(box_uri, provider), (use_uri, "class Use {}")];
            docs.sort_by_key(|(uri, _)| *uri);
            for (uri, text) in docs {
                client.open(uri, text);
            }
            let explicit = "  def explicit(): Any = /* 😀 */ new Box[Int](7)";
            let inferred = "  def inferred(): Any = new Box(8)";
            let truth = "  def truth(): Any = new Box[Boolean](true)";
            let read = "  def read(): Int = new Box[Int](9).value";
            let text = ["class Use {", explicit, inferred, truth, read, "}"].join("\r\n");
            client.edit(use_uri, 2, range(0, 0, "class Use {}".len()), &text);
            client.diagnostics(use_uri, 2, json!([]));
            for (line, source, argument, ty) in [
                (1, explicit, "7)", "Int"),
                (2, inferred, "8)", "Int"),
                (3, truth, "true)", "Boolean"),
                (4, read, "9)", "Int"),
            ] {
                let help =
                    client.signature_help(use_uri, line, token_column(enc, source, argument));
                assert_eq!(
                    help,
                    json!({"signatures":[{"label":format!("new Box[{ty}](val value: {ty})"),"parameters":[{"label":format!("val value: {ty}")}]}],"activeSignature":0,"activeParameter":0})
                );
                let at = token_column(enc, source, "Box");
                let definition = client.request(
                    "textDocument/definition",
                    json!({"textDocument":{"uri":use_uri},"position":{"line":line,"character":at}}),
                );
                assert_eq!(
                    definition,
                    json!([{"originSelectionRange":range(line,at,at+3),"targetUri":box_uri,"targetSelectionRange":range(0,6,9),"targetRange":range(0,0,provider.len())}])
                );
            }
            assert_eq!(
                client.hover(use_uri, 4, token_column(enc, read, "value"))["contents"]["value"],
                "value: Int"
            );
            assert_eq!(
                client
                    .references(box_uri, 0, 6, false)
                    .as_array()
                    .unwrap()
                    .len(),
                4
            );
            let changed = explicit.replace("Box[Int](7)", "Box[Boolean](true)");
            client.edit(
                use_uri,
                3,
                range(
                    1,
                    0,
                    if enc == "utf-8" {
                        explicit.len()
                    } else {
                        explicit.encode_utf16().count()
                    },
                ),
                &changed,
            );
            client.diagnostics(use_uri, 3, json!([]));
            assert_eq!(
                client.signature_help(use_uri, 1, token_column(enc, &changed, "true)"))["signatures"]
                    [0]["label"],
                "new Box[Boolean](val value: Boolean)"
            );
            let at = token_column(enc, inferred, "8)");
            client.edit(use_uri, 4, range(2, at, at + 1), "false");
            client.diagnostics(use_uri, 4, json!([]));
            assert_eq!(
                client.signature_help(use_uri, 2, at)["signatures"][0]["label"],
                "new Box[Boolean](val value: Boolean)"
            );
            assert_eq!(
                client.hover(use_uri, 4, token_column(enc, read, "value"))["contents"]["value"],
                "value: Int"
            );
            client.shutdown();
        }
    }
}

#[test]
fn unfinished_generic_constructor_help_tracks_all_four_slots_and_closed_revisions() {
    let provider = "class Box[T](val first: T, second: Int, val third: T, var fourth: Int)";
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![A]);
        client.open(A, provider);
        let good = "  def good(): Int = new Box[Int](1,2,3,4).first";
        let mut previous = String::new();
        for (i, (expression, ty, slot, closed)) in [
            ("new Box[Int](7,1,8,2)", "Int", 3, true),
            ("new Box[Int](", "Int", 0, false),
            ("new Box[Int](7,", "Int", 1, false),
            ("new Box[Int](7,1,", "Int", 2, false),
            ("new Box[Int](7,1,8,", "Int", 3, false),
            ("new Box[Boolean](true,1,false,", "Boolean", 3, false),
            ("new Box[Boolean](true,1,false,2)", "Boolean", 3, true),
        ]
        .into_iter()
        .enumerate()
        {
            let line = format!("  def editing(): Any = /* 😀 */ {expression}");
            let version = i as i32 + 1;
            if i == 0 {
                client.open(B, &format!("class Use {{\r\n{good}\r\n{line}\r\n}}"));
            } else {
                client.edit(
                    B,
                    version,
                    range(
                        2,
                        0,
                        if enc == "utf-8" {
                            previous.len()
                        } else {
                            previous.encode_utf16().count()
                        },
                    ),
                    &line,
                );
            }
            if closed {
                client.diagnostics(B, version, json!([]));
            } else {
                expect_missing_argument(&mut client, version);
            }
            let start = token_column(enc, &line, expression);
            let cursor = start + expression.len() - usize::from(closed);
            let help = client.signature_help(B, 2, cursor);
            assert_eq!(
                help["signatures"][0],
                json!({"label":format!("new Box[{ty}](val first: {ty}, second: Int, val third: {ty}, var fourth: Int)"),"parameters":[{"label":format!("val first: {ty}")},{"label":"second: Int"},{"label":format!("val third: {ty}")},{"label":"var fourth: Int"}]})
            );
            assert_eq!(help["activeParameter"], slot);
            let name = start + 4;
            let definition = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":B},"position":{"line":2,"character":name}}),
            );
            assert_eq!(definition.is_null(), !closed);
            assert_eq!(
                client.hover(B, 1, token_column(enc, good, ".first") + 1)["contents"]["value"],
                "first: Int"
            );
            assert_eq!(
                client.references(A, 0, 6, false).as_array().unwrap().len(),
                if closed { 2 } else { 1 }
            );
            previous = line;
        }
        let raw = "  def editing(): Any = /* 😀 */ new Box(";
        client.edit(
            B,
            8,
            range(
                2,
                0,
                if enc == "utf-8" {
                    previous.len()
                } else {
                    previous.encode_utf16().count()
                },
            ),
            raw,
        );
        expect_missing_argument(&mut client, 8);
        assert_eq!(
            client.signature_help(
                B,
                2,
                if enc == "utf-8" {
                    raw.len()
                } else {
                    raw.encode_utf16().count()
                }
            ),
            Value::Null
        );
        client.shutdown();
    }
}

#[test]
fn generic_constructor_argument_and_bound_diagnostics_clear_after_repair() {
    for enc in ["utf-8", "utf-16"] {
        for (provider, expression, token, message, code) in [
            (
                "class Box[T](val value: T)",
                "new Box[Int](false)",
                "false",
                "Expected Int, found Boolean",
                Some("typer.application_argument_type_mismatch"),
            ),
            (
                "class Box[T <: Int](val value: T)",
                "new Box[Boolean](false)",
                "Boolean",
                "Type argument violates its declared bound",
                None,
            ),
            (
                "class Box[T](val value: T)",
                "new Box[Int, Boolean](7)",
                "Box[Int, Boolean]",
                "Expected 1 constructor type argument, got 2",
                None,
            ),
        ] {
            let mut client = Client::start(enc, vec![A]);
            client.open(A, provider);
            let good = "  def good(): Int = new Box[Int](7).value";
            let line = format!("  def bad(): Any = /* 😀 */ {expression}");
            client.open(B, &format!("class Use {{\r\n{good}\r\n{line}\r\n}}"));
            let start = token_column(enc, &line, token);
            let mut diagnostic = json!({"range":range(2,start,start+token.len()),"severity":1,"source":"dotty","message":message});
            if let Some(code) = code {
                diagnostic["code"] = json!(code);
            }
            client.diagnostics(B, 1, json!([diagnostic]));
            assert_eq!(
                client.signature_help(
                    B,
                    2,
                    token_column(
                        enc,
                        &line,
                        if expression.contains("false") {
                            "false"
                        } else {
                            "7)"
                        }
                    )
                ),
                Value::Null
            );
            assert_eq!(
                client.hover(B, 1, token_column(enc, good, "value"))["contents"]["value"],
                "value: Int"
            );
            let at = token_column(enc, &line, expression);
            client.edit(B, 2, range(2, at, at + expression.len()), "new Box[Int](8)");
            client.diagnostics(B, 2, json!([]));
            assert_eq!(
                client.signature_help(B, 2, at + "new Box[Int](".len())["signatures"][0]["label"],
                "new Box[Int](val value: Int)"
            );
            client.shutdown();
        }
    }
}

#[test]
fn applied_type_references_navigate_and_refresh_across_edits_in_both_source_orders() {
    let model = "class Item; class Other; class Box[T](val value: T)";
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Model.scala", "file:///second/Use.scala"),
            ("file:///second/Model.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            let mut docs = [(provider, model), (consumer, "class Use {}")];
            docs.sort_by_key(|(uri, _)| *uri);
            for (uri, text) in docs {
                client.open(uri, text);
            }
            let lines = [
                "class Use {",
                " def id[U](x: U): U = x",
                " def plain(i: Item): Item = i",
                " def applied(b: /* 😀 */ Box[`Item`]): Box[Item] = b",
                " def make(i: Item): Box[Item] = new Box[Item](i)",
                " def invoke(i: Item): Item = id[Item](i)",
                "}",
            ];
            client.edit(
                consumer,
                2,
                range(0, 0, "class Use {}".len()),
                &lines.join("\r\n"),
            );
            client.diagnostics(consumer, 2, json!([]));
            for (line, token, label) in [
                (3, "Box", "class Box[Item]"),
                (3, "`Item`", "class Item"),
                (4, "Item](i)", "class Item"),
                (5, "Item](i)", "class Item"),
            ] {
                let column = token_column(enc, lines[line], token);
                let width = if token == "Box" {
                    3
                } else if token == "`Item`" {
                    6
                } else {
                    4
                };
                assert_eq!(
                    client.hover(consumer, line, column),
                    json!({"contents":{"kind":"plaintext","value":label},"range":range(line,column,column+width)})
                );
                let result=client.request("textDocument/definition",json!({"textDocument":{"uri":consumer},"position":{"line":line,"character":column}}));
                let target = model
                    .find(if token == "Box" { "Box" } else { "Item" })
                    .unwrap();
                assert_eq!(result[0]["targetUri"], provider);
                assert_eq!(
                    result[0]["targetSelectionRange"],
                    range(0, target, target + if token == "Box" { 3 } else { 4 })
                );
            }
            assert_eq!(
                client
                    .references(provider, 0, model.find("Item").unwrap(), false)
                    .as_array()
                    .unwrap()
                    .len(),
                10
            );
            assert_eq!(
                client
                    .references(provider, 0, model.find("Box").unwrap(), false)
                    .as_array()
                    .unwrap()
                    .len(),
                4
            );
            let edited = lines[3]
                .replace("`Item`", "Other")
                .replace("[Item]", "[Other]");
            let length = if enc == "utf-8" {
                lines[3].len()
            } else {
                lines[3].encode_utf16().count()
            };
            client.edit(consumer, 3, range(3, 0, length), &edited);
            client.diagnostics(consumer, 3, json!([]));
            assert_eq!(
                client.hover(consumer, 3, token_column(enc, &edited, "Box"))["contents"]["value"],
                "class Box[Other]"
            );
            assert_eq!(
                client
                    .references(provider, 0, model.find("Item").unwrap(), false)
                    .as_array()
                    .unwrap()
                    .len(),
                8
            );
            assert_eq!(
                client
                    .references(provider, 0, model.find("Other").unwrap(), false)
                    .as_array()
                    .unwrap()
                    .len(),
                2
            );
            let broken = edited.replace("= b", "= missing");
            let end = if enc == "utf-8" {
                edited.len()
            } else {
                edited.encode_utf16().count()
            };
            client.edit(consumer, 4, range(3, 0, end), &broken);
            let at = token_column(enc, &broken, "missing");
            client.diagnostics(consumer,4,json!([{"range":range(3,at,at+7),"severity":1,"source":"dotty","code":"typer.term_name_not_found","message":"Unknown term name"}]));
            assert_eq!(
                client
                    .references(provider, 0, model.find("Other").unwrap(), false)
                    .as_array()
                    .unwrap()
                    .len(),
                2
            );
            assert_eq!(
                client.hover(consumer, 3, token_column(enc, &broken, "Box"))["contents"]["value"],
                "class Box[Other]"
            );
            client.edit(consumer, 5, range(3, at, at + 7), "b");
            client.diagnostics(consumer, 5, json!([]));
            client.shutdown();
        }
    }
}

#[test]
fn type_parameter_navigation_preserves_shadowing_bounds_and_builtin_absence() {
    let model = "class Item";
    let lines = [
        "class Shadow[+ /* 😀 */ `T`](val original: T) {",
        " def id[T](x: T): T = x",
        " def limit[U <: Item](x: U): U = x",
        " def number(n: Int): Int = n",
        "}",
    ];
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![A]);
        client.open(A, model);
        client.open(B, &lines.join("\r\n"));
        client.diagnostics(B, 1, json!([]));
        let class_name = token_column(enc, lines[0], "`T`");
        let method_name = token_column(enc, lines[1], "[T]") + 1;
        for (line, at, target_line, target_column, width) in [
            (0, token_column(enc, lines[0], "T)"), 0, class_name, 3),
            (1, token_column(enc, lines[1], "T):"), 1, method_name, 1),
            (1, token_column(enc, lines[1], "T ="), 1, method_name, 1),
        ] {
            assert_eq!(
                client.hover(B, line, at)["contents"]["value"],
                "type T >: Nothing <: Any"
            );
            let result = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":B},"position":{"line":line,"character":at}}),
            );
            assert_eq!(result[0]["targetUri"], B);
            assert_eq!(
                result[0]["targetSelectionRange"],
                range(target_line, target_column, target_column + width)
            );
        }
        assert_eq!(
            client
                .references(B, 0, class_name, false)
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(
            client
                .references(B, 1, method_name, false)
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            client.hover(B, 2, token_column(enc, lines[2], "[U") + 1)["contents"]["value"],
            "type U >: Nothing <: Item"
        );
        let at = token_column(enc, lines[3], "Int");
        assert_eq!(client.hover(B, 3, at)["contents"]["value"], "Int");
        assert_eq!(
            client.references(B, 3, at, true).as_array().unwrap().len(),
            2
        );
        assert_eq!(
            client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":B},"position":{"line":3,"character":at}})
            ),
            Value::Null
        );
        client.shutdown();
    }
}

#[test]
fn rejected_signatures_and_recovered_calls_publish_only_authenticated_type_references() {
    let model = "class Item; class Box[T]";
    let good = " def good(i: Item): Item = i";
    let initial = " def echo(x: Box[Item]): Box[Item] = x";
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![A]);
        client.open(A, model);
        client.open(B, &format!("class Use {{\r\n{good}\r\n{initial}\r\n}}"));
        client.diagnostics(B, 1, json!([]));
        let at = token_column(enc, initial, "Box[Item] =");
        client.edit(B, 2, range(2, at, at + 9), "Missing");
        client.diagnostics(B,2,json!([{"range":range(2,at,at+7),"severity":1,"source":"dotty","code":"typer.type_name_not_found","message":"Unknown type name"}]));
        assert_eq!(
            client.hover(B, 2, token_column(enc, initial, "Box")),
            Value::Null
        );
        assert_eq!(
            client.references(A, 0, 6, false).as_array().unwrap().len(),
            2
        );
        client.edit(B, 3, range(2, at, at + 7), "Box[Item]");
        client.diagnostics(B, 3, json!([]));
        assert_eq!(
            client.references(A, 0, 6, false).as_array().unwrap().len(),
            4
        );
        let open = " def echo(x: Box[Item]): Box[Item] = id[Box[Item]](";
        let text = format!("class Use {{\r\n def id[T](x: T): T = x\r\n{good}\r\n{open}\r\n}}");
        client.notify(
            "textDocument/didChange",
            json!({"textDocument":{"uri":B,"version":4},"contentChanges":[{"text":text}]}),
        );
        expect_missing_argument(&mut client, 4);
        let cursor = open.len();
        assert!(!client.signature_help(B, 3, cursor).is_null());
        let arg = token_column(enc, open, "Item]]");
        assert_eq!(client.hover(B, 3, arg), Value::Null);
        assert_eq!(
            client.references(A, 0, 6, false).as_array().unwrap().len(),
            4
        );
        client.edit(B, 5, range(3, cursor, cursor), "x)");
        client.diagnostics(B, 5, json!([]));
        assert_eq!(client.hover(B, 3, arg)["contents"]["value"], "class Item");
        assert_eq!(
            client.references(A, 0, 6, false).as_array().unwrap().len(),
            5
        );
        client.shutdown();
    }
}

#[test]
fn deferred_explicit_overload_is_a_located_document_diagnostic() {
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![]);
        let text = "class C { def pick[T](x: T): T = x; def pick[T](x: T, y: T): T = x; def run(): Any = pick[Int] }";
        client.open(A, text);
        let message = loop {
            let Message::Notification(n) = client.receive() else {
                panic!("expected diagnostic")
            };
            if n.method == "textDocument/publishDiagnostics" && n.params["uri"] == A {
                break n.params["diagnostics"].clone();
            }
        };
        let diagnostics = message.as_array().unwrap();
        assert_eq!(diagnostics.len(), 1, "{message}");
        let start = text.rfind("pick[Int]").unwrap();
        assert_eq!(
            diagnostics[0]["range"],
            range(0, start, start + "pick[Int]".len())
        );
        assert_eq!(diagnostics[0]["severity"], 1);
        assert!(
            diagnostics[0]["message"]
                .as_str()
                .unwrap()
                .contains("OverloadedTypeApplicationDeferred")
        );
    }
}

#[test]
fn explicit_overload_help_navigation_and_references_refresh_through_edits() {
    let methods = [
        "class Ops[R] {",
        " def choose[T](value: R, result: T, flag: Boolean, last: Int): T = result",
        " def choose[T](value: R, result: T, flag: Int, last: Int): T = result",
        "}",
    ];
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Ops.scala", "file:///second/Use.scala"),
            ("file:///second/Ops.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            let model = methods.join("\r\n");
            let mut docs = [(provider, model.as_str()), (consumer, "class Use {}")];
            docs.sort_by_key(|(uri, _)| *uri);
            for (uri, text) in docs {
                client.open(uri, text);
            }
            let line =
                " def run(o: Ops[Int]): Boolean = /* 😀 */ o.choose[Boolean](7,true,false,2)";
            let source = format!("class Use {{\r\n def good(): Int = 40\r\n{line}\r\n}}");
            client.edit(consumer, 2, range(0, 0, "class Use {}".len()), &source);
            client.diagnostics(consumer, 2, json!([]));
            let name = token_column(enc, line, "choose");
            let label = "def choose[Boolean](value: Int, result: Boolean, flag: Boolean, last: Int): Boolean";
            assert_eq!(client.hover(consumer, 2, name)["contents"]["value"], label);
            for (prefix, slot) in [
                ("choose[Boolean](", 0),
                ("choose[Boolean](7,", 1),
                ("choose[Boolean](7,true,", 2),
                ("choose[Boolean](7,true,false,", 3),
            ] {
                let help = client.signature_help(consumer, 2, name + prefix.len());
                assert_eq!(help["activeParameter"], slot);
                assert_eq!(help["signatures"][0]["label"], label);
            }
            let target = token_column(enc, methods[1], "choose");
            let definition = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":consumer},"position":{"line":2,"character":name}}),
            );
            assert_eq!(definition[0]["targetUri"], provider);
            assert_eq!(
                definition[0]["targetSelectionRange"],
                range(1, target, target + 6)
            );
            assert_eq!(
                client
                    .references(provider, 1, target, false)
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
            let width = |s: &str| {
                if enc == "utf-8" {
                    s.len()
                } else {
                    s.encode_utf16().count()
                }
            };
            let open = line.replace("false,2)", "");
            client.edit(consumer, 3, range(2, 0, width(line)), &open);
            let Message::Notification(n) = client.receive() else {
                panic!()
            };
            assert_eq!(n.method, "textDocument/publishDiagnostics");
            assert_eq!(n.params["uri"], consumer);
            assert_eq!(n.params["version"], 3);
            assert_eq!(
                n.params["diagnostics"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|d| d["code"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                [
                    "parser.expression.missing_argument",
                    "parser.expected_token"
                ]
            );
            let help = client.signature_help(consumer, 2, width(&open));
            assert_eq!(help["activeParameter"], 2);
            assert_eq!(help["signatures"].as_array().unwrap().len(), 2);
            assert_eq!(client.hover(consumer, 2, name), Value::Null);
            let other = line.replace("false,2)", "3,2)");
            client.edit(consumer, 4, range(2, 0, width(&open)), &other);
            client.diagnostics(consumer, 4, json!([]));
            assert_eq!(
                client.hover(consumer, 2, name)["contents"]["value"],
                "def choose[Boolean](value: Int, result: Boolean, flag: Int, last: Int): Boolean"
            );
            assert_eq!(client.references(provider, 1, target, false), json!([]));
            assert_eq!(
                client
                    .references(provider, 2, token_column(enc, methods[2], "choose"), false)
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
            let bad = line.replace("false,2)", "(),2)");
            client.edit(consumer, 5, range(2, 0, width(&other)), &bad);
            let expression = "o.choose[Boolean](7,true,(),2)";
            let start = token_column(enc, &bad, expression);
            client.diagnostics(consumer,5,json!([{"range":range(2,start,start+expression.len()),"severity":1,"source":"dotty","code":"typer.no_applicable_overload","message":"No overload accepts these arguments"}]));
            assert_eq!(client.hover(consumer, 2, name), Value::Null);
            assert_eq!(
                client.hover(consumer, 1, 5)["contents"]["value"],
                "def good(): Int"
            );
            client.edit(consumer, 6, range(2, 0, width(&bad)), line);
            client.diagnostics(consumer, 6, json!([]));
            assert_eq!(client.hover(consumer, 2, name)["contents"]["value"], label);
            client.shutdown();
        }
    }
}

#[test]
fn explicit_overload_type_arity_bounds_and_ambiguity_have_document_diagnostics_and_repair() {
    let bounded = "class Ops { def pick[T <: Int](x: T, y: Boolean): T = x; def pick[T <: Int](x: T, y: Int): T = x }";
    let tied = "class Ops { def pick[T](x: T, y: Int): T = x; def pick[T](x: Int, y: T): T = y }";
    for enc in ["utf-8", "utf-16"] {
        for (provider, expression, repair, code, message) in [
            (
                bounded,
                "o.pick[Boolean](true,true)",
                "o.pick[Int](7,true)",
                "typer.no_applicable_overload",
                "No overload accepts these arguments",
            ),
            (
                bounded,
                "o.pick[Int,Boolean](missing,true)",
                "o.pick[Int](7,true)",
                "typer.no_applicable_overload",
                "No overload accepts these arguments",
            ),
            (
                tied,
                "o.pick[Int](7,1)",
                "o.pick[Boolean](true,1)",
                "typer.ambiguous_overload",
                "More than one overload accepts these arguments",
            ),
        ] {
            let mut client = Client::start(enc, vec![A]);
            client.open(A, provider);
            let line = format!(" def run(o: Ops): Any = /* 😀 */ {expression}");
            client.open(B, &format!("class Use {{\r\n{line}\r\n}}"));
            let start = token_column(enc, &line, expression);
            client.diagnostics(B,1,json!([{"range":range(1,start,start+expression.len()),"severity":1,"source":"dotty","code":code,"message":message}]));
            assert_eq!(client.hover(B, 1, start + 2), Value::Null);
            client.edit(B, 2, range(1, start, start + expression.len()), repair);
            client.diagnostics(B, 2, json!([]));
            assert!(
                client.hover(B, 1, start + 2)["contents"]["value"]
                    .as_str()
                    .unwrap()
                    .starts_with("def pick[")
            );
            client.shutdown();
        }
    }
}

#[test]
fn generic_named_signature_help_and_targets_survive_completion_inference_and_edits() {
    let methods = [
        "class Ops[R] {",
        " def choose[T](value: R, result: T, flag: Boolean, last: Int): T = result",
        " def choose[T](value: R, result: T, count: Int, last: Int): T = result",
        "}",
    ];
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Ops.scala", "file:///second/Use.scala"),
            ("file:///second/Ops.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            let model = methods.join("\r\n");
            let mut docs = [(provider, model.as_str()), (consumer, "class Use {}")];
            docs.sort_by_key(|(uri, _)| *uri);
            for (uri, text) in docs {
                client.open(uri, text);
            }
            let width = |s: &str| {
                if enc == "utf-8" {
                    s.len()
                } else {
                    s.encode_utf16().count()
                }
            };
            let line = " def run(o: Ops[Int]): Boolean = /* 😀 */ o.choose[Boolean](last = 2, flag = false, result = true, value = 7)";
            let source = format!("class Use {{\r\n def good(): Int = 40\r\n{line}\r\n}}");
            client.edit(consumer, 2, range(0, 0, "class Use {}".len()), &source);
            client.diagnostics(consumer, 2, json!([]));
            let name = token_column(enc, line, "choose");
            let expected = "def choose[Boolean](value: Int, result: Boolean, flag: Boolean, last: Int): Boolean";
            assert_eq!(
                client.hover(consumer, 2, name)["contents"]["value"],
                expected
            );
            for (label, formal) in [
                ("last =", 3),
                ("flag =", 2),
                ("result =", 1),
                ("value =", 0),
            ] {
                let help = client.signature_help(consumer, 2, token_column(enc, line, label));
                assert_eq!(help["activeParameter"], formal);
                assert_eq!(help["signatures"][0]["label"], expected);
            }
            let flag = token_column(enc, line, "flag =");
            let target = token_column(enc, methods[1], "flag:");
            let definition = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":consumer},"position":{"line":2,"character":flag}}),
            );
            assert_eq!(definition[0]["targetUri"], provider);
            assert_eq!(
                definition[0]["targetSelectionRange"],
                range(1, target, target + 4)
            );
            assert_eq!(
                client
                    .references(provider, 1, target, false)
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );

            let open = line.split("flag =").next().unwrap().to_owned() + "flag = ";
            client.edit(consumer, 3, range(2, 0, width(line)), &open);
            let Message::Notification(n) = client.receive() else {
                panic!()
            };
            assert_eq!(n.method, "textDocument/publishDiagnostics");
            assert_eq!(n.params["uri"], consumer);
            assert_eq!(n.params["version"], 3);
            assert_eq!(
                n.params["diagnostics"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|d| d["code"].as_str().unwrap())
                    .collect::<Vec<_>>(),
                [
                    "parser.expression.missing_assignment_rhs",
                    "parser.expected_token"
                ]
            );
            let help = client.signature_help(consumer, 2, width(&open));
            assert_eq!(help["activeParameter"], 2);
            assert_eq!(help["signatures"].as_array().unwrap().len(), 1);
            assert_eq!(help["signatures"][0]["label"], expected);
            assert_eq!(client.hover(consumer, 2, name), Value::Null);

            let inferred = line.replace("choose[Boolean]", "choose");
            client.edit(consumer, 4, range(2, 0, width(&open)), &inferred);
            client.diagnostics(consumer, 4, json!([]));
            assert_eq!(
                client.hover(consumer, 2, name)["contents"]["value"],
                expected
            );
            let help = client.signature_help(consumer, 2, token_column(enc, &inferred, "last ="));
            assert_eq!(help["activeParameter"], 3);
            assert_eq!(help["signatures"][0]["label"], expected);

            let other = inferred.replace("flag = false", "count = 3");
            client.edit(consumer, 5, range(2, 0, width(&inferred)), &other);
            client.diagnostics(consumer, 5, json!([]));
            assert_eq!(client.references(provider, 1, target, false), json!([]));
            let count = token_column(enc, methods[2], "count:");
            assert_eq!(
                client
                    .references(provider, 2, count, false)
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
            assert_eq!(
                client.hover(consumer, 2, name)["contents"]["value"],
                "def choose[Boolean](value: Int, result: Boolean, count: Int, last: Int): Boolean"
            );
            assert_eq!(
                client.signature_help(consumer, 2, token_column(enc, &other, "count ="))["activeParameter"],
                2
            );

            let bad = other.replace("count = 3", "count = ()");
            client.edit(consumer, 6, range(2, 0, width(&other)), &bad);
            let expression = &bad[bad.find("o.choose").unwrap()..];
            let start = token_column(enc, &bad, expression);
            client.diagnostics(consumer,6,json!([{"range":range(2,start,start+expression.len()),"severity":1,"source":"dotty","code":"typer.no_applicable_overload","message":"No overload accepts these arguments"}]));
            assert_eq!(client.hover(consumer, 2, name), Value::Null);
            assert_eq!(client.references(provider, 2, count, false), json!([]));
            assert_eq!(
                client.hover(consumer, 1, 5)["contents"]["value"],
                "def good(): Int"
            );
            client.edit(consumer, 7, range(2, 0, width(&bad)), line);
            client.diagnostics(consumer, 7, json!([]));
            assert_eq!(
                client.hover(consumer, 2, name)["contents"]["value"],
                expected
            );
            assert_eq!(
                client
                    .references(provider, 1, target, false)
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
            client.shutdown();
        }
    }
}

#[test]
fn unsupported_named_generic_inference_is_located_and_clears_after_explicit_types() {
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Ops.scala", "file:///second/Use.scala"),
            ("file:///second/Ops.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            let model = "class Ops { def pick[T](x: Int, y: Int): Int = x; def pick[T](x: Int, y: Boolean): Int = x }";
            let mut docs = [(provider, model), (consumer, "class Use {}")];
            docs.sort_by_key(|(uri, _)| *uri);
            for (uri, text) in docs {
                client.open(uri, text);
            }
            let line = " def bad(o: Ops): Int = /* 😀 */ o.pick(y = 2, x = 1)";
            client.edit(
                consumer,
                2,
                range(0, 0, "class Use {}".len()),
                &format!("class Use {{\r\n{line}\r\n}}"),
            );
            let Message::Notification(n) = client.receive() else {
                panic!()
            };
            assert_eq!(n.method, "textDocument/publishDiagnostics");
            assert_eq!(n.params["uri"], consumer);
            assert_eq!(n.params["version"], 2);
            let diagnostics = n.params["diagnostics"].as_array().unwrap();
            assert_eq!(diagnostics.len(), 1);
            let expression = "o.pick(y = 2, x = 1)";
            let start = token_column(enc, line, expression);
            assert_eq!(
                diagnostics[0]["range"],
                range(1, start, start + expression.len())
            );
            assert!(
                diagnostics[0]["message"]
                    .as_str()
                    .unwrap()
                    .contains("OverloadResolutionRequiresUnsupportedCandidate")
            );
            let width = if enc == "utf-8" {
                line.len()
            } else {
                line.encode_utf16().count()
            };
            let repaired = line.replace("o.pick(", "o.pick[Int](");
            client.edit(consumer, 3, range(1, 0, width), &repaired);
            client.diagnostics(consumer, 3, json!([]));
            let at = token_column(enc, &repaired, "pick");
            assert_eq!(
                client.hover(consumer, 1, at)["contents"]["value"],
                "def pick[Int](x: Int, y: Int): Int"
            );
            client.shutdown();
        }
    }
}

#[test]
fn value_type_navigation_and_references_refresh_after_local_errors_and_initializer_errors() {
    let model = "class Item\r\nclass Other\r\nclass Box[T]";
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Model.scala", "file:///second/Use.scala"),
            ("file:///second/Model.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            let mut docs = [(provider, model), (consumer, "class Use {}")];
            docs.sort_by_key(|(uri, _)| *uri);
            for (uri, text) in docs {
                client.open(uri, text);
            }
            let width = |s: &str| {
                if enc == "utf-8" {
                    s.len()
                } else {
                    s.encode_utf16().count()
                }
            };
            let lines = [
                "class Use(input: Box[Item], alternate: Box[Other]) {",
                " val field: Box[Item] = input",
                " def copy(input: Box[Item], alternate: Box[Other]): Any = { /* 😀 */ var local: Box[Item] = input; local }",
                "}",
            ];
            let initial = lines.join("\r\n");
            client.edit(consumer, 2, range(0, 0, "class Use {}".len()), &initial);
            client.diagnostics(consumer, 2, json!([]));
            for row in [1, 2] {
                let at = width(&lines[row][..lines[row].rfind("Box[Item]").unwrap()]);
                assert_eq!(
                    client.hover(consumer, row, at),
                    json!({"contents":{"kind":"plaintext","value":"class Box[Item]"},"range":range(row,at,at+3)})
                );
                let item = at + 4;
                let definition=client.request("textDocument/definition",json!({"textDocument":{"uri":consumer},"position":{"line":row,"character":item}}));
                assert_eq!(definition[0]["targetUri"], provider);
                assert_eq!(definition[0]["targetSelectionRange"], range(0, 6, 10));
                assert_eq!(
                    definition[0]["originSelectionRange"],
                    range(row, item, item + 4)
                );
            }
            let references = client.references(provider, 0, 6, false);
            assert_eq!(
                references
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|r| r["range"]["start"]["line"].as_u64().unwrap())
                    .collect::<Vec<_>>(),
                [0, 1, 2, 2]
            );
            let changed = initial
                .replace("field: Box[Item] = input", "field: Box[Other] = alternate")
                .replace("local: Box[Item] = input", "local: Box[Other] = alternate");
            let whole = || json!({"start":{"line":0,"character":0},"end":{"line":3,"character":1}});
            client.edit(consumer, 3, whole(), &changed);
            client.diagnostics(consumer, 3, json!([]));
            let changed_lines = changed.split("\r\n").collect::<Vec<_>>();
            for row in [1, 2] {
                let at =
                    width(&changed_lines[row][..changed_lines[row].rfind("Box[Other]").unwrap()]);
                assert_eq!(
                    client.hover(consumer, row, at)["contents"]["value"],
                    "class Box[Other]"
                );
                let definition=client.request("textDocument/definition",json!({"textDocument":{"uri":consumer},"position":{"line":row,"character":at+4}}));
                assert_eq!(definition[0]["targetSelectionRange"], range(1, 6, 11));
            }
            assert_eq!(
                client
                    .references(provider, 0, 6, false)
                    .as_array()
                    .unwrap()
                    .len(),
                2
            );
            assert_eq!(
                client
                    .references(provider, 1, 6, false)
                    .as_array()
                    .unwrap()
                    .len(),
                4
            );
            let broken = changed.replace("local: Box[Other]", "local: Box[Missing]");
            client.edit(consumer, 4, whole(), &broken);
            let broken_line = broken.split("\r\n").nth(2).unwrap();
            let missing = token_column(enc, broken_line, "Missing");
            client.diagnostics(consumer,4,json!([{"range":range(2,missing,missing+7),"severity":1,"source":"dotty","code":"typer.type_name_not_found","message":"Unknown type name"}]));
            let local = width(&broken_line[..broken_line.rfind("Box[Missing]").unwrap()]);
            assert_eq!(client.hover(consumer, 2, local), Value::Null);
            let field = token_column(enc, changed_lines[1], "Box");
            assert_eq!(
                client.hover(consumer, 1, field)["contents"]["value"],
                "class Box[Other]"
            );
            assert_eq!(
                client
                    .references(provider, 1, 6, false)
                    .as_array()
                    .unwrap()
                    .len(),
                3
            );
            client.edit(consumer, 5, whole(), &changed);
            client.diagnostics(consumer, 5, json!([]));
            assert_eq!(
                client
                    .references(provider, 1, 6, false)
                    .as_array()
                    .unwrap()
                    .len(),
                4
            );
            let wrong =
                changed.replace("field: Box[Other] = alternate", "field: Box[Other] = true");
            client.edit(consumer, 6, whole(), &wrong);
            let wrong_line = wrong.split("\r\n").nth(1).unwrap();
            let at = token_column(enc, wrong_line, "true");
            client.diagnostics(consumer,6,json!([{"range":range(1,at,at+4),"severity":1,"source":"dotty","code":"typer.expected_expression_type_mismatch","message":"Expression does not conform to the expected type"}]));
            assert_eq!(
                client.hover(consumer, 1, field)["contents"]["value"],
                "class Box[Other]"
            );
            let local = width(&changed_lines[2][..changed_lines[2].rfind("Box[Other]").unwrap()]);
            assert_eq!(
                client.hover(consumer, 2, local)["contents"]["value"],
                "class Box[Other]"
            );
            assert_eq!(
                client
                    .references(provider, 1, 6, false)
                    .as_array()
                    .unwrap()
                    .len(),
                4
            );
            client.edit(consumer, 7, whole(), &changed);
            client.diagnostics(consumer, 7, json!([]));
            client.shutdown();
        }
    }
}

#[test]
fn a_local_type_parameter_annotation_navigates_to_the_shadowing_method_parameter() {
    let lines = [
        "class Use[T](val original: T) {",
        " def copy[T](x: T): T = { /* 😀 */ var local: T = x; local }",
        "}",
    ];
    for enc in ["utf-8", "utf-16"] {
        let mut client = Client::start(enc, vec![]);
        client.open(B, &lines.join("\r\n"));
        client.diagnostics(B, 1, json!([]));
        let byte = lines[1].rfind(": T").unwrap() + 2;
        let local = if enc == "utf-8" {
            byte
        } else {
            lines[1][..byte].encode_utf16().count()
        };
        let method = token_column(enc, lines[1], "[T]") + 1;
        let class = token_column(enc, lines[0], "[T]") + 1;
        assert_eq!(
            client.hover(B, 1, local),
            json!({"contents":{"kind":"plaintext","value":"type T >: Nothing <: Any"},"range":range(1,local,local+1)})
        );
        let definition = client.request(
            "textDocument/definition",
            json!({"textDocument":{"uri":B},"position":{"line":1,"character":local}}),
        );
        assert_eq!(definition[0]["targetUri"], B);
        assert_eq!(
            definition[0]["targetSelectionRange"],
            range(1, method, method + 1)
        );
        assert_eq!(
            client
                .references(B, 0, class, false)
                .as_array()
                .unwrap()
                .len(),
            1
        );
        let uses = client.references(B, 1, method, false);
        assert_eq!(uses.as_array().unwrap().len(), 3);
        assert_eq!(uses[2]["range"], range(1, local, local + 1));
        client.shutdown();
    }
}

#[test]
fn generic_field_initializers_and_inferred_types_refresh_through_typed_failure_and_repair() {
    let model_lines = [
        "class Cell[T]",
        "class Box[A, B](x: A, y: B, nested: Cell[Cell[A]]) {",
        " /* 😀 */ val value: A = x",
        " var state: B = y",
        " val inferred = x",
        " val deep = nested",
        " def copy[A](v: A): A = { val local: A = v; local }",
        "}",
    ];
    let caller_lines = [
        "class Use(b: Box[Int, Boolean]) {",
        " def read: Int = b.value",
        " def inferred: Int = b.inferred",
        " def deep: Cell[Cell[Int]] = b.deep",
        " def write(n: Boolean): Unit = b.state = n",
        "}",
    ];
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Model.scala", "file:///second/Use.scala"),
            ("file:///second/Model.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            let model = model_lines.join("\r\n");
            let caller = caller_lines.join("\r\n");
            let mut docs = [(provider, model.as_str()), (consumer, "class Use {}")];
            docs.sort_by_key(|(uri, _)| *uri);
            for (uri, text) in docs {
                client.open(uri, text);
            }
            client.edit(consumer, 2, range(0, 0, "class Use {}".len()), &caller);
            client.diagnostics(consumer, 2, json!([]));
            for (row, name, ty, declaration_row) in [
                (1, "value", "Int", 2),
                (2, "inferred", "Int", 4),
                (3, "deep", "Cell[Cell[Int]]", 5),
                (4, "state", "Boolean", 3),
            ] {
                let at = token_column(enc, caller_lines[row], &format!("b.{name}")) + 2;
                assert_eq!(
                    client.hover(consumer, row, at),
                    json!({"contents":{"kind":"plaintext","value":format!("{name}: {ty}")},"range":range(row,at,at+name.len())})
                );
                let definition = client.request(
                    "textDocument/definition",
                    json!({"textDocument":{"uri":consumer},"position":{"line":row,"character":at}}),
                );
                let target = token_column(enc, model_lines[declaration_row], name);
                assert_eq!(definition[0]["targetUri"], provider);
                assert_eq!(
                    definition[0]["targetSelectionRange"],
                    range(declaration_row, target, target + name.len())
                );
                assert_eq!(
                    client.references(provider, declaration_row, target, false),
                    json!([{"uri":consumer,"range":range(row,at,at+name.len())}])
                );
            }
            let parameter = token_column(enc, model_lines[1], "[A,") + 1;
            let written = token_column(enc, model_lines[2], ": A") + 2;
            let definition = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":provider},"position":{"line":2,"character":written}}),
            );
            assert_eq!(
                definition[0]["targetSelectionRange"],
                range(1, parameter, parameter + 1)
            );
            let method = token_column(enc, model_lines[6], "copy[A]") + 5;
            let local = token_column(enc, model_lines[6], "local: A") + 7;
            let definition = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":provider},"position":{"line":6,"character":local}}),
            );
            assert_eq!(
                definition[0]["targetSelectionRange"],
                range(6, method, method + 1)
            );
            let whole_model =
                || json!({"start":{"line":0,"character":0},"end":{"line":7,"character":1}});
            let reports =
                |client: &Client, provider_version: i32, consumer_version: i32, findings: Value| {
                    let mut reports = [
                        (provider, provider_version, findings),
                        (consumer, consumer_version, json!([])),
                    ];
                    reports.sort_by_key(|(uri, _, _)| *uri);
                    for (uri, version, diagnostics) in reports {
                        client.diagnostics(uri, version, diagnostics);
                    }
                };
            let broken = model.replace("value: A = x", "value: A = y");
            client.edit(provider, 2, whole_model(), &broken);
            let at = token_column(enc, &model_lines[2].replace("= x", "= y"), "= y") + 2;
            reports(
                &client,
                2,
                2,
                json!([{"range":range(2,at,at+1),"severity":1,"source":"dotty","code":"typer.expected_expression_conformance_unsupported","message":"Cannot check whether B conforms to A"}]),
            );
            let read = token_column(enc, caller_lines[1], "b.value") + 2;
            assert_eq!(
                client.hover(consumer, 1, read)["contents"]["value"],
                "value: Int"
            );
            let definition = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":provider},"position":{"line":6,"character":local}}),
            );
            assert_eq!(
                definition[0]["targetSelectionRange"],
                range(6, method, method + 1)
            );
            client.edit(provider, 3, whole_model(), &model);
            reports(&client, 3, 2, json!([]));
            // Changing the actual receiver arguments updates inferred as well as
            // explicit field views without changing either field declaration.
            let changed = caller
                .replace("Box[Int, Boolean]", "Box[Boolean, Int]")
                .replace("def read: Int", "def read: Boolean")
                .replace("def inferred: Int", "def inferred: Boolean")
                .replace("Cell[Cell[Int]]", "Cell[Cell[Boolean]]")
                .replace("write(n: Boolean)", "write(n: Int)");
            client.edit(
                consumer,
                3,
                json!({"start":{"line":0,"character":0},"end":{"line":5,"character":1}}),
                &changed,
            );
            reports(&client, 3, 3, json!([]));
            for (row, name, ty) in [
                (1, "value", "Boolean"),
                (2, "inferred", "Boolean"),
                (3, "deep", "Cell[Cell[Boolean]]"),
                (4, "state", "Int"),
            ] {
                let line = changed.split("\r\n").nth(row).unwrap();
                let at = token_column(enc, line, &format!("b.{name}")) + 2;
                assert_eq!(
                    client.hover(consumer, row, at)["contents"]["value"],
                    format!("{name}: {ty}")
                );
            }
            client.shutdown();
        }
    }
}

#[test]
fn qualified_type_navigation_tracks_exact_tokens_failed_bodies_and_same_named_package_edits() {
    const OTHER: &str = "file:///decoy/Other.scala";
    let model = "package model.sub\r\nclass `Café`\r\nclass Box[T](val value: T)";
    let decoy = "package other\r\nclass `Café`\r\nclass Box[T]";
    let lines = [
        "package model.sub",
        "class Use(input: _root_.model.sub.Box[model.sub.`Café`]) {",
        " val field: model.sub.Box[model.sub.`Café`] = input",
        " def id[T](x: T): T = x",
        " def copy(x: model.sub.Box[model.sub.`Café`]): model.sub.Box[model.sub.`Café`] = { /* 😀 */ var local: model.sub.Box[model.sub.`Café`] = x; local }",
        " def call(x: model.sub.`Café`): model.sub.`Café` = id[model.sub.`Café`](x)",
        " def make(x: model.sub.`Café`): model.sub.Box[model.sub.`Café`] = new Box[model.sub.`Café`](x)",
        "}",
    ];
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Model.scala", "file:///second/Use.scala"),
            ("file:///second/Model.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer, OTHER]);
            let mut docs = [
                (provider, model),
                (consumer, "class Use {}"),
                (OTHER, decoy),
            ];
            docs.sort_by_key(|(uri, _)| *uri);
            for (uri, text) in docs {
                client.open(uri, text);
            }
            let width = |s: &str| {
                if enc == "utf-8" {
                    s.len()
                } else {
                    s.encode_utf16().count()
                }
            };
            let text = lines.join("\r\n");
            client.edit(consumer, 2, range(0, 0, "class Use {}".len()), &text);
            client.diagnostics(consumer, 2, json!([]));
            let token_len = width("`Café`");
            for row in [1, 2, 4, 5, 6] {
                let at = width(&lines[row][..lines[row].rfind("model.sub.`Café`").unwrap()]) + 10;
                assert_eq!(
                    client.hover(consumer, row, at),
                    json!({"contents":{"kind":"plaintext","value":"class Café"},"range":range(row,at,at+token_len)})
                );
                let definition = client.request(
                    "textDocument/definition",
                    json!({"textDocument":{"uri":consumer},"position":{"line":row,"character":at}}),
                );
                assert_eq!(definition[0]["targetUri"], provider);
                assert_eq!(
                    definition[0]["originSelectionRange"],
                    range(row, at, at + token_len)
                );
                assert_eq!(
                    definition[0]["targetSelectionRange"],
                    range(1, 6, 6 + token_len)
                );
                assert_eq!(client.hover(consumer, row, at - 10), Value::Null);
                assert_eq!(client.hover(consumer, row, at - 1), Value::Null);
                assert_eq!(client.hover(consumer, row, at + token_len), Value::Null);
            }
            let expected = lines
                .iter()
                .enumerate()
                .flat_map(|(row, line)| {
                    line.match_indices("model.sub.`Café`")
                        .map(move |(byte, _)| {
                            let at = width(&line[..byte]) + 10;
                            json!({"uri":consumer,"range":range(row,at,at+token_len)})
                        })
                })
                .collect::<Vec<_>>();
            assert_eq!(client.references(provider, 1, 6, false), json!(expected));
            assert_eq!(client.references(OTHER, 1, 6, false), json!([]));
            let local_box = width(&lines[4][..lines[4].rfind("model.sub.Box").unwrap()]) + 10;
            assert_eq!(
                client.hover(consumer, 4, local_box)["contents"]["value"],
                "class Box[Café]"
            );
            let whole = || json!({"start":{"line":0,"character":0},"end":{"line":7,"character":1}});
            let broken = text.replace(
                "local: model.sub.Box[model.sub.`Café`]",
                "local: model.sub.Box[model.sub.Missing]",
            );
            client.edit(consumer, 3, whole(), &broken);
            let broken_line = broken.split("\r\n").nth(4).unwrap();
            let missing = token_column(enc, broken_line, "model.sub.Missing");
            client.diagnostics(consumer,3,json!([{"range":range(4,missing,missing+"model.sub.Missing".len()),"severity":1,"source":"dotty","code":"typer.type_name_not_found","message":"Unknown type name"}]));
            assert_eq!(client.hover(consumer, 4, local_box), Value::Null);
            let field = token_column(enc, lines[2], "model.sub.Box") + 10;
            assert_eq!(
                client.hover(consumer, 2, field)["contents"]["value"],
                "class Box[Café]"
            );
            assert_eq!(
                client
                    .references(provider, 1, 6, false)
                    .as_array()
                    .unwrap()
                    .len(),
                expected.len() - 1
            );
            client.edit(consumer, 4, whole(), &text);
            client.diagnostics(consumer, 4, json!([]));
            assert_eq!(client.references(provider, 1, 6, false), json!(expected));
            let wrong_call = text.replace("id[model.sub.`Café`](x)", "id[model.sub.`Café`](true)");
            client.edit(consumer, 5, whole(), &wrong_call);
            let bad_line = wrong_call.split("\r\n").nth(5).unwrap();
            let at = token_column(enc, bad_line, "true");
            client.diagnostics(consumer,5,json!([{"range":range(5,at,at+4),"severity":1,"source":"dotty","code":"typer.application_argument_type_mismatch","message":"Expected Café, found Boolean"}]));
            let type_argument =
                width(&bad_line[..bad_line.rfind("model.sub.`Café`").unwrap()]) + 10;
            assert_eq!(client.hover(consumer, 5, type_argument), Value::Null);
            assert_eq!(
                client
                    .references(provider, 1, 6, false)
                    .as_array()
                    .unwrap()
                    .len(),
                expected.len() - 1
            );
            client.edit(consumer, 6, whole(), &text);
            client.diagnostics(consumer, 6, json!([]));
            let changed = text.replace(
                lines[4],
                &lines[4].replace("model.sub.Box[model.sub.`Café`]", "other.Box[other.`Café`]"),
            );
            client.edit(consumer, 7, whole(), &changed);
            client.diagnostics(consumer, 7, json!([]));
            let line = changed.split("\r\n").nth(4).unwrap();
            let at = width(&line[..line.rfind("other.`Café`").unwrap()]) + 6;
            let definition = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":consumer},"position":{"line":4,"character":at}}),
            );
            assert_eq!(definition[0]["targetUri"], OTHER);
            assert_eq!(
                definition[0]["targetSelectionRange"],
                range(1, 6, 6 + token_len)
            );
            assert_eq!(
                client
                    .references(provider, 1, 6, false)
                    .as_array()
                    .unwrap()
                    .len(),
                expected.len() - 3
            );
            assert_eq!(
                client
                    .references(OTHER, 1, 6, false)
                    .as_array()
                    .unwrap()
                    .len(),
                3
            );
            client.shutdown();
        }
    }
}

#[test]
fn compound_type_navigation_tracks_leaves_structural_hover_and_failed_argument_edits() {
    const OTHER: &str = "file:///decoy/Compound.scala";
    let model = "package model\r\nclass `Café`\r\nclass B\r\nclass Box[T]";
    let decoy = "package other\r\nclass `Café`\r\nclass B";
    let lines = [
        "package model",
        "class Use(input: (model.`Café` | model.B)) {",
        " val field: ((model.`Café` | model.B)) = input",
        " def id[T](x: T): T = x",
        " def nested(x: Box[(model.`Café` | model.B)]): Int = 1",
        " def copy(x: (model.`Café` | model.B)): (model.`Café` | model.B) = { /* 😀 */ var local: (model.`Café` | model.B) = x; id[(model.`Café` | model.B)](local) }",
        " def make(): Int = { new Box[(model.`Café` | model.B)](); 7 }",
        "}",
    ];
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Model.scala", "file:///second/Use.scala"),
            ("file:///second/Model.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer, OTHER]);
            let mut docs = [
                (provider, model),
                (consumer, "class Use {}"),
                (OTHER, decoy),
            ];
            docs.sort_by_key(|(uri, _)| *uri);
            for (uri, text) in docs {
                client.open(uri, text);
            }
            let width = |s: &str| {
                if enc == "utf-8" {
                    s.len()
                } else {
                    s.encode_utf16().count()
                }
            };
            let text = lines.join("\r\n");
            let whole = || json!({"start":{"line":0,"character":0},"end":{"line":7,"character":1}});
            client.edit(consumer, 2, range(0, 0, "class Use {}".len()), &text);
            client.diagnostics(consumer, 2, json!([]));
            let name_len = width("`Café`");
            let expected: Vec<_> = lines
                .iter()
                .enumerate()
                .flat_map(|(row, line)| {
                    line.match_indices("model.`Café`").map(move |(byte, _)| {
                        let at = width(&line[..byte]) + 6;
                        json!({"uri":consumer,"range":range(row,at,at+name_len)})
                    })
                })
                .collect();
            assert_eq!(client.references(provider, 1, 6, false), json!(expected));
            assert_eq!(client.references(OTHER, 1, 6, false), json!([]));
            for (row, line) in lines.iter().enumerate() {
                for (byte, _) in line.match_indices("model.`Café`") {
                    let at = width(&line[..byte]) + 6;
                    assert_eq!(
                        client.hover(consumer, row, at),
                        json!({"contents":{"kind":"plaintext","value":"class Café"},"range":range(row,at,at+name_len)})
                    );
                    let definition = client.request("textDocument/definition", json!({"textDocument":{"uri":consumer},"position":{"line":row,"character":at}}));
                    assert_eq!(definition[0]["targetUri"], provider);
                    assert_eq!(
                        definition[0]["originSelectionRange"],
                        range(row, at, at + name_len)
                    );
                    assert_eq!(
                        definition[0]["targetSelectionRange"],
                        range(1, 6, 6 + name_len)
                    );
                }
                for (byte, _) in line
                    .char_indices()
                    .filter(|(_, c)| matches!(c, '|' | '(' | ')'))
                {
                    let at = width(&line[..byte]);
                    // Parentheses belonging to calls may have other semantic uses;
                    // the explicit type wrappers themselves have no type symbol.
                    if line[..byte]
                        .rfind('[')
                        .is_some_and(|open| !line[open..byte].contains(']'))
                        || line[byte..].starts_with('|')
                    {
                        assert_eq!(client.hover(consumer, row, at), Value::Null);
                        assert_eq!(client.request("textDocument/definition",json!({"textDocument":{"uri":consumer},"position":{"line":row,"character":at}})), Value::Null);
                    }
                }
            }
            let box_at = token_column(enc, lines[4], "Box[");
            assert_eq!(
                client.hover(consumer, 4, box_at)["contents"]["value"],
                "class Box[(Café | B)]"
            );
            let local = token_column(enc, lines[5], "local:");
            assert_eq!(
                client.hover(consumer, 5, local)["contents"]["value"],
                "local: (Café | B)"
            );
            let intersection = text.replace(
                lines[4],
                &lines[4].replace("model.`Café` | model.B", "other.`Café` & other.B"),
            );
            client.edit(consumer, 3, whole(), &intersection);
            client.diagnostics(consumer, 3, json!([]));
            assert_eq!(
                client.hover(consumer, 4, box_at)["contents"]["value"],
                "class Box[(Café & B)]"
            );
            let line = intersection.split("\r\n").nth(4).unwrap();
            let at = token_column(enc, line, "other.`Café`") + 6;
            let definition = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":consumer},"position":{"line":4,"character":at}}),
            );
            assert_eq!(definition[0]["targetUri"], OTHER);
            assert_eq!(
                client
                    .references(OTHER, 1, 6, false)
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
            let op = token_column(enc, line, "&");
            assert_eq!(client.hover(consumer, 4, op), Value::Null);
            let unsupported = text
                .replace(
                    "id[(model.`Café` | model.B)]",
                    "id[(model.`Café` & model.B)]",
                )
                .replace(
                    "new Box[(model.`Café` | model.B)]",
                    "new Box[(model.`Café` & model.B)]",
                );
            client.edit(consumer, 4, whole(), &unsupported);
            let diagnostics: Vec<_> = [(5,"typer.explicit_type_argument_bound_check_unsupported"),(6,"typer.constructor_type_argument_bound_check_unsupported")].into_iter().map(|(row,code)| {
                let line = unsupported.split("\r\n").nth(row).unwrap();
                let byte = line.rfind("(model.`Café` & model.B)").unwrap();
                let at = width(&line[..byte]);
                json!({"range":range(row,at,at+width("(model.`Café` & model.B)")),"severity":1,"source":"dotty","code":code,"message":"Cannot check this type argument against its bound"})
            }).collect();
            client.diagnostics(consumer, 4, json!(diagnostics));
            assert_eq!(client.hover(consumer, 5, local), Value::Null);
            let call_leaf = width(&lines[5][..lines[5].rfind("model.`Café`").unwrap()]) + 6;
            assert_eq!(client.hover(consumer, 5, call_leaf), Value::Null);
            let field_leaf = token_column(enc, lines[2], "model.`Café`") + 6;
            assert_eq!(
                client.hover(consumer, 2, field_leaf)["contents"]["value"],
                "class Café"
            );
            client.edit(consumer, 5, whole(), &text);
            client.diagnostics(consumer, 5, json!([]));
            assert_eq!(client.references(provider, 1, 6, false), json!(expected));
            assert_eq!(client.references(OTHER, 1, 6, false), json!([]));
            assert_eq!(
                client.hover(consumer, 5, local)["contents"]["value"],
                "local: (Café | B)"
            );
            let broken = text.replace(
                "local: (model.`Café` | model.B)",
                "local: (model.Missing | model.B)",
            );
            client.edit(consumer, 6, whole(), &broken);
            let line = broken.split("\r\n").nth(5).unwrap();
            let at = token_column(enc, line, "model.Missing");
            client.diagnostics(consumer,6,json!([{"range":range(5,at,at+13),"severity":1,"source":"dotty","code":"typer.type_name_not_found","message":"Unknown type name"}]));
            assert_eq!(client.hover(consumer, 5, local), Value::Null);
            client.edit(consumer, 7, whole(), &text);
            client.diagnostics(consumer, 7, json!([]));
            assert_eq!(client.references(provider, 1, 6, false), json!(expected));
            client.shutdown();
        }
    }
}

#[test]
fn function_tuple_components_navigate_and_refresh_through_typed_failures_and_shape_edits() {
    const SHAPES: &str = "file:///stdlib/Shapes.scala";
    const OTHER: &str = "file:///decoy/OtherShapes.scala";
    let shapes = "package scala\r\nclass Function0[R]; class Function1[A, R]; class Function2[A, B, R]; class Function4[A, B, C, D, R]; class Tuple2[A, B]; class Tuple4[A, B, C, D]";
    let model = "package model\r\nclass `Café`\r\nclass B; class C; class D; class Box[T]";
    let other = "package other\r\nclass `Café`\r\nclass B; class C; class D; class Function1[A, R]";
    let lines = [
        "package model",
        "class Use(input: model.`Café` => model.B, pair: (model.`Café`, model.B)) {",
        " val field: model.`Café` => model.B = input",
        " def id[T](x: T): T = x",
        " def shape(f: (model.`Café`, model.B) ?=> model.C): Int = 1",
        " def copy(x: model.`Café` => model.B): model.`Café` => model.B = { /* 😀 */ var local: model.`Café` => model.B = x; id[model.`Café` => model.B](local) }",
        " def pairs(x: (model.`Café`, model.B)): (model.`Café`, model.B) = { val saved: (model.`Café`, model.B) = x; id[(model.`Café`, model.B)](saved) }",
        " def four(x: (model.`Café`, model.B, model.C, model.D) => model.`Café`): Int = 1",
        " def nested(x: Box[((model.`Café`, model.B), model.C => model.D)]): Int = 1",
        " def make(): Int = { new Box[model.`Café` => model.B](); new Box[(model.`Café`, model.B)](); 7 }",
        "}",
    ];
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Model.scala", "file:///second/Use.scala"),
            ("file:///second/Model.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![SHAPES, OTHER, provider, consumer]);
            let mut docs = [
                (SHAPES, shapes),
                (OTHER, other),
                (provider, model),
                (consumer, "class Use {}"),
            ];
            docs.sort_by_key(|(uri, _)| *uri);
            for (uri, text) in docs {
                client.open(uri, text);
            }
            let width = |s: &str| {
                if enc == "utf-8" {
                    s.len()
                } else {
                    s.encode_utf16().count()
                }
            };
            let text = lines.join("\r\n");
            let whole =
                || json!({"start":{"line":0,"character":0},"end":{"line":10,"character":1}});
            client.edit(consumer, 2, range(0, 0, "class Use {}".len()), &text);
            client.diagnostics(consumer, 2, json!([]));
            let len = width("`Café`");
            let expected: Vec<_> = lines
                .iter()
                .enumerate()
                .flat_map(|(row, line)| {
                    line.match_indices("model.`Café`").map(move |(byte, _)| {
                        let at = width(&line[..byte]) + 6;
                        json!({"uri":consumer,"range":range(row,at,at+len)})
                    })
                })
                .collect();
            assert_eq!(client.references(provider, 1, 6, false), json!(expected));
            assert_eq!(client.references(OTHER, 1, 6, false), json!([]));
            for (row, line) in lines.iter().enumerate() {
                for (byte, _) in line.match_indices("model.`Café`") {
                    let at = width(&line[..byte]) + 6;
                    assert_eq!(
                        client.hover(consumer, row, at),
                        json!({"contents":{"kind":"plaintext","value":"class Café"},"range":range(row,at,at+len)})
                    );
                    let definition = client.request("textDocument/definition",json!({"textDocument":{"uri":consumer},"position":{"line":row,"character":at}}));
                    assert_eq!(definition[0]["targetUri"], provider);
                    assert_eq!(
                        definition[0]["originSelectionRange"],
                        range(row, at, at + len)
                    );
                    assert_eq!(definition[0]["targetSelectionRange"], range(1, 6, 6 + len));
                }
                for (byte, _) in line.match_indices("=>") {
                    let at = width(&line[..byte]);
                    assert_eq!(client.hover(consumer, row, at), Value::Null);
                    assert_eq!(client.request("textDocument/definition",json!({"textDocument":{"uri":consumer},"position":{"line":row,"character":at}})),Value::Null);
                }
            }
            let nested = token_column(enc, lines[8], "Box[");
            assert_eq!(
                client.hover(consumer, 8, nested)["contents"]["value"],
                "class Box[Tuple2[Tuple2[Café, B], Function1[C, D]]]"
            );
            let local = token_column(enc, lines[5], "local:");
            assert_eq!(
                client.hover(consumer, 5, local)["contents"]["value"],
                "local: Function1[Café, B]"
            );
            let shape = token_column(enc, lines[4], "shape(");
            assert_eq!(
                client.hover(consumer, 4, shape)["contents"]["value"],
                "def shape(f: ContextFunction2[Café, B, C]): Int"
            );
            let argument = width(&lines[5][..lines[5].rfind("(local)").unwrap()]) + 1;
            let help = client.request(
                "textDocument/signatureHelp",
                json!({"textDocument":{"uri":consumer},"position":{"line":5,"character":argument}}),
            );
            assert_eq!(
                help["signatures"][0]["label"],
                "def id[Function1[Café, B]](x: Function1[Café, B]): Function1[Café, B]"
            );
            let changed = text.replace(
                lines[4],
                " def shape(f: (other.`Café`, other.B, other.C, other.D)): Int = 1",
            );
            client.edit(consumer, 3, whole(), &changed);
            client.diagnostics(consumer, 3, json!([]));
            assert_eq!(
                client.hover(consumer, 4, shape)["contents"]["value"],
                "def shape(f: Tuple4[Café, B, C, D]): Int"
            );
            let line = changed.split("\r\n").nth(4).unwrap();
            let at = token_column(enc, line, "other.`Café`") + 6;
            let definition = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":consumer},"position":{"line":4,"character":at}}),
            );
            assert_eq!(definition[0]["targetUri"], OTHER);
            assert_eq!(
                client
                    .references(OTHER, 1, 6, false)
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
            let wrong = text.replace("](local)", "](true)");
            client.edit(consumer, 4, whole(), &wrong);
            let line = wrong.split("\r\n").nth(5).unwrap();
            let at = token_column(enc, line, "true");
            client.diagnostics(consumer,4,json!([{"range":range(5,at,at+4),"severity":1,"source":"dotty","code":"typer.application_argument_type_mismatch","message":"Expected Function1[Café, B], found Boolean"}]));
            assert_eq!(client.hover(consumer, 5, local), Value::Null);
            let at = width(&line[..line.rfind("model.`Café`").unwrap()]) + 6;
            assert_eq!(client.hover(consumer, 5, at), Value::Null);
            assert_eq!(
                client.hover(consumer, 4, shape)["contents"]["value"],
                "def shape(f: ContextFunction2[Café, B, C]): Int"
            );
            client.edit(consumer, 5, whole(), &text);
            client.diagnostics(consumer, 5, json!([]));
            assert_eq!(client.references(provider, 1, 6, false), json!(expected));
            assert_eq!(
                client.hover(consumer, 5, local)["contents"]["value"],
                "local: Function1[Café, B]"
            );
            let missing = text.replace(
                "local: model.`Café` => model.B",
                "local: model.`Café` => model.Missing",
            );
            client.edit(consumer, 6, whole(), &missing);
            let line = missing.split("\r\n").nth(5).unwrap();
            let at = token_column(enc, line, "model.Missing");
            client.diagnostics(consumer,6,json!([{"range":range(5,at,at+13),"severity":1,"source":"dotty","code":"typer.type_name_not_found","message":"Unknown type name"}]));
            assert_eq!(client.hover(consumer, 5, local), Value::Null);
            let field = token_column(enc, lines[2], "field:");
            assert_eq!(
                client.hover(consumer, 2, field)["contents"]["value"],
                "field: Function1[Café, B]"
            );
            client.edit(consumer, 7, whole(), &text);
            client.diagnostics(consumer, 7, json!([]));
            assert_eq!(client.references(provider, 1, 6, false), json!(expected));
            client.shutdown();
        }
    }
}

#[test]
fn parameter_mode_hover_signature_help_and_typed_failures_refresh_after_consumer_edits() {
    let model_lines = [
        "package model",
        "class `Café`",
        "class Box[T]",
        "class Ops {",
        " def force(value: => `Café`): `Café` = value",
        " def take(a: Int, b: => Int, c: Boolean, d: => Int): Int = b",
        " def many(values: Box[`Café`]*): Int = 1",
        " def generic[T](value: => T): Int = 1",
        "}",
    ];
    let lines = [
        "package model",
        "class Use {",
        " def copy(o: Ops, x: `Café`): `Café` = o.force(x)",
        " def run(o: Ops): Int = { /* 😀 */ o.take(1, 2, true, 4) }",
        "}",
    ];
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Ops.scala", "file:///second/Use.scala"),
            ("file:///second/Ops.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            client.open(provider, &model_lines.join("\r\n"));
            client.open(consumer, "class Use {}");
            let width = |s: &str| {
                if enc == "utf-8" {
                    s.len()
                } else {
                    s.encode_utf16().count()
                }
            };
            let text = lines.join("\r\n");
            let whole = || json!({"start":{"line":0,"character":0},"end":{"line":4,"character":1}});
            client.edit(consumer, 2, range(0, 0, "class Use {}".len()), &text);
            client.diagnostics(consumer, 2, json!([]));
            let force = token_column(enc, model_lines[4], "force(");
            let many = token_column(enc, model_lines[6], "many(");
            assert_eq!(
                client.hover(provider, 4, force)["contents"]["value"],
                "def force(value: => Café): Café"
            );
            assert_eq!(
                client.hover(provider, 6, many)["contents"]["value"],
                "def many(values: Box[Café]*): Int"
            );
            for row in [4, 6] {
                let at = token_column(enc, model_lines[row], "`Café`");
                assert_eq!(
                    client.hover(provider, row, at)["contents"]["value"],
                    "class Café"
                );
                let definition = client.request(
                    "textDocument/definition",
                    json!({"textDocument":{"uri":provider},"position":{"line":row,"character":at}}),
                );
                assert_eq!(definition[0]["targetUri"], provider);
                assert_eq!(
                    definition[0]["targetSelectionRange"],
                    range(1, 6, 6 + width("`Café`"))
                );
            }
            let at = token_column(enc, model_lines[6], "*");
            assert_eq!(client.hover(provider, 6, at), Value::Null);
            let at = token_column(enc, model_lines[4], "=>");
            assert_eq!(client.hover(provider, 4, at), Value::Null);
            let last = width(&lines[3][..lines[3].rfind('4').unwrap()]);
            let signature = "def take(a: Int, b: => Int, c: Boolean, d: => Int): Int";
            let help = client.signature_help(consumer, 3, last);
            assert_eq!(help["signatures"][0]["label"], signature);
            assert_eq!(help["activeParameter"], 3);
            for (version, expression, code, message, site) in [
                (
                    3,
                    "o.take(1, false, true, 4)",
                    "typer.application_argument_type_mismatch",
                    "Expected Int, found Boolean",
                    "false",
                ),
                (
                    4,
                    "o.many(1)",
                    "typer.varargs_application_parameter_deferred",
                    "Calls with repeated parameters are not supported yet",
                    "o.many(1)",
                ),
                (
                    5,
                    "o.generic(1)",
                    "typer.unsupported_polymorphic_application_shape",
                    "This polymorphic application shape is not supported yet",
                    "o.generic(1)",
                ),
            ] {
                let changed = text.replace("o.take(1, 2, true, 4)", expression);
                client.edit(consumer, version, whole(), &changed);
                let line = changed.split("\r\n").nth(3).unwrap();
                let at = token_column(enc, line, site);
                client.diagnostics(consumer,version,json!([{"range":range(3,at,at+width(site)),"severity":1,"source":"dotty","code":code,"message":message}]));
                let call = token_column(enc, line, expression) + 2;
                assert_eq!(client.hover(consumer, 3, call), Value::Null);
                assert_eq!(
                    client.hover(provider, 6, many)["contents"]["value"],
                    "def many(values: Box[Café]*): Int"
                );
                let copy = token_column(enc, lines[2], "force(");
                assert_eq!(
                    client.hover(consumer, 2, copy)["contents"]["value"],
                    "def force(value: => Café): Café"
                );
            }
            client.edit(consumer, 6, whole(), &text);
            client.diagnostics(consumer, 6, json!([]));
            assert_eq!(
                client.signature_help(consumer, 3, last)["signatures"][0]["label"],
                signature
            );
            for (version, expression, expected) in [
                (7, "o.take(1, 2, true, ", Some(signature)),
                (8, "o.many(", None),
            ] {
                let changed = text.replace("o.take(1, 2, true, 4)", expression);
                client.edit(consumer, version, whole(), &changed);
                let Message::Notification(n) = client.receive() else {
                    panic!("expected syntax findings")
                };
                assert_eq!(n.method, "textDocument/publishDiagnostics");
                assert_eq!(n.params["uri"], consumer);
                assert_eq!(n.params["version"], version);
                let findings = n.params["diagnostics"].as_array().unwrap();
                assert!(!findings.is_empty());
                assert!(
                    findings
                        .iter()
                        .all(|d| d["code"].as_str().unwrap().starts_with("parser."))
                );
                let line = changed.split("\r\n").nth(3).unwrap();
                let cursor = token_column(enc, line, expression) + width(expression);
                let help = client.signature_help(consumer, 3, cursor);
                if let Some(label) = expected {
                    assert_eq!(help["signatures"][0]["label"], label);
                    assert_eq!(help["activeParameter"], 3);
                } else {
                    assert_eq!(help, Value::Null);
                }
            }
            client.edit(consumer, 9, whole(), &text);
            client.diagnostics(consumer, 9, json!([]));
            assert_eq!(
                client.signature_help(consumer, 3, last)["signatures"][0]["label"],
                signature
            );
            client.shutdown();
        }
    }
}

#[test]
fn provider_mode_edits_and_repeated_body_failure_preserve_typed_declarations() {
    let lines = [
        "package model",
        "class `Café`",
        "class Box[T]",
        "class Ops {",
        " def force(value: => `Café`): `Café` = value",
        " def many(values: Box[`Café`]*): Int = 1",
        "}",
    ];
    let caller = "package model\r\nclass Use { def run(o: Ops, x: `Café`): `Café` = o.force(x) }";
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Ops.scala", "file:///second/Use.scala"),
            ("file:///second/Ops.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            let model = lines.join("\r\n");
            client.open(provider, &model);
            client.open(consumer, caller);
            let whole = || json!({"start":{"line":0,"character":0},"end":{"line":6,"character":1}});
            let force = token_column(enc, lines[4], "force(");
            let many = token_column(enc, lines[5], "many(");
            let changed = model
                .replace("value: => `Café`", "value: `Café`")
                .replace("values: Box[`Café`]*", "values: Box[`Café`]");
            client.edit(provider, 2, whole(), &changed);
            client.diagnostics(provider, 2, json!([]));
            assert_eq!(
                client.hover(provider, 4, force)["contents"]["value"],
                "def force(value: Café): Café"
            );
            assert_eq!(
                client.hover(provider, 5, many)["contents"]["value"],
                "def many(values: Box[Café]): Int"
            );
            let broken = model.replace("*): Int = 1", "*): Int = values");
            client.edit(provider, 3, whole(), &broken);
            let line = broken.split("\r\n").nth(5).unwrap();
            let at = token_column(enc, line, "= values") + 2;
            client.diagnostics(provider,3,json!([{"range":range(5,at,at+6),"severity":1,"source":"dotty","code":"typer.varargs_parameter_reference_deferred","message":"Reading a repeated parameter requires sequence typing"}]));
            assert_eq!(
                client.hover(provider, 5, many)["contents"]["value"],
                "def many(values: Box[Café]*): Int"
            );
            let parameter = token_column(enc, lines[5], "values:");
            assert_eq!(
                client.hover(provider, 5, parameter)["contents"]["value"],
                "values: Box[Café]*"
            );
            let read = token_column(enc, line, "= values") + 2;
            assert_eq!(client.hover(provider, 5, read), Value::Null);
            client.edit(provider, 4, whole(), &model);
            client.diagnostics(provider, 4, json!([]));
            assert_eq!(
                client.hover(provider, 4, force)["contents"]["value"],
                "def force(value: => Café): Café"
            );
            assert_eq!(
                client.hover(provider, 5, many)["contents"]["value"],
                "def many(values: Box[Café]*): Int"
            );
            client.shutdown();
        }
    }
}

#[test]
fn literal_signatures_checked_overloads_and_unfinished_calls_refresh_over_stdio() {
    let model_lines = [
        "package model",
        "class Box[T](val value: T)",
        "class Ops {",
        " def take(a: 1, b: true, c: 1L, d: 'a'): Int = 1",
        " def pick(a: Int, b: Boolean, c: 1, d: Int): Int = 1",
        " def pick(a: Int, b: Boolean, c: 2, d: Boolean): Int = 1",
        " def one(value: 1): 1 = 1",
        " def kinds(f: 1.0f, d: 1.0, text: \"Café\\n😀\"): Int = 1",
        "}",
    ];
    let lines = [
        "package model",
        "class Use {",
        " def run(o: Ops): Int = { /* 😀 */ o.take(1, true, 1L, 'a') }",
        " def good(o: Ops): 1 = o.one(1)",
        " def make(): Box[1] = new Box[1](1)",
        "}",
    ];
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Ops.scala", "file:///second/Use.scala"),
            ("file:///second/Ops.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            client.open(provider, &model_lines.join("\r\n"));
            client.open(consumer, "class Use {}");
            let text = lines.join("\r\n");
            let whole = || json!({"start":{"line":0,"character":0},"end":{"line":5,"character":1}});
            let width = |s: &str| {
                if enc == "utf-8" {
                    s.len()
                } else {
                    s.encode_utf16().count()
                }
            };
            client.edit(consumer, 2, range(0, 0, "class Use {}".len()), &text);
            client.diagnostics(consumer, 2, json!([]));
            let take_label = "def take(a: 1, b: true, c: 1L, d: 'a'): Int";
            let at = token_column(enc, model_lines[3], "take(");
            assert_eq!(
                client.hover(provider, 3, at)["contents"]["value"],
                take_label
            );
            let at = token_column(enc, model_lines[7], "kinds(");
            assert_eq!(
                client.hover(provider, 7, at)["contents"]["value"],
                "def kinds(f: 1.0f, d: 1.0, text: \"Café\\n\\uD83D\\uDE00\"): Int"
            );
            let last = token_column(enc, lines[2], "'a'");
            let help = client.signature_help(consumer, 2, last);
            assert_eq!(help["signatures"][0]["label"], take_label);
            assert_eq!(help["activeParameter"], 3);
            let boxed = token_column(enc, lines[4], "Box[1]");
            assert_eq!(
                client.hover(consumer, 4, boxed)["contents"]["value"],
                "class Box[1]"
            );
            let target = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":consumer},"position":{"line":4,"character":boxed}}),
            );
            assert_eq!(target[0]["targetUri"], provider);
            assert_eq!(target[0]["targetSelectionRange"], range(1, 6, 9));
            assert_eq!(client.hover(consumer, 4, boxed + 4), Value::Null);
            let bad = text.replace("o.one(1)", "o.one(2)");
            client.edit(consumer, 3, whole(), &bad);
            let line = bad.split("\r\n").nth(3).unwrap();
            let at = token_column(enc, line, "one(2)") + 4;
            client.diagnostics(consumer,3,json!([{"range":range(3,at,at+1),"severity":1,"source":"dotty","code":"typer.application_argument_type_mismatch","message":"Expected 1, found 2"}]));
            assert_eq!(client.hover(consumer, 3, at - 4), Value::Null);
            assert_eq!(
                client.signature_help(consumer, 2, last)["signatures"][0]["label"],
                take_label
            );
            client.edit(consumer, 4, whole(), &text);
            client.diagnostics(consumer, 4, json!([]));
            for (version, expression, row, label) in [
                (
                    5,
                    "o.pick(1, true, 1, 7)",
                    4,
                    "def pick(a: Int, b: Boolean, c: 1, d: Int): Int",
                ),
                (
                    6,
                    "o.pick(1, true, 2, false)",
                    5,
                    "def pick(a: Int, b: Boolean, c: 2, d: Boolean): Int",
                ),
            ] {
                let changed = text.replace("o.take(1, true, 1L, 'a')", expression);
                client.edit(consumer, version, whole(), &changed);
                client.diagnostics(consumer, version, json!([]));
                let line = changed.split("\r\n").nth(2).unwrap();
                let cursor = token_column(enc, line, expression) + width(expression) - 2;
                let help = client.signature_help(consumer, 2, cursor);
                assert_eq!(help["signatures"][0]["label"], label);
                assert_eq!(help["activeParameter"], 3);
                let at = token_column(enc, line, "pick(");
                let target = client.request(
                    "textDocument/definition",
                    json!({"textDocument":{"uri":consumer},"position":{"line":2,"character":at}}),
                );
                let name = token_column(enc, model_lines[row], "pick(");
                assert_eq!(target[0]["targetUri"], provider);
                assert_eq!(
                    target[0]["targetSelectionRange"],
                    range(row, name, name + 4)
                );
            }
            for (version, expression, expected) in [
                (
                    7,
                    "o.pick(1, true, 1, ",
                    Some("def pick(a: Int, b: Boolean, c: 1, d: Int): Int"),
                ),
                (8, "o.pick(1, true, 3, ", None),
                (9, "o.take(1, true, 1L, ", Some(take_label)),
                (10, "o.take(2, ", None),
            ] {
                let changed = text.replace("o.take(1, true, 1L, 'a')", expression);
                client.edit(consumer, version, whole(), &changed);
                let Message::Notification(n) = client.receive() else {
                    panic!("expected parser findings")
                };
                assert_eq!(n.method, "textDocument/publishDiagnostics");
                assert_eq!(n.params["uri"], consumer);
                assert_eq!(n.params["version"], version);
                let findings = n.params["diagnostics"].as_array().unwrap();
                assert!(!findings.is_empty());
                assert!(
                    findings
                        .iter()
                        .all(|d| d["code"].as_str().unwrap().starts_with("parser."))
                );
                let line = changed.split("\r\n").nth(2).unwrap();
                let help = client.signature_help(
                    consumer,
                    2,
                    token_column(enc, line, expression) + width(expression),
                );
                if let Some(label) = expected {
                    assert_eq!(help["signatures"][0]["label"], label);
                    assert_eq!(help["activeParameter"], 3);
                } else {
                    assert_eq!(help, Value::Null);
                }
            }
            client.edit(consumer, 11, whole(), &text);
            client.diagnostics(consumer, 11, json!([]));
            assert_eq!(
                client.signature_help(consumer, 2, last)["signatures"][0]["label"],
                take_label
            );
            client.shutdown();
        }
    }
}

#[test]
fn provider_literal_edits_and_rejected_bodies_keep_declarations_and_independent_client_calls() {
    let lines = [
        "package model",
        "class Box[T]",
        "class Ops {",
        " def chosen(value: 1): 1 = 1",
        " def shape(value: Box[1]): Int = 1",
        " def text(value: \"Café\\n😀\"): Int = 1",
        " def other(): Int = 7",
        "}",
    ];
    let caller = "package model\r\nclass Use { def run(o: Ops): Int = o.other() }";
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Ops.scala", "file:///second/Use.scala"),
            ("file:///second/Ops.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            let original = lines.join("\r\n");
            client.open(provider, &original);
            client.open(consumer, caller);
            let whole = || json!({"start":{"line":0,"character":0},"end":{"line":7,"character":1}});
            let at = token_column(enc, lines[3], "chosen(");
            let snapshot = client.hover(provider, 3, at);
            let changed = original
                .replace("chosen(value: 1): 1 = 1", "chosen(value: 2): 2 = 2")
                .replace("Box[1]", "Box[2]")
                .replace("Café\\n😀", "different");
            client.edit(provider, 2, whole(), &changed);
            client.diagnostics(provider, 2, json!([]));
            assert_eq!(
                client.hover(provider, 3, at)["contents"]["value"],
                "def chosen(value: 2): 2"
            );
            let boxed = token_column(enc, lines[4], "Box[1]");
            assert_eq!(
                client.hover(provider, 4, boxed)["contents"]["value"],
                "class Box[2]"
            );
            let string = token_column(enc, lines[5], "text(");
            assert_eq!(
                client.hover(provider, 5, string)["contents"]["value"],
                "def text(value: \"different\"): Int"
            );
            let broken = changed.replace("chosen(value: 2): 2 = 2", "chosen(value: 2): 2 = 1");
            client.edit(provider, 3, whole(), &broken);
            let line = broken.split("\r\n").nth(3).unwrap();
            let rhs = token_column(enc, line, "= 1") + 2;
            client.diagnostics(provider,3,json!([{"range":range(3,rhs,rhs+1),"severity":1,"source":"dotty","code":"typer.expected_expression_type_mismatch","message":"Expected 2, found 1"}]));
            assert_eq!(
                client.hover(provider, 3, at)["contents"]["value"],
                "def chosen(value: 2): 2"
            );
            let other = token_column(enc, caller.split("\r\n").nth(1).unwrap(), "other(");
            assert_eq!(
                client.hover(consumer, 1, other)["contents"]["value"],
                "def other(): Int"
            );
            client.edit(provider, 4, whole(), &changed);
            client.diagnostics(provider, 4, json!([]));
            client.edit(provider, 5, whole(), &original);
            client.diagnostics(provider, 5, json!([]));
            assert_eq!(client.hover(provider, 3, at), snapshot);
            client.shutdown();
        }
    }
}

#[test]
fn retained_mismatch_types_drive_literal_messages_and_related_overload_reasons() {
    let model = [
        "package model",
        "class Ops {",
        " def one(value: 1): 1 = 1",
        " def pick(a: 1, b: Int): Int = 1",
        " def pick(a: 2, b: Boolean): Int = 1",
        "}",
    ];
    let lines = [
        "package model",
        "class Use {",
        " def arg(o: Ops): Int = { /* 😀 */ o.one(1) }",
        " def result(): true = true",
        " def call(o: Ops): Int = o.pick(1,0)",
        "}",
    ];
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Ops.scala", "file:///second/Use.scala"),
            ("file:///second/Ops.scala", "file:///first/Use.scala"),
        ] {
            let mut client =
                Client::start_configured(enc, vec![provider, consumer], Value::Null, true);
            client.open(provider, &model.join("\r\n"));
            client.open(consumer, "class Use {}");
            let text = lines.join("\r\n");
            let whole = || json!({"start":{"line":0,"character":0},"end":{"line":5,"character":1}});
            client.edit(consumer, 2, range(0, 0, "class Use {}".len()), &text);
            client.diagnostics(consumer, 2, json!([]));
            let bad = text
                .replace("o.one(1)", "o.one(2)")
                .replace("true = true", "true = false");
            client.edit(consumer, 3, whole(), &bad);
            let actual_lines: Vec<_> = bad.split("\r\n").collect();
            let arg = token_column(enc, actual_lines[2], "one(2)") + 4;
            let result = token_column(enc, actual_lines[3], "false");
            client.diagnostics(consumer,3,json!([
                {"range":range(2,arg,arg+1),"severity":1,"source":"dotty","code":"typer.application_argument_type_mismatch","message":"Expected 1, found 2"},
                {"range":range(3,result,result+5),"severity":1,"source":"dotty","code":"typer.expected_expression_type_mismatch","message":"Expected true, found false"},
            ]));
            client.edit(consumer, 4, whole(), &text);
            client.diagnostics(consumer, 4, json!([]));
            let rejected = text.replace("o.pick(1,0)", "o.pick(3,0)");
            client.edit(consumer, 5, whole(), &rejected);
            let Message::Notification(n) = client.receive() else {
                panic!("expected overload diagnostic")
            };
            assert_eq!(n.params["uri"], consumer);
            assert_eq!(n.params["version"], 5);
            let reports = n.params["diagnostics"].as_array().unwrap();
            assert_eq!(reports.len(), 1);
            assert_eq!(reports[0]["code"], "typer.no_applicable_overload");
            assert_eq!(reports[0]["message"], "No overload accepts these arguments");
            let related = reports[0]["relatedInformation"].as_array().unwrap();
            assert_eq!(related.len(), 4);
            for message in ["Expected 1, found 3", "Expected 2, found 3"] {
                assert_eq!(
                    related.iter().filter(|r| r["message"] == message).count(),
                    2
                );
            }
            for r in related {
                assert!(r["location"]["uri"] == provider || r["location"]["uri"] == consumer);
            }
            client.edit(consumer, 6, whole(), &text);
            client.diagnostics(consumer, 6, json!([]));
            client.shutdown();
        }
    }
}

#[test]
fn retained_field_and_result_comparisons_survive_provider_failure_edit_and_repair() {
    let lines = [
        "package model",
        "class Ops {",
        " val field: 1 = 1",
        " def result(): true = true",
        " def other(): Int = 7",
        "}",
    ];
    let caller = "package model\r\nclass Use { def run(o: Ops): Int = o.other() }";
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Ops.scala", "file:///second/Use.scala"),
            ("file:///second/Ops.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            let text = lines.join("\r\n");
            client.open(provider, &text);
            client.open(consumer, caller);
            let whole = || json!({"start":{"line":0,"character":0},"end":{"line":5,"character":1}});
            let bad = text
                .replace("field: 1 = 1", "field: 1 = 2")
                .replace("true = true", "true = false");
            client.edit(provider, 2, whole(), &bad);
            let bad_lines: Vec<_> = bad.split("\r\n").collect();
            let field = token_column(enc, bad_lines[2], "= 2") + 2;
            let result = token_column(enc, bad_lines[3], "false");
            client.diagnostics(provider,2,json!([
                {"range":range(2,field,field+1),"severity":1,"source":"dotty","code":"typer.expected_expression_type_mismatch","message":"Expected 1, found 2"},
                {"range":range(3,result,result+5),"severity":1,"source":"dotty","code":"typer.expected_expression_type_mismatch","message":"Expected true, found false"},
            ]));
            let other = token_column(enc, caller.split("\r\n").nth(1).unwrap(), "other(");
            assert_eq!(
                client.hover(consumer, 1, other)["contents"]["value"],
                "def other(): Int"
            );
            let edited = text
                .replace("field: 1 = 1", "field: 2 = 2")
                .replace("true = true", "false = false");
            client.edit(provider, 3, whole(), &edited);
            client.diagnostics(provider, 3, json!([]));
            let field = token_column(enc, lines[2], "field:");
            assert_eq!(
                client.hover(provider, 2, field)["contents"]["value"],
                "field: 2"
            );
            let method = token_column(enc, lines[3], "result(");
            assert_eq!(
                client.hover(provider, 3, method)["contents"]["value"],
                "def result(): false"
            );
            client.edit(provider, 4, whole(), &text);
            client.diagnostics(provider, 4, json!([]));
            assert_eq!(
                client.hover(provider, 2, field)["contents"]["value"],
                "field: 1"
            );
            client.shutdown();
        }
    }
}

#[test]
fn retained_applied_mismatch_types_render_nested_values_and_clear_after_annotation_repair() {
    let model = "package model\r\nclass Box[T]\r\nclass Ops { def need(value: Box[1]): Int = 1 }";
    let line = "class Use { def run(o: Ops, b: Box[2]): Int = { /* 😀 */ o.need(b) } }";
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Ops.scala", "file:///second/Use.scala"),
            ("file:///second/Ops.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            client.open(provider, model);
            client.open(consumer, "class Use {}");
            let text = format!("package model\r\n{line}");
            client.edit(consumer, 2, range(0, 0, "class Use {}".len()), &text);
            let at = token_column(enc, line, "need(b)") + 5;
            client.diagnostics(consumer,2,json!([{"range":range(1,at,at+1),"severity":1,"source":"dotty","code":"typer.application_argument_type_mismatch","message":"Expected Box[1], found Box[2]"}]));
            let width = if enc == "utf-8" {
                line.len()
            } else {
                line.encode_utf16().count()
            };
            client.edit(
                consumer,
                3,
                json!({"start":{"line":0,"character":0},"end":{"line":1,"character":width}}),
                &text.replace("Box[2]", "Box[1]"),
            );
            client.diagnostics(consumer, 3, json!([]));
            client.shutdown();
        }
    }
}

#[test]
fn specialized_comparisons_render_owned_types_and_clear_after_each_consumer_repair() {
    let model = "package model\r\nclass Ops { def value(): Int = 7 }";
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Ops.scala", "file:///second/Use.scala"),
            ("file:///second/Ops.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            client.open(provider, model);
            let mut previous = "class Use {}".to_owned();
            client.open(consumer, &previous);
            let width = |s: &str| {
                if enc == "utf-8" {
                    s.len()
                } else {
                    s.encode_utf16().count()
                }
            };
            let whole = |text: &str| {
                let lines: Vec<_> = text.split("\r\n").collect();
                json!({"start":{"line":0,"character":0},"end":{"line":lines.len()-1,"character":width(lines.last().unwrap())}})
            };
            let mut version = 1;
            for (body, result, repair, code, message) in [
                (
                    "if «1» then 1 else 0",
                    "Int",
                    "if flag then 1 else 0",
                    "typer.if_condition_type_mismatch",
                    "Expected Boolean, found Int",
                ),
                (
                    "while «1» do ()",
                    "Unit",
                    "while false do ()",
                    "typer.while_condition_type_mismatch",
                    "Expected Boolean, found Int",
                ),
                (
                    "return «false»",
                    "Int",
                    "return 7",
                    "typer.return_expression_type_mismatch",
                    "Expected Int, found Boolean",
                ),
                (
                    "«return»",
                    "Int",
                    "return 7",
                    "typer.return_expression_type_mismatch",
                    "Expected Int, found Unit",
                ),
                (
                    "return «2»",
                    "1",
                    "return 1",
                    "typer.return_expression_type_mismatch",
                    "Expected 1, found 2",
                ),
                (
                    "{ val n: 1 = «2»; 7 }",
                    "Int",
                    "{ val n: 1 = 1; 7 }",
                    "typer.local_value_type_mismatch",
                    "Expected 1, found 2",
                ),
                (
                    "{ var n: Int = «false»; 7 }",
                    "Int",
                    "{ var n: Int = 1; 7 }",
                    "typer.local_value_type_mismatch",
                    "Expected Int, found Boolean",
                ),
                (
                    "{ var n: 1 = 1; n = «2»; 7 }",
                    "Int",
                    "{ var n: 1 = 1; n = 1; 7 }",
                    "typer.expected_expression_type_mismatch",
                    "Expected 1, found 2",
                ),
            ] {
                let source = |body: &str| {
                    format!(
                        "package model\r\nclass Use {{ def bad(o: Ops, flag: Boolean): {result} = {{ /* 😀 */ {body} }}; def good(o: Ops): Int = o.value() }}"
                    )
                };
                let marked = source(body);
                let (before, tail) = marked.split_once('«').unwrap();
                let (selected, after) = tail.split_once('»').unwrap();
                let text = format!("{before}{selected}{after}");
                version += 1;
                client.edit(consumer, version, whole(&previous), &text);
                let column = width(before.rsplit("\r\n").next().unwrap());
                client.diagnostics(consumer,version,json!([{"range":range(1,column,column+width(selected)),"severity":1,"source":"dotty","code":code,"message":message}]));
                let line = text.split("\r\n").nth(1).unwrap();
                assert_eq!(
                    client.hover(consumer, 1, token_column(enc, line, "o.value()") + 2)["contents"]
                        ["value"],
                    "def value(): Int"
                );
                assert_eq!(
                    client.hover(consumer, 1, token_column(enc, line, "bad("))["contents"]["value"],
                    format!("def bad(o: Ops, flag: Boolean): {result}")
                );
                let repaired = source(repair);
                version += 1;
                client.edit(consumer, version, whole(&text), &repaired);
                client.diagnostics(consumer, version, json!([]));
                previous = repaired;
            }
            client.shutdown();
        }
    }
}

#[test]
fn specialized_provider_errors_keep_independent_calls_and_refresh_applied_types_after_edit() {
    let lines = [
        "package model",
        "class Box[T]",
        "class Ops {",
        " def check(b: Box[2]): Int = { /* 😀 */ val café: Box[2] = b; 7 }",
        " def result(): Int = return 7",
        " def other(): Int = 7",
        "}",
    ];
    let caller = "package model\r\nclass Use { def run(o: Ops): Int = o.other() }";
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Ops.scala", "file:///second/Use.scala"),
            ("file:///second/Ops.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            let original = lines.join("\r\n");
            client.open(provider, &original);
            client.open(consumer, caller);
            let whole = || json!({"start":{"line":0,"character":0},"end":{"line":6,"character":1}});
            let bad = original
                .replace("café: Box[2]", "café: Box[1]")
                .replace("return 7", "return false");
            client.edit(provider, 2, whole(), &bad);
            let current: Vec<_> = bad.split("\r\n").collect();
            let value = token_column(enc, current[3], "= b") + 2;
            let result = token_column(enc, current[4], "false");
            let result_error = json!({"range":range(4,result,result+5),"severity":1,"source":"dotty","code":"typer.return_expression_type_mismatch","message":"Expected Int, found Boolean"});
            client.diagnostics(provider,2,json!([
                {"range":range(3,value,value+1),"severity":1,"source":"dotty","code":"typer.local_value_type_mismatch","message":"Expected Box[1], found Box[2]"},
                result_error.clone(),
            ]));
            let other = token_column(enc, caller.split("\r\n").nth(1).unwrap(), "other(");
            assert_eq!(
                client.hover(consumer, 1, other)["contents"]["value"],
                "def other(): Int"
            );
            let check = token_column(enc, current[3], "check(");
            assert_eq!(
                client.hover(provider, 3, check)["contents"]["value"],
                "def check(b: Box[2]): Int"
            );
            let partially_repaired = bad.replace("b: Box[2]", "b: Box[1]");
            client.edit(provider, 3, whole(), &partially_repaired);
            client.diagnostics(provider, 3, json!([result_error]));
            assert_eq!(
                client.hover(provider, 3, check)["contents"]["value"],
                "def check(b: Box[1]): Int"
            );
            assert_eq!(
                client.hover(consumer, 1, other)["contents"]["value"],
                "def other(): Int"
            );
            client.edit(provider, 4, whole(), &original);
            client.diagnostics(provider, 4, json!([]));
            assert_eq!(
                client.hover(provider, 3, check)["contents"]["value"],
                "def check(b: Box[2]): Int"
            );
            client.shutdown();
        }
    }
}

#[test]
fn indecisive_comparisons_transition_to_proven_mismatches_and_clear_after_consumer_edits() {
    let model = "package model\r\nclass Ops { def only(value: Int): Int = value; def choose(left: Int, right: Boolean): Int = left; def later(flag: Boolean)(value: Int): Int = value; def value(): Int = 7 }";
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Ops.scala", "file:///second/Use.scala"),
            ("file:///second/Ops.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            client.open(provider, model);
            let mut previous = "class Use {}".to_owned();
            client.open(consumer, &previous);
            let width = |s: &str| {
                if enc == "utf-8" {
                    s.len()
                } else {
                    s.encode_utf16().count()
                }
            };
            let whole = |text: &str| {
                let lines: Vec<_> = text.split("\r\n").collect();
                json!({"start":{"line":0,"character":0},"end":{"line":lines.len()-1,"character":width(lines.last().unwrap())}})
            };
            let mut version = 1;
            for (body, result, code, wrong, repair, expected, mismatch_message) in [
                (
                    "«value»",
                    "Int",
                    "typer.expected_expression_conformance_unsupported",
                    "Boolean",
                    "Int",
                    "Int",
                    "Expression does not conform to the expected type",
                ),
                (
                    "o.only(«value»)",
                    "Int",
                    "typer.application_argument_conformance_unsupported",
                    "Boolean",
                    "Int",
                    "Int",
                    "Expected Int, found Boolean",
                ),
                (
                    "o.choose(right = true, left = «value»)",
                    "Int",
                    "typer.application_argument_conformance_unsupported",
                    "Boolean",
                    "Int",
                    "Int",
                    "Expected Int, found Boolean",
                ),
                (
                    "o.later(true)(«value»)",
                    "Int",
                    "typer.application_argument_conformance_unsupported",
                    "Boolean",
                    "Int",
                    "Int",
                    "Expected Int, found Boolean",
                ),
                (
                    "if «value» then 1 else 0",
                    "Int",
                    "typer.if_condition_conformance_unsupported",
                    "Int",
                    "Boolean",
                    "Boolean",
                    "Expected Boolean, found Int",
                ),
                (
                    "while «value» do ()",
                    "Unit",
                    "typer.while_condition_conformance_unsupported",
                    "Int",
                    "Boolean",
                    "Boolean",
                    "Expected Boolean, found Int",
                ),
                (
                    "return «value»",
                    "Int",
                    "typer.return_expression_conformance_unsupported",
                    "Boolean",
                    "Int",
                    "Int",
                    "Expected Int, found Boolean",
                ),
                (
                    "«return»",
                    "T",
                    "typer.return_expression_conformance_unsupported",
                    "Int",
                    "Unit",
                    "T",
                    "Expected Int, found Unit",
                ),
                (
                    "{ val n: Int = «value»; 7 }",
                    "Int",
                    "typer.local_value_conformance_unsupported",
                    "Boolean",
                    "Int",
                    "Int",
                    "Expected Int, found Boolean",
                ),
                (
                    "{ var n: Int = «value»; 7 }",
                    "Int",
                    "typer.local_value_conformance_unsupported",
                    "Boolean",
                    "Int",
                    "Int",
                    "Expected Int, found Boolean",
                ),
            ] {
                let source = |parameter: &str, result: &str| {
                    format!(
                        "package model\r\nclass Use {{ def bad[T](o: Ops, value: {parameter}): {result} = /* 😀 */ {body}; def good(o: Ops): Int = o.value() }}"
                    )
                };
                for (parameter, result, message, code) in [
                    (
                        "T",
                        result,
                        format!(
                            "Cannot check whether {} conforms to {expected}",
                            if result == "T" { "Unit" } else { "T" }
                        ),
                        code.to_owned(),
                    ),
                    (
                        if result == "T" { "T" } else { wrong },
                        if result == "T" { wrong } else { result },
                        mismatch_message.to_owned(),
                        code.replace("_conformance_unsupported", "_type_mismatch"),
                    ),
                ] {
                    let marked = source(parameter, result);
                    let (before, tail) = marked.split_once('«').unwrap();
                    let (selected, after) = tail.split_once('»').unwrap();
                    let text = format!("{before}{selected}{after}");
                    version += 1;
                    client.edit(consumer, version, whole(&previous), &text);
                    let column = width(before.rsplit("\r\n").next().unwrap());
                    client.diagnostics(consumer,version,json!([{"range":range(1,column,column+width(selected)),"severity":1,"source":"dotty","code":code,"message":message}]));
                    let line = text.split("\r\n").nth(1).unwrap();
                    assert_eq!(
                        client.hover(consumer, 1, token_column(enc, line, "o.value()") + 2)["contents"]
                            ["value"],
                        "def value(): Int"
                    );
                    previous = text;
                }
                let fixed = source(
                    if result == "T" { "T" } else { repair },
                    if result == "T" { repair } else { result },
                )
                .replace(['«', '»'], "");
                version += 1;
                client.edit(consumer, version, whole(&previous), &fixed);
                client.diagnostics(consumer, version, json!([]));
                previous = fixed;
            }
            client.shutdown();
        }
    }
}

#[test]
fn indecisive_provider_comparisons_refresh_after_signature_edits_without_hiding_other_calls() {
    let lines = [
        "package model",
        "class Ops {",
        " def returning[T](value: T): Int = /* 😀 */ 7",
        " def initializing[T](value: T): Int = { /* 😀 */ val café: Int = 7; 7 }",
        " def stable(): Int = 7",
        "}",
    ];
    let caller = "package model\r\nclass Use { def run(o: Ops): Int = o.stable() }";
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Ops.scala", "file:///second/Use.scala"),
            ("file:///second/Ops.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            let original = lines.join("\r\n");
            client.open(provider, &original);
            client.open(consumer, caller);
            let whole = || json!({"start":{"line":0,"character":0},"end":{"line":5,"character":1}});
            let bad = original
                .replace("/* 😀 */ 7", "/* 😀 */ return value")
                .replace("café: Int = 7", "café: Int = value");
            let reports = |text: &str, proven: bool| {
                let lines: Vec<_> = text.split("\r\n").collect();
                let ret = token_column(enc, lines[2], "return value") + 7;
                let local = token_column(enc, lines[3], "= value") + 2;
                let suffix = if proven {
                    "type_mismatch"
                } else {
                    "conformance_unsupported"
                };
                let message = if proven {
                    "Expected Int, found Boolean"
                } else {
                    "Cannot check whether T conforms to Int"
                };
                json!([
                    {"range":range(2,ret,ret+5),"severity":1,"source":"dotty","code":format!("typer.return_expression_{suffix}"),"message":message},
                    {"range":range(3,local,local+5),"severity":1,"source":"dotty","code":format!("typer.local_value_{suffix}"),"message":message},
                ])
            };
            client.edit(provider, 2, whole(), &bad);
            client.diagnostics(provider, 2, reports(&bad, false));
            let stable = token_column(enc, caller.split("\r\n").nth(1).unwrap(), "stable(");
            assert_eq!(
                client.hover(consumer, 1, stable)["contents"]["value"],
                "def stable(): Int"
            );
            let wrong = bad.replace("value: T", "value: Boolean");
            client.edit(provider, 3, whole(), &wrong);
            client.diagnostics(provider, 3, reports(&wrong, true));
            let fixed = bad.replace("value: T", "value: Int");
            client.edit(provider, 4, whole(), &fixed);
            client.diagnostics(provider, 4, json!([]));
            let returning = token_column(enc, lines[2], "returning[");
            assert_eq!(
                client.hover(provider, 2, returning)["contents"]["value"],
                "def returning[T >: Nothing <: Any](value: Int): Int"
            );
            assert_eq!(
                client.hover(consumer, 1, stable)["contents"]["value"],
                "def stable(): Int"
            );
            client.edit(provider, 5, whole(), &original);
            client.diagnostics(provider, 5, json!([]));
            assert_eq!(
                client.hover(provider, 2, returning)["contents"]["value"],
                "def returning[T >: Nothing <: Any](value: T): Int"
            );
            client.shutdown();
        }
    }
}

#[test]
fn rapid_provider_edits_publish_the_latest_signature_and_diagnostics_in_both_encodings() {
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Ops.scala", "file:///second/Use.scala"),
            ("file:///second/Ops.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            let model = "package demo\r\nclass Ops { /* 😀 */ def take(n: Int): Int = n }";
            let caller = "package demo\r\nclass Use { /* 😀 */ def run(o: Ops): Int = o.take(1) }";
            client.open(provider, model);
            client.open(consumer, caller);
            let at = token_column(enc, caller.split("\r\n").nth(1).unwrap(), "o.take(1)") + 2;
            assert_eq!(
                client.hover(consumer, 1, at)["contents"]["value"],
                "def take(n: Int): Int"
            );
            let wrong = model
                .replace("n: Int", "n: Boolean")
                .replace("= n }", "= 7 }");
            let latest = model
                .replace("n: Int", "latest: Int")
                .replace("= n }", "= latest }");
            for (version, text) in [(2, wrong), (3, latest)] {
                client.notify("textDocument/didChange",json!({"textDocument":{"uri":provider,"version":version},"contentChanges":[{"text":text}]}));
            }
            let id = lsp_server::RequestId::from(client.next_id);
            client.next_id += 1;
            client.send(Request::new(
                id.clone(),
                "textDocument/hover".into(),
                json!({"textDocument":{"uri":consumer},"position":{"line":1,"character":at}}),
            ));
            let mut reports = std::collections::BTreeMap::new();
            let mut saw_latest = false;
            let mut reply = None;
            while reply.is_none() || !saw_latest {
                match client
                    .incoming
                    .recv_timeout(TIMEOUT)
                    .expect("latest LSP result")
                {
                    Message::Notification(n) if n.method == "textDocument/publishDiagnostics" => {
                        let uri = n.params["uri"].as_str().unwrap().to_owned();
                        if uri == provider {
                            let version = n.params["version"].as_i64().unwrap();
                            assert!(
                                !saw_latest || version == 3,
                                "a stale provider result followed version 3"
                            );
                            saw_latest |= version == 3;
                        }
                        if saw_latest {
                            assert_eq!(n.params["diagnostics"], json!([]));
                        }
                        reports.insert(uri, n.params["diagnostics"].clone());
                    }
                    Message::Response(r) => {
                        assert_eq!(r.id, id);
                        assert!(r.error.is_none(), "{:?}", r.error);
                        reply = r.result;
                    }
                    other => panic!("unexpected message: {other:?}"),
                }
            }
            assert_eq!(
                reply.unwrap()["contents"]["value"],
                "def take(latest: Int): Int"
            );
            assert_eq!(reports[provider], json!([]));
            assert_eq!(reports[consumer], json!([]));
            let definition = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":consumer},"position":{"line":1,"character":at}}),
            );
            assert_eq!(definition[0]["targetUri"], provider);
            client.shutdown();
        }
    }
}

#[test]
fn rapid_unfinished_receiver_edits_publish_current_help_and_switch_to_checked_views() {
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Box.scala", "file:///second/Use.scala"),
            ("file:///second/Box.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            let model = "class Box[T] { def pick(a: T, b: Int, n: Int, tail: Boolean): T = a; def pick(a: T, b: Int, flag: Boolean, tail: Int): T = a }";
            let initial = "class Use {\r\n def good(): Int = 7\r\n def run(b: Box[Int]): Any = /* 😀 */ b.pick(7,1,2,true)\r\n}";
            let middle = initial.replace("b.pick(7,1,2,true)", "b.pick(7,1,");
            let latest = initial
                .replace("Box[Int]", "Box[Boolean]")
                .replace("b.pick(7,1,2,true)", "b.pick(true,1,false,");
            client.open(provider, model);
            client.open(consumer, initial);
            let first_line = initial.split("\r\n").nth(2).unwrap();
            let first = token_column(enc, first_line, "b.pick") + 2;
            assert_eq!(
                client.hover(consumer, 2, first)["contents"]["value"],
                "def pick(a: Int, b: Int, n: Int, tail: Boolean): Int"
            );
            for (version, text) in [(2, middle.as_str()), (3, latest.as_str())] {
                client.notify("textDocument/didChange", json!({"textDocument":{"uri":consumer,"version":version},"contentChanges":[{"text":text}]}));
            }
            let line = latest.split("\r\n").nth(2).unwrap();
            let cursor = if enc == "utf-8" {
                line.len()
            } else {
                line.encode_utf16().count()
            };
            let id = lsp_server::RequestId::from(client.next_id);
            client.next_id += 1;
            client.send(Request::new(
                id.clone(),
                "textDocument/signatureHelp".into(),
                json!({"textDocument":{"uri":consumer},"position":{"line":2,"character":cursor}}),
            ));
            let mut saw_latest = false;
            let mut reply = None;
            while reply.is_none() || !saw_latest {
                match client
                    .incoming
                    .recv_timeout(TIMEOUT)
                    .expect("latest incomplete signature")
                {
                    Message::Notification(n) if n.method == "textDocument/publishDiagnostics" => {
                        if n.params["uri"] == consumer {
                            let version = n.params["version"].as_i64().unwrap();
                            assert!(
                                !saw_latest || version == 3,
                                "stale index published after the current revision"
                            );
                            if version == 3 {
                                saw_latest = true;
                                let findings = n.params["diagnostics"].as_array().unwrap();
                                assert!(!findings.is_empty());
                                assert!(
                                    findings.iter().all(|d| d["code"]
                                        .as_str()
                                        .unwrap()
                                        .starts_with("parser."))
                                );
                            }
                        }
                    }
                    Message::Response(r) => {
                        assert_eq!(r.id, id);
                        assert!(r.error.is_none());
                        reply = r.result;
                    }
                    other => panic!("unexpected message: {other:?}"),
                }
            }
            let help = reply.unwrap();
            assert_eq!(help["activeParameter"], 3);
            assert_eq!(help["signatures"].as_array().unwrap().len(), 1);
            let label = "def pick(a: Boolean, b: Int, flag: Boolean, tail: Int): Boolean";
            assert_eq!(help["signatures"][0]["label"], label);
            let at = token_column(enc, line, "b.pick") + 2;
            assert!(client.hover(consumer, 2, at).is_null());
            assert_eq!(
                client.hover(consumer, 1, 5)["contents"]["value"],
                "def good(): Int"
            );
            let repaired = latest.replace("b.pick(true,1,false,", "b.pick(true,1,false,5)");
            client.notify("textDocument/didChange", json!({"textDocument":{"uri":consumer,"version":4},"contentChanges":[{"text":repaired}]}));
            client.diagnostics(consumer, 4, json!([]));
            assert_eq!(client.hover(consumer, 2, at)["contents"]["value"], label);
            let definition = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":consumer},"position":{"line":2,"character":at}}),
            );
            assert_eq!(definition[0]["targetUri"], provider);
            client.shutdown();
        }
    }
}

#[test]
fn rapid_edits_through_a_long_lexical_error_keep_only_current_reports_and_navigation() {
    for enc in ["utf-8", "utf-16"] {
        for (provider, consumer) in [
            ("file:///first/Ops.scala", "file:///second/Use.scala"),
            ("file:///second/Ops.scala", "file:///first/Use.scala"),
        ] {
            let mut client = Client::start(enc, vec![provider, consumer]);
            let model = "package demo\r\nclass Ops { /* 😀 */ def take(n: Int): Int = n }";
            let caller = "package demo\r\nclass Use { /* 😀 */ def run(o: Ops): Int = o.take(40) }";
            client.open(provider, model);
            client.open(consumer, caller);
            let at = token_column(enc, caller.split("\r\n").nth(1).unwrap(), "o.take(40)") + 2;
            assert_eq!(
                client.hover(consumer, 1, at)["contents"]["value"],
                "def take(n: Int): Int"
            );
            let broken = format!("/* 😀 {}", "x".repeat(32_768));
            let latest = model
                .replace("n: Int", "latest: Int")
                .replace("= n }", "= latest }");
            for (version, text) in [(2, broken.as_str()), (3, latest.as_str())] {
                client.notify("textDocument/didChange", json!({"textDocument":{"uri":provider,"version":version},"contentChanges":[{"text":text}]}));
            }
            let id = lsp_server::RequestId::from(client.next_id);
            client.next_id += 1;
            client.send(Request::new(
                id.clone(),
                "textDocument/hover".into(),
                json!({"textDocument":{"uri":consumer},"position":{"line":1,"character":at}}),
            ));
            let mut saw_latest = false;
            let mut reply = None;
            while reply.is_none() || !saw_latest {
                match client
                    .incoming
                    .recv_timeout(TIMEOUT)
                    .expect("current scan and parse result")
                {
                    Message::Notification(n) if n.method == "textDocument/publishDiagnostics" => {
                        if n.params["uri"] == provider {
                            let version = n.params["version"].as_i64().unwrap();
                            assert!(
                                !saw_latest || version == 3,
                                "stale syntax followed the repaired revision"
                            );
                            saw_latest |= version == 3;
                        }
                        if saw_latest {
                            assert_eq!(n.params["diagnostics"], json!([]));
                        }
                    }
                    Message::Response(r) => {
                        assert_eq!(r.id, id);
                        assert!(r.error.is_none());
                        reply = r.result;
                    }
                    other => panic!("unexpected message: {other:?}"),
                }
            }
            assert_eq!(
                reply.unwrap()["contents"]["value"],
                "def take(latest: Int): Int"
            );
            let definition = client.request(
                "textDocument/definition",
                json!({"textDocument":{"uri":consumer},"position":{"line":1,"character":at}}),
            );
            assert_eq!(definition[0]["targetUri"], provider);
            let column = token_column(enc, latest.split("\r\n").nth(1).unwrap(), "take(");
            assert_eq!(
                definition[0]["targetSelectionRange"],
                range(1, column, column + 4)
            );
            client.shutdown();
        }
    }
}
