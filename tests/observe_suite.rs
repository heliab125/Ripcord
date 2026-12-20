//! Observation-only MCP proof tests: lock-free stdio, HTTP auth/authorization,
//! and observe-only host registration snippets.
use std::{
    collections::HashMap,
    io::Write,
    net::SocketAddr,
    process::{Command, Stdio},
};

use ripcord::control::{ClaimError, DesktopClaim};
use ripcord::mcp_http::{self, DEFAULT_MAX_BODY_BYTES};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

const BIN: &str = env!("CARGO_BIN_EXE_ripcord");
const TOKEN: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn child_command(home: &std::path::Path) -> Command {
    let mut command = Command::new(BIN);
    command
        .env("USERPROFILE", home)
        .env("HOME", home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn valid_config(home: &std::path::Path) -> std::path::PathBuf {
    let path = home.join("ripcord.toml");
    std::fs::create_dir_all(home).unwrap();
    std::fs::write(
        &path,
        "version = 1\n[routing]\nspeech = 'disabled'\nbrain = 'disabled'\ndecide = 'local'\nmotor = 'direct'\nverify = 'os'\n",
    )
    .unwrap();
    path
}

#[test]
fn observe_only_stdio_starts_while_runtime_lock_is_held_and_normal_stdio_is_refused() {
    let temp = tempfile::tempdir().unwrap();
    let home = temp.path();
    let config = valid_config(home);
    let runtime_dir = home.join(".config").join("ripcord").join("run");
    let claim = DesktopClaim::try_acquire(&runtime_dir).expect("test owns runtime.lock");
    let lock_path = runtime_dir.join("runtime.lock");
    assert!(lock_path.exists());

    let initialize = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"protocolVersion": "2025-11-25", "clientInfo": {"name": "observe-suite", "version": "1"}, "capabilities": {}}
    });
    let tools_list = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}});
    let denied = json!({
        "jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {"name": "window_observe", "arguments": {"window_id": "0xdeadbeef"}}
    });
    let ping = json!({"jsonrpc": "2.0", "id": 4, "method": "ping", "params": {}});
    let mut observed = child_command(home)
        .args(["mcp", "--observe-only"])
        .spawn()
        .unwrap();
    {
        let stdin = observed.stdin.as_mut().unwrap();
        writeln!(stdin, "{initialize}").unwrap();
        writeln!(
            stdin,
            "{}",
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"})
        )
        .unwrap();
        writeln!(stdin, "{tools_list}").unwrap();
        writeln!(stdin, "{denied}").unwrap();
        writeln!(stdin, "{ping}").unwrap();
    }
    drop(observed.stdin.take());
    let output = observed.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "observe-only stdio failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    let responses: Vec<Value> = stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(responses.len(), 4, "{stdout}");
    assert_eq!(responses[0]["id"], 1);
    assert_eq!(responses[0]["result"]["protocolVersion"], "2025-11-25");
    assert!(
        responses[0]["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("authorized")
    );
    assert_eq!(responses[1]["id"], 2);
    let tool_names: Vec<&str> = responses[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|tool| tool["name"].as_str())
        .collect();
    assert_eq!(tool_names, ["window_observe", "window_list_authorized"]);
    assert_eq!(responses[2]["id"], 3);
    assert_eq!(responses[2]["error"]["code"], -32003);
    assert!(responses[2].get("result").is_none());
    assert_eq!(responses[3]["id"], 4);
    assert_eq!(responses[3]["result"], json!({}));
    assert!(lock_path.exists(), "observe-only must not delete runtime.lock");
    assert!(matches!(
        DesktopClaim::try_acquire(&runtime_dir),
        Err(ClaimError::Busy(_))
    ));

    // Normal control MCP stdio still enforces the single-writer lock.
    let mut normal = child_command(home)
        .args(["mcp", "--headless", "--config"])
        .arg(&config)
        .spawn()
        .unwrap();
    {
        let stdin = normal.stdin.as_mut().unwrap();
        writeln!(stdin, "{initialize}").unwrap();
    }
    drop(normal.stdin.take());
    let normal_output = normal.wait_with_output().unwrap();
    assert!(!normal_output.status.success());
    let stderr = String::from_utf8_lossy(&normal_output.stderr);
    assert!(
        stderr.contains("runtime.lock") && stderr.contains("Another acting Ripcord process"),
        "unexpected normal stdio stderr: {stderr}"
    );
    assert!(normal_output.stdout.is_empty());
    drop(claim);
}

async fn http_request(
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
        request.push_str("Content-Type: application/json\r\n");
        request.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    request.push_str("\r\n");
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
}

#[tokio::test]
async fn observe_only_http_requires_bearer_and_refuses_unauthorized_capture() {
    let temp = tempfile::tempdir().unwrap();
    let store_path = temp.path().join("window-authorizations.json");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = mcp_http::serve_observe_listener(
            listener,
            store_path,
            TOKEN.to_owned(),
            DEFAULT_MAX_BODY_BYTES,
            addr.port(),
        )
        .await;
    });
    let host_header = format!("127.0.0.1:{}", addr.port());
    let authorization = format!("Bearer {TOKEN}");
    let initialize = json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {"protocolVersion": "2025-11-25", "clientInfo": {"name": "http-suite", "version": "1"}, "capabilities": {}}
    });
    let (status, headers, body) = http_request(
        addr,
        "POST",
        "/mcp",
        &host_header,
        &[("Accept", "application/json, text/event-stream")],
        initialize.to_string().as_bytes(),
    )
    .await;
    assert_eq!(status, 401);
    assert!(!headers.contains_key("www-authenticate"));
    assert!(serde_json::from_slice::<Value>(&body).unwrap()["error"].is_string());

    let (status, headers, body) = http_request(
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
    assert!(!headers.contains_key("www-authenticate"));
    let session = headers.get("mcp-session-id").expect("session id").clone();
    let reply: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(reply["result"]["protocolVersion"], "2025-11-25");
    assert!(
        reply["result"]["instructions"]
            .as_str()
            .unwrap()
            .contains("authorized")
    );

    let list = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}});
    let (status, _, body) = http_request(
        addr,
        "POST",
        "/mcp",
        &host_header,
        &[("Authorization", &authorization), ("Mcp-Session-Id", &session)],
        list.to_string().as_bytes(),
    )
    .await;
    assert_eq!(status, 200);
    let reply: Value = serde_json::from_slice(&body).unwrap();
    let tools = reply["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 2);
    assert!(tools.iter().any(|tool| tool["name"] == "window_observe"));
    assert!(!tools.iter().any(|tool| tool["name"] == "desktop_act"));

    let denied = json!({
        "jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {"name": "window_observe", "arguments": {"window_id": "0xdeadbeef"}}
    });
    let (status, _, body) = http_request(
        addr,
        "POST",
        "/mcp",
        &host_header,
        &[("Authorization", &authorization), ("Mcp-Session-Id", &session)],
        denied.to_string().as_bytes(),
    )
    .await;
    assert_eq!(status, 200);
    let reply: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(reply["error"]["code"], -32003);
    assert!(reply.get("result").is_none());

    let control = json!({
        "jsonrpc": "2.0", "id": 4, "method": "tools/call",
        "params": {"name": "desktop_act", "arguments": {}}
    });
    let (status, _, body) = http_request(
        addr,
        "POST",
        "/mcp",
        &host_header,
        &[("Authorization", &authorization), ("Mcp-Session-Id", &session)],
        control.to_string().as_bytes(),
    )
    .await;
    assert_eq!(status, 200);
    let reply: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(reply["error"]["code"], -32602);

    let (status, headers, _) = http_request(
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
}

#[test]
fn observe_only_print_config_and_codex_connect_use_observe_args() {
    let temp = tempfile::tempdir().unwrap();
    let codex_home = temp.path().join("codex-home");
    let output = Command::new(BIN)
        .args(["mcp", "--print-config", "codex", "--observe-only", "--headless"])
        .env("CODEX_HOME", &codex_home)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("args = [\"mcp\",\"--observe-only\",\"--headless\"]"), "{text}");

    let connect = |args: &[&str]| {
        Command::new(BIN)
            .args(args)
            .env("CODEX_HOME", &codex_home)
            .output()
            .unwrap()
    };
    let added = connect(&["--json", "connect", "codex", "--observe-only", "--headless"]);
    assert!(
        added.status.success(),
        "{}",
        String::from_utf8_lossy(&added.stderr)
    );
    let config = std::fs::read_to_string(codex_home.join("config.toml")).unwrap();
    let parsed: toml::Value = toml::from_str(&config).unwrap();
    let args: Vec<&str> = parsed["mcp_servers"]["ripcord"]["args"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    assert_eq!(args, ["mcp", "--observe-only", "--headless"]);

    // Switching an existing managed entry must update its args instead of reporting
    // AlreadyConnected and leaving the old mode active.
    let switched = connect(&["--json", "connect", "codex", "--observe-only"]);
    assert!(
        switched.status.success(),
        "{}",
        String::from_utf8_lossy(&switched.stderr)
    );
    assert_eq!(
        serde_json::from_slice::<Value>(&switched.stdout).unwrap(),
        json!("updated")
    );
    let config = std::fs::read_to_string(codex_home.join("config.toml")).unwrap();
    let parsed: toml::Value = toml::from_str(&config).unwrap();
    let args: Vec<&str> = parsed["mcp_servers"]["ripcord"]["args"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    assert_eq!(args, ["mcp", "--observe-only"]);
    let same = connect(&["--json", "connect", "codex", "--observe-only"]);
    assert!(same.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&same.stdout).unwrap(),
        json!("already_connected")
    );
    let dry = connect(&["--json", "connect", "codex", "--headless", "--dry-run"]);
    assert!(dry.status.success());
    let dry_json: Value = serde_json::from_slice(&dry.stdout).unwrap();
    assert_eq!(dry_json["outcome"], "updated");
    assert_eq!(dry_json["changed"], true);
    let still = std::fs::read_to_string(codex_home.join("config.toml")).unwrap();
    assert_eq!(still, config);

    let removed = connect(&["--json", "disconnect", "codex"]);
    assert!(removed.status.success());
    let after = std::fs::read_to_string(codex_home.join("config.toml")).unwrap();
    assert!(!after.contains("ripcord"));
}
