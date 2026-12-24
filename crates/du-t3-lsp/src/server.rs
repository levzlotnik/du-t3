//! The official `lsp-server` + `lsp-types` language server for `du-t3`.
//!
//! [`serve`] wraps a [`WorkspaceService`] and drives the Language Server
//! Protocol over any [`lsp_server::Connection`]. Every request and notification
//! calls the in-process Rust service directly: no subprocess and no temporary
//! JSON files are involved.
//!
//! Advertised capabilities: full-text document sync (open/change/save/close),
//! hover, inlay hints, and quick-fix code actions. Diagnostics are published
//! from the same structured [`du_t3_driver::diag::DttDiagnostic`] model the MCP
//! server and the driver emitter use.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use lsp_server::{Connection, ErrorCode, ExtractError, Message, Notification, RequestId, Response};
use lsp_types::notification::{
    DidChangeTextDocument, DidCloseTextDocument, DidOpenTextDocument, DidSaveTextDocument, Exit,
    Notification as LspNotification, PublishDiagnostics,
};
use lsp_types::request::{
    CodeActionRequest, HoverRequest, InlayHintRequest, Request as LspRequest,
};
use lsp_types::{
    CodeAction, CodeActionKind, CodeActionOrCommand, CodeActionParams,
    CodeActionProviderCapability, Diagnostic, DiagnosticRelatedInformation, DiagnosticSeverity,
    DidChangeTextDocumentParams, DidCloseTextDocumentParams, DidOpenTextDocumentParams,
    DidSaveTextDocumentParams, Hover, HoverContents, HoverParams, HoverProviderCapability,
    InlayHint, InlayHintKind, InlayHintLabel, InlayHintParams, InlayHintTooltip, InitializeParams,
    Location, MarkupContent, MarkupKind, NumberOrString, OneOf, Position,
    PublishDiagnosticsParams, Range, SaveOptions, ServerCapabilities, TextDocumentSyncCapability,
    TextDocumentSyncKind, TextDocumentSyncOptions, TextDocumentSyncSaveOptions, TextEdit, Uri,
    WorkspaceEdit,
};

use du_t3_driver::diag::{DiagKind, DttDiagnostic, Severity, SpanInfo, Suggestion};
use du_t3_driver::service::{same_file, HoverInfo, InlayHintInfo, WorkspaceService};

/// The server capabilities advertised during initialization.
fn server_capabilities() -> ServerCapabilities {
    ServerCapabilities {
        text_document_sync: Some(TextDocumentSyncCapability::Options(
            TextDocumentSyncOptions {
                open_close: Some(true),
                change: Some(TextDocumentSyncKind::FULL),
                save: Some(TextDocumentSyncSaveOptions::SaveOptions(SaveOptions {
                    include_text: Some(true),
                })),
                ..Default::default()
            },
        )),
        hover_provider: Some(HoverProviderCapability::Simple(true)),
        inlay_hint_provider: Some(OneOf::Left(true)),
        code_action_provider: Some(CodeActionProviderCapability::Simple(true)),
        ..Default::default()
    }
}

/// Serve `conn` until the client shuts the server down.
///
/// The workspace root is resolved from `workspace_folders` first, then from the
/// deprecated `root_uri` field, then from `default_project_dir`, and finally
/// from the process working directory.
pub fn serve(
    conn: Connection,
    default_project_dir: Option<PathBuf>,
) -> Result<(), String> {
    let caps = serde_json::to_value(server_capabilities())
        .map_err(|err| format!("cannot serialize server capabilities: {err}"))?;
    let params = conn
        .initialize(caps)
        .map_err(|err| format!("LSP initialization failed: {err}"))?;
    let init_params: InitializeParams = serde_json::from_value(params)
        .map_err(|err| format!("cannot decode InitializeParams: {err}"))?;
    let project_dir = resolve_project_dir(&init_params, default_project_dir);
    let service = WorkspaceService::new(project_dir);

    loop {
        let message = match conn.receiver.recv() {
            Ok(message) => message,
            Err(_) => return Ok(()),
        };
        match message {
            Message::Request(req) => {
                match conn.handle_shutdown(&req) {
                    Ok(true) => return Ok(()),
                    Ok(false) => {}
                    Err(err) => {
                        eprintln!("du-t3 LSP: shutdown protocol error: {err}");
                        return Ok(());
                    }
                }
                handle_request(&conn, &service, req);
            }
            Message::Notification(note) => {
                if note.method == Exit::METHOD {
                    return Ok(());
                }
                handle_notification(&conn, &service, note);
            }
            Message::Response(_) => {}
        }
    }
}

/// Create a stdio connection and serve it until shutdown.
pub fn run_stdio(default_project_dir: Option<PathBuf>) -> Result<(), String> {
    let (conn, io_threads) = Connection::stdio();
    serve(conn, default_project_dir)?;
    io_threads
        .join()
        .map_err(|err| format!("LSP I/O thread failed: {err}"))
}

/// Resolve the workspace root from the initialization parameters.
#[allow(deprecated)]
fn resolve_project_dir(
    params: &InitializeParams,
    default_project_dir: Option<PathBuf>,
) -> PathBuf {
    if let Some(folders) = &params.workspace_folders {
        for folder in folders {
            if let Some(path) = uri_to_path(&folder.uri) {
                return path;
            }
        }
    }
    if let Some(uri) = &params.root_uri {
        if let Some(path) = uri_to_path(uri) {
            return path;
        }
    }
    default_project_dir
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Handle one non-shutdown request, sending exactly one response.
///
/// Handler and parameter-extraction failures are turned into LSP error
/// responses instead of propagating out of [`serve`]: a malformed request or a
/// broken project must never kill the server loop.
fn handle_request(conn: &Connection, service: &WorkspaceService, req: lsp_server::Request) {
    let id = req.id.clone();
    match req.method.as_str() {
        HoverRequest::METHOD => match req.extract::<HoverParams>(HoverRequest::METHOD) {
            Ok((id, params)) => match hover_response(service, &params) {
                Ok(result) => send_response(conn, Response::new_ok(id, result)),
                Err(err) => send_internal_error(conn, id, err),
            },
            Err(err) => send_extract_error(conn, id, err),
        },
        InlayHintRequest::METHOD => match req.extract::<InlayHintParams>(InlayHintRequest::METHOD) {
            Ok((id, params)) => match inlay_hint_response(service, &params) {
                Ok(result) => send_response(conn, Response::new_ok(id, result)),
                Err(err) => send_internal_error(conn, id, err),
            },
            Err(err) => send_extract_error(conn, id, err),
        },
        CodeActionRequest::METHOD => match req.extract::<CodeActionParams>(CodeActionRequest::METHOD)
        {
            Ok((id, params)) => match code_action_response(service, &params) {
                Ok(result) => send_response(conn, Response::new_ok(id, result)),
                Err(err) => send_internal_error(conn, id, err),
            },
            Err(err) => send_extract_error(conn, id, err),
        },
        other => {
            send_response(
                conn,
                Response::new_err(
                    id,
                    ErrorCode::MethodNotFound as i32,
                    format!("unsupported request `{other}`"),
                ),
            );
        }
    }
}

/// Handle one notification, publishing diagnostics where appropriate.
///
/// A malformed notification is logged and ignored: it must not terminate the
/// server loop.
fn handle_notification(conn: &Connection, service: &WorkspaceService, note: Notification) {
    match note.method.as_str() {
        DidOpenTextDocument::METHOD => {
            let Ok(params) = note.extract::<DidOpenTextDocumentParams>(DidOpenTextDocument::METHOD)
            else {
                eprintln!("du-t3 LSP: ignoring malformed didOpen notification");
                return;
            };
            let uri = params.text_document.uri;
            if let Some(path) = uri_to_path(&uri) {
                service.with_overlay(path.clone(), params.text_document.text);
                publish_diagnostics(conn, service, &uri, &path);
            }
        }
        DidChangeTextDocument::METHOD => {
            let Ok(params) =
                note.extract::<DidChangeTextDocumentParams>(DidChangeTextDocument::METHOD)
            else {
                eprintln!("du-t3 LSP: ignoring malformed didChange notification");
                return;
            };
            let uri = params.text_document.uri;
            if let (Some(path), Some(change)) =
                (uri_to_path(&uri), params.content_changes.into_iter().last())
            {
                service.with_overlay(path.clone(), change.text);
                publish_diagnostics(conn, service, &uri, &path);
            }
        }
        DidSaveTextDocument::METHOD => {
            let Ok(params) = note.extract::<DidSaveTextDocumentParams>(DidSaveTextDocument::METHOD)
            else {
                eprintln!("du-t3 LSP: ignoring malformed didSave notification");
                return;
            };
            let uri = params.text_document.uri;
            if let Some(path) = uri_to_path(&uri) {
                match params.text {
                    Some(text) => service.with_overlay(path.clone(), text),
                    None => service.clear_overlay(&path),
                }
                publish_diagnostics(conn, service, &uri, &path);
            }
        }
        DidCloseTextDocument::METHOD => {
            let Ok(params) =
                note.extract::<DidCloseTextDocumentParams>(DidCloseTextDocument::METHOD)
            else {
                eprintln!("du-t3 LSP: ignoring malformed didClose notification");
                return;
            };
            let uri = params.text_document.uri;
            if let Some(path) = uri_to_path(&uri) {
                service.clear_overlay(&path);
            }
            publish_empty(conn, &uri);
        }
        _ => {}
    }
}

/// Reply to a request whose parameters could not be decoded.
fn send_extract_error(
    conn: &Connection,
    id: RequestId,
    err: ExtractError<lsp_server::Request>,
) {
    let message = match err {
        ExtractError::JsonError { method, error } => {
            format!("invalid params for `{method}`: {error}")
        }
        ExtractError::MethodMismatch(req) => {
            format!("method mismatch for `{}`", req.method)
        }
    };
    send_response(
        conn,
        Response::new_err(id, ErrorCode::InvalidParams as i32, message),
    );
}

/// Reply to a request whose handler failed inside the workspace service.
fn send_internal_error(conn: &Connection, id: RequestId, err: String) {
    send_response(
        conn,
        Response::new_err(id, ErrorCode::InternalError as i32, err),
    );
}

/// Send one response message.
fn send_response(conn: &Connection, response: Response) {
    let _ = conn.sender.send(response.into());
}

/// Send a `textDocument/publishDiagnostics` notification for `path`.
fn publish_diagnostics(
    conn: &Connection,
    service: &WorkspaceService,
    uri: &Uri,
    path: &Path,
) {
    let path_string = path.to_string_lossy();
    let source = service.source_text(&path_string);
    let diagnostics = match service.check(None, true, 0, None) {
        Ok(result) => result
            .diagnostics
            .iter()
            .filter(|diag| {
                diag.span
                    .as_ref()
                    .is_some_and(|span| same_file(&span.file, &path_string))
            })
            .map(|diag| to_lsp_diagnostic(uri, diag, source.as_deref()))
            .collect(),
        Err(message) => vec![Diagnostic {
            range: Range::default(),
            severity: Some(DiagnosticSeverity::ERROR),
            source: Some("du-t3".to_string()),
            message: format!("[dtt] analysis failed: {message}"),
            ..Default::default()
        }],
    };
    let params = PublishDiagnosticsParams::new(uri.clone(), diagnostics, None);
    let _ = conn.sender.send(
        Notification::new(PublishDiagnostics::METHOD.to_string(), params).into(),
    );
}

/// Publish an empty diagnostic list for `uri`.
fn publish_empty(conn: &Connection, uri: &Uri) {
    let params = PublishDiagnosticsParams::new(uri.clone(), Vec::new(), None);
    let _ = conn.sender.send(
        Notification::new(PublishDiagnostics::METHOD.to_string(), params).into(),
    );
}

/// Convert one structured diagnostic into its LSP form.
fn to_lsp_diagnostic(uri: &Uri, diag: &DttDiagnostic, source: Option<&str>) -> Diagnostic {
    let range = diag
        .span
        .as_ref()
        .map(|span| span_to_range(span, source))
        .unwrap_or_default();
    let mut message = diag.message.clone();
    if let Some(help) = &diag.help {
        message.push_str("\n\n");
        message.push_str(help);
    }
    let related_information = if diag.notes.is_empty() {
        None
    } else {
        Some(
            diag.notes
                .iter()
                .map(|note| DiagnosticRelatedInformation {
                    location: Location::new(uri.clone(), range),
                    message: note.clone(),
                })
                .collect(),
        )
    };
    Diagnostic {
        range,
        severity: Some(lsp_severity(diag.severity)),
        code: Some(NumberOrString::String(diag_kind_code(diag.kind).to_string())),
        source: Some("du-t3".to_string()),
        message,
        related_information,
        ..Default::default()
    }
}

/// Map the DTT severity onto the LSP severity.
fn lsp_severity(severity: Severity) -> DiagnosticSeverity {
    match severity {
        Severity::Error => DiagnosticSeverity::ERROR,
        Severity::Warning => DiagnosticSeverity::WARNING,
        Severity::Note => DiagnosticSeverity::INFORMATION,
    }
}

/// The stable code string for a DTT failure mode.
fn diag_kind_code(kind: DiagKind) -> &'static str {
    match kind {
        DiagKind::MissingMatchArm => "missing_match_arm",
        DiagKind::DuplicateMatchArm => "duplicate_match_arm",
        DiagKind::MissingAtb => "missing_atb",
        DiagKind::WrongArmConstructor => "wrong_arm_constructor",
        DiagKind::ArmBoundMismatch => "arm_bound_mismatch",
        DiagKind::IncompleteStructLiteral => "incomplete_struct_literal",
        DiagKind::ClosedWorldViolation => "closed_world_violation",
        DiagKind::SealPrivacy => "seal_privacy",
        DiagKind::NonTermination => "non_termination",
        DiagKind::LetBoundMismatch => "let_bound_mismatch",
        DiagKind::ScrutineeTypeMismatch => "scrutinee_type_mismatch",
        DiagKind::StructFieldTypeMismatch => "struct_field_type_mismatch",
        DiagKind::ReturnTypeMismatch => "return_type_mismatch",
        DiagKind::ValueParamDefEq => "value_param_def_eq",
        DiagKind::AssertEqMismatch => "assert_eq_mismatch",
        DiagKind::CallMismatch => "call_mismatch",
        DiagKind::InferTypeMismatch => "infer_type_mismatch",
        DiagKind::SolverOverflow => "solver_overflow",
        DiagKind::TypedHole => "typed_hole",
        DiagKind::MalformedDomain => "malformed_domain",
    }
}

/// Build the hover response for `params`.
fn hover_response(
    service: &WorkspaceService,
    params: &HoverParams,
) -> Result<Option<Hover>, String> {
    let position = params.text_document_position_params.position;
    let uri = &params.text_document_position_params.text_document.uri;
    let Some(path) = uri_to_path(uri) else {
        return Ok(None);
    };
    let path_string = path.display().to_string();
    let source = service.source_text(&path_string);
    let col = utf16_to_char_col(source.as_deref(), position.line, position.character);
    let Some(info) = service.hover(&path_string, position.line as usize + 1, col, None)? else {
        return Ok(None);
    };
    Ok(Some(Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value: hover_markdown(&info),
        }),
        range: info
            .span
            .as_ref()
            .map(|span| span_to_range(span, source.as_deref())),
    }))
}

/// Render hover information as Markdown.
fn hover_markdown(info: &HoverInfo) -> String {
    let mut out = format!("### {}\n", info.title);
    if let Some(dtt_type) = &info.dtt_type {
        out.push_str(&format!("\n**Type:** `{dtt_type}`\n"));
    }
    if let Some(normalized) = &info.normalized {
        out.push_str(&format!("\n**Normalized:** `{normalized}`\n"));
    }
    if let Some(detail) = &info.detail {
        out.push('\n');
        out.push_str(detail);
        out.push('\n');
    }
    out
}

/// Build the inlay-hint response for `params`.
fn inlay_hint_response(
    service: &WorkspaceService,
    params: &InlayHintParams,
) -> Result<Vec<InlayHint>, String> {
    let Some(path) = uri_to_path(&params.text_document.uri) else {
        return Ok(Vec::new());
    };
    let path_string = path.display().to_string();
    let source = service.source_text(&path_string);
    let hints = service.inlay_hints(
        &path_string,
        params.range.start.line as usize + 1,
        params.range.end.line as usize + 1,
        None,
    )?;
    Ok(hints
        .iter()
        .map(|hint| to_lsp_inlay_hint(hint, source.as_deref()))
        .collect())
}

/// Convert one service inlay hint into its LSP form.
fn to_lsp_inlay_hint(hint: &InlayHintInfo, source: Option<&str>) -> InlayHint {
    InlayHint {
        position: Position::new(
            hint.line.saturating_sub(1) as u32,
            char_col_to_utf16(source, hint.line, hint.col),
        ),
        label: InlayHintLabel::String(hint.label.clone()),
        kind: Some(if hint.kind == "parameter" {
            InlayHintKind::PARAMETER
        } else {
            InlayHintKind::TYPE
        }),
        text_edits: None,
        tooltip: hint.tooltip.clone().map(InlayHintTooltip::String),
        padding_left: None,
        padding_right: None,
        data: None,
    }
}

/// Build the quick-fix code actions for `params`.
fn code_action_response(
    service: &WorkspaceService,
    params: &CodeActionParams,
) -> Result<Vec<CodeActionOrCommand>, String> {
    let Some(path) = uri_to_path(&params.text_document.uri) else {
        return Ok(Vec::new());
    };
    let result = service.check(Some(&path.display().to_string()), true, 0, None)?;
    let path_string = path.to_string_lossy();
    let source = service.source_text(&path_string);
    let mut actions = Vec::new();
    for diagnostic in &result.diagnostics {
        let Some(span) = &diagnostic.span else {
            continue;
        };
        if !same_file(&span.file, &path_string) {
            continue;
        }
        let diagnostic_range = span_to_range(span, source.as_deref());
        if !ranges_overlap(diagnostic_range, params.range) {
            continue;
        }
        let Some(suggestion) = &diagnostic.suggestion else {
            continue;
        };
        let (edit_range, new_text) =
            quickfix_edit(diagnostic.kind, span, suggestion, source.as_deref());
        let mut changes = HashMap::new();
        changes.insert(
            params.text_document.uri.clone(),
            vec![TextEdit::new(edit_range, new_text)],
        );
        actions.push(CodeActionOrCommand::CodeAction(CodeAction {
            title: suggestion.label.clone(),
            kind: Some(CodeActionKind::QUICKFIX),
            diagnostics: None,
            edit: Some(WorkspaceEdit {
                changes: Some(changes),
                document_changes: None,
                change_annotations: None,
            }),
            command: None,
            is_preferred: Some(true),
            disabled: None,
            data: None,
        }));
    }

    if let Ok(holes) = service.hole_views(None) {
        for info in holes.values() {
            let Some(span) = &info.span else {
                continue;
            };
            if !same_file(&span.file, &path_string) {
                continue;
            }
            let hole_range = span_to_range(span, source.as_deref());
            if !ranges_overlap(hole_range, params.range) {
                continue;
            }
            let candidates = info
                .suggestions
                .in_scope
                .iter()
                .map(|c| (c.as_str(), true))
                .chain(
                    info.suggestions
                        .constructors
                        .iter()
                        .map(|c| (c.as_str(), false)),
                )
                .chain(
                    info.suggestions
                        .functions
                        .iter()
                        .take(5)
                        .map(|c| (c.as_str(), false)),
                );
            let mut preferred_used = false;
            for (replacement, prefer) in candidates {
                let is_preferred = prefer && !preferred_used;
                if is_preferred {
                    preferred_used = true;
                }
                let mut changes = HashMap::new();
                changes.insert(
                    params.text_document.uri.clone(),
                    vec![TextEdit::new(hole_range, replacement.to_string())],
                );
                actions.push(CodeActionOrCommand::CodeAction(CodeAction {
                    title: format!("Fill ?{} with `{replacement}`", info.name),
                    kind: Some(CodeActionKind::QUICKFIX),
                    diagnostics: None,
                    edit: Some(WorkspaceEdit {
                        changes: Some(changes),
                        document_changes: None,
                        change_annotations: None,
                    }),
                    command: None,
                    is_preferred: Some(is_preferred),
                    disabled: None,
                    data: None,
                }));
            }
        }
    }
    Ok(actions)
}

/// Compute a clean, paste-ready edit for a diagnostic suggestion.
fn quickfix_edit(
    kind: DiagKind,
    span: &SpanInfo,
    suggestion: &Suggestion,
    source: Option<&str>,
) -> (Range, String) {
    let replacement = suggestion.replacement.trim_end().to_string();
    match kind {
        DiagKind::MissingMatchArm | DiagKind::MissingAtb | DiagKind::IncompleteStructLiteral => {
            let end_line = span.end_line.max(span.line);
            let end_col = if end_line == span.line {
                span.end_col.max(span.col)
            } else {
                span.end_col.max(1)
            };
            let position = Position::new(
                end_line.saturating_sub(1) as u32,
                char_col_to_utf16(source, end_line, end_col),
            );
            let indented = replacement
                .lines()
                .map(|line| format!("    {line}"))
                .collect::<Vec<_>>()
                .join("\n");
            (
                Range::new(position, position),
                format!("\n{indented}"),
            )
        }
        _ => (span_to_range(span, source), replacement),
    }
}

/// Whether two 0-based LSP ranges overlap.
fn ranges_overlap(a: Range, b: Range) -> bool {
    let a_start = (a.start.line, a.start.character);
    let a_end = (a.end.line, a.end.character);
    let b_start = (b.start.line, b.start.character);
    let b_end = (b.end.line, b.end.character);
    a_start <= b_end && b_start <= a_end
}

/// Convert a 1-based Unicode scalar (`char`) column into a 0-based LSP UTF-16
/// code-unit offset on `line_1` (falling back to `col_1 - 1` if `source` is
/// unavailable).
fn char_col_to_utf16(source: Option<&str>, line_1: usize, col_1: usize) -> u32 {
    let char_idx = col_1.saturating_sub(1);
    let Some(line) = source.and_then(|src| src.lines().nth(line_1.saturating_sub(1))) else {
        return char_idx as u32;
    };
    line.chars()
        .take(char_idx)
        .map(|ch| ch.len_utf16() as u32)
        .sum()
}

/// Convert a 0-based LSP UTF-16 code-unit offset on `line_0` into a 1-based
/// Unicode scalar (`char`) column.
fn utf16_to_char_col(source: Option<&str>, line_0: u32, utf16_col: u32) -> usize {
    let Some(line) = source.and_then(|src| src.lines().nth(line_0 as usize)) else {
        return utf16_col as usize + 1;
    };
    let mut units = 0u32;
    let mut chars = 0usize;
    for ch in line.chars() {
        if units >= utf16_col {
            break;
        }
        units += ch.len_utf16() as u32;
        chars += 1;
    }
    chars + 1
}

/// Convert a 1-based [`SpanInfo`] into a 0-based UTF-16 LSP range.
fn span_to_range(span: &SpanInfo, source: Option<&str>) -> Range {
    let end_line = span.end_line.max(span.line);
    let end_col = if end_line == span.line {
        span.end_col.max(span.col)
    } else {
        span.end_col.max(1)
    };
    Range::new(
        Position::new(
            span.line.saturating_sub(1) as u32,
            char_col_to_utf16(source, span.line, span.col),
        ),
        Position::new(
            end_line.saturating_sub(1) as u32,
            char_col_to_utf16(source, end_line, end_col),
        ),
    )
}

/// Convert a `file://` URI into a filesystem path, decoding `%XX` escapes.
pub fn uri_to_path(uri: &Uri) -> Option<PathBuf> {
    let raw = uri.as_str();
    let rest = raw.strip_prefix("file://")?;
    if rest.is_empty() {
        return None;
    }
    Some(PathBuf::from(percent_decode(rest)))
}

/// Convert a filesystem path into a `file://` URI, percent-encoding specials.
pub fn path_to_uri(path: &Path) -> Option<Uri> {
    let path = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = path.to_string_lossy();
    let mut uri = String::from("file://");
    if !raw.starts_with('/') {
        uri.push('/');
    }
    for byte in raw.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~' | b':' | b'@' | b'+')
        {
            uri.push(byte as char);
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri.parse().ok()
}

/// Decode `%XX` escapes in a URI path.
fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex_digit(bytes[index + 1]), hex_digit(bytes[index + 2]))
            {
                out.push(high * 16 + low);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Decode one hexadecimal digit.
fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{char_col_to_utf16, utf16_to_char_col};

    #[test]
    fn utf16_and_char_columns_roundtrip_with_non_bmp() {
        let src = "// 𝕏 math\nlet 𝕏 = ?hole;\n";
        assert_eq!(char_col_to_utf16(Some(src), 2, 1), 0);
        assert_eq!(char_col_to_utf16(Some(src), 2, 5), 4);
        assert_eq!(char_col_to_utf16(Some(src), 2, 6), 6);
        assert_eq!(char_col_to_utf16(Some(src), 2, 9), 9);

        assert_eq!(utf16_to_char_col(Some(src), 1, 0), 1);
        assert_eq!(utf16_to_char_col(Some(src), 1, 4), 5);
        assert_eq!(utf16_to_char_col(Some(src), 1, 6), 6);
        assert_eq!(utf16_to_char_col(Some(src), 1, 9), 9);
    }
}
