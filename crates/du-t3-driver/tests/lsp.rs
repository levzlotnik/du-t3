//! Layer 4 LSP tests: the official `lsp-server` in-memory connection and a
//! real `cargo-du-t3 lsp` child process speaking Content-Length framed
//! JSON-RPC over stdio.

#![cfg(feature = "driver")]
#![cfg_attr(feature = "driver", feature(rustc_private))]

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lsp_server::{Connection, ErrorCode, Message, Notification, Request, RequestId};
use serde_json::{json, Value};

/// The workspace root.
fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(|p| p.parent())
        .expect("workspace root")
        .to_path_buf()
}

/// A unique temporary directory.
fn unique_temp_dir(tag: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "du-t3-{tag}-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).expect("create temp fixture dir");
    dir
}

/// A broken program: the `Succ` arm of `Double` is deliberately missing.
const BROKEN_SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// Doubling on Peano numerals — the `Succ` arm is deliberately missing.
    zfn Double<N: TNat::AsTrait>: TNat::AsTrait {
        use TNat::intro::*;
        match N {
            TNat::Zero => TNat::Zero,
        }
    }
}
"#;

/// A fixed program with a compute block and a top-level type alias.
const FIXED_SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    /// A compute block with a reducible `let` binding.
    zfn Demo<N: TNat::AsTrait>: TNat::AsTrait {
        {
            let Sum: TNat::AsTrait = TNat::Add::Call<TNat::lit!(2), TNat::lit!(3)>;
            Sum
        }
    }
}

type Five = TNat::Add::Call<TNat::lit!(2), TNat::lit!(3)>;
"#;

/// The compute-block expression that reduces to `TNat::lit!(5)`.
const REDUCING_EXPR: &str = "TNat::Add::Call<TNat::lit!(2), TNat::lit!(3)>";

/// A temporary Cargo project depending on the workspace `du-t3` facade.
struct LspFixture {
    root: PathBuf,
}

impl LspFixture {
    /// Create the fixture with the broken source on disk.
    fn new(tag: &str) -> Self {
        let root = unique_temp_dir(tag);
        fs::create_dir_all(root.join("src")).expect("create fixture src");
        let du_t3_dir = workspace_root().join("crates/du-t3");
        let manifest = format!(
            "[package]\n\
             name = \"lsp_fixture\"\n\
             version = \"0.0.0\"\n\
             edition = \"2024\"\n\
             \n\
             [workspace]\n\
             \n\
             [dependencies]\n\
             du-t3 = {{ path = \"{}\" }}\n",
            du_t3_dir.display()
        );
        fs::write(root.join("Cargo.toml"), manifest).expect("write fixture manifest");
        fs::write(root.join("src/lib.rs"), BROKEN_SOURCE).expect("write fixture source");
        let lock = workspace_root().join("Cargo.lock");
        if lock.is_file() {
            fs::copy(lock, root.join("Cargo.lock")).expect("copy workspace Cargo.lock");
        }
        let toolchain = workspace_root().join("rust-toolchain.toml");
        if toolchain.is_file() {
            fs::copy(toolchain, root.join("rust-toolchain.toml"))
                .expect("copy workspace rust-toolchain.toml");
        }
        Self { root }
    }

    /// The project directory.
    fn project_dir(&self) -> &Path {
        &self.root
    }

    /// The source file path.
    fn source_path(&self) -> PathBuf {
        self.root.join("src/lib.rs")
    }

    /// The dedicated Cargo target directory.
    fn target_dir(&self) -> PathBuf {
        self.root.join("target")
    }

    /// The `file://` URI of the fixture source.
    fn source_uri(&self) -> String {
        du_t3_driver::lsp::path_to_uri(&self.source_path())
            .expect("source URI")
            .as_str()
            .to_string()
    }
}

impl Drop for LspFixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

/// The 0-based line and character of the first occurrence of `needle`.
fn position_of(source: &str, needle: &str) -> (u32, u32) {
    for (line_index, line) in source.lines().enumerate() {
        if let Some(byte) = line.find(needle) {
            let character = line[..byte].chars().count();
            return (line_index as u32, character as u32);
        }
    }
    panic!("`{needle}` not found in source");
}

/// The number of lines in `source`.
fn line_count(source: &str) -> u32 {
    source.lines().count() as u32
}

/// Send one LSP request over an in-memory connection.
fn send_request(conn: &Connection, id: i32, method: &str, params: Value) {
    let request = Request::new(RequestId::from(id), method.to_string(), params);
    conn.sender.send(Message::Request(request)).expect("send request");
}

/// Send one LSP notification over an in-memory connection.
fn send_notification(conn: &Connection, method: &str, params: Value) {
    let notification = Notification::new(method.to_string(), params);
    conn.sender
        .send(Message::Notification(notification))
        .expect("send notification");
}

/// Receive the next message, panicking after `timeout`.
fn recv_message(conn: &Connection, timeout: Duration) -> Message {
    conn.receiver
        .recv_timeout(timeout)
        .expect("timed out waiting for an LSP message")
}

/// Receive the response to request `id`, skipping unrelated notifications.
fn recv_response(conn: &Connection, id: i32) -> Value {
    let timeout = Duration::from_secs(900);
    loop {
        match recv_message(conn, timeout) {
            Message::Response(response) => {
                assert_eq!(response.id, RequestId::from(id), "response id mismatch");
                assert!(response.error.is_none(), "request {id} failed: {response:?}");
                return response.result.unwrap_or(Value::Null);
            }
            Message::Notification(_) => continue,
            Message::Request(request) => panic!("unexpected server request: {request:?}"),
        }
    }
}

/// Receive the raw response to request `id`, skipping unrelated notifications.
///
/// Unlike [`recv_response`], this does not assert that the response succeeded:
/// it is used to inspect error responses and prove the server stayed alive.
fn recv_raw_response(conn: &Connection, id: i32) -> lsp_server::Response {
    let timeout = Duration::from_secs(900);
    loop {
        match recv_message(conn, timeout) {
            Message::Response(response) => {
                assert_eq!(response.id, RequestId::from(id), "response id mismatch");
                return response;
            }
            Message::Notification(_) => continue,
            Message::Request(request) => panic!("unexpected server request: {request:?}"),
        }
    }
}

/// Receive the next `textDocument/publishDiagnostics` notification payload.
fn recv_diagnostics(conn: &Connection) -> Value {
    let timeout = Duration::from_secs(900);
    loop {
        match recv_message(conn, timeout) {
            Message::Notification(notification)
                if notification.method == "textDocument/publishDiagnostics" =>
            {
                return notification.params;
            }
            Message::Notification(notification) => {
                panic!("unexpected notification `{}`", notification.method);
            }
            Message::Response(response) => panic!("unexpected response: {response:?}"),
            Message::Request(request) => panic!("unexpected server request: {request:?}"),
        }
    }
}

/// Extract the diagnostics array from a publish notification.
fn diagnostics_array(params: &Value) -> &Vec<Value> {
    params["diagnostics"]
        .as_array()
        .expect("diagnostics array")
}

/// Pick the quick-fix actions out of a code-action response.
fn quickfix_texts(response: &Value, uri: &str) -> Vec<String> {
    let actions = response.as_array().expect("code action array");
    let mut texts = Vec::new();
    for action in actions {
        if action["kind"].as_str() != Some("quickfix") {
            continue;
        }
        let Some(changes) = action["edit"]["changes"].as_object() else {
            continue;
        };
        let edits = changes
            .get(uri)
            .or_else(|| changes.values().next())
            .and_then(Value::as_array);
        if let Some(edits) = edits {
            for edit in edits {
                if let Some(text) = edit["newText"].as_str() {
                    texts.push(text.to_string());
                }
            }
        }
    }
    texts
}

/// The full in-process memory session: initialize, diagnostics, quick fix,
/// an unsaved in-memory fix, hover, inlay hints, and a clean shutdown.
#[test]
fn lsp_in_process_memory_full_flow() {
    let fixture = LspFixture::new("lsp-memory");
    let uri = fixture.source_uri();
    let (client, server) = Connection::memory();
    let project_dir = fixture.project_dir().to_path_buf();
    let server_thread = thread::spawn(move || du_t3_driver::lsp::serve(server, Some(project_dir)));

    let workspace_uri = du_t3_driver::lsp::path_to_uri(fixture.project_dir())
        .expect("workspace URI")
        .as_str()
        .to_string();
    send_request(
        &client,
        1,
        "initialize",
        json!({
            "processId": null,
            "rootUri": null,
            "capabilities": {},
            "workspaceFolders": [{ "uri": workspace_uri, "name": "lsp-fixture" }],
        }),
    );
    let init = recv_response(&client, 1);
    let caps = &init["capabilities"];
    assert!(caps["hoverProvider"].as_bool().unwrap_or(false));
    assert!(caps["inlayHintProvider"].as_bool().unwrap_or(false));
    assert!(caps["codeActionProvider"].as_bool().unwrap_or(false));
    assert!(caps["textDocumentSync"].is_object());
    send_notification(&client, "initialized", json!({}));

    send_notification(
        &client,
        "textDocument/didOpen",
        json!({
            "textDocument": {
                "uri": uri,
                "languageId": "rust",
                "version": 1,
                "text": BROKEN_SOURCE,
            }
        }),
    );
    let published = recv_diagnostics(&client);
    assert_eq!(published["uri"].as_str(), Some(uri.as_str()));
    let diagnostics = diagnostics_array(&published);
    let error = diagnostics
        .iter()
        .find(|diag| diag["source"].as_str() == Some("du-t3"))
        .unwrap_or_else(|| panic!("missing du-t3 diagnostic: {published:#?}"));
    assert_eq!(error["severity"].as_i64(), Some(1), "expected an error");
    assert!(
        error["message"]
            .as_str()
            .is_some_and(|message| message.contains("Succ")),
        "diagnostic should name `Succ`: {error:#?}"
    );
    let (function_line, _) = position_of(BROKEN_SOURCE, "zfn Double");
    assert_eq!(
        error["range"]["start"]["line"].as_u64(),
        Some(function_line as u64),
        "missing-arm diagnostic should sit on the function line: {error:#?}"
    );

    send_request(
        &client,
        2,
        "textDocument/codeAction",
        json!({
            "textDocument": { "uri": uri },
            "range": error["range"],
            "context": { "diagnostics": [] },
        }),
    );
    let actions = recv_response(&client, 2);
    let texts = quickfix_texts(&actions, &uri);
    assert!(
        texts.iter().any(|text| text.contains("Succ")),
        "quick fix should contain the missing `Succ` arm: {actions:#?}"
    );

    send_notification(
        &client,
        "textDocument/didChange",
        json!({
            "textDocument": { "uri": uri, "version": 2 },
            "contentChanges": [{ "text": FIXED_SOURCE }],
        }),
    );
    let published = recv_diagnostics(&client);
    assert!(
        diagnostics_array(&published).is_empty(),
        "the in-memory fixed buffer should publish no diagnostics: {published:#?}"
    );

    let (line, character) = position_of(FIXED_SOURCE, REDUCING_EXPR);
    send_request(
        &client,
        3,
        "textDocument/hover",
        json!({
            "textDocument": { "uri": uri },
            "position": { "line": line, "character": character },
        }),
    );
    let hover = recv_response(&client, 3);
    let hover_text = hover["contents"]["value"]
        .as_str()
        .unwrap_or_else(|| panic!("missing hover markdown: {hover:#?}"));
    assert!(
        hover_text.contains("TNat::lit!(5)"),
        "hover should show the normal form: {hover_text}"
    );

    let (line, character) = position_of(FIXED_SOURCE, "zfn Demo");
    send_request(
        &client,
        4,
        "textDocument/hover",
        json!({
            "textDocument": { "uri": uri },
            "position": { "line": line, "character": character + 4 },
        }),
    );
    let hover = recv_response(&client, 4);
    let hover_text = hover["contents"]["value"]
        .as_str()
        .unwrap_or_else(|| panic!("missing definition hover: {hover:#?}"));
    assert!(
        hover_text.contains("Demo"),
        "definition hover should name `Demo`: {hover_text}"
    );
    assert!(
        hover_text.contains("TNat::AsTrait"),
        "definition hover should show the return bound: {hover_text}"
    );

    send_request(
        &client,
        5,
        "textDocument/inlayHint",
        json!({
            "textDocument": { "uri": uri },
            "range": {
                "start": { "line": 0, "character": 0 },
                "end": { "line": line_count(FIXED_SOURCE), "character": 0 },
            },
        }),
    );
    let hints = recv_response(&client, 5);
    assert!(
        hints.as_array().is_some_and(|hints| !hints.is_empty()),
        "expected non-empty inlay hints: {hints:#?}"
    );

    send_request(&client, 6, "shutdown", json!(null));
    let _ = recv_response(&client, 6);
    send_notification(&client, "exit", json!(null));
    server_thread
        .join()
        .expect("join server thread")
        .expect("server exited cleanly");
}

/// A real child process speaking framed JSON-RPC over piped stdio.
struct StdioClient {
    child: Child,
    reader: BufReader<std::process::ChildStdout>,
    next_id: i32,
}

impl StdioClient {
    /// Spawn `cargo-du-t3 lsp --project-dir <fixture>`.
    fn spawn(fixture: &LspFixture) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_cargo-du-t3"))
            .args(["du-t3", "lsp", "--project-dir"])
            .arg(fixture.project_dir())
            .env("CARGO_TARGET_DIR", fixture.target_dir())
            .env_remove("RUSTC_WORKSPACE_WRAPPER")
            .env_remove("DU_T3_DRIVER")
            .env_remove("DU_T3_DRIVER_IMPL")
            .env_remove("DU_T3_DRIVER_FORCE")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn cargo-du-t3 lsp");
        let reader = BufReader::new(child.stdout.take().expect("child stdout"));
        Self {
            child,
            reader,
            next_id: 1,
        }
    }

    /// Write one framed JSON message.
    fn write_message(&mut self, value: &Value) {
        let body = serde_json::to_string(value).expect("serialize message");
        let stdin = self.child.stdin.as_mut().expect("child stdin");
        write!(stdin, "Content-Length: {}\r\n\r\n{}", body.len(), body).expect("write frame");
        stdin.flush().expect("flush frame");
    }

    /// Read one framed JSON message.
    fn read_message(&mut self) -> Value {
        let mut content_length = None;
        loop {
            let mut line = String::new();
            let read = self.reader.read_line(&mut line).expect("read header");
            assert!(read > 0, "child closed stdout unexpectedly");
            let trimmed = line.trim_end_matches(['\r', '\n']);
            if trimmed.is_empty() {
                break;
            }
            if let Some(value) = trimmed.strip_prefix("Content-Length:") {
                content_length = Some(value.trim().parse::<usize>().expect("content length"));
            }
        }
        let length = content_length.expect("missing Content-Length header");
        let mut body = vec![0u8; length];
        self.reader.read_exact(&mut body).expect("read body");
        serde_json::from_slice(&body).expect("decode JSON body")
    }

    /// Send one request and return the matching response.
    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        self.write_message(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params,
        }));
        loop {
            let message = self.read_message();
            if message.get("id").and_then(Value::as_i64) == Some(id as i64) {
                assert!(
                    message.get("error").is_none(),
                    "request `{method}` failed: {message:?}"
                );
                return message.get("result").cloned().unwrap_or(Value::Null);
            }
        }
    }

    /// Send one notification.
    fn notify(&mut self, method: &str, params: Value) {
        self.write_message(&json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params,
        }));
    }

    /// Read until the next `textDocument/publishDiagnostics` notification.
    fn next_diagnostics(&mut self) -> Value {
        loop {
            let message = self.read_message();
            if message.get("method").and_then(Value::as_str)
                == Some("textDocument/publishDiagnostics")
            {
                return message.get("params").cloned().unwrap_or(Value::Null);
            }
        }
    }
}

impl Drop for StdioClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The full stdio child-process session: initialize, diagnostics, quick fix,
/// an unsaved in-memory fix, hover, inlay hints, and a clean exit.
#[test]
fn lsp_stdio_child_process_e2e() {
    let fixture = LspFixture::new("lsp-stdio");
    let uri = fixture.source_uri();
    let mut client = StdioClient::spawn(&fixture);

    let init = client.request(
        "initialize",
        json!({
            "processId": null,
            "rootUri": null,
            "capabilities": {},
        }),
    );
    let caps = &init["capabilities"];
    assert!(caps["hoverProvider"].as_bool().unwrap_or(false));
    assert!(caps["inlayHintProvider"].as_bool().unwrap_or(false));
    assert!(caps["codeActionProvider"].as_bool().unwrap_or(false));
    assert!(caps["textDocumentSync"].is_object());
    client.notify("initialized", json!({}));

    client.notify(
        "textDocument/didOpen",
        json!({
            "textDocument": {
                "uri": uri,
                "languageId": "rust",
                "version": 1,
                "text": BROKEN_SOURCE,
            }
        }),
    );
    let published = client.next_diagnostics();
    let diagnostics = diagnostics_array(&published);
    let error = diagnostics
        .iter()
        .find(|diag| diag["source"].as_str() == Some("du-t3"))
        .unwrap_or_else(|| panic!("missing du-t3 diagnostic: {published:#?}"))
        .clone();
    let (function_line, _) = position_of(BROKEN_SOURCE, "zfn Double");
    assert_eq!(
        error["range"]["start"]["line"].as_u64(),
        Some(function_line as u64)
    );

    let actions = client.request(
        "textDocument/codeAction",
        json!({
            "textDocument": { "uri": uri },
            "range": error["range"],
            "context": { "diagnostics": [] },
        }),
    );
    let texts = quickfix_texts(&actions, &uri);
    assert!(
        texts.iter().any(|text| text.contains("Succ")),
        "quick fix should contain the missing `Succ` arm: {actions:#?}"
    );

    client.notify(
        "textDocument/didChange",
        json!({
            "textDocument": { "uri": uri, "version": 2 },
            "contentChanges": [{ "text": FIXED_SOURCE }],
        }),
    );
    let published = client.next_diagnostics();
    assert!(
        diagnostics_array(&published).is_empty(),
        "the in-memory fixed buffer should publish no diagnostics: {published:#?}"
    );

    let (line, character) = position_of(FIXED_SOURCE, REDUCING_EXPR);
    let hover = client.request(
        "textDocument/hover",
        json!({
            "textDocument": { "uri": uri },
            "position": { "line": line, "character": character },
        }),
    );
    let hover_text = hover["contents"]["value"]
        .as_str()
        .unwrap_or_else(|| panic!("missing hover markdown: {hover:#?}"));
    assert!(
        hover_text.contains("TNat::lit!(5)"),
        "hover should show the normal form: {hover_text}"
    );

    let hints = client.request(
        "textDocument/inlayHint",
        json!({
            "textDocument": { "uri": uri },
            "range": {
                "start": { "line": 0, "character": 0 },
                "end": { "line": line_count(FIXED_SOURCE), "character": 0 },
            },
        }),
    );
    assert!(
        hints.as_array().is_some_and(|hints| !hints.is_empty()),
        "expected non-empty inlay hints: {hints:#?}"
    );

    let _ = client.request("shutdown", json!(null));
    client.notify("exit", json!(null));
    let status = client.child.wait().expect("wait for child");
    assert!(status.success(), "child exited with {status:?}");
}

/// Send `initialize` over an in-memory connection and assert it succeeded.
fn initialize_memory(client: &Connection, workspace_uri: Option<String>) {
    let workspace_folders =
        workspace_uri.map(|uri| json!([{ "uri": uri, "name": "lsp-fixture" }]));
    send_request(
        client,
        1,
        "initialize",
        json!({
            "processId": null,
            "rootUri": null,
            "capabilities": {},
            "workspaceFolders": workspace_folders,
        }),
    );
    let init = recv_response(client, 1);
    assert!(init["capabilities"].is_object(), "missing capabilities");
    send_notification(client, "initialized", json!({}));
}

/// A malformed request is answered with `InvalidParams` and the server keeps
/// serving subsequent requests instead of dying.
#[test]
fn lsp_malformed_request_stays_alive() {
    let fixture = LspFixture::new("lsp-malformed");
    let uri = fixture.source_uri();
    let workspace_uri = du_t3_driver::lsp::path_to_uri(fixture.project_dir())
        .expect("workspace URI")
        .as_str()
        .to_string();
    let (client, server) = Connection::memory();
    let project_dir = fixture.project_dir().to_path_buf();
    let server_thread = thread::spawn(move || du_t3_driver::lsp::serve(server, Some(project_dir)));

    initialize_memory(&client, Some(workspace_uri));

    send_request(
        &client,
        2,
        "textDocument/inlayHint",
        json!({ "textDocument": { "uri": uri } }),
    );
    let response = recv_raw_response(&client, 2);
    let error = response.error.as_ref().unwrap_or_else(|| {
        panic!("malformed request should fail, got: {response:?}");
    });
    assert_eq!(
        error.code,
        ErrorCode::InvalidParams as i32,
        "expected InvalidParams, got: {error:?}"
    );
    assert!(
        error.message.contains("textDocument/inlayHint"),
        "error should name the method: {error:?}"
    );

    send_request(&client, 3, "du-t3/unknown", json!({}));
    let response = recv_raw_response(&client, 3);
    let error = response
        .error
        .as_ref()
        .unwrap_or_else(|| panic!("unknown method should fail, got: {response:?}"));
    assert_eq!(
        error.code,
        ErrorCode::MethodNotFound as i32,
        "expected MethodNotFound, got: {error:?}"
    );

    let (line, character) = position_of(BROKEN_SOURCE, "zfn Double");
    send_request(
        &client,
        4,
        "textDocument/hover",
        json!({
            "textDocument": { "uri": uri },
            "position": { "line": line, "character": character + 4 },
        }),
    );
    let response = recv_raw_response(&client, 4);
    assert!(
        response.error.is_none(),
        "valid request after a malformed one failed: {response:?}"
    );

    send_request(&client, 5, "shutdown", json!(null));
    let _ = recv_response(&client, 5);
    send_notification(&client, "exit", json!(null));
    server_thread
        .join()
        .expect("join server thread")
        .expect("server exited cleanly");
}

/// A workspace-service failure is answered with `InternalError` and the server
/// stays alive to shut down cleanly.
#[test]
fn lsp_broken_project_returns_internal_error() {
    let root = unique_temp_dir("lsp-broken-project");
    let project_dir = root.join("does-not-exist");
    let (client, server) = Connection::memory();
    let server_thread = thread::spawn(move || du_t3_driver::lsp::serve(server, Some(project_dir)));

    initialize_memory(&client, None);

    send_request(
        &client,
        2,
        "textDocument/inlayHint",
        json!({
            "textDocument": { "uri": "file:///nonexistent/lib.rs" },
            "range": {
                "start": { "line": 0, "character": 0 },
                "end": { "line": 1, "character": 0 },
            },
        }),
    );
    let response = recv_raw_response(&client, 2);
    let error = response
        .error
        .as_ref()
        .unwrap_or_else(|| panic!("broken project should fail, got: {response:?}"));
    assert_eq!(
        error.code,
        ErrorCode::InternalError as i32,
        "expected InternalError, got: {error:?}"
    );
    assert!(
        !error.message.is_empty(),
        "InternalError should carry the service message"
    );

    send_request(&client, 3, "shutdown", json!(null));
    let _ = recv_response(&client, 3);
    send_notification(&client, "exit", json!(null));
    server_thread
        .join()
        .expect("join server thread")
        .expect("server exited cleanly");
    fs::remove_dir_all(&root).expect("remove temp fixture dir");
}

/// `didSave` updates the overlay, and `didClose` clears it and publishes an
/// empty diagnostic list.
#[test]
fn lsp_did_save_and_did_close() {
    let fixture = LspFixture::new("lsp-save-close");
    let uri = fixture.source_uri();
    let workspace_uri = du_t3_driver::lsp::path_to_uri(fixture.project_dir())
        .expect("workspace URI")
        .as_str()
        .to_string();
    let (client, server) = Connection::memory();
    let project_dir = fixture.project_dir().to_path_buf();
    let server_thread = thread::spawn(move || du_t3_driver::lsp::serve(server, Some(project_dir)));

    initialize_memory(&client, Some(workspace_uri));

    send_notification(
        &client,
        "textDocument/didOpen",
        json!({
            "textDocument": {
                "uri": uri,
                "languageId": "rust",
                "version": 1,
                "text": BROKEN_SOURCE,
            }
        }),
    );
    let published = recv_diagnostics(&client);
    assert!(
        !diagnostics_array(&published).is_empty(),
        "the broken source should publish diagnostics: {published:#?}"
    );

    send_notification(
        &client,
        "textDocument/didSave",
        json!({
            "textDocument": { "uri": uri },
            "text": FIXED_SOURCE,
        }),
    );
    let published = recv_diagnostics(&client);
    assert!(
        diagnostics_array(&published).is_empty(),
        "saving the fixed buffer should publish no diagnostics: {published:#?}"
    );

    send_notification(
        &client,
        "textDocument/didClose",
        json!({ "textDocument": { "uri": uri } }),
    );
    let published = recv_diagnostics(&client);
    assert_eq!(published["uri"].as_str(), Some(uri.as_str()));
    assert!(
        diagnostics_array(&published).is_empty(),
        "didClose should publish an empty diagnostic list: {published:#?}"
    );

    send_notification(
        &client,
        "textDocument/didSave",
        json!({ "textDocument": { "uri": uri } }),
    );
    let published = recv_diagnostics(&client);
    assert!(
        !diagnostics_array(&published).is_empty(),
        "after didClose the overlay is gone and the on-disk broken source is re-analyzed: {published:#?}"
    );

    send_request(&client, 2, "shutdown", json!(null));
    let _ = recv_response(&client, 2);
    send_notification(&client, "exit", json!(null));
    server_thread
        .join()
        .expect("join server thread")
        .expect("server exited cleanly");
}

/// Named typed holes publish exact `typed_hole` diagnostics and rich hover
/// payloads directly over `?name`.
#[test]
fn lsp_named_typed_hole_diagnostic_and_hover() {
    const HOLE_SOURCE: &str = r#"
du_t3::setup!();
use du_t3::std::TNat;

du_t3::program! {
    zfn Todo<N: TNat::AsTrait>: TNat::AsTrait {
        TNat::Succ<?inner>
    }
}
"#;
    let fixture = LspFixture::new("lsp-holes");
    let uri = fixture.source_uri();
    let workspace_uri = du_t3_driver::lsp::path_to_uri(fixture.project_dir())
        .expect("workspace URI")
        .as_str()
        .to_string();
    let (client, server) = Connection::memory();
    let project_dir = fixture.project_dir().to_path_buf();
    let server_thread = thread::spawn(move || du_t3_driver::lsp::serve(server, Some(project_dir)));

    initialize_memory(&client, Some(workspace_uri));

    send_notification(
        &client,
        "textDocument/didOpen",
        json!({
            "textDocument": {
                "uri": uri,
                "languageId": "rust",
                "version": 1,
                "text": HOLE_SOURCE,
            }
        }),
    );
    let published = recv_diagnostics(&client);
    let diags = diagnostics_array(&published);
    assert_eq!(diags.len(), 1, "expected 1 typed_hole diagnostic: {diags:#?}");
    assert_eq!(diags[0]["code"].as_str(), Some("typed_hole"));
    let (hole_line, hole_col) = position_of(HOLE_SOURCE, "?inner");
    assert_eq!(diags[0]["range"]["start"]["line"].as_u64(), Some(hole_line as u64));

    send_request(
        &client,
        2,
        "textDocument/hover",
        json!({
            "textDocument": { "uri": uri },
            "position": { "line": hole_line, "character": hole_col + 1 },
        }),
    );
    let hover = recv_response(&client, 2);
    let hover_text = hover["contents"]["value"]
        .as_str()
        .unwrap_or_else(|| panic!("missing hole hover markdown: {hover:#?}"));
    assert_eq!(
        hover_text,
        "### typed hole ?inner\n\n**Type:** `du_t3::du_t3_std::TNat::AsTrait`\n\nOwner: `Todo`\nSite (zfn_body): `du_t3::du_t3_std::TNat::Succ<?inner>`\n\nIn scope:\n- `N: du_t3::du_t3_std::TNat::AsTrait`\n\nMatching in scope: N\n"
    );

    send_request(
        &client,
        3,
        "textDocument/codeAction",
        json!({
            "textDocument": { "uri": uri },
            "range": diags[0]["range"],
            "context": { "diagnostics": [] },
        }),
    );
    let actions = recv_response(&client, 3);
    let action_list = actions
        .as_array()
        .unwrap_or_else(|| panic!("expected codeAction array: {actions:#?}"));
    let titles: Vec<&str> = action_list
        .iter()
        .filter_map(|a| a["title"].as_str())
        .collect();
    assert!(
        titles.contains(&"Fill ?inner with `N`"),
        "missing in-scope fill quickfix in {titles:?}"
    );
    assert!(
        titles
            .iter()
            .any(|t| t.contains("Fill ?inner with `") && t.contains("Zero")),
        "missing constructor fill quickfix in {titles:?}"
    );
    let preferred = action_list
        .iter()
        .find(|a| a["title"].as_str() == Some("Fill ?inner with `N`"))
        .expect("preferred N action");
    assert_eq!(preferred["isPreferred"], Value::Bool(true));

    send_request(&client, 4, "shutdown", json!(null));
    let _ = recv_response(&client, 4);
    send_notification(&client, "exit", json!(null));
    server_thread
        .join()
        .expect("join server thread")
        .expect("server exited cleanly");
}
