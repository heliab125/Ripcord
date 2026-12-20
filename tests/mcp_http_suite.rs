#[path = "control_support.rs"]
pub mod support;

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::Arc,
    time::Duration,
};

use ripcord::{
    host::{Host, LocalHost},
    mcp_http::{self, DEFAULT_MAX_BODY_BYTES},
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use support::*;

const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

async fn start_server() -> (SocketAddr, Arc<Harness>) {
    let harness = Arc::new(Harness::default());
    let control = harness.start().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let host: Arc<dyn Host> = Arc::new(LocalHost::new(control));
    tokio::spawn(async move {
        let _ = mcp_http::serve_listener(
            listener,
            host,
            TOKEN.to_owned(),
            DEFAULT_MAX_BODY_BYTES,
            addr.port(),
        )
        .await;
    });
    (addr, harness)
}

async fn request(
    addr: SocketAddr,
    method: &str,
    path: &str,
    host_header: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> (u16, HashMap<String, String>, Vec<u8>) {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    let mut request = format!("{method} {path} HTTP/1.1\r\nHost: {host_header}\r\nConnection: close\r\n");
    for (name, value) in headers {
        request.push_str(name);
        request.push_str(": ");
        request.push_str(value);
        request.push_str("\r\n");
    }
    if !body.is_empty() {
        request.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            body.len()
        ));
    }
    request.push_str("\r\n");
    tokio::time::timeout(Duration::from_secs(10), async {
        stream.write_all(request.as_bytes()).await.unwrap();
        stream.write_all(body).await.unwrap();
        let mut raw = Vec::new();
        stream.read_to_end(&mut raw).await.unwrap();
        let split = raw
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .expect("HTTP response separator");
        let head = String::from_utf8_lossy(&raw[..split]);
        let mut lines = head.split("\r\n");
        let status = lines
            .next()
            .unwrap()
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<u16>()
            .unwrap();
        let mut parsed = HashMap::new();
        for line in lines {
            if let Some((name, value)) = line.split_once(':') {
                parsed.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
            }
        }
        (status, parsed, raw[split + 4..].to_vec())
    })
    .await
    .expect("HTTP request timed out")
}

fn parse_body(body: &[u8]) -> Value {
    serde_json::from_slice(body).unwrap_or(Value::Null)
}

#[tokio::test]
async fn unauthenticated_probe_gets_401_without_oauth_metadata() {
    let (addr, _harness) = start_server().await;
    let host_header = format!("127.0.0.1:{}", addr.port());
    let body = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"protocolVersion": "2025-11-25", "clientInfo": {"name": "Vovy", "version": "1"}, "capabilities": {}}
    });
    let (status, headers, response) = request(
        addr,
        "POST",
        "/mcp",
        &host_header,
        &[("Accept", "application/json, text/event-stream")],
        body.to_string().as_bytes(),
    )
    .await;
    assert_eq!(status, 401);
    assert!(!headers.contains_key("www-authenticate"), "401 must not trigger OAuth discovery");
    assert!(!headers.contains_key("mcp-session-id"));
    assert!(parse_body(&response)["error"].is_string());

    // A wrong Host or a browser Origin is rejected even with a valid token.
    let authorized = format!("Bearer {TOKEN}");
    let (status, _, _) = request(
        addr,
        "POST",
        "/mcp",
        "evil.example",
        &[("Authorization", &authorized)],
        body.to_string().as_bytes(),
    )
    .await;
    assert_eq!(status, 403);
    let (status, _, _) = request(
        addr,
        "POST",
        "/mcp",
        &host_header,
        &[("Authorization", &authorized), ("Origin", "https://evil.example")],
        body.to_string().as_bytes(),
    )
    .await;
    assert_eq!(status, 403);
}

#[tokio::test]
async fn vovy_style_authenticated_handshake_lists_tools_and_runs_status() {
    let (addr, harness) = start_server().await;
    let host_header = format!("127.0.0.1:{}", addr.port());
    let authorization = format!("Bearer {TOKEN}");

    let initialize = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"protocolVersion": "2025-11-25", "clientInfo": {"name": "Vovy", "version": "1"}, "capabilities": {}}
    });
    let (status, headers, body) = request(
        addr,
        "POST",
        "/mcp",
        &host_header,
        &[
            ("Authorization", &authorization),
            ("Accept", "application/json, text/event-stream"),
        ],
        initialize.to_string().as_bytes(),
    )
    .await;
    assert_eq!(status, 200);
    let reply = parse_body(&body);
    assert_eq!(reply["result"]["protocolVersion"], "2025-11-25");
    assert!(reply["result"]["instructions"].as_str().unwrap().contains("desktop_observe"));
    assert!(reply["result"]["capabilities"]["tools"].is_object());
    let session = headers.get("mcp-session-id").expect("session header").clone();

    // Initialized notification: accepted with no JSON-RPC response body.
    let initialized = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
    let (status, _, body) = request(
        addr,
        "POST",
        "/mcp",
        &host_header,
        &[("Authorization", &authorization), ("Mcp-Session-Id", &session)],
        initialized.to_string().as_bytes(),
    )
    .await;
    assert_eq!(status, 202);
    assert!(body.is_empty());

    // tools/list exposes the six desktop tools with annotations.
    let list = json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}});
    let (status, _, body) = request(
        addr,
        "POST",
        "/mcp",
        &host_header,
        &[("Authorization", &authorization), ("Mcp-Session-Id", &session)],
        list.to_string().as_bytes(),
    )
    .await;
    assert_eq!(status, 200);
    let reply = parse_body(&body);
    let tools = reply["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 6);
    let observe = tools.iter().find(|tool| tool["name"] == "desktop_observe").unwrap();
    assert_eq!(observe["annotations"]["readOnlyHint"], true);
    let act = tools.iter().find(|tool| tool["name"] == "desktop_act").unwrap();
    assert_eq!(act["annotations"]["destructiveHint"], true);

    // A real tool call reaches the local host/daemon state.
    let status_call = json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"session_status","arguments":{}}});
    let (status, _, body) = request(
        addr,
        "POST",
        "/mcp",
        &host_header,
        &[("Authorization", &authorization), ("Mcp-Session-Id", &session)],
        status_call.to_string().as_bytes(),
    )
    .await;
    assert_eq!(status, 200);
    let reply = parse_body(&body);
    assert!(reply["result"]["structuredContent"]["state"].is_string());

    // Observe returns structured metadata plus a JPEG image block.
    let observe_call = json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"desktop_observe","arguments":{}}});
    let (status, _, body) = request(
        addr,
        "POST",
        "/mcp",
        &host_header,
        &[("Authorization", &authorization), ("Mcp-Session-Id", &session)],
        observe_call.to_string().as_bytes(),
    )
    .await;
    assert_eq!(status, 200);
    let reply = parse_body(&body);
    let content = reply["result"]["content"].as_array().unwrap();
    assert_eq!(content.len(), 2);
    assert_eq!(content[0]["type"], "text");
    assert_eq!(content[1]["type"], "image");
    assert_eq!(content[1]["mimeType"], "image/jpeg");

    // session_stop transitions the shared local control state.
    let stop_call = json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"session_stop","arguments":{}}});
    let (status, _, body) = request(
        addr,
        "POST",
        "/mcp",
        &host_header,
        &[("Authorization", &authorization), ("Mcp-Session-Id", &session)],
        stop_call.to_string().as_bytes(),
    )
    .await;
    assert_eq!(status, 200);
    let reply = parse_body(&body);
    assert_eq!(reply["result"]["structuredContent"]["state"], "terminated");
    assert!(harness.applied.lock().unwrap().is_empty());

    // GET is refused cleanly (405), which MCP Streamable HTTP clients accept.
    let (status, headers, body) = request(
        addr,
        "GET",
        "/mcp",
        &host_header,
        &[("Authorization", &authorization), ("Mcp-Session-Id", &session)],
        &[],
    )
    .await;
    assert_eq!(status, 405);
    assert!(headers.get("allow").is_some_and(|value| value.contains("POST")));
    assert!(parse_body(&body)["error"].is_string());

    // DELETE removes the session; a later request with it is rejected.
    let (status, _, _) = request(
        addr,
        "DELETE",
        "/mcp",
        &host_header,
        &[("Authorization", &authorization), ("Mcp-Session-Id", &session)],
        &[],
    )
    .await;
    assert_eq!(status, 204);
    let (status, _, _) = request(
        addr,
        "POST",
        "/mcp",
        &host_header,
        &[("Authorization", &authorization), ("Mcp-Session-Id", &session)],
        status_call.to_string().as_bytes(),
    )
    .await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn rejects_wrong_path_wrong_method_and_large_bodies() {
    let (addr, _harness) = start_server().await;
    let host_header = format!("127.0.0.1:{}", addr.port());
    let authorization = format!("Bearer {TOKEN}");
    let (status, _, _) = request(addr, "POST", "/other", &host_header, &[("Authorization", &authorization)], b"{}").await;
    assert_eq!(status, 404);
    let (status, _, _) = request(addr, "PUT", "/mcp", &host_header, &[("Authorization", &authorization)], b"{}").await;
    assert_eq!(status, 405);
    let (status, _, _) = request(addr, "GET", "/mcp", &host_header, &[("Authorization", &authorization)], &[]).await;
    assert_eq!(status, 405);
    let (status, _, _) = request(
        addr,
        "POST",
        "/mcp",
        &host_header,
        &[("Authorization", "Bearer wrong")],
        b"{}",
    )
    .await;
    assert_eq!(status, 401);
    let (status, _, _) = request(
        addr,
        "POST",
        "/mcp",
        &host_header,
        &[("Authorization", &authorization), ("Content-Type", "text/plain")],
        b"{}",
    )
    .await;
    assert_eq!(status, 415);
}

#[tokio::test]
async fn accepts_chunked_json_bodies_and_rejects_oversized_chunks() {
    let (addr, _harness) = start_server().await;
    let host_header = format!("127.0.0.1:{}", addr.port());
    let authorization = format!("Bearer {TOKEN}");
    let body = json!({"jsonrpc":"2.0","id":7,"method":"ping","params":{}}).to_string();
    let (first, second) = body.split_at(body.len() / 2);
    let raw_request = format!(
        "POST /mcp HTTP/1.1\r\nHost: {host_header}\r\nAuthorization: {authorization}\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{:x}\r\n{first}\r\n{:x}\r\n{second}\r\n0\r\n\r\n",
        first.len(),
        second.len()
    );
    let mut stream = TcpStream::connect(addr).await.unwrap();
    stream.write_all(raw_request.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    let split = raw
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .expect("HTTP response separator");
    assert!(
        String::from_utf8_lossy(&raw[..split]).starts_with("HTTP/1.1 200 OK"),
        "{}",
        String::from_utf8_lossy(&raw[..split])
    );
    let reply: Value = serde_json::from_slice(&raw[split + 4..]).unwrap();
    assert_eq!(reply["id"], 7);
    assert!(reply["result"].is_object());

    // A declared chunk larger than the 16 MiB cap is rejected without reading it.
    let raw_request = format!(
        "POST /mcp HTTP/1.1\r\nHost: {host_header}\r\nAuthorization: {authorization}\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n1000001\r\n"
    );
    let mut stream = TcpStream::connect(addr).await.unwrap();
    stream.write_all(raw_request.as_bytes()).await.unwrap();
    let mut raw = Vec::new();
    stream.read_to_end(&mut raw).await.unwrap();
    let text = String::from_utf8_lossy(&raw);
    assert!(text.starts_with("HTTP/1.1 413 Payload Too Large"), "{text}");
    assert!(text.contains("request body too large"));
}
