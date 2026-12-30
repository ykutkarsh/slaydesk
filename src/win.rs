use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr::null_mut;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, FindWindowExW, FindWindowW,
    GetMessageW, RegisterClassW, SendMessageTimeoutW, SetParent, SetWindowPos, ShowWindow,
    HWND_TOP, MSG, SMTO_NORMAL, SWP_NOACTIVATE, SW_SHOW, WINDOW_EX_STYLE, WM_DESTROY,
    WNDCLASSW, WS_CHILD, WS_POPUP, WS_VISIBLE,
};

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_DESTROY {
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn find_worker_w() -> Result<HWND, String> {
    let progman = FindWindowW(w!("Progman"), None)
        .map_err(|e| format!("FindWindowW(Progman) failed: {e}"))?;
    if progman.0.is_null() {
        return Err("Progman window not found".into());
    }

    let mut result: usize = 0;
    let _ = SendMessageTimeoutW(
        progman,
        0x052C,
        WPARAM(0),
        LPARAM(0),
        SMTO_NORMAL,
        1000,
        Some(&mut result),
    );

    unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let shell_view = FindWindowExW(hwnd, None, w!("SHELLDLL_DefView"), None)
            .unwrap_or(HWND(null_mut()));
        if !shell_view.0.is_null() {
            let worker_w = FindWindowExW(None, hwnd, w!("WorkerW"), None)
                .unwrap_or(HWND(null_mut()));
            if !worker_w.0.is_null() {
                let target = &mut *(lparam.0 as *mut HWND);
                *target = worker_w;
                return BOOL(0);
            }
        }
        BOOL(1)
    }

    let mut worker_w = HWND(null_mut());
    let _ = windows::Win32::UI::WindowsAndMessaging::EnumWindows(
        Some(enum_windows_proc),
        LPARAM(&mut worker_w as *mut HWND as isize),
    );

    if worker_w.0.is_null() {
        worker_w = FindWindowExW(progman, None, w!("WorkerW"), None)
            .unwrap_or(HWND(null_mut()));
        if worker_w.0.is_null() {
            worker_w = progman;
        }
    }

    Ok(worker_w)
}

unsafe extern "system" fn monitor_enum_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    if GetMonitorInfoW(hmonitor, &mut info).as_bool() {
        let rects = &mut *(lparam.0 as *mut Vec<RECT>);
        rects.push(info.rcMonitor);
    }
    BOOL(1)
}

pub fn run_slaydesk_window() -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let worker_w = find_worker_w()?;

        let mut monitors: Vec<RECT> = Vec::new();
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(monitor_enum_proc),
            LPARAM(&mut monitors as *mut Vec<RECT> as isize),
        );

        let class_name = to_wide("SlaydeskWorkerHost");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        RegisterClassW(&wc);

        for rect in monitors {
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                PCWSTR(class_name.as_ptr()),
                w!("slaydesk"),
                WS_POPUP | WS_CHILD | WS_VISIBLE,
                rect.left,
                rect.top,
                width,
                height,
                worker_w,
                None,
                None,
                None,
            )
            .map_err(|e| format!("CreateWindowExW failed: {e}"))?;

            let _ = SetParent(hwnd, worker_w);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOP,
                rect.left,
                rect.top,
                width,
                height,
                SWP_NOACTIVATE,
            );
            let _ = ShowWindow(hwnd, SW_SHOW);
        }

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}
