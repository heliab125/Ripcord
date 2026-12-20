//! User-approved authorizations for single-window MCP capture.
//!
//! Authorizations are explicit, per-window-instance grants created only from
//! the Ripcord desktop app. They are stored separately from `ripcord.toml`
//! with owner-only permissions and are never created or edited by MCP tools.
use super::credentials;
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub const MAX_AUTHORIZATIONS: usize = 64;
const MAX_STORE_BYTES: u64 = 256 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowAuthorization {
    pub window_id: String,
    pub pid: u32,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    pub authorized_at_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_ms: Option<u64>,
}

impl WindowAuthorization {
    pub fn new(
        window_id: impl Into<String>,
        pid: u32,
        title: impl Into<String>,
        app: Option<String>,
        executable: Option<String>,
        class: Option<String>,
    ) -> Self {
        Self {
            window_id: window_id.into(),
            pid,
            title: title.into(),
            app,
            executable,
            class,
            authorized_at_ms: 0,
            expires_at_ms: None,
        }
    }

    pub fn is_expired(&self, now_ms: u64) -> bool {
        self.expires_at_ms.is_some_and(|expires| now_ms >= expires)
    }
}

pub fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn validate(authorization: &WindowAuthorization) -> io::Result<()> {
    let valid_id = !authorization.window_id.is_empty()
        && authorization.window_id.len() <= 64
        && authorization
            .window_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'x' || byte == b'X');
    if !valid_id || authorization.pid == 0 {
        return Err(invalid("Invalid window authorization identity"));
    }
    let clean = |value: &str, limit: usize| {
        value.len() <= limit && !value.contains(['\0', '\r', '\n'])
    };
    if !clean(&authorization.title, 512)
        || authorization
            .app
            .as_deref()
            .is_some_and(|value| !clean(value, 256))
        || authorization
            .executable
            .as_deref()
            .is_some_and(|value| !clean(value, 2048))
        || authorization
            .class
            .as_deref()
            .is_some_and(|value| !clean(value, 256))
    {
        return Err(invalid("Invalid window authorization metadata"));
    }
    Ok(())
}

#[derive(Clone, Debug)]
pub struct WindowAuthorizationStore {
    path: PathBuf,
}

impl WindowAuthorizationStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn default_store() -> Option<Self> {
        super::default_config_dir().map(|dir| Self::new(dir.join("window-authorizations.json")))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn read_locked(&self) -> io::Result<Vec<WindowAuthorization>> {
        match fs::metadata(&self.path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error),
            Ok(meta) if !meta.is_file() || meta.len() > MAX_STORE_BYTES => {
                return Err(invalid("Invalid window authorization store"));
            }
            Ok(_) => {}
        }
        let raw = fs::read_to_string(&self.path)?;
        let entries: Vec<WindowAuthorization> = serde_json::from_str(&raw)
            .map_err(|_| invalid("Invalid window authorization store"))?;
        if entries.len() > MAX_AUTHORIZATIONS {
            return Err(invalid("Too many window authorizations"));
        }
        for entry in &entries {
            validate(entry)?;
        }
        Ok(entries)
    }

    fn write_locked(&self, entries: &[WindowAuthorization]) -> io::Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut bytes = serde_json::to_vec_pretty(entries)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        bytes.push(b'\n');
        credentials::replace(&self.path, &bytes)
    }

    pub fn list(&self) -> io::Result<Vec<WindowAuthorization>> {
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _guard = credentials::lock(&self.path)?;
        self.read_locked()
    }

    /// Store a user-created authorization. Replaces an earlier grant for the same window ID.
    pub fn authorize(
        &self,
        mut authorization: WindowAuthorization,
    ) -> io::Result<WindowAuthorization> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let _guard = credentials::lock(&self.path)?;
        let mut entries = self.read_locked()?;
        entries.retain(|entry| {
            !entry
                .window_id
                .eq_ignore_ascii_case(&authorization.window_id)
        });
        if entries.len() >= MAX_AUTHORIZATIONS {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Too many authorized windows; revoke one first",
            ));
        }
        if authorization.authorized_at_ms == 0 {
            authorization.authorized_at_ms = unix_ms();
        }
        validate(&authorization)?;
        entries.push(authorization.clone());
        self.write_locked(&entries)?;
        Ok(authorization)
    }

    pub fn revoke(&self, window_id: &str) -> io::Result<bool> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let _guard = credentials::lock(&self.path)?;
        let mut entries = self.read_locked()?;
        let before = entries.len();
        entries.retain(|entry| !entry.window_id.eq_ignore_ascii_case(window_id.trim()));
        let removed = entries.len() != before;
        if removed {
            self.write_locked(&entries)?;
        }
        Ok(removed)
    }

    pub fn clear(&self) -> io::Result<()> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let _guard = credentials::lock(&self.path)?;
        self.write_locked(&[])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grant(id: &str) -> WindowAuthorization {
        WindowAuthorization::new(
            id,
            42,
            "Ripcord Window Capture Test",
            Some("test.exe".into()),
            Some(r"C:\test\test.exe".into()),
            Some("TestWindow".into()),
        )
    }

    #[test]
    fn store_round_trips_authorizations_without_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let store = WindowAuthorizationStore::new(dir.path().join("window-authorizations.json"));
        assert!(store.list().unwrap().is_empty());
        let first = store.authorize(grant("0x1a2b")).unwrap();
        assert!(first.authorized_at_ms > 0);
        assert_eq!(store.list().unwrap().len(), 1);

        let mut replacement = grant("0x1A2B");
        replacement.title = "Renamed Authorized Window".into();
        let replacement = store.authorize(replacement).unwrap();
        let entries = store.list().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].window_id, replacement.window_id);
        assert_eq!(entries[0].title, "Renamed Authorized Window");
        assert!(store.path().exists());

        assert!(store.revoke("0x1A2B").unwrap());
        assert!(!store.revoke("0x1a2b").unwrap());
        assert!(store.list().unwrap().is_empty());

        store.authorize(grant("0x1a2b")).unwrap();
        store.clear().unwrap();
        assert!(store.list().unwrap().is_empty());
    }

    #[test]
    fn store_rejects_invalid_or_corrupt_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("window-authorizations.json");
        let store = WindowAuthorizationStore::new(&path);
        assert!(
            store
                .authorize(WindowAuthorization::new("bad id", 1, "x", None, None, None))
                .is_err()
        );
        assert!(
            store
                .authorize(WindowAuthorization::new("0x1", 0, "x", None, None, None))
                .is_err()
        );
        fs::write(&path, "{not json").unwrap();
        assert!(store.list().is_err());
        assert!(store.revoke("0x1").is_err());
    }

    #[test]
    fn expiration_is_explicit() {
        let mut grant = grant("0x1");
        assert!(!grant.is_expired(u64::MAX));
        grant.expires_at_ms = Some(100);
        assert!(!grant.is_expired(99));
        assert!(grant.is_expired(100));
    }
}
