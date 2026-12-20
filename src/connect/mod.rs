//! Host-specific Ripcord MCP registration.
use serde_json::{Value, json};
use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
};
use toml_edit::{DocumentMut, Item, Table};

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum HostKind {
    #[value(alias = "claude")]
    ClaudeCode,
    Codex,
    #[value(name = "opencode", alias = "open-code")]
    OpenCode,
    Cursor,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConnectOptions {
    pub headless: bool,
    pub dry_run: bool,
    /// Register with `mcp --observe-only` so the server never claims runtime.lock.
    pub observe_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectOutcome {
    Added,
    Updated,
    AlreadyConnected,
    Removed,
    AlreadyDisconnected,
}

/// Resolve the Codex configuration path, honoring `CODEX_HOME` like Codex itself.
pub fn codex_config_path(codex_home: Option<&Path>, home: &Path) -> PathBuf {
    codex_home
        .filter(|path| !path.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .unwrap_or_else(|| home.join(".codex"))
        .join("config.toml")
}

fn configured_codex_home() -> Option<PathBuf> {
    std::env::var_os("CODEX_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

impl HostKind {
    pub fn default_path(self) -> io::Result<PathBuf> {
        let home = std::env::home_dir()
            .ok_or_else(|| io::Error::other("home directory unavailable"))?;
        Ok(match self {
            Self::ClaudeCode => home.join(".claude.json"),
            Self::Codex => codex_config_path(configured_codex_home().as_deref(), &home),
            Self::OpenCode => home.join(".config/opencode/opencode.json"),
            Self::Cursor => home.join(".cursor/mcp.json"),
        })
    }
}

/// Resolve the path that a connect/disconnect operation would touch.
pub fn config_path(host: HostKind, config_path_override: Option<&Path>) -> io::Result<PathBuf> {
    match config_path_override {
        Some(path) => Ok(path.to_owned()),
        None => host.default_path(),
    }
}

pub fn connect(
    host: HostKind,
    binary_path: &Path,
    config_path_override: Option<&Path>,
) -> io::Result<ConnectOutcome> {
    connect_with_options(
        host,
        binary_path,
        config_path_override,
        ConnectOptions::default(),
    )
}

pub fn connect_with_options(
    host: HostKind,
    binary_path: &Path,
    config_path_override: Option<&Path>,
    options: ConnectOptions,
) -> io::Result<ConnectOutcome> {
    update(
        host,
        Some(binary_path.to_str().ok_or(io::ErrorKind::InvalidInput)?),
        config_path_override,
        options,
    )
}

pub fn disconnect(
    host: HostKind,
    config_path_override: Option<&Path>,
) -> io::Result<ConnectOutcome> {
    update(
        host,
        None,
        config_path_override,
        ConnectOptions::default(),
    )
}

const MCP_ARGS: [&str; 1] = ["mcp"];
const MCP_HEADLESS_ARGS: [&str; 2] = ["mcp", "--headless"];
const MCP_OBSERVE_ARGS: [&str; 2] = ["mcp", "--observe-only"];
const MCP_OBSERVE_HEADLESS_ARGS: [&str; 3] = ["mcp", "--observe-only", "--headless"];

fn mcp_args(headless: bool, observe_only: bool) -> &'static [&'static str] {
    match (headless, observe_only) {
        (false, false) => &MCP_ARGS,
        (true, false) => &MCP_HEADLESS_ARGS,
        (false, true) => &MCP_OBSERVE_ARGS,
        (true, true) => &MCP_OBSERVE_HEADLESS_ARGS,
    }
}

fn is_mcp_args(args: &[&str]) -> bool {
    args.first() == Some(&"mcp")
        && matches!(
            &args[1..],
            [] | ["--headless"] | ["--observe-only"] | ["--observe-only", "--headless"]
        )
}

fn is_mcp_arg_list(args: &[Value]) -> bool {
    let parsed: Option<Vec<&str>> = args.iter().map(Value::as_str).collect();
    parsed.is_some_and(|args| is_mcp_args(&args))
}

fn update(
    host: HostKind,
    binary: Option<&str>,
    path: Option<&Path>,
    options: ConnectOptions,
) -> io::Result<ConnectOutcome> {
    let path = config_path(host, path)?;
    let original = match fs::read_to_string(&path) {
        Ok(s) => Some(s),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let next = match host {
        HostKind::Codex => edit_toml(
            original.as_deref().unwrap_or(""),
            binary,
            options.headless,
            options.observe_only,
        )?,
        HostKind::OpenCode => edit_opencode_json(
            original.as_deref().unwrap_or("{}"),
            binary,
            options.headless,
            options.observe_only,
        )?,
        HostKind::ClaudeCode | HostKind::Cursor => edit_json(
            original.as_deref().unwrap_or("{}"),
            "mcpServers",
            binary,
            options.headless,
            options.observe_only,
        )?,
    };
    let Some((next, updated)) = next else {
        return Ok(if binary.is_some() {
            ConnectOutcome::AlreadyConnected
        } else {
            ConnectOutcome::AlreadyDisconnected
        });
    };
    let outcome = if binary.is_some() {
        if updated {
            ConnectOutcome::Updated
        } else {
            ConnectOutcome::Added
        }
    } else {
        ConnectOutcome::Removed
    };
    if options.dry_run {
        return Ok(outcome);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(uuid::Uuid::new_v4().to_string());
    let mut opts = fs::OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.write(true).create_new(true).open(&tmp)?;
    let result = (|| {
        if original.is_some() {
            f.set_permissions(fs::metadata(&path)?.permissions())?;
        }
        f.write_all(next.as_bytes())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, &path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result?;
    Ok(outcome)
}

fn our_executable(command: &str) -> bool {
    // Only the absolute command emitted by this installation is ours. A
    // wrapper can share both its basename and its arguments with Ripcord.
    let path = Path::new(command);
    path.is_absolute() && std::env::current_exe().is_ok_and(|exe| exe == path)
}

fn is_managed_standard(entry: &Value) -> bool {
    entry.as_object().is_some_and(|obj| {
        obj.len() == 2
            && obj
                .get("command")
                .and_then(Value::as_str)
                .is_some_and(our_executable)
            && obj
                .get("args")
                .and_then(Value::as_array)
                .is_some_and(|args| is_mcp_arg_list(args))
    })
}

fn is_managed_opencode(entry: &Value) -> bool {
    entry.as_object().is_some_and(|obj| {
        obj.len() == 2
            && obj.get("type") == Some(&json!("local"))
            && obj
                .get("command")
                .and_then(Value::as_array)
                .is_some_and(|arr| {
                    matches!(arr.len(), 2..=4)
                        && arr[0].as_str().is_some_and(our_executable)
                        && arr
                            .iter()
                            .skip(1)
                            .map(Value::as_str)
                            .collect::<Option<Vec<_>>>()
                            .is_some_and(|args| is_mcp_args(&args))
                })
    })
}

fn is_managed_toml(item: &Item) -> bool {
    item.as_table_like().is_some_and(|t| {
        t.len() == 2
            && t.get("command")
                .and_then(Item::as_str)
                .is_some_and(our_executable)
            && t.get("args")
                .and_then(Item::as_value)
                .and_then(toml_edit::Value::as_array)
                .is_some_and(|arr| {
                    let args: Vec<&str> = arr.iter().filter_map(|v| v.as_str()).collect();
                    is_mcp_args(&args)
                })
    })
}

fn edit_json(
    raw: &str,
    key: &str,
    binary: Option<&str>,
    headless: bool,
    observe_only: bool,
) -> io::Result<Option<(String, bool)>> {
    let mut root: Value = serde_json::from_str(raw)?;
    let map = root.as_object_mut().ok_or(io::ErrorKind::InvalidData)?;
    if let Some(command) = binary {
        let servers = map
            .entry(key)
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or(io::ErrorKind::InvalidData)?;
        let desired = mcp_args(headless, observe_only);
        if let Some(existing) = servers.get("ripcord") {
            if !is_managed_standard(existing) {
                return Ok(None);
            }
            let current = existing["args"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>();
            if current.as_slice() == desired {
                return Ok(None);
            }
            if let Some(entry) = servers.get_mut("ripcord").and_then(Value::as_object_mut) {
                entry.insert("args".into(), json!(desired));
            }
            return Ok(Some((serde_json::to_string_pretty(&root)? + "\n", true)));
        }
        servers.insert(
            "ripcord".into(),
            json!({"command":command,"args":desired}),
        );
    } else {
        let Some(servers) = map.get_mut(key).and_then(Value::as_object_mut) else {
            return Ok(None);
        };
        if !servers.get("ripcord").is_some_and(is_managed_standard) {
            return Ok(None);
        }
        servers.remove("ripcord");
        if servers.is_empty() {
            map.remove(key);
        }
    }
    Ok(Some((serde_json::to_string_pretty(&root)? + "\n", false)))
}

fn edit_opencode_json(
    raw: &str,
    binary: Option<&str>,
    headless: bool,
    observe_only: bool,
) -> io::Result<Option<(String, bool)>> {
    let mut root: Value = serde_json::from_str(raw)?;
    let map = root.as_object_mut().ok_or(io::ErrorKind::InvalidData)?;
    if let Some(command) = binary {
        let mcp = map
            .entry("mcp")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or(io::ErrorKind::InvalidData)?;
        let servers = mcp
            .entry("servers")
            .or_insert_with(|| json!({}))
            .as_object_mut()
            .ok_or(io::ErrorKind::InvalidData)?;
        let desired = mcp_args(headless, observe_only);
        if let Some(existing) = servers.get("ripcord") {
            if !is_managed_opencode(existing) {
                return Ok(None);
            }
            let current = existing["command"]
                .as_array()
                .unwrap()
                .iter()
                .skip(1)
                .filter_map(Value::as_str)
                .collect::<Vec<_>>();
            if current.as_slice() == desired {
                return Ok(None);
            }
            if let Some(entry) = servers.get_mut("ripcord").and_then(Value::as_object_mut) {
                let mut argv = vec![json!(command)];
                argv.extend(desired.iter().map(|arg| json!(arg)));
                entry.insert("command".into(), Value::Array(argv));
            }
            return Ok(Some((serde_json::to_string_pretty(&root)? + "\n", true)));
        }
        let mut argv = vec![json!(command)];
        argv.extend(desired.iter().map(|arg| json!(arg)));
        servers.insert(
            "ripcord".into(),
            json!({"type":"local","command":argv}),
        );
    } else {
        let Some(mcp) = map.get_mut("mcp").and_then(Value::as_object_mut) else {
            return Ok(None);
        };
        let Some(servers) = mcp.get_mut("servers").and_then(Value::as_object_mut) else {
            return Ok(None);
        };
        if !servers.get("ripcord").is_some_and(is_managed_opencode) {
            return Ok(None);
        }
        servers.remove("ripcord");
        if servers.is_empty() {
            mcp.remove("servers");
        }
        if mcp.is_empty() {
            map.remove("mcp");
        }
    }
    Ok(Some((serde_json::to_string_pretty(&root)? + "\n", false)))
}

fn edit_toml(
    raw: &str,
    binary: Option<&str>,
    headless: bool,
    observe_only: bool,
) -> io::Result<Option<(String, bool)>> {
    let mut doc = raw
        .parse::<DocumentMut>()
        .map_err(|_| io::ErrorKind::InvalidData)?;
    if let Some(command) = binary {
        let servers = doc
            .entry("mcp_servers")
            .or_insert(Item::Table(Table::new()))
            .as_table_like_mut()
            .ok_or(io::ErrorKind::InvalidData)?;
        let desired = mcp_args(headless, observe_only);
        if let Some(existing) = servers.get("ripcord") {
            if !is_managed_toml(existing) {
                return Ok(None);
            }
            let current = existing
                .as_table_like()
                .and_then(|table| table.get("args"))
                .and_then(Item::as_value)
                .and_then(toml_edit::Value::as_array)
                .map(|array| {
                    array
                        .iter()
                        .filter_map(toml_edit::Value::as_str)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            if current.as_slice() == desired {
                return Ok(None);
            }
            if let Some(table) = servers.get_mut("ripcord").and_then(Item::as_table_like_mut) {
                table.insert(
                    "args",
                    toml_edit::value(desired.iter().copied().collect::<toml_edit::Array>()),
                );
            }
            return Ok(Some((doc.to_string(), true)));
        }
        let mut entry = Table::new();
        entry["command"] = toml_edit::value(command);
        entry["args"] = toml_edit::value(
            desired
                .iter()
                .copied()
                .collect::<toml_edit::Array>(),
        );
        servers.insert("ripcord", Item::Table(entry));
    } else {
        let Some(servers) = doc.get_mut("mcp_servers").and_then(Item::as_table_like_mut) else {
            return Ok(None);
        };
        if !servers.get("ripcord").is_some_and(is_managed_toml) {
            return Ok(None);
        }
        servers.remove("ripcord");
        if servers.is_empty() {
            doc.remove("mcp_servers");
        }
    }
    Ok(Some((doc.to_string(), false)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codex_path_honors_non_empty_codex_home() {
        let home = Path::new(r"C:\Users\tester");
        assert_eq!(
            codex_config_path(None, home),
            home.join(".codex").join("config.toml")
        );
        assert_eq!(
            codex_config_path(Some(Path::new("")), home),
            home.join(".codex").join("config.toml")
        );
        assert_eq!(
            codex_config_path(Some(Path::new(r"D:\profiles\codex")), home),
            Path::new(r"D:\profiles\codex").join("config.toml")
        );
    }

    #[test]
    fn managed_entries_accept_visible_headless_and_observe_forms() {
        let exe = std::env::current_exe().unwrap();
        let program = exe.to_str().unwrap();
        for args in [
            json!(["mcp"]),
            json!(["mcp", "--headless"]),
            json!(["mcp", "--observe-only"]),
            json!(["mcp", "--observe-only", "--headless"]),
        ] {
            assert!(is_managed_standard(
                &json!({"command": program, "args": args})
            ));
        }
        for args in [
            json!([program, "mcp"]),
            json!([program, "mcp", "--headless"]),
            json!([program, "mcp", "--observe-only"]),
            json!([program, "mcp", "--observe-only", "--headless"]),
        ] {
            assert!(is_managed_opencode(
                &json!({"type": "local", "command": args})
            ));
        }
    }

    #[test]
    fn headless_connect_round_trips_and_preserves_existing_tables() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(
            &path,
            "# keep\n[mcp_servers.other]\ncommand = 'keep'\n",
        )
        .unwrap();
        let exe = std::env::current_exe().unwrap();
        let options = ConnectOptions {
            headless: true,
            dry_run: false,
            observe_only: false,
        };
        assert_eq!(
            connect_with_options(HostKind::Codex, &exe, Some(&path), options).unwrap(),
            ConnectOutcome::Added
        );
        let raw = fs::read_to_string(&path).unwrap();
        let cfg = toml::from_str::<toml::Value>(&raw).unwrap();
        let args: Vec<&str> = cfg["mcp_servers"]["ripcord"]["args"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(toml::Value::as_str)
            .collect();
        assert_eq!(args, ["mcp", "--headless"]);
        assert_eq!(cfg["mcp_servers"]["other"]["command"].as_str(), Some("keep"));
        assert_eq!(
            connect_with_options(HostKind::Codex, &exe, Some(&path), options).unwrap(),
            ConnectOutcome::AlreadyConnected
        );
        assert_eq!(
            disconnect(HostKind::Codex, Some(&path)).unwrap(),
            ConnectOutcome::Removed
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "# keep\n[mcp_servers.other]\ncommand = 'keep'\n");
    }

    #[test]
    fn switching_mode_updates_managed_entries_and_keeps_custom_entries() {
        let dir = tempfile::tempdir().unwrap();
        let exe = std::env::current_exe().unwrap();
        let program = exe.to_str().unwrap();
        let options = |headless: bool, observe_only: bool, dry_run: bool| ConnectOptions {
            headless,
            dry_run,
            observe_only,
        };

        // Codex TOML
        let path = dir.path().join("codex.toml");
        fs::write(&path, "# keep\n[mcp_servers.other]\ncommand = 'keep'\n").unwrap();
        assert_eq!(
            connect_with_options(HostKind::Codex, &exe, Some(&path), options(false, false, false))
                .unwrap(),
            ConnectOutcome::Added
        );
        assert_eq!(
            connect_with_options(HostKind::Codex, &exe, Some(&path), options(false, true, false))
                .unwrap(),
            ConnectOutcome::Updated
        );
        let raw = fs::read_to_string(&path).unwrap();
        let cfg = toml::from_str::<toml::Value>(&raw).unwrap();
        let args: Vec<&str> = cfg["mcp_servers"]["ripcord"]["args"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(toml::Value::as_str)
            .collect();
        assert_eq!(args, ["mcp", "--observe-only"]);
        assert_eq!(cfg["mcp_servers"]["other"]["command"].as_str(), Some("keep"));
        assert_eq!(
            connect_with_options(HostKind::Codex, &exe, Some(&path), options(false, true, false))
                .unwrap(),
            ConnectOutcome::AlreadyConnected
        );
        assert_eq!(
            connect_with_options(HostKind::Codex, &exe, Some(&path), options(true, true, true))
                .unwrap(),
            ConnectOutcome::Updated
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), raw);
        // Custom entries are never rewritten.
        fs::write(
            &path,
            format!(
                "[mcp_servers.ripcord]\ncommand = '{program}'\nargs = [\"mcp\", \"--custom\"]\n"
            ),
        )
        .unwrap();
        let custom = fs::read_to_string(&path).unwrap();
        assert_eq!(
            connect_with_options(HostKind::Codex, &exe, Some(&path), options(false, true, false))
                .unwrap(),
            ConnectOutcome::AlreadyConnected
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), custom);

        // JSON standard hosts (Claude Code / Cursor)
        for host in [HostKind::ClaudeCode, HostKind::Cursor] {
            let path = dir.path().join(format!("{host:?}.json"));
            fs::write(
                &path,
                serde_json::json!({"env": {"KEEP": "1"}, "mcpServers": {"other": {"command": "keep"}}})
                    .to_string(),
            )
            .unwrap();
            assert_eq!(
                connect_with_options(host, &exe, Some(&path), options(false, false, false)).unwrap(),
                ConnectOutcome::Added
            );
            assert_eq!(
                connect_with_options(host, &exe, Some(&path), options(false, true, false)).unwrap(),
                ConnectOutcome::Updated
            );
            let cfg: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(cfg["env"]["KEEP"], "1");
            assert_eq!(
                cfg["mcpServers"]["ripcord"],
                serde_json::json!({"command": program, "args": ["mcp", "--observe-only"]})
            );
            assert_eq!(cfg["mcpServers"]["other"]["command"], "keep");
            assert_eq!(
                connect_with_options(host, &exe, Some(&path), options(true, false, false)).unwrap(),
                ConnectOutcome::Updated
            );
            let cfg: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
            assert_eq!(
                cfg["mcpServers"]["ripcord"]["args"],
                serde_json::json!(["mcp", "--headless"])
            );
        }

        // OpenCode command array
        let path = dir.path().join("opencode.json");
        fs::write(&path, serde_json::json!({"env": {"KEEP": "1"}}).to_string()).unwrap();
        assert_eq!(
            connect_with_options(HostKind::OpenCode, &exe, Some(&path), options(false, false, false))
                .unwrap(),
            ConnectOutcome::Added
        );
        assert_eq!(
            connect_with_options(HostKind::OpenCode, &exe, Some(&path), options(false, true, false))
                .unwrap(),
            ConnectOutcome::Updated
        );
        let cfg: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(cfg["env"]["KEEP"], "1");
        assert_eq!(
            cfg["mcp"]["servers"]["ripcord"],
            serde_json::json!({"type": "local", "command": [program, "mcp", "--observe-only"]})
        );
        assert_eq!(
            connect_with_options(HostKind::OpenCode, &exe, Some(&path), options(false, true, false))
                .unwrap(),
            ConnectOutcome::AlreadyConnected
        );
    }

    #[test]
    fn dry_run_does_not_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        let exe = std::env::current_exe().unwrap();
        let outcome = connect_with_options(
            HostKind::Codex,
            &exe,
            Some(&path),
            ConnectOptions {
                headless: true,
                dry_run: true,
                observe_only: false,
            },
        )
        .unwrap();
        assert_eq!(outcome, ConnectOutcome::Added);
        assert!(!path.exists());
    }
}
