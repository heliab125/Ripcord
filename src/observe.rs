//! Observation-only MCP server for single-window capture.
//!
//! This mode never claims `runtime.lock`, never constructs a control owner or
//! input backend, and exposes only two read-only tools:
//! - `window_observe` renders one snapshot of one user-authorized window.
//! - `window_list_authorized` reports only the windows the user authorized.
use std::{
    io,
    path::{Path, PathBuf},
};

use base64::{Engine, engine::general_purpose::STANDARD};
use image::codecs::jpeg::JpegEncoder;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};

use crate::{
    config::window_auth::unix_ms,
    config::WindowAuthorizationStore,
    window_capture::{self, CapturedWindow, WindowCaptureError},
};

pub const OBSERVE_INSTRUCTIONS: &str = "Ripcord observation-only MCP server. Only single-window snapshots of windows explicitly authorized by the user in Ripcord are available. Call window_observe (with optional window_id) to capture one JPEG snapshot; unauthorized windows are refused. No desktop input, shell, full-screen capture or continuous capture is exposed.";

const SUPPORTED_PROTOCOL_VERSIONS: [&str; 4] =
    ["2024-11-05", "2025-03-26", "2025-06-18", "2025-11-25"];

#[derive(Clone, Debug)]
pub struct ObserveService {
    store_path: PathBuf,
}

impl ObserveService {
    pub fn new(store_path: impl Into<PathBuf>) -> Self {
        Self {
            store_path: store_path.into(),
        }
    }

    pub fn from_store(store: &WindowAuthorizationStore) -> Self {
        Self::new(store.path())
    }

    pub fn default_service() -> Result<Self, String> {
        WindowAuthorizationStore::default_store()
            .map(|store| Self::from_store(&store))
            .ok_or_else(|| "Home directory unavailable".into())
    }

    pub fn store_path(&self) -> &Path {
        &self.store_path
    }

    /// Handle one JSON-RPC request value; notifications return `None`.
    pub async fn handle_request(&self, request: Value) -> Option<Value> {
        frame(self, request).await
    }
}

fn error(code: i32, message: impl Into<String>) -> Value {
    json!({"code": code, "message": message.into()})
}

async fn frame(service: &ObserveService, request: Value) -> Option<Value> {
    let id = request.get("id");
    let method = request.get("method").and_then(Value::as_str);
    if request["jsonrpc"] != "2.0"
        || method.is_none()
        || id.is_some_and(|id| !id.is_string() && !id.is_i64() && !id.is_u64())
    {
        return Some(json!({"jsonrpc":"2.0","id":null,"error":error(-32600,"Invalid Request")}));
    }
    // Notifications never execute anything in this read-only server either.
    let id = id?;
    let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
    let response = match dispatch(service, method?, params).await {
        Ok(result) => json!({"jsonrpc":"2.0", "id":id, "result":result}),
        Err(error) => json!({"jsonrpc":"2.0", "id":id, "error":error}),
    };
    Some(response)
}

async fn dispatch(
    service: &ObserveService,
    method: &str,
    params: Value,
) -> Result<Value, Value> {
    if !params.is_object() {
        return Err(error(-32602, "Invalid params"));
    }
    match method {
        "initialize" => {
            let version = params["protocolVersion"]
                .as_str()
                .filter(|version| SUPPORTED_PROTOCOL_VERSIONS.contains(version))
                .unwrap_or("2025-11-25");
            Ok(json!({
                "protocolVersion": version,
                "capabilities": {"tools": {"listChanged": false}},
                "serverInfo": {"name": "ripcord", "version": env!("CARGO_PKG_VERSION")},
                "instructions": OBSERVE_INSTRUCTIONS
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tools()})),
        "tools/call" => call_tool(service, params).await,
        _ => Err(error(-32601, "Method not found")),
    }
}

pub fn tools() -> Value {
    json!([
        {
            "name": "window_observe",
            "description": "Capture one JPEG snapshot of a single window explicitly authorized by the user in Ripcord. Optionally pass window_id; when omitted exactly one authorized window must be open. Unauthorized windows are refused. The response includes an MCP image block and JSON metadata with the window title and dimensions.",
            "annotations": {
                "readOnlyHint": true,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false
            },
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "window_id": {
                        "type": "string",
                        "minLength": 1,
                        "description": "Window ID previously authorized in Ripcord. Optional when exactly one authorized window is open."
                    }
                }
            }
        },
        {
            "name": "window_list_authorized",
            "description": "List only the windows currently authorized for single-window capture in Ripcord and whether each is open. Unauthorized windows are never listed.",
            "annotations": {
                "readOnlyHint": true,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false
            },
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        }
    ])
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ObserveArgs {
    window_id: Option<String>,
}

async fn call_tool(service: &ObserveService, request: Value) -> Result<Value, Value> {
    let name = request["name"]
        .as_str()
        .ok_or_else(|| error(-32602, "Expected a tool name"))?;
    let args = request
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
    if !args.is_object() {
        return Err(error(-32602, "Expected an arguments object"));
    }
    match name {
        "window_observe" => {
            // An explicit null must never silently widen the target selection.
            if args
                .as_object()
                .is_some_and(|fields| fields.values().any(Value::is_null))
            {
                return Err(error(
                    -32602,
                    "Omit unused window_id instead of passing null",
                ));
            }
            let parsed: ObserveArgs =
                serde_json::from_value(args).map_err(|err| error(-32602, err.to_string()))?;
            if parsed
                .window_id
                .as_deref()
                .is_some_and(|id| id.trim().is_empty())
            {
                return Err(error(-32602, "window_id must not be empty"));
            }
            let store = WindowAuthorizationStore::new(service.store_path.clone());
            let requested = parsed.window_id;
            let captured = tokio::task::spawn_blocking(move || {
                window_capture::capture_authorized(&store, requested.as_deref())
            })
            .await
            .map_err(|_| error(-32603, "Window capture task failed"))?;
            let captured = match captured {
                Ok(captured) => captured,
                Err(err) => return Err(window_error(err)),
            };
            capture_result(captured).await
        }
        "window_list_authorized" => {
            if args != json!({}) {
                return Err(error(-32602, "This tool takes no arguments"));
            }
            let store = WindowAuthorizationStore::new(service.store_path.clone());
            let now_ms = unix_ms();
            let windows = tokio::task::spawn_blocking(move || {
                window_capture::authorized_windows(&store, now_ms)
            })
            .await
            .map_err(|_| error(-32603, "Window authorization task failed"))?;
            let windows = match windows {
                Ok(windows) => windows,
                Err(err) => return Err(window_error(err)),
            };
            Ok(tool_result(json!({"windows": windows}), false))
        }
        _ => Err(error(-32602, "Unknown tool")),
    }
}

fn window_error(err: WindowCaptureError) -> Value {
    match err {
        WindowCaptureError::NotAuthorized => json!({
            "code": -32003,
            "message": "Window is not authorized in Ripcord",
            "data": {"reason": "not_authorized"}
        }),
        WindowCaptureError::MultipleAuthorized => error(
            -32602,
            "More than one authorized window is open; pass window_id",
        ),
        WindowCaptureError::WindowClosed => json!({
            "code": -32004,
            "message": "Authorized window is no longer open",
            "data": {"reason": "window_closed"}
        }),
        WindowCaptureError::IdentityChanged => json!({
            "code": -32004,
            "message": "Authorized window identity changed",
            "data": {"reason": "identity_changed"}
        }),
        WindowCaptureError::WindowUnavailable => json!({
            "code": -32004,
            "message": "Authorized window is minimized, hidden or not capturable",
            "data": {"reason": "window_unavailable"}
        }),
        WindowCaptureError::CaptureFailed => json!({
            "code": -32004,
            "message": "Window capture failed",
            "data": {"reason": "capture_failed"}
        }),
        WindowCaptureError::InvalidInput => error(-32602, "Invalid window identifier"),
        WindowCaptureError::Unavailable => {
            error(-32000, "Single-window capture is unavailable on this platform")
        }
        WindowCaptureError::Platform(_) | WindowCaptureError::Store(_) => {
            error(-32000, "Window capture service unavailable")
        }
    }
}

fn tool_result(data: Value, failed: bool) -> Value {
    json!({
        "content": [{"type": "text", "text": data.to_string()}],
        "structuredContent": data,
        "isError": failed,
    })
}

async fn capture_result(captured: CapturedWindow) -> Result<Value, Value> {
    let CapturedWindow {
        window,
        width,
        height,
        frame,
    } = captured;
    let (jpeg_bytes, data) = tokio::task::spawn_blocking(move || -> Result<(usize, String), String> {
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, 85)
            .encode_image(&frame)
            .map_err(|error| error.to_string())?;
        let data = STANDARD.encode(&jpeg);
        Ok((jpeg.len(), data))
    })
    .await
    .map_err(|_| error(-32603, "Image encoder unavailable"))?
    .map_err(|_| error(-32603, "Image encoding failed"))?;
    let meta = json!({
        "window_id": window.id,
        "pid": window.pid,
        "title": window.title,
        "app": window.app,
        "class": window.class,
        "width": width,
        "height": height,
        "mime_type": "image/jpeg",
        "jpeg_bytes": jpeg_bytes,
    });
    // Keep the image and metadata as sibling content blocks without
    // structuredContent: some MCP clients drop the image when structuredContent
    // is present alongside it.
    Ok(json!({
        "content": [
            {"type": "text", "text": meta.to_string()},
            {"type": "image", "mimeType": "image/jpeg", "data": data},
        ],
        "isError": false
    }))
}

/// Serve the observation-only MCP protocol over line-delimited JSON-RPC on stdin/stdout.
pub async fn serve_stdio() -> io::Result<()> {
    let service = ObserveService::default_service()
        .map_err(|message| io::Error::new(io::ErrorKind::NotFound, message))?;
    serve_rw(
        service,
        BufReader::new(tokio::io::stdin()),
        tokio::io::stdout(),
    )
    .await
}

/// Run the observation-only JSON-RPC loop on arbitrary async streams.
pub async fn serve_rw(
    service: ObserveService,
    mut reader: impl AsyncBufRead + Unpin,
    mut writer: impl AsyncWrite + Unpin,
) -> io::Result<()> {
    let mut line = Vec::new();
    loop {
        line.clear();
        if reader.read_until(b'\n', &mut line).await? == 0 {
            break;
        }
        let response = match serde_json::from_slice::<Value>(&line) {
            Ok(request) => service.handle_request(request).await,
            Err(_) => Some(json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": error(-32700, "Parse error")
            })),
        };
        if let Some(response) = response {
            let mut encoded = serde_json::to_vec(&response).map_err(io::Error::other)?;
            encoded.push(b'\n');
            writer.write_all(&encoded).await?;
            writer.flush().await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service() -> (tempfile::TempDir, ObserveService) {
        let dir = tempfile::tempdir().unwrap();
        let store = dir.path().join("window-authorizations.json");
        (dir, ObserveService::new(store))
    }

    async fn request(service: &ObserveService, value: Value) -> Value {
        service
            .handle_request(value)
            .await
            .expect("request expects a response")
    }

    #[tokio::test]
    async fn initialize_and_tools_list_expose_only_window_tools() {
        let (_dir, service) = service();
        let init = request(
            &service,
            json!({
                "jsonrpc": "2.0", "id": 1, "method": "initialize",
                "params": {"protocolVersion": "2025-11-25", "clientInfo": {"name": "test", "version": "1"}, "capabilities": {}}
            }),
        )
        .await;
        assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
        assert_eq!(init["result"]["serverInfo"]["name"], "ripcord");
        assert!(
            init["result"]["instructions"]
                .as_str()
                .unwrap()
                .contains("authorized")
        );

        let list = request(
            &service,
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}}),
        )
        .await;
        let tools = list["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 2);
        assert!(tools.iter().any(|tool| tool["name"] == "window_observe"));
        assert!(
            tools
                .iter()
                .any(|tool| tool["name"] == "window_list_authorized")
        );
        assert!(!tools.iter().any(|tool| matches!(
            tool["name"].as_str(),
            Some("desktop_observe" | "desktop_act" | "session_stop" | "overlay_annotate")
        )));
        let observe = tools
            .iter()
            .find(|tool| tool["name"] == "window_observe")
            .unwrap();
        assert_eq!(observe["annotations"]["readOnlyHint"], true);
        assert_eq!(observe["annotations"]["destructiveHint"], false);
    }

    #[tokio::test]
    async fn unauthorized_capture_and_control_tools_are_refused() {
        let (_dir, service) = service();
        let denied = request(
            &service,
            json!({
                "jsonrpc": "2.0", "id": 3, "method": "tools/call",
                "params": {"name": "window_observe", "arguments": {"window_id": "0xdeadbeef"}}
            }),
        )
        .await;
        assert_eq!(denied["error"]["code"], -32003);
        assert!(
            denied["error"]["message"]
                .as_str()
                .unwrap()
                .contains("not authorized")
        );
        assert!(denied.get("result").is_none());

        let no_id = request(
            &service,
            json!({
                "jsonrpc": "2.0", "id": 4, "method": "tools/call",
                "params": {"name": "window_observe", "arguments": {}}
            }),
        )
        .await;
        assert_eq!(no_id["error"]["code"], -32003);

        let control = request(
            &service,
            json!({
                "jsonrpc": "2.0", "id": 5, "method": "tools/call",
                "params": {"name": "desktop_act", "arguments": {}}
            }),
        )
        .await;
        assert_eq!(control["error"]["code"], -32602);

        let null_arg = request(
            &service,
            json!({
                "jsonrpc": "2.0", "id": 6, "method": "tools/call",
                "params": {"name": "window_observe", "arguments": {"window_id": null}}
            }),
        )
        .await;
        assert_eq!(null_arg["error"]["code"], -32602);
    }

    #[tokio::test]
    async fn notifications_and_pings_follow_json_rpc() {
        let (_dir, service) = service();
        assert!(
            service
                .handle_request(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
                .await
                .is_none()
        );
        let ping = request(
            &service,
            json!({"jsonrpc": "2.0", "id": "p", "method": "ping", "params": {}}),
        )
        .await;
        assert_eq!(ping["result"], json!({}));
        let missing = request(
            &service,
            json!({"jsonrpc": "2.0", "id": 8, "method": "unknown", "params": {}}),
        )
        .await;
        assert_eq!(missing["error"]["code"], -32601);
    }

    #[tokio::test]
    async fn authorized_list_never_returns_unauthorized_windows() {
        let (_dir, service) = service();
        let response = request(
            &service,
            json!({
                "jsonrpc": "2.0", "id": 9, "method": "tools/call",
                "params": {"name": "window_list_authorized", "arguments": {}}
            }),
        )
        .await;
        assert_eq!(response["result"]["structuredContent"]["windows"], json!([]));
    }
}
