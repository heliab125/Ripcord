//! Win32 single-window enumeration and PrintWindow capture.
use std::io;

use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT},
    Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute},
    UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetPropW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
    },
};

use super::{WindowCaptureError, WindowDescriptor, MAX_CAPTURE_HEIGHT, MAX_CAPTURE_PIXELS, MAX_CAPTURE_WIDTH};
use crate::desktop::{
    Rect,
    focus::executable_basename,
    win32::{PILL_PROPERTY, gdi},
};

const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const MAX_LISTED_WINDOWS: usize = 1_000;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn OpenProcess(desired_access: u32, inherit_handle: i32, process_id: u32) -> HANDLE;
    fn QueryFullProcessImageNameW(
        process: HANDLE,
        flags: u32,
        exe_name: *mut u16,
        size: *mut u32,
    ) -> i32;
}

fn is_window_cloaked(hwnd: HWND) -> bool {
    let mut cloaked: u32 = 0;
    let hr = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&raw mut cloaked).cast(),
            size_of::<u32>() as u32,
        )
    };
    hr == 0 && cloaked != 0
}

fn window_process(hwnd: HWND) -> (u32, Option<String>) {
    let mut pid: u32 = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
    }
    if pid == 0 {
        return (0, None);
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return (pid, None);
    }
    let mut buffer = vec![0u16; 1024];
    let mut len = buffer.len() as u32;
    let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut len) };
    unsafe {
        CloseHandle(handle);
    }
    if ok == 0 || len == 0 {
        return (pid, None);
    }
    (
        pid,
        Some(String::from_utf16_lossy(&buffer[..len as usize])),
    )
}

fn window_class(hwnd: HWND) -> Option<String> {
    let mut class = [0u16; 256];
    let len = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32) };
    (len > 0).then(|| String::from_utf16_lossy(&class[..len as usize]))
}

fn window_title(hwnd: HWND) -> String {
    let len = unsafe { GetWindowTextLengthW(hwnd) };
    if len <= 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; len as usize + 1];
    let written = unsafe { GetWindowTextW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    if written <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..written as usize])
}

fn raw_rect(raw: RECT) -> Option<Rect> {
    let width = raw.right.abs_diff(raw.left);
    let height = raw.bottom.abs_diff(raw.top);
    (width > 0 && height > 0).then_some(Rect {
        x: raw.left,
        y: raw.top,
        width,
        height,
    })
}

fn describe_hwnd(hwnd: HWND) -> Option<WindowDescriptor> {
    let (pid, executable) = window_process(hwnd);
    let app = executable
        .as_deref()
        .and_then(executable_basename);
    let mut bounds = RECT::default();
    let bounds = if unsafe { GetWindowRect(hwnd, &mut bounds) } != 0 {
        raw_rect(bounds)
    } else {
        None
    };
    Some(WindowDescriptor {
        id: format!("{hwnd:p}"),
        pid,
        title: window_title(hwnd),
        app,
        executable,
        class: window_class(hwnd),
        bounds,
    })
}

struct EnumState {
    windows: Vec<WindowDescriptor>,
}

pub(super) fn list_windows() -> Result<Vec<WindowDescriptor>, WindowCaptureError> {
    let _pixels = gdi::PhysicalPixels::enter()
        .map_err(|error| WindowCaptureError::Platform(error.to_string()))?;
    unsafe extern "system" fn collect(hwnd: HWND, data: LPARAM) -> i32 {
        let state = unsafe { &mut *(data as *mut EnumState) };
        if state.windows.len() >= MAX_LISTED_WINDOWS {
            return 0;
        }
        unsafe {
            if IsWindowVisible(hwnd) == 0
                || is_window_cloaked(hwnd)
                || !GetPropW(hwnd, PILL_PROPERTY).is_null()
            {
                return 1;
            }
            if let Some(descriptor) = describe_hwnd(hwnd)
                && !descriptor.title.trim().is_empty()
            {
                state.windows.push(descriptor);
            }
        }
        1
    }
    let mut state = EnumState {
        windows: Vec::new(),
    };
    let ok = unsafe { EnumWindows(Some(collect), (&raw mut state) as LPARAM) };
    if ok == 0 {
        return Err(WindowCaptureError::Platform(format!(
            "EnumWindows failed: {}",
            io::Error::last_os_error()
        )));
    }
    Ok(state.windows)
}

fn parse_hwnd_id(id: &str) -> Option<usize> {
    let trimmed = id.trim();
    let value = if let Some(hex) = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
    {
        usize::from_str_radix(hex, 16).ok()?
    } else {
        trimmed.parse::<usize>().ok()?
    };
    (value != 0).then_some(value)
}

pub(super) fn descriptor_for(id: &str) -> Result<WindowDescriptor, WindowCaptureError> {
    let raw = parse_hwnd_id(id).ok_or(WindowCaptureError::InvalidInput)?;
    let _pixels = gdi::PhysicalPixels::enter()
        .map_err(|error| WindowCaptureError::Platform(error.to_string()))?;
    let hwnd = raw as HWND;
    unsafe {
        if IsWindow(hwnd) == 0 {
            return Err(WindowCaptureError::WindowClosed);
        }
    }
    describe_hwnd(hwnd).ok_or(WindowCaptureError::WindowClosed)
}

pub(super) fn capture_window(
    descriptor: &WindowDescriptor,
) -> Result<(u32, u32, image::RgbaImage), WindowCaptureError> {
    let raw = parse_hwnd_id(&descriptor.id).ok_or(WindowCaptureError::InvalidInput)?;
    let _pixels = gdi::PhysicalPixels::enter()
        .map_err(|error| WindowCaptureError::Platform(error.to_string()))?;
    let hwnd = raw as HWND;
    unsafe {
        if IsWindow(hwnd) == 0 {
            return Err(WindowCaptureError::WindowClosed);
        }
        if IsWindowVisible(hwnd) == 0 || is_window_cloaked(hwnd) {
            return Err(WindowCaptureError::WindowUnavailable);
        }
        if IsIconic(hwnd) != 0 {
            return Err(WindowCaptureError::WindowUnavailable);
        }
    }
    let live = describe_hwnd(hwnd).ok_or(WindowCaptureError::WindowClosed)?;
    if live.pid != descriptor.pid {
        return Err(WindowCaptureError::IdentityChanged);
    }
    let bounds = live.bounds.ok_or(WindowCaptureError::WindowUnavailable)?;
    if bounds.width == 0
        || bounds.height == 0
        || bounds.width > MAX_CAPTURE_WIDTH
        || bounds.height > MAX_CAPTURE_HEIGHT
        || u64::from(bounds.width) * u64::from(bounds.height) > MAX_CAPTURE_PIXELS
    {
        return Err(WindowCaptureError::WindowUnavailable);
    }
    let frame = gdi::Dib::capture_window(hwnd, bounds.width, bounds.height)
        .map_err(|_| WindowCaptureError::CaptureFailed)?;
    Ok((bounds.width, bounds.height, frame))
}
