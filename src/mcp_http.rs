//! Loopback MCP Streamable HTTP transport with bearer authentication.
//!
//! The JSON-RPC logic and desktop safety rules stay in [`crate::mcp`]; this
//! module only adds a strictly local HTTP transport for MCP clients that do
//! not launch stdio servers (for example the Vovy custom connector).
use std::{
    collections::HashMap,
    fs, io,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use futures::future::BoxFuture;
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Mutex,
};

use crate::{
    host::Host,
    mcp::{self, McpHandler},
    observe::ObserveService,
};

pub const DEFAULT_MAX_BODY_BYTES: usize = 16 * 1024 * 1024;
const MAX_HEADER_BYTES: usize = 64 * 1024;
const IO_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, thiserror::Error)]
pub enum McpHttpError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("bind address must be loopback (127.0.0.1, ::1 or localhost): {0}")]
    NonLoopback(String),
    #[error("invalid bind address: {0}")]
    InvalidBind(String),
    #[error("invalid token file {path}: {reason}")]
    TokenFile { path: PathBuf, reason: String },
    #[error("configuration unavailable: {0}")]
    Config(String),
}

/// One HTTP MCP session. Control sessions retain a differential observation
/// view; observation-only sessions are stateless.
pub trait HttpMcpSession: Send + Sync {
    fn handle(&self, request: Value) -> BoxFuture<'_, Option<Value>>;
}

/// Factory and stop hook for the JSON-RPC service behind the HTTP transport.
pub trait HttpMcpService: Send + Sync {
    fn new_session(&self) -> Arc<dyn HttpMcpSession>;
    fn is_stop(&self, _request: &Value) -> bool {
        false
    }
    fn handle_stop(&self, request: Value) -> BoxFuture<'_, Option<Value>>;
}

struct ControlService {
    host: Arc<dyn Host>,
}

struct ControlSession {
    host: Arc<dyn Host>,
    handler: Mutex<McpHandler>,
}

impl HttpMcpSession for ControlSession {
    fn handle(&self, request: Value) -> BoxFuture<'_, Option<Value>> {
        Box::pin(async move {
            let mut handler = self.handler.lock().await;
            handler.handle(&*self.host, request).await
        })
    }
}

impl HttpMcpService for ControlService {
    fn new_session(&self) -> Arc<dyn HttpMcpSession> {
        Arc::new(ControlSession {
            host: self.host.clone(),
            handler: Mutex::new(McpHandler::new()),
        })
    }

    fn is_stop(&self, request: &Value) -> bool {
        mcp::is_stop_request(request)
    }

    fn handle_stop(&self, request: Value) -> BoxFuture<'_, Option<Value>> {
        let host = self.host.clone();
        Box::pin(async move { mcp::handle_stateless(&*host, request).await })
    }
}

struct ObserveHttpService {
    service: ObserveService,
}

struct ObserveHttpSession {
    service: ObserveService,
}

impl HttpMcpSession for ObserveHttpSession {
    fn handle(&self, request: Value) -> BoxFuture<'_, Option<Value>> {
        let service = self.service.clone();
        Box::pin(async move { service.handle_request(request).await })
    }
}

impl HttpMcpService for ObserveHttpService {
    fn new_session(&self) -> Arc<dyn HttpMcpSession> {
        Arc::new(ObserveHttpSession {
            service: self.service.clone(),
        })
    }

    fn handle_stop(&self, request: Value) -> BoxFuture<'_, Option<Value>> {
        let service = self.service.clone();
        Box::pin(async move { service.handle_request(request).await })
    }
}

#[derive(Clone, Debug)]
pub struct HttpOptions {
    pub bind: IpAddr,
    pub port: u16,
    pub token_file: PathBuf,
    pub port_file: Option<PathBuf>,
    pub max_body_bytes: usize,
}

impl HttpOptions {
    pub fn new(bind: IpAddr, port: u16, token_file: PathBuf) -> Self {
        Self {
            bind,
            port,
            token_file,
            port_file: None,
            max_body_bytes: DEFAULT_MAX_BODY_BYTES,
        }
    }
}

/// Parse `--bind`, accepting only loopback addresses.
pub fn parse_bind(raw: &str) -> Result<IpAddr, McpHttpError> {
    let value = raw.trim();
    if value.eq_ignore_ascii_case("localhost") {
        return Ok(IpAddr::V4(Ipv4Addr::LOCALHOST));
    }
    let ip: IpAddr = value
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse()
        .map_err(|_| McpHttpError::InvalidBind(raw.to_owned()))?;
    if !ip.is_loopback() {
        return Err(McpHttpError::NonLoopback(raw.to_owned()));
    }
    Ok(ip)
}

/// Default token path under Ripcord's private configuration directory.
pub fn default_token_path() -> Option<PathBuf> {
    crate::config::default_config_dir().map(|dir| dir.join("mcp-http.token"))
}

/// Load an existing bearer token or create a new random one with owner-only access.
pub fn load_or_create_token(path: &Path) -> Result<String, McpHttpError> {
    match fs::read_to_string(path) {
        Ok(raw) => validate_token(path, &raw),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            let token = new_token();
            match write_private_new(path, &token) {
                Ok(()) => Ok(token),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    let raw = fs::read_to_string(path)?;
                    validate_token(path, &raw)
                }
                Err(error) => Err(McpHttpError::Io(error)),
            }
        }
        Err(error) => Err(McpHttpError::Io(error)),
    }
}

fn validate_token(path: &Path, raw: &str) -> Result<String, McpHttpError> {
    let token = raw.trim();
    if token.len() < 32 || token.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(McpHttpError::TokenFile {
            path: path.to_owned(),
            reason: "token must be at least 32 non-whitespace characters".into(),
        });
    }
    Ok(token.to_owned())
}

fn new_token() -> String {
    // Two v4 UUIDs provide 256 bits from the OS CSPRNG without a new dependency.
    format!(
        "{}{}",
        uuid::Uuid::new_v4().simple(),
        uuid::Uuid::new_v4().simple()
    )
}

fn write_private_new(path: &Path, token: &str) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    use std::io::Write;
    let result = (|| {
        file.write_all(token.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        Ok::<_, io::Error>(())
    })();
    drop(file);
    if let Err(error) = result {
        let _ = fs::remove_file(path);
        return Err(error);
    }
    #[cfg(windows)]
    if let Err(error) = restrict_windows_file(path) {
        let _ = fs::remove_file(path);
        return Err(error);
    }
    Ok(())
}

#[cfg(windows)]
fn restrict_windows_file(path: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let system_root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let system32 = system_root.join("System32");
    let whoami = Command::new(system32.join("whoami.exe"))
        .args(["/user", "/fo", "csv", "/nh"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    if !whoami.status.success() {
        return Err(io::Error::other("whoami failed while securing the token file"));
    }
    let text = String::from_utf8_lossy(&whoami.stdout);
    let sid = text
        .split('"')
        .find(|field| field.starts_with("S-1-"))
        .ok_or_else(|| io::Error::other("could not parse the current Windows SID"))?;
    let status = Command::new(system32.join("icacls.exe"))
        .arg(path)
        .arg("/inheritance:r")
        .arg("/grant:r")
        .arg(format!("*{sid}:F"))
        .arg("/q")
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    if !status.status.success() {
        return Err(io::Error::other(
            "icacls failed while restricting the token file to the current user",
        ));
    }
    Ok(())
}

/// Serve MCP over loopback HTTP until the future is cancelled.
pub async fn serve(host: Arc<dyn Host>, options: HttpOptions) -> Result<(), McpHttpError> {
    serve_service(
        Arc::new(ControlService { host }),
        options,
        "Ripcord MCP HTTP",
    )
    .await
}

/// Serve the observation-only MCP tool set over loopback HTTP.
pub async fn serve_observe(options: HttpOptions) -> Result<(), McpHttpError> {
    let service = ObserveService::default_service().map_err(McpHttpError::Config)?;
    serve_service(
        Arc::new(ObserveHttpService { service }),
        options,
        "Ripcord MCP HTTP (observation-only)",
    )
    .await
}

async fn serve_service(
    service: Arc<dyn HttpMcpService>,
    options: HttpOptions,
    label: &str,
) -> Result<(), McpHttpError> {
    let token = load_or_create_token(&options.token_file)?;
    let listener = TcpListener::bind(SocketAddr::new(options.bind, options.port)).await?;
    let local = listener.local_addr()?;
    let port = local.port();
    if let Some(port_file) = &options.port_file {
        write_port_file(port_file, &local, &options.token_file)?;
    }
    let authority = if local.is_ipv6() {
        format!("[{}]:{}", local.ip(), local.port())
    } else {
        format!("{}:{}", local.ip(), local.port())
    };
    eprintln!(
        "{label} listening on http://{authority}/mcp (token file: {})",
        options.token_file.display()
    );
    serve_listener_with_service(
        listener,
        service,
        token,
        options.max_body_bytes,
        port,
    )
    .await
}

fn write_port_file(path: &Path, local: &SocketAddr, token_file: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let metadata = json!({
        "pid": std::process::id(),
        "host": local.ip().to_string(),
        "port": local.port(),
        "token_file": std::path::absolute(token_file).unwrap_or_else(|_| token_file.to_path_buf()),
    });
    let mut bytes = serde_json::to_vec_pretty(&metadata)?;
    bytes.push(b'\n');
    fs::write(path, bytes)
}

/// Serve on an already-bound listener. Used by tests and by [`serve`].
pub async fn serve_listener(
    listener: TcpListener,
    host: Arc<dyn Host>,
    token: String,
    max_body_bytes: usize,
    port: u16,
) -> Result<(), McpHttpError> {
    serve_listener_with_service(
        listener,
        Arc::new(ControlService { host }),
        token,
        max_body_bytes,
        port,
    )
    .await
}

/// Serve the observation-only tool set on an already-bound listener with an
/// explicit authorization store path (used by tests and embedding callers).
pub async fn serve_observe_listener(
    listener: TcpListener,
    store_path: PathBuf,
    token: String,
    max_body_bytes: usize,
    port: u16,
) -> Result<(), McpHttpError> {
    serve_listener_with_service(
        listener,
        Arc::new(ObserveHttpService {
            service: ObserveService::new(store_path),
        }),
        token,
        max_body_bytes,
        port,
    )
    .await
}

async fn serve_listener_with_service(
    listener: TcpListener,
    service: Arc<dyn HttpMcpService>,
    token: String,
    max_body_bytes: usize,
    port: u16,
) -> Result<(), McpHttpError> {
    let server = Arc::new(Server {
        service,
        token: Arc::new(token.into_bytes()),
        sessions: Mutex::new(HashMap::new()),
        max_body_bytes,
        port,
    });
    loop {
        let (stream, _) = listener.accept().await?;
        let server = server.clone();
        tokio::spawn(async move {
            if let Err(error) = handle_connection(server, stream).await {
                tracing::debug!(%error, "MCP HTTP connection ended with an error");
            }
        });
    }
}

type SharedHandler = Arc<dyn HttpMcpSession>;

struct Server {
    service: Arc<dyn HttpMcpService>,
    token: Arc<Vec<u8>>,
    sessions: Mutex<HashMap<String, SharedHandler>>,
    max_body_bytes: usize,
    port: u16,
}

impl Server {
    fn valid_host(&self, request: &HttpRequest) -> bool {
        let Some(host) = request.headers.get("host") else {
            return false;
        };
        let host = host.trim();
        [
            format!("127.0.0.1:{}", self.port),
            format!("localhost:{}", self.port),
            format!("[::1]:{}", self.port),
        ]
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
    }

    fn valid_origin(&self, origin: &str) -> bool {
        let origin = origin.trim();
        [
            format!("http://127.0.0.1:{}", self.port),
            format!("http://localhost:{}", self.port),
            format!("http://[::1]:{}", self.port),
        ]
        .iter()
        .any(|allowed| origin.eq_ignore_ascii_case(allowed))
    }

    fn authorized(&self, header: Option<&String>) -> bool {
        let Some(value) = header else {
            return false;
        };
        let value = value.trim();
        let Some((scheme, token)) = value.split_once(' ') else {
            return false;
        };
        if !scheme.eq_ignore_ascii_case("bearer") {
            return false;
        }
        constant_time_eq(token.trim().as_bytes(), &self.token)
    }

    async fn session(
        &self,
        id: &str,
    ) -> Option<SharedHandler> {
        let sessions = self.sessions.lock().await;
        sessions.get(id).cloned()
    }

    async fn create_session(&self) -> (String, SharedHandler) {
        let id = uuid::Uuid::new_v4().to_string();
        let handler: SharedHandler = self.service.new_session();
        self.sessions
            .lock()
            .await
            .insert(id.clone(), handler.clone());
        (id, handler)
    }

    async fn default_session(&self) -> SharedHandler {
        let mut sessions = self.sessions.lock().await;
        sessions
            .entry(String::new())
            .or_insert_with(|| self.service.new_session())
            .clone()
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut difference = 0u8;
    for (left, right) in a.iter().zip(b) {
        difference |= left ^ right;
    }
    difference == 0
}

#[derive(Debug)]
struct HttpRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

#[derive(Debug)]
struct HttpResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpResponse {
    fn json(status: u16, value: &Value) -> Self {
        Self {
            status,
            headers: vec![("Content-Type".into(), "application/json".into())],
            body: serde_json::to_vec(value).unwrap_or_else(|_| b"{}".to_vec()),
        }
    }

    fn empty(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    fn with_header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_owned(), value.into()));
        self
    }
}

async fn handle_connection(server: Arc<Server>, mut stream: TcpStream) -> io::Result<()> {
    let response = match tokio::time::timeout(
        IO_TIMEOUT,
        read_request(&mut stream, server.max_body_bytes),
    )
    .await
    {
        Ok(Ok(Some(request))) => dispatch(&server, request).await,
        Ok(Ok(None)) => return Ok(()),
        Ok(Err(response)) => response,
        Err(_) => HttpResponse::json(408, &json!({"error": "request timeout"})),
    };
    let _ = tokio::time::timeout(IO_TIMEOUT, write_response(&mut stream, response)).await;
    Ok(())
}

async fn read_request(
    stream: &mut TcpStream,
    max_body_bytes: usize,
) -> Result<Option<HttpRequest>, HttpResponse> {
    let mut buffer = Vec::with_capacity(4096);
    let header_end = loop {
        if let Some(index) = find_header_end(&buffer) {
            break index;
        }
        if buffer.len() > MAX_HEADER_BYTES {
            return Err(HttpResponse::json(
                431,
                &json!({"error": "request headers too large"}),
            ));
        }
        let mut chunk = [0u8; 4096];
        let read = stream.read(&mut chunk).await.map_err(|error| {
            HttpResponse::json(400, &json!({"error": format!("read failed: {error}")}))
        })?;
        if read == 0 {
            if buffer.is_empty() {
                return Ok(None);
            }
            return Err(HttpResponse::json(
                400,
                &json!({"error": "incomplete request headers"}),
            ));
        }
        buffer.extend_from_slice(&chunk[..read]);
    };
    let header_bytes = buffer[..header_end].to_vec();
    let mut rest = buffer[header_end + 4..].to_vec();
    let header_text = std::str::from_utf8(&header_bytes)
        .map_err(|_| HttpResponse::json(400, &json!({"error": "headers must be UTF-8"})))?;
    let mut lines = header_text.split("\r\n");
    let request_line = lines
        .next()
        .ok_or_else(|| HttpResponse::json(400, &json!({"error": "missing request line"})))?;
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| HttpResponse::json(400, &json!({"error": "missing method"})))?
        .to_ascii_uppercase();
    let target = parts
        .next()
        .ok_or_else(|| HttpResponse::json(400, &json!({"error": "missing target"})))?;
    let version = parts
        .next()
        .ok_or_else(|| HttpResponse::json(400, &json!({"error": "missing version"})))?;
    if parts.next().is_some() || !version.starts_with("HTTP/1.") {
        return Err(HttpResponse::json(
            400,
            &json!({"error": "invalid request line"}),
        ));
    }
    let path = target.split(['?', '#']).next().unwrap_or(target).to_owned();
    let mut headers = HashMap::<String, String>::new();
    for line in lines {
        if line.is_empty() {
            continue;
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(HttpResponse::json(
                400,
                &json!({"error": "malformed header"}),
            ));
        };
        let name = name.trim().to_ascii_lowercase();
        let value = value.trim().to_owned();
        headers
            .entry(name)
            .and_modify(|existing| {
                existing.push_str(", ");
                existing.push_str(&value);
            })
            .or_insert(value);
    }

    let body = if headers
        .get("transfer-encoding")
        .is_some_and(|value| value.to_ascii_lowercase().contains("chunked"))
    {
        read_chunked(stream, rest, max_body_bytes).await?
    } else {
        let length = headers
            .get("content-length")
            .map(|value| {
                value.trim().parse::<usize>().map_err(|_| {
                    HttpResponse::json(400, &json!({"error": "invalid content-length"}))
                })
            })
            .transpose()?
            .unwrap_or(0);
        if length > max_body_bytes {
            return Err(HttpResponse::json(
                413,
                &json!({"error": "request body too large"}),
            ));
        }
        while rest.len() < length {
            let mut chunk = vec![0u8; (length - rest.len()).min(64 * 1024)];
            let read = stream.read(&mut chunk).await.map_err(|error| {
                HttpResponse::json(400, &json!({"error": format!("read failed: {error}")}))
            })?;
            if read == 0 {
                return Err(HttpResponse::json(
                    400,
                    &json!({"error": "incomplete request body"}),
                ));
            }
            rest.extend_from_slice(&chunk[..read]);
        }
        rest.truncate(length);
        rest
    };

    Ok(Some(HttpRequest {
        method,
        path,
        headers,
        body,
    }))
}

fn find_header_end(buffer: &[u8]) -> Option<usize> {
    buffer.windows(4).position(|window| window == b"\r\n\r\n")
}

async fn read_chunked(
    stream: &mut TcpStream,
    mut buffer: Vec<u8>,
    max_body_bytes: usize,
) -> Result<Vec<u8>, HttpResponse> {
    let mut body = Vec::new();
    loop {
        let line_end = loop {
            if let Some(index) = buffer.windows(2).position(|window| window == b"\r\n") {
                break index;
            }
            if buffer.len() > MAX_HEADER_BYTES {
                return Err(HttpResponse::json(
                    400,
                    &json!({"error": "chunk header too large"}),
                ));
            }
            read_more(stream, &mut buffer).await?;
        };
        if line_end > MAX_HEADER_BYTES {
            return Err(HttpResponse::json(
                400,
                &json!({"error": "chunk header too large"}),
            ));
        }
        let line = std::str::from_utf8(&buffer[..line_end])
            .map_err(|_| HttpResponse::json(400, &json!({"error": "invalid chunk size"})))?;
        let size_text = line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_text, 16)
            .map_err(|_| HttpResponse::json(400, &json!({"error": "invalid chunk size"})))?;
        buffer.drain(..line_end + 2);
        if size == 0 {
            // Consume optional trailer headers up to the blank line.
            loop {
                if buffer.len() > MAX_HEADER_BYTES {
                    return Err(HttpResponse::json(
                        400,
                        &json!({"error": "chunk trailer too large"}),
                    ));
                }
                if buffer.starts_with(b"\r\n") {
                    buffer.drain(..2);
                    break;
                }
                if buffer.windows(2).any(|window| window == b"\r\n") {
                    let index = buffer
                        .windows(2)
                        .position(|window| window == b"\r\n")
                        .unwrap();
                    buffer.drain(..index + 2);
                    if buffer.starts_with(b"\r\n") {
                        buffer.drain(..2);
                        break;
                    }
                } else {
                    read_more(stream, &mut buffer).await?;
                }
            }
            return Ok(body);
        }
        if size > max_body_bytes - body.len() {
            return Err(HttpResponse::json(
                413,
                &json!({"error": "request body too large"}),
            ));
        }
        while buffer.len() < size + 2 {
            read_more(stream, &mut buffer).await?;
        }
        body.extend_from_slice(&buffer[..size]);
        if &buffer[size..size + 2] != b"\r\n" {
            return Err(HttpResponse::json(
                400,
                &json!({"error": "invalid chunk terminator"}),
            ));
        }
        buffer.drain(..size + 2);
    }
}

async fn read_more(stream: &mut TcpStream, buffer: &mut Vec<u8>) -> Result<(), HttpResponse> {
    let mut chunk = [0u8; 8192];
    let read = stream.read(&mut chunk).await.map_err(|error| {
        HttpResponse::json(400, &json!({"error": format!("read failed: {error}")}))
    })?;
    if read == 0 {
        return Err(HttpResponse::json(
            400,
            &json!({"error": "incomplete chunked body"}),
        ));
    }
    buffer.extend_from_slice(&chunk[..read]);
    Ok(())
}

async fn write_response(stream: &mut TcpStream, response: HttpResponse) -> io::Result<()> {
    let reason = match response.status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        413 => "Payload Too Large",
        415 => "Unsupported Media Type",
        431 => "Request Header Fields Too Large",
        _ => "Error",
    };
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        response.status,
        reason,
        response.body.len()
    );
    for (name, value) in response.headers {
        head.push_str(&name);
        head.push_str(": ");
        head.push_str(&value);
        head.push_str("\r\n");
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(&response.body).await?;
    stream.flush().await
}

async fn dispatch(server: &Server, request: HttpRequest) -> HttpResponse {
    if request.path != "/mcp" {
        return HttpResponse::json(404, &json!({"error": "not found"}));
    }
    if !server.valid_host(&request) {
        return HttpResponse::json(403, &json!({"error": "invalid host"}));
    }
    if let Some(origin) = request.headers.get("origin")
        && !server.valid_origin(origin)
    {
        return HttpResponse::json(403, &json!({"error": "invalid origin"}));
    }
    if !server.authorized(request.headers.get("authorization")) {
        return HttpResponse::json(401, &json!({"error": "unauthorized"}));
    }
    match request.method.as_str() {
        "POST" => post_jsonrpc(server, request).await,
        "DELETE" => {
            if let Some(session_id) = request.headers.get("mcp-session-id") {
                server.sessions.lock().await.remove(session_id.trim());
            }
            HttpResponse::empty(204)
        }
        "GET" => HttpResponse::json(
            405,
            &json!({"error": "SSE stream not supported; use POST /mcp"}),
        )
        .with_header("Allow", "POST, DELETE"),
        _ => HttpResponse::json(405, &json!({"error": "method not allowed"}))
            .with_header("Allow", "POST, DELETE"),
    }
}

async fn post_jsonrpc(server: &Server, request: HttpRequest) -> HttpResponse {
    if let Some(content_type) = request.headers.get("content-type") {
        let media_type = content_type
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if !matches!(
            media_type.as_str(),
            "application/json" | "application/json-rpc" | "application/jsonrequest"
        ) {
            return HttpResponse::json(
                415,
                &json!({"error": "Content-Type must be application/json"}),
            );
        }
    }
    let value: Value = match serde_json::from_slice(&request.body) {
        Ok(value) => value,
        Err(_) => {
            return HttpResponse::json(
                400,
                &json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}),
            );
        }
    };
    let batch = value.is_array();
    let items: Vec<Value> = match value {
        Value::Array(items) => items,
        other => vec![other],
    };
    if items.is_empty() {
        return HttpResponse::json(
            400,
            &json!({"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Invalid Request"}}),
        );
    }

    let requested_session = request
        .headers
        .get("mcp-session-id")
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty());
    let mut responses = Vec::new();
    let mut assigned_session: Option<String> = None;

    for item in items {
        let method = item.get("method").and_then(Value::as_str);
        let has_id = item.get("id").is_some();
        if method == Some("initialize") && has_id {
            let (session_id, handler) = server.create_session().await;
            if let Some(response) = handler.handle(item).await {
                responses.push(response);
            }
            assigned_session = Some(session_id);
            continue;
        }
        let session_id = match &requested_session {
            Some(id) => id.clone(),
            None => String::new(),
        };
        let handler = if session_id.is_empty() {
            server.default_session().await
        } else {
            match server.session(&session_id).await {
                Some(handler) => handler,
                None => {
                    return HttpResponse::json(
                        404,
                        &json!({"error": "unknown MCP session; send initialize again"}),
                    );
                }
            }
        };
        if server.service.is_stop(&item) {
            // A stop must not queue behind a slow observe/act on the same session.
            if let Some(response) = server.service.handle_stop(item).await {
                responses.push(response);
            }
            continue;
        }
        if !has_id {
            // Notifications carry no response and never execute a mutation.
            continue;
        }
        if let Some(response) = handler.handle(item).await {
            responses.push(response);
        }
    }

    let mut response = if responses.is_empty() {
        HttpResponse::empty(202)
    } else if batch {
        HttpResponse::json(200, &Value::Array(responses))
    } else {
        HttpResponse::json(200, &responses.remove(0))
    };
    if let Some(session_id) = assigned_session {
        response = response.with_header("Mcp-Session-Id", session_id);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bind_only_accepts_loopback() {
        assert_eq!(
            parse_bind("localhost").unwrap(),
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        );
        assert_eq!(
            parse_bind("127.0.0.1").unwrap(),
            IpAddr::V4(Ipv4Addr::LOCALHOST)
        );
        assert!(parse_bind("::1").unwrap().is_loopback());
        assert!(parse_bind("[::1]").unwrap().is_loopback());
        assert!(parse_bind("0.0.0.0").is_err());
        assert!(parse_bind("192.168.1.10").is_err());
        assert!(parse_bind("example.com").is_err());
    }

    #[test]
    fn token_validation_and_creation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("token");
        let token = load_or_create_token(&path).unwrap();
        assert_eq!(token.len(), 64);
        assert_eq!(load_or_create_token(&path).unwrap(), token);
        fs::write(&path, "short").unwrap();
        assert!(load_or_create_token(&path).is_err());
    }

    #[test]
    fn constant_time_compare_requires_exact_bytes() {
        assert!(constant_time_eq(b"abc", b"abc"));
        assert!(!constant_time_eq(b"abc", b"abd"));
        assert!(!constant_time_eq(b"abc", b"abcd"));
    }
}
