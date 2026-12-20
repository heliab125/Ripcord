//! Single-window observation for windows explicitly authorized by the user.
//!
//! This module is intentionally read-only: it lists visible top-level windows
//! for the Ripcord UI, verifies persisted user authorizations, and renders one
//! snapshot of one authorized window. It never sends input, runs shell commands,
//! captures the full desktop, or loops in the background.
use std::path::Path;

use image::RgbaImage;
use serde::{Deserialize, Serialize};

use crate::config::{WindowAuthorization, WindowAuthorizationStore, window_auth::unix_ms};
use crate::desktop::Rect;

#[cfg(windows)]
#[path = "window_capture/win.rs"]
mod platform;

#[cfg(not(windows))]
mod platform {
    use super::*;

    pub(super) fn list_windows() -> Result<Vec<WindowDescriptor>, WindowCaptureError> {
        Err(WindowCaptureError::Unavailable)
    }

    pub(super) fn descriptor_for(_id: &str) -> Result<WindowDescriptor, WindowCaptureError> {
        Err(WindowCaptureError::Unavailable)
    }

    pub(super) fn capture_window(
        _descriptor: &WindowDescriptor,
    ) -> Result<(u32, u32, RgbaImage), WindowCaptureError> {
        Err(WindowCaptureError::Unavailable)
    }
}

pub const MAX_CAPTURE_WIDTH: u32 = 8192;
pub const MAX_CAPTURE_HEIGHT: u32 = 8192;
pub const MAX_CAPTURE_PIXELS: u64 = 32_000_000;
const MAX_LISTED_WINDOWS: usize = 1_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowDescriptor {
    pub id: String,
    pub pid: u32,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executable: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<Rect>,
}

#[derive(Debug)]
pub struct CapturedWindow {
    pub window: WindowDescriptor,
    pub width: u32,
    pub height: u32,
    pub frame: RgbaImage,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AuthorizedWindowInfo {
    pub window_id: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    pub pid: u32,
    pub authorized_at_ms: u64,
    pub open: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current_title: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum WindowCaptureError {
    #[error("Single-window capture is unavailable on this platform")]
    Unavailable,
    #[error("Window capture is not available: {0}")]
    Platform(String),
    #[error("Invalid window identifier")]
    InvalidInput,
    #[error("Window is not authorized in Ripcord")]
    NotAuthorized,
    #[error("More than one authorized window is open; pass window_id")]
    MultipleAuthorized,
    #[error("Authorized window is no longer open")]
    WindowClosed,
    #[error("Authorized window identity changed")]
    IdentityChanged,
    #[error("Authorized window is minimized or not visible")]
    WindowUnavailable,
    #[error("Window capture failed")]
    CaptureFailed,
    #[error("Window authorization store failed")]
    Store(#[source] std::io::Error),
}

/// Enumerate visible top-level windows for the Ripcord authorization UI.
///
/// This list is never exposed through MCP; the observation server only sees
/// windows the user already authorized.
pub fn list_windows() -> Result<Vec<WindowDescriptor>, WindowCaptureError> {
    let mut windows = platform::list_windows()?;
    if windows.len() > MAX_LISTED_WINDOWS {
        windows.truncate(MAX_LISTED_WINDOWS);
    }
    Ok(windows)
}

/// Build a persisted authorization record from a live window descriptor.
pub fn authorization_for(descriptor: &WindowDescriptor) -> WindowAuthorization {
    WindowAuthorization::new(
        descriptor.id.clone(),
        descriptor.pid,
        descriptor.title.clone(),
        descriptor.app.clone(),
        descriptor.executable.clone(),
        descriptor.class.clone(),
    )
}

fn same_executable(left: &str, right: &str) -> bool {
    let left_path = Path::new(left);
    let right_path = Path::new(right);
    match (left_path.canonicalize(), right_path.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        _ => {
            #[cfg(windows)]
            {
                left.eq_ignore_ascii_case(right)
            }
            #[cfg(not(windows))]
            {
                left == right
            }
        }
    }
}

fn verify_identity(
    authorization: &WindowAuthorization,
    live: &WindowDescriptor,
) -> Result<(), WindowCaptureError> {
    if !authorization.window_id.eq_ignore_ascii_case(&live.id) || authorization.pid != live.pid {
        return Err(WindowCaptureError::IdentityChanged);
    }
    if let Some(expected_class) = authorization.class.as_deref()
        && live.class.as_deref() != Some(expected_class)
    {
        return Err(WindowCaptureError::IdentityChanged);
    }
    if let Some(expected_app) = authorization.app.as_deref()
        && !live
            .app
            .as_deref()
            .is_some_and(|app| app.eq_ignore_ascii_case(expected_app))
    {
        return Err(WindowCaptureError::IdentityChanged);
    }
    if let Some(expected_executable) = authorization.executable.as_deref() {
        let Some(actual_executable) = live.executable.as_deref() else {
            return Err(WindowCaptureError::IdentityChanged);
        };
        if !same_executable(expected_executable, actual_executable) {
            return Err(WindowCaptureError::IdentityChanged);
        }
    }
    Ok(())
}

fn live_authorized(
    authorization: &WindowAuthorization,
    now_ms: u64,
) -> Result<WindowDescriptor, WindowCaptureError> {
    if authorization.is_expired(now_ms) {
        return Err(WindowCaptureError::NotAuthorized);
    }
    let live = platform::descriptor_for(&authorization.window_id).map_err(|error| match error {
        WindowCaptureError::InvalidInput => WindowCaptureError::IdentityChanged,
        other => other,
    })?;
    verify_identity(authorization, &live)?;
    Ok(live)
}

/// Report currently authorized windows. Only entries previously granted by the
/// user in Ripcord are returned; unauthorized windows are never enumerated here.
pub fn authorized_windows(
    store: &WindowAuthorizationStore,
    now_ms: u64,
) -> Result<Vec<AuthorizedWindowInfo>, WindowCaptureError> {
    let entries = store.list().map_err(WindowCaptureError::Store)?;
    let mut result = Vec::new();
    for authorization in entries
        .into_iter()
        .filter(|entry| !entry.is_expired(now_ms))
    {
        let live = live_authorized(&authorization, now_ms).ok();
        result.push(AuthorizedWindowInfo {
            window_id: authorization.window_id.clone(),
            title: authorization.title.clone(),
            app: authorization.app.clone(),
            pid: authorization.pid,
            authorized_at_ms: authorization.authorized_at_ms,
            open: live.is_some(),
            current_title: live.map(|window| window.title),
        });
    }
    Ok(result)
}

/// Capture one JPEG-ready snapshot of one user-authorized window.
///
/// With `requested_id = None` exactly one authorized window must currently be
/// open. A requested ID that is not present in the user-created authorization
/// store is rejected before any window is inspected.
pub fn capture_authorized(
    store: &WindowAuthorizationStore,
    requested_id: Option<&str>,
) -> Result<CapturedWindow, WindowCaptureError> {
    let now_ms = unix_ms();
    let entries: Vec<WindowAuthorization> = store
        .list()
        .map_err(WindowCaptureError::Store)?
        .into_iter()
        .filter(|entry| !entry.is_expired(now_ms))
        .collect();
    let (live, descriptor) = match requested_id {
        Some(raw) => {
            let id = raw.trim();
            if id.is_empty() {
                return Err(WindowCaptureError::InvalidInput);
            }
            let authorization = entries
                .into_iter()
                .find(|entry| entry.window_id.eq_ignore_ascii_case(id))
                .ok_or(WindowCaptureError::NotAuthorized)?;
            let live = live_authorized(&authorization, now_ms)?;
            (live, authorization)
        }
        None => {
            if entries.is_empty() {
                return Err(WindowCaptureError::NotAuthorized);
            }
            let mut open = Vec::new();
            let mut closed = false;
            let mut changed = false;
            for authorization in entries {
                match live_authorized(&authorization, now_ms) {
                    Ok(live) => open.push((live, authorization)),
                    Err(WindowCaptureError::WindowClosed) => closed = true,
                    Err(WindowCaptureError::IdentityChanged) => changed = true,
                    Err(_) => {}
                }
            }
            match open.len() {
                1 => open.remove(0),
                0 if closed => return Err(WindowCaptureError::WindowClosed),
                0 if changed => return Err(WindowCaptureError::IdentityChanged),
                0 => return Err(WindowCaptureError::NotAuthorized),
                _ => return Err(WindowCaptureError::MultipleAuthorized),
            }
        }
    };
    // Check the identity one more time on the fresh descriptor returned by the
    // capture path; the platform helper verifies the window is still the same
    // PID/HWND and renders it through PrintWindow.
    verify_identity(&descriptor, &live)?;
    let (width, height, frame) = platform::capture_window(&live)?;
    Ok(CapturedWindow {
        window: live,
        width,
        height,
        frame,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor(id: &str, pid: u32) -> WindowDescriptor {
        WindowDescriptor {
            id: id.into(),
            pid,
            title: "Authorized Window".into(),
            app: Some("fixture.exe".into()),
            executable: Some(r"C:\fixture\fixture.exe".into()),
            class: Some("FixtureClass".into()),
            bounds: Some(Rect {
                x: 0,
                y: 0,
                width: 320,
                height: 200,
            }),
        }
    }

    #[test]
    fn identity_verification_rejects_pid_executable_class_and_app_changes() {
        let live = descriptor("0x1a2b", 42);
        let auth = authorization_for(&live);
        assert!(verify_identity(&auth, &live).is_ok());

        let mut changed = live.clone();
        changed.pid = 43;
        assert!(matches!(
            verify_identity(&auth, &changed),
            Err(WindowCaptureError::IdentityChanged)
        ));

        let mut changed = live.clone();
        changed.executable = Some(r"C:\other\other.exe".into());
        assert!(matches!(
            verify_identity(&auth, &changed),
            Err(WindowCaptureError::IdentityChanged)
        ));

        let mut changed = live.clone();
        changed.class = Some("OtherClass".into());
        assert!(matches!(
            verify_identity(&auth, &changed),
            Err(WindowCaptureError::IdentityChanged)
        ));

        let mut changed = live;
        changed.app = None;
        assert!(matches!(
            verify_identity(&auth, &changed),
            Err(WindowCaptureError::IdentityChanged)
        ));
    }

    #[test]
    fn capture_without_authorization_is_refused_before_window_access() {
        let dir = tempfile::tempdir().unwrap();
        let store = WindowAuthorizationStore::new(dir.path().join("window-authorizations.json"));
        assert!(matches!(
            capture_authorized(&store, Some("0xdeadbeef")),
            Err(WindowCaptureError::NotAuthorized)
        ));
        assert!(matches!(
            capture_authorized(&store, None),
            Err(WindowCaptureError::NotAuthorized)
        ));
    }

    #[cfg(windows)]
    #[test]
    fn lists_authorizes_and_captures_a_visible_test_window() {
        use std::{ptr::null_mut, sync::mpsc, time::Duration};
        use windows_sys::{
            Win32::{
                Foundation::{HWND, LPARAM, LRESULT, WPARAM},
                Graphics::Gdi::{GetStockObject, HBRUSH, WHITE_BRUSH, UpdateWindow},
                System::LibraryLoader::GetModuleHandleW,
                UI::WindowsAndMessaging::{
                    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
                    GetMessageW, PostMessageW, PostQuitMessage, RegisterClassW,
                    SW_SHOWNOACTIVATE, ShowWindow, TranslateMessage, WM_CLOSE, WM_DESTROY,
                    WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
                },
            },
            core::{PCWSTR, w},
        };

        unsafe extern "system" fn procedure(
            hwnd: HWND,
            msg: u32,
            wp: WPARAM,
            lp: LPARAM,
        ) -> LRESULT {
            match msg {
                WM_CLOSE => {
                    unsafe {
                        DestroyWindow(hwnd);
                    }
                    0
                }
                WM_DESTROY => {
                    unsafe {
                        PostQuitMessage(0);
                    }
                    0
                }
                _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
            }
        }

        let title = format!("Ripcord Capture Test Window {}", std::process::id());
        let title_for_thread = title.clone();
        let (tx, rx) = mpsc::channel::<(usize, String)>();
        let window_thread = std::thread::spawn(move || {
            let wide: Vec<u16> = title_for_thread
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            unsafe {
                let class = WNDCLASSW {
                    lpfnWndProc: Some(procedure),
                    hInstance: GetModuleHandleW(std::ptr::null()),
                    lpszClassName: w!("RipcordCaptureTestWindowClass"),
                    hbrBackground: GetStockObject(WHITE_BRUSH) as HBRUSH,
                    ..Default::default()
                };
                if RegisterClassW(&class) == 0 {
                    let _ = tx.send((0, String::new()));
                    return;
                }
                let hwnd = CreateWindowExW(
                    0,
                    class.lpszClassName,
                    wide.as_ptr() as PCWSTR,
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                    120,
                    120,
                    320,
                    200,
                    null_mut(),
                    null_mut(),
                    class.hInstance,
                    std::ptr::null(),
                );
                if hwnd.is_null() {
                    let _ = tx.send((0, String::new()));
                    return;
                }
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                UpdateWindow(hwnd);
                let id = format!("{hwnd:p}");
                if tx.send((hwnd as usize, id)).is_err() {
                    return;
                }
                let mut message = std::mem::zeroed();
                while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        });

        let (raw_hwnd, id) = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("window thread did not report a window");
        assert_ne!(raw_hwnd, 0, "could not create test window");
        let descriptor = list_windows()
            .expect("window enumeration")
            .into_iter()
            .find(|window| window.id == id)
            .unwrap_or_else(|| panic!("test window {id} missing from window list"));
        assert_eq!(descriptor.title, title);

        let dir = tempfile::tempdir().unwrap();
        let store = WindowAuthorizationStore::new(dir.path().join("window-authorizations.json"));
        store
            .authorize(authorization_for(&descriptor))
            .expect("authorize test window");
        let captured = capture_authorized(&store, Some(&id)).expect("capture test window");
        assert_eq!(captured.window.id, id);
        assert_eq!(captured.window.title, title);
        assert_eq!(captured.width, captured.frame.width());
        assert_eq!(captured.height, captured.frame.height());
        assert!(captured.width >= 300 && captured.height >= 180);
        assert!(captured.frame.pixels().all(|pixel| pixel[3] == 255));
        assert!(
            captured
                .frame
                .pixels()
                .any(|pixel| pixel[0] > 100 || pixel[1] > 100 || pixel[2] > 100),
            "captured frame should contain rendered pixels"
        );

        // Capturing by requested ID of an unrelated live window must be refused.
        let denied = capture_authorized(&store, Some("0x1")).unwrap_err();
        assert!(matches!(denied, WindowCaptureError::NotAuthorized));

        unsafe {
            PostMessageW(raw_hwnd as HWND, WM_CLOSE, 0, 0);
        }
        window_thread.join().expect("window thread join");
    }
}
