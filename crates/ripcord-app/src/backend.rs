//! Non-UI services for ripcord-app: CLI bridge, IPC workers, backups and atomic writes.
use std::{
    env, fs, io,
    ffi::OsStr,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::mpsc::Sender,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use ripcord::{
    config::{AppConfig, EnvFileStore, default_config_dir},
    connect::HostKind,
    daemon::{DaemonIpc, DaemonStatus, IpcRequest, IpcResponse, LocalIpcClient},
    models::ModelInfo,
};
use serde_json::Value;

pub const DEFAULT_BRIDGE_PORT: u16 = 47825;
pub const HOSTS: [HostKind; 4] = [
    HostKind::Codex,
    HostKind::ClaudeCode,
    HostKind::OpenCode,
    HostKind::Cursor,
];

pub enum BgMessage {
    Status(Result<Option<DaemonStatus>, String>),
    Action {
        label: String,
        result: Result<String, String>,
    },
    DaemonStart(Result<String, String>),
    ProviderTest {
        name: String,
        result: Result<Value, String>,
    },
    Discover {
        provider: String,
        result: Result<Vec<ModelInfo>, String>,
    },
    Doctor(Result<Value, String>),
    Connect {
        host: HostKind,
        verb: String,
        result: Result<String, String>,
    },
    Migrate(Result<String, String>),
}

pub fn config_root() -> PathBuf {
    default_config_dir().unwrap_or_else(|| PathBuf::from(".ripcord"))
}

pub fn default_config_path() -> PathBuf {
    config_root().join("ripcord.toml")
}

pub fn env_file_path() -> PathBuf {
    config_root().join("env")
}

pub fn telemetry_dir() -> PathBuf {
    config_root().join("telemetry")
}

pub fn quiet_command(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Locate the sibling `ripcord` executable used for CLI-only operations.
pub fn ripcord_binary() -> Option<PathBuf> {
    if let Some(raw) = env::var_os("RIPCORD_BIN") {
        let path = PathBuf::from(raw);
        if path.is_file() {
            return Some(path);
        }
    }
    let name = if cfg!(windows) { "ripcord.exe" } else { "ripcord" };
    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join(name);
        if sibling.is_file() {
            return Some(sibling);
        }
    }
    let path_var = env::var_os("PATH")?;
    env::split_paths(&path_var)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

pub fn missing_binary_message() -> String {
    "Binário `ripcord` não encontrado ao lado do ripcord-app. Compile com `cargo build -p ripcord -p ripcord-app` ou defina RIPCORD_BIN.".into()
}

pub struct CliResult {
    pub ok: bool,
    pub stdout: String,
    pub stderr: String,
}

impl CliResult {
    pub fn error_text(&self) -> String {
        if !self.stderr.is_empty() {
            self.stderr.clone()
        } else if !self.stdout.is_empty() {
            self.stdout.clone()
        } else {
            "O comando ripcord falhou sem detalhes".into()
        }
    }
}

pub fn run_cli(args: &[String]) -> Result<CliResult, String> {
    let binary = ripcord_binary().ok_or_else(missing_binary_message)?;
    let output = quiet_command(&binary)
        .args(args)
        .output()
        .map_err(|error| format!("Falha ao executar ripcord: {error}"))?;
    Ok(CliResult {
        ok: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
    })
}

fn global_args(config: Option<&Path>, json: bool) -> Vec<String> {
    let mut args = Vec::new();
    if json {
        args.push("--json".to_owned());
    }
    if let Some(config) = config {
        args.push("--config".to_owned());
        args.push(config.display().to_string());
    }
    args
}

pub fn default_toml_template() -> String {
    "# Ripcord configuration\nversion = 1\n\n[routing]\nspeech = \"disabled\"\nbrain = \"disabled\"\ndecide = \"local\"\nmotor = \"direct\"\nverify = \"os\"\n".into()
}

pub fn load_config(path: &Path) -> (AppConfig, Option<String>, bool) {
    if !path.exists() {
        return (AppConfig::default(), None, false);
    }
    match AppConfig::from_file(path) {
        Ok(config) => (config, None, true),
        Err(error) => (AppConfig::default(), Some(error.to_string()), true),
    }
}

pub fn read_config_text(path: &Path) -> Result<String, String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(default_toml_template()),
        Err(error) => Err(format!("Não foi possível ler {}: {error}", path.display())),
    }
}

pub fn backup_file(path: &Path) -> Result<Option<PathBuf>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    let mut backup = path.as_os_str().to_owned();
    backup.push(format!(".bak-{stamp}"));
    let mut backup = PathBuf::from(backup);
    let mut suffix = 1u32;
    while backup.exists() {
        let mut candidate = path.as_os_str().to_owned();
        candidate.push(format!(".bak-{stamp}-{suffix}"));
        backup = PathBuf::from(candidate);
        suffix += 1;
    }
    fs::copy(path, &backup)
        .map_err(|error| format!("Falha ao criar backup de {}: {error}", path.display()))?;
    Ok(Some(backup))
}

fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Falha ao criar {}: {error}", parent.display()))?;
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let mut temp = path.as_os_str().to_owned();
    temp.push(format!(".tmp-{}-{stamp}", std::process::id()));
    let temp = PathBuf::from(temp);
    let result = (|| -> io::Result<()> {
        use io::Write;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(|error| format!("Falha ao salvar {}: {error}", path.display()))
}

/// Validate raw TOML, create a backup of the previous file and replace it atomically.
pub fn save_toml_text(
    path: &Path,
    text: &str,
    make_backup: bool,
) -> Result<(AppConfig, Option<PathBuf>), String> {
    let parsed = AppConfig::from_toml_str(text).map_err(|error| error.to_string())?;
    let backup = if make_backup { backup_file(path)? } else { None };
    atomic_write(path, text.as_bytes())?;
    Ok((parsed, backup))
}

pub fn read_daemon_logs() -> Result<Vec<String>, String> {
    let path = config_root().join("run").join("daemon.log");
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("Não foi possível ler {}: {error}", path.display())),
    };
    let lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let start = lines.len().saturating_sub(200);
    Ok(lines[start..].to_vec())
}

pub fn is_offline_error(error: &io::Error) -> bool {
    if matches!(
        error.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused | io::ErrorKind::BrokenPipe
    ) {
        return true;
    }
    #[cfg(windows)]
    if let Some(code) = error.raw_os_error() {
        // ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_PIPE_BUSY, ERROR_NO_DATA
        if matches!(code, 2 | 3 | 109 | 231 | 232 | 233) {
            return true;
        }
    }
    false
}

pub fn spawn_status_poll(tx: Sender<BgMessage>) {
    thread::spawn(move || {
        let result = (|| -> Result<Option<DaemonStatus>, String> {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())?;
            let client = LocalIpcClient::connect_default().with_timeout(Duration::from_secs(2));
            match runtime.block_on(client.request(IpcRequest::StatusCurrent)) {
                Ok(IpcResponse::Status(status)) => Ok(Some(status)),
                Ok(IpcResponse::Error { code, message }) => Err(format!("{message} ({code})")),
                Ok(_) => Err("Resposta inesperada do daemon".into()),
                Err(error) if is_offline_error(&error) => Ok(None),
                Err(error) => Err(error.to_string()),
            }
        })();
        let _ = tx.send(BgMessage::Status(result));
    });
}

pub fn spawn_ipc_action(tx: Sender<BgMessage>, label: impl Into<String>, request: IpcRequest) {
    let label = label.into();
    thread::spawn(move || {
        let result = (|| -> Result<String, String> {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())?;
            let client = LocalIpcClient::connect_default().with_timeout(Duration::from_secs(5));
            match runtime.block_on(client.request(request)) {
                Ok(IpcResponse::Accepted) => Ok("Comando aceito".into()),
                Ok(IpcResponse::CommandOutcome(outcome)) => Ok(format!("Resultado: {outcome:?}")),
                Ok(IpcResponse::Status(status)) => Ok(format!("Sessão: {:?}", status.session.state)),
                Ok(IpcResponse::Error { code, message }) => Err(format!("{message} ({code})")),
                Ok(other) => {
                    let text = serde_json::to_string(&other).unwrap_or_else(|_| format!("{other:?}"));
                    Ok(if text.chars().count() > 200 {
                        format!("{}…", text.chars().take(200).collect::<String>())
                    } else {
                        text
                    })
                }
                Err(error) if is_offline_error(&error) => {
                    Err("Daemon não está em execução".into())
                }
                Err(error) => Err(error.to_string()),
            }
        })();
        let _ = tx.send(BgMessage::Action { label, result });
    });
}

pub fn spawn_daemon_start(tx: Sender<BgMessage>, config_arg: Option<PathBuf>) {
    thread::spawn(move || {
        let result = (|| -> Result<String, String> {
            let mut args = global_args(config_arg.as_deref(), true);
            args.push("daemon".into());
            args.push("start".into());
            let output = run_cli(&args)?;
            if !output.ok {
                return Err(output.error_text());
            }
            let value: Value =
                serde_json::from_str(&output.stdout).unwrap_or(Value::String(output.stdout));
            let pid = value
                .get("pid")
                .and_then(Value::as_u64)
                .map(|pid| format!(" (PID {pid})"))
                .unwrap_or_default();
            Ok(format!("Daemon iniciado{pid}"))
        })();
        let _ = tx.send(BgMessage::DaemonStart(result));
    });
}

pub fn spawn_provider_test(tx: Sender<BgMessage>, config_path: PathBuf, name: String) {
    thread::spawn(move || {
        let result = (|| -> Result<Value, String> {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())?;
            runtime
                .block_on(ripcord::cli::dispatch_provider(
                    &config_path,
                    ripcord::cli::ProviderCommand::Test {
                        name: name.clone(),
                        role: None,
                    },
                ))
                .map_err(|error| error.to_string())
        })();
        let _ = tx.send(BgMessage::ProviderTest { name, result });
    });
}

pub fn spawn_discover(
    tx: Sender<BgMessage>,
    provider_name: String,
    provider: ripcord::config::ProviderConfig,
    env_path: PathBuf,
) {
    thread::spawn(move || {
        let result = (|| -> Result<Vec<ModelInfo>, String> {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())?;
            let store = EnvFileStore::new(env_path);
            runtime
                .block_on(ripcord::models::discover_models(&provider, &store))
                .map_err(|error| error.to_string())
        })();
        let _ = tx.send(BgMessage::Discover {
            provider: provider_name,
            result,
        });
    });
}

pub fn spawn_doctor(tx: Sender<BgMessage>, config_arg: Option<PathBuf>) {
    thread::spawn(move || {
        let result = (|| -> Result<Value, String> {
            let mut args = global_args(config_arg.as_deref(), true);
            args.push("doctor".into());
            let output = run_cli(&args)?;
            if !output.ok {
                return Err(output.error_text());
            }
            serde_json::from_str(&output.stdout)
                .map_err(|_| "O doctor não retornou JSON válido".to_owned())
        })();
        let _ = tx.send(BgMessage::Doctor(result));
    });
}

pub fn spawn_migrate(tx: Sender<BgMessage>, config_path: PathBuf, apply: bool) {
    thread::spawn(move || {
        let result = (|| -> Result<String, String> {
            let mut args = global_args(Some(&config_path), true);
            args.push("config".into());
            args.push("migrate".into());
            args.push(if apply { "--apply" } else { "--preview" }.into());
            let output = run_cli(&args)?;
            if !output.ok {
                return Err(output.error_text());
            }
            let value: Value =
                serde_json::from_str(&output.stdout).unwrap_or(Value::String(output.stdout));
            Ok(serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string()))
        })();
        let _ = tx.send(BgMessage::Migrate(result));
    });
}

pub fn host_cli_name(host: HostKind) -> &'static str {
    match host {
        HostKind::Codex => "codex",
        HostKind::ClaudeCode => "claude-code",
        HostKind::OpenCode => "opencode",
        HostKind::Cursor => "cursor",
    }
}

pub fn host_label(host: HostKind) -> &'static str {
    match host {
        HostKind::Codex => "Codex / ChatGPT Desktop",
        HostKind::ClaudeCode => "Claude Code",
        HostKind::OpenCode => "OpenCode",
        HostKind::Cursor => "Cursor",
    }
}

pub fn spawn_connect(
    tx: Sender<BgMessage>,
    host: HostKind,
    verb: &'static str,
    headless: bool,
    observe_only: bool,
) {
    thread::spawn(move || {
        let result = (|| -> Result<String, String> {
            let path = ripcord::connect::config_path(host, None).map_err(|e| e.to_string())?;
            let backup = if verb == "dry-run" {
                None
            } else {
                backup_file(&path)?
            };
            let mut args = vec!["--json".to_owned()];
            match verb {
                "connect" => {
                    args.extend(["connect".to_owned(), host_cli_name(host).to_owned()]);
                    if observe_only {
                        args.push("--observe-only".into());
                    }
                    if headless {
                        args.push("--headless".into());
                    }
                }
                "disconnect" => {
                    args.extend(["disconnect".to_owned(), host_cli_name(host).to_owned()]);
                }
                "dry-run" => {
                    args.extend([
                        "connect".to_owned(),
                        host_cli_name(host).to_owned(),
                        "--dry-run".to_owned(),
                    ]);
                }
                _ => return Err("Ação desconhecida".into()),
            }
            let output = run_cli(&args)?;
            if !output.ok {
                return Err(output.error_text());
            }
            let value: Value =
                serde_json::from_str(&output.stdout).unwrap_or(Value::String(output.stdout));
            let summary = match value.as_str() {
                Some("added") => "Entrada adicionada".to_owned(),
                Some("updated") => "Entrada atualizada (modo alterado)".to_owned(),
                Some("already_connected") => "Já estava conectado".to_owned(),
                Some("removed") => "Entrada removida".to_owned(),
                Some("already_disconnected") => "Nada para remover".to_owned(),
                _ => value.to_string(),
            };
            Ok(match backup {
                Some(backup) => format!("{summary}. Backup: {}", backup.display()),
                None => summary,
            })
        })();
        let _ = tx.send(BgMessage::Connect {
            host,
            verb: verb.to_owned(),
            result,
        });
    });
}

#[derive(Clone, Debug)]
pub struct HostRegistration {
    pub host: HostKind,
    pub path: PathBuf,
    pub exists: bool,
    pub registered: bool,
    pub managed: bool,
    pub command: Option<String>,
    pub args: Vec<String>,
    pub error: Option<String>,
}

fn same_executable(configured: &str, candidate: &Path) -> bool {
    let configured_path = Path::new(configured);
    match (
        configured_path.canonicalize(),
        candidate.canonicalize(),
    ) {
        (Ok(left), Ok(right)) => left == right,
        _ => {
            #[cfg(windows)]
            {
                configured.eq_ignore_ascii_case(&candidate.to_string_lossy())
            }
            #[cfg(not(windows))]
            {
                configured == candidate.to_string_lossy()
            }
        }
    }
}

pub fn host_registration(host: HostKind) -> HostRegistration {
    let mut state = HostRegistration {
        host,
        path: PathBuf::new(),
        exists: false,
        registered: false,
        managed: false,
        command: None,
        args: Vec::new(),
        error: None,
    };
    match ripcord::connect::config_path(host, None) {
        Ok(path) => state.path = path,
        Err(error) => {
            state.error = Some(error.to_string());
            return state;
        }
    }
    if !state.path.exists() {
        return state;
    }
    state.exists = true;
    let raw = match fs::read_to_string(&state.path) {
        Ok(raw) => raw,
        Err(error) => {
            state.error = Some(format!("Não foi possível ler o arquivo: {error}"));
            return state;
        }
    };
    let expected = ripcord_binary();
    let managed_standard = |command: &str, args: &[String]| {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let valid_args = args.first() == Some(&"mcp")
            && matches!(
                &args[1..],
                [] | ["--headless"] | ["--observe-only"] | ["--observe-only", "--headless"]
            );
        valid_args
            && expected
                .as_deref()
                .is_some_and(|binary| same_executable(command, binary))
    };
    match host {
        HostKind::Codex => match toml::from_str::<toml::Value>(&raw) {
            Ok(value) => {
                if let Some(entry) = value
                    .get("mcp_servers")
                    .and_then(|servers| servers.get("ripcord"))
                {
                    state.registered = true;
                    state.command = entry
                        .get("command")
                        .and_then(toml::Value::as_str)
                        .map(str::to_owned);
                    state.args = entry
                        .get("args")
                        .and_then(toml::Value::as_array)
                        .map(|args| {
                            args.iter()
                                .filter_map(toml::Value::as_str)
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default();
                    state.managed = state
                        .command
                        .as_deref()
                        .is_some_and(|command| managed_standard(command, &state.args));
                }
            }
            Err(error) => state.error = Some(format!("TOML inválido: {error}")),
        },
        HostKind::OpenCode => match serde_json::from_str::<Value>(&raw) {
            Ok(value) => {
                if let Some(entry) = value
                    .get("mcp")
                    .and_then(|mcp| mcp.get("servers"))
                    .and_then(|servers| servers.get("ripcord"))
                {
                    state.registered = true;
                    if let Some(command) = entry.get("command").and_then(Value::as_array) {
                        let parts: Vec<&str> = command
                            .iter()
                            .filter_map(Value::as_str)
                            .collect();
                        if let Some((first, rest)) = parts.split_first() {
                            state.command = Some((*first).to_owned());
                            state.args = rest.iter().map(|part| (*part).to_owned()).collect();
                            state.managed = entry.get("type").and_then(Value::as_str)
                                == Some("local")
                                && managed_standard(first, &state.args);
                        }
                    }
                }
            }
            Err(error) => state.error = Some(format!("JSON inválido: {error}")),
        },
        HostKind::ClaudeCode | HostKind::Cursor => match serde_json::from_str::<Value>(&raw) {
            Ok(value) => {
                if let Some(entry) = value
                    .get("mcpServers")
                    .and_then(|servers| servers.get("ripcord"))
                {
                    state.registered = true;
                    state.command = entry
                        .get("command")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    state.args = entry
                        .get("args")
                        .and_then(Value::as_array)
                        .map(|args| {
                            args.iter()
                                .filter_map(Value::as_str)
                                .map(str::to_owned)
                                .collect()
                        })
                        .unwrap_or_default();
                    state.managed = state
                        .command
                        .as_deref()
                        .is_some_and(|command| managed_standard(command, &state.args));
                }
            }
            Err(error) => state.error = Some(format!("JSON inválido: {error}")),
        },
    }
    state
}

pub struct BridgeProcess {
    pub port: u16,
    child: Option<Child>,
    pub last_error: Option<String>,
}

impl BridgeProcess {
    pub fn new(port: u16) -> Self {
        Self {
            port,
            child: None,
            last_error: None,
        }
    }

    pub fn set_port(&mut self, port: u16) {
        if self.port != port {
            self.stop();
            self.port = port;
        }
    }

    pub fn is_running(&mut self) -> bool {
        let Some(child) = self.child.as_mut() else {
            return false;
        };
        match child.try_wait() {
            Ok(None) => true,
            Ok(Some(status)) => {
                self.last_error = Some(format!("A ponte mcp-http terminou ({status})"));
                self.child = None;
                false
            }
            Err(error) => {
                self.last_error = Some(format!("Falha ao verificar a ponte: {error}"));
                false
            }
        }
    }

    pub fn start(&mut self, config_arg: Option<&Path>) -> Result<(), String> {
        self.last_error = None;
        if self.is_running() {
            return Err("A ponte já está rodando nesta janela".into());
        }
        if port_open(self.port) {
            return Err(format!(
                "A porta {} já está em uso; pare o outro processo ou escolha outra porta",
                self.port
            ));
        }
        let binary = ripcord_binary().ok_or_else(missing_binary_message)?;
        let mut command = quiet_command(&binary);
        if let Some(config) = config_arg {
            command.arg("--config").arg(config);
        }
        command
            .arg("mcp-http")
            .arg("--port")
            .arg(self.port.to_string());
        let log_path = config_root().join("run").join("mcp-http.log");
        if let Some(parent) = log_path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let stderr = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .map(Stdio::from)
            .unwrap_or_else(|_| Stdio::null());
        command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(stderr);
        let child = command
            .spawn()
            .map_err(|error| format!("Falha ao iniciar mcp-http: {error}"))?;
        self.child = Some(child);
        Ok(())
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Drop for BridgeProcess {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn port_open(port: u16) -> bool {
    use std::net::{SocketAddr, TcpStream};
    let address = SocketAddr::from(([127, 0, 0, 1], port));
    TcpStream::connect_timeout(&address, Duration::from_millis(120)).is_ok()
}

pub fn format_timestamp_ms(timestamp_ms: u64) -> String {
    let total_seconds = timestamp_ms / 1000;
    let days = (total_seconds / 86_400) as i64;
    let seconds_of_day = total_seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{day:02}/{month:02}/{year:04} {:02}:{:02} UTC",
        seconds_of_day / 3600,
        (seconds_of_day % 3600) / 60
    )
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (year + i64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamp_formatting_uses_utc_civil_date() {
        assert_eq!(format_timestamp_ms(0), "01/01/1970 00:00 UTC");
        assert_eq!(format_timestamp_ms(1_700_000_000_000), "14/11/2023 22:13 UTC");
    }

    #[test]
    fn save_toml_validates_creates_backup_and_replaces_atomically() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ripcord.toml");
        let initial = "# keep\nversion = 1\n[routing]\nbrain = 'disabled'\n";
        fs::write(&path, initial).unwrap();
        let next = "# keep\nversion = 1\n[routing]\nbrain = 'disabled'\n[control]\npacing = 'fast'\n";
        let (config, backup) = save_toml_text(&path, next, true).unwrap();
        let backup = backup.expect("backup path");
        assert_eq!(fs::read_to_string(&path).unwrap(), next);
        assert_eq!(fs::read_to_string(&backup).unwrap(), initial);
        assert_eq!(
            config.control.pacing,
            ripcord::control::ActionPacing::Fast
        );

        let error = save_toml_text(&path, "invalid = [", true).unwrap_err();
        assert!(!error.is_empty());
        assert_eq!(fs::read_to_string(&path).unwrap(), next);
        assert_eq!(
            fs::read_dir(dir.path())
                .unwrap()
                .filter_map(Result::ok)
                .filter(|entry| entry.file_name().to_string_lossy().contains(".tmp-"))
                .count(),
            0
        );
    }

    #[test]
    fn load_config_reports_missing_invalid_and_valid_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ripcord.toml");
        let (config, error, exists) = load_config(&path);
        assert!(!exists);
        assert!(error.is_none());
        assert_eq!(config.routing.brain.provider(), "disabled");

        fs::write(&path, "version = 1\n[routing]\nbrain = 'disabled'\n").unwrap();
        let (config, error, exists) = load_config(&path);
        assert!(exists);
        assert!(error.is_none());
        assert_eq!(config.routing.brain.provider(), "disabled");

        fs::write(&path, "version = 1\n[routing]\nbrain = \n").unwrap();
        let (_, error, exists) = load_config(&path);
        assert!(exists);
        assert!(error.is_some());
    }
}
