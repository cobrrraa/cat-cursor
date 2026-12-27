#![windows_subsystem = "windows"]

use cat_cursor_home_rust::ipc::{IpcServer, WM_OPEN_EDITOR};
use cat_cursor_home_rust::model::{Model, Store};
use cat_cursor_home_rust::overlay::{BenchCursor, Overlay, RenderBackend};
use cat_cursor_home_rust::tray::TrayHost;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM,
};
use windows::Win32::System::Threading::{CreateEventW, CreateMutexW, SetEvent, WaitForSingleObject, INFINITE};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_QUIT};

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct SingleInstance {
    mutex: HANDLE,
    show_event: HANDLE,
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.mutex);
            let _ = CloseHandle(self.show_event);
        }
    }
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let args: Vec<String> = std::env::args().collect();
    let mut backend = RenderBackend::Layered;
    let mut data_dir = Store::default_folder();
    let mut startup = false;
    let mut no_open = false;
    let mut empty_core = false;
    let mut ignore_shell_block = false;
    let mut bench_cursor = BenchCursor::Real;
    #[cfg(feature = "production")]
    let mut instance_id = "Local\\CatCursor.Home.v14".to_string();
    #[cfg(not(feature = "production"))]
    let mut instance_id = "Local\\CatCursor.HomeRustExp.v1".to_string();
    #[cfg(feature = "production")]
    let mut pipe_name = "\\\\.\\pipe\\CatCursorHomeRust".to_string();
    #[cfg(not(feature = "production"))]
    let mut pipe_name = "\\\\.\\pipe\\CatCursorHomeRustExp".to_string();
    let mut exit_after_ms: Option<u64> = None;

    let mut i = 1;
    while i < args.len() {
        let a = &args[i];
        if let Some(v) = a.strip_prefix("--renderer=") {
            backend = match v {
                "composition" | "dcomp" => RenderBackend::Composition,
                _ => RenderBackend::Layered,
            };
        } else if let Some(v) = a.strip_prefix("--data-dir=") {
            data_dir = PathBuf::from(v);
        } else if a == "--data-dir" && i + 1 < args.len() {
            i += 1;
            data_dir = PathBuf::from(&args[i]);
        } else if let Some(v) = a.strip_prefix("--instance-id=") {
            instance_id = v.to_string();
        } else if let Some(v) = a.strip_prefix("--pipe=") {
            pipe_name = v.to_string();
        } else if let Some(v) = a.strip_prefix("--exit-after-ms=") {
            exit_after_ms = v.parse().ok();
        } else if a == "--startup" || a == "--background" {
            startup = true;
        } else if a == "--no-open" {
            no_open = true;
        } else if a == "--empty-core" {
            empty_core = true;
        } else if a == "--ignore-shell-block" {
            ignore_shell_block = true;
        } else if let Some(v) = a.strip_prefix("--bench-cursor=") {
            bench_cursor = match v {
                "static" => BenchCursor::Static,
                "move" | "moving" => BenchCursor::Moving,
                _ => BenchCursor::Real,
            };
        }
        i += 1;
    }

    let instance = unsafe {
        let w_id = wide_null(&instance_id);
        let w_ev = wide_null(&format!("{instance_id}.Show"));
        let Ok(mutex) = CreateMutexW(None, true, PCWSTR(w_id.as_ptr())) else {
            return;
        };
        let already = GetLastError() == ERROR_ALREADY_EXISTS;
        let Ok(ev) = CreateEventW(None, false, false, PCWSTR(w_ev.as_ptr())) else {
            let _ = CloseHandle(mutex);
            return;
        };
        if already {
            if !startup && !no_open {
                let _ = SetEvent(ev);
            }
            let _ = CloseHandle(ev);
            let _ = CloseHandle(mutex);
            return;
        }
        SingleInstance {
            mutex,
            show_event: ev,
        }
    };

    // First-run confirmation (matches C# Program.cs: if settings.json doesn't exist yet)
    let settings_file = data_dir.join("settings.json");
    if !settings_file.exists() && !empty_core && !no_open && exit_after_ms.is_none() {
        if startup || !IpcServer::run_first_run_dialog(&data_dir) {
            return;
        }
    }

    let model = Model::load(data_dir);
    let overlay = Arc::new(Overlay::new(
        model.clone(),
        backend,
        ignore_shell_block,
        bench_cursor,
    ));

    let Ok(mut tray) = TrayHost::new(model.clone(), overlay.clone(), empty_core) else {
        return;
    };

    let hwnd_raw = tray.hwnd.0 as isize;
    let ipc = Arc::new(IpcServer::start(
        pipe_name,
        model.clone(),
        overlay.clone(),
        hwnd_raw,
    ));
    tray.set_ipc(ipc.clone());

    if !empty_core && model.settings().enabled {
        overlay.start();
    }

    // Open settings editor on interactive launch (just like C# Program.cs)
    if !startup && !no_open && !empty_core && exit_after_ms.is_none() {
        let _ = tray.open_editor(&[]);
    }

    // Listen for second-instance Show events to open/activate the editor
    let quitting = Arc::new(AtomicBool::new(false));
    let quit_flag = quitting.clone();
    let show_ev_raw = instance.show_event.0 as isize;
    thread::Builder::new()
        .name("Instance show waiter".into())
        .spawn(move || {
            let ev = HANDLE(show_ev_raw as *mut std::ffi::c_void);
            while !quit_flag.load(Ordering::Relaxed) {
                let r = unsafe { WaitForSingleObject(ev, INFINITE) };
                if quit_flag.load(Ordering::Relaxed) {
                    break;
                }
                if r == WAIT_OBJECT_0 {
                    unsafe {
                        let _ = PostMessageW(
                            HWND(hwnd_raw as *mut std::ffi::c_void),
                            WM_OPEN_EDITOR,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                } else {
                    break;
                }
            }
        })
        .ok();

    if let Some(ms) = exit_after_ms {
        let hwnd_copy = hwnd_raw;
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(ms));
            unsafe {
                let _ = PostMessageW(
                    HWND(hwnd_copy as *mut std::ffi::c_void),
                    WM_QUIT,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        });
    }

    tray.run_message_loop();

    quitting.store(true, Ordering::SeqCst);
    unsafe {
        let _ = SetEvent(instance.show_event);
    }
    ipc.stop();
    overlay.stop();
    model.save();
}
