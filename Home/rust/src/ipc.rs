use crate::model::{Model, Settings};
use crate::overlay::Overlay;
use crate::style::Style;
use serde::{Deserialize, Serialize};
use std::ffi::c_void;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_PIPE_CONNECTED, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM, WPARAM,
};
use windows::Win32::Storage::FileSystem::{
    FlushFileBuffers, ReadFile, WriteFile, PIPE_ACCESS_DUPLEX,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_TRAY_REFRESH: u32 = WM_APP + 10;
pub const WM_OPEN_EDITOR: u32 = WM_APP + 11;
const MAX_MSG_BYTES: usize = 2 * 1024 * 1024;

static EMBEDDED_EDITOR: &[u8] = include_bytes!("../../editor/CatCursorEditor.exe");

fn fnv1a_32(bytes: &[u8]) -> u32 {
    let mut h: u32 = 0x811c9dc5;
    for &b in bytes {
        h ^= b as u32;
        h = h.wrapping_mul(0x01000193);
    }
    h
}

/// Resolves CatCursorEditor.exe: prefers a sibling file if present, otherwise extracts
/// the embedded editor into `<data_dir>\cache\CatCursorEditor-<hash>.exe` on demand.
fn resolve_editor_exe(data_dir: &PathBuf) -> Result<PathBuf, String> {
    let core_exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("CatCursorHomeRust.exe"));
    if let Some(exe_dir) = core_exe.parent() {
        let sibling = exe_dir.join("CatCursorEditor.exe");
        if sibling.exists() {
            return Ok(sibling);
        }
    }
    let cache_dir = data_dir.join("cache");
    std::fs::create_dir_all(&cache_dir)
        .map_err(|e| format!("Не удалось создать папку кэша редактора: {e}"))?;
    let hash = fnv1a_32(EMBEDDED_EDITOR);
    let cached = cache_dir.join(format!("CatCursorEditor-{hash:08x}.exe"));
    let need_write = match std::fs::metadata(&cached) {
        Ok(m) => m.len() != EMBEDDED_EDITOR.len() as u64,
        Err(_) => true,
    };
    if need_write {
        let tmp = cache_dir.join(format!("CatCursorEditor-{hash:08x}.tmp"));
        std::fs::write(&tmp, EMBEDDED_EDITOR)
            .map_err(|e| format!("Не удалось распаковать редактор: {e}"))?;
        if std::fs::rename(&tmp, &cached).is_err() {
            let _ = std::fs::remove_file(&cached);
            std::fs::rename(&tmp, &cached)
                .map_err(|e| format!("Не удалось сохранить редактор в кэш: {e}"))?;
        }
    }
    Ok(cached)
}

#[derive(Deserialize)]
#[serde(tag = "cmd")]
enum IpcRequest {
    #[serde(rename = "get_state")]
    GetState,
    #[serde(rename = "set_state")]
    SetState {
        settings: Settings,
        custom: Option<Vec<Style>>,
    },
    #[serde(rename = "toggle_yarn")]
    ToggleYarn,
    #[serde(rename = "ping")]
    Ping,
}

#[derive(Serialize)]
struct StateResponse {
    ok: bool,
    settings: Settings,
    custom: Vec<Style>,
    #[serde(rename = "hasYarn")]
    has_yarn: bool,
    frames: u64,
}

#[derive(Serialize)]
struct SimpleResponse {
    ok: bool,
}

pub struct IpcServer {
    pub pipe_name: String,
    stop: Arc<AtomicBool>,
    editor_child: Arc<Mutex<Option<Child>>>,
}

impl IpcServer {
    pub fn start(
        pipe_name: String,
        model: Arc<Model>,
        overlay: Arc<Overlay>,
        tray_hwnd_raw: isize,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
        let name_bg = pipe_name.clone();
        thread::Builder::new()
            .name("IPC server".into())
            .spawn(move || {
                pipe_loop(&name_bg, &stop_bg, &model, &overlay, tray_hwnd_raw);
            })
            .expect("spawn ipc thread");

        Self {
            pipe_name,
            stop,
            editor_child: Arc::new(Mutex::new(None)),
        }
    }

    pub fn open_editor(&self, data_dir: &PathBuf, extra_args: &[&str]) -> Result<(), String> {
        let mut guard = self.editor_child.lock().unwrap();
        if let Some(ref mut ch) = *guard {
            if let Ok(None) = ch.try_wait() {
                // Already running: signal its Show event to restore & activate the window
                let short = self
                    .pipe_name
                    .strip_prefix("\\\\.\\pipe\\")
                    .unwrap_or(&self.pipe_name);
                let ev_name = wide_null(&format!("Local\\CatCursorEditor.{short}.Show"));
                unsafe {
                    if let Ok(ev) = OpenEventW(EVENT_MODIFY_STATE, false, PCWSTR(ev_name.as_ptr())) {
                        let _ = SetEvent(ev);
                        let _ = CloseHandle(ev);
                    }
                }
                return Ok(());
            }
            *guard = None;
        }
        let core_exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("CatCursorHomeRust.exe"));
        let editor_exe = resolve_editor_exe(data_dir)?;
        let autostart_name = if cfg!(feature = "production") {
            "CatCursorHome"
        } else {
            "CatCursorHomeRustExperimental"
        };
        let mut cmd = Command::new(&editor_exe);
        cmd.arg("--pipe").arg(&self.pipe_name);
        cmd.arg("--data-dir").arg(data_dir);
        cmd.arg("--core-exe").arg(&core_exe);
        cmd.arg("--autostart-name").arg(autostart_name);
        for a in extra_args {
            cmd.arg(a);
        }
        let child = cmd.spawn().map_err(|e| format!("Не удалось запустить редактор: {e}"))?;
        *guard = Some(child);
        Ok(())
    }

    /// Runs the FirstRun confirmation dialog via CatCursorEditor.exe before starting the pet.
    /// Returns true if confirmed (or editor missing), false if user cancelled.
    pub fn run_first_run_dialog(data_dir: &PathBuf) -> bool {
        let core_exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("CatCursorHomeRust.exe"));
        let Ok(editor_exe) = resolve_editor_exe(data_dir) else {
            return true;
        };
        let autostart_name = if cfg!(feature = "production") {
            "CatCursorHome"
        } else {
            "CatCursorHomeRustExperimental"
        };
        match Command::new(&editor_exe)
            .arg("--first-run-only")
            .arg("--data-dir")
            .arg(data_dir)
            .arg("--core-exe")
            .arg(&core_exe)
            .arg("--autostart-name")
            .arg(autostart_name)
            .status()
        {
            Ok(st) => st.code() == Some(0),
            Err(_) => true,
        }
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        // Poke the pipe so ConnectNamedPipe unblocks cleanly
        let _ = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&self.pipe_name);
        let mut guard = self.editor_child.lock().unwrap();
        if let Some(ref mut ch) = *guard {
            let _ = ch.kill();
            let _ = ch.wait();
        }
        *guard = None;
    }
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn pipe_loop(
    pipe_name: &str,
    stop: &Arc<AtomicBool>,
    model: &Arc<Model>,
    overlay: &Arc<Overlay>,
    tray_hwnd_raw: isize,
) {
    let wname = wide_null(pipe_name);
    while !stop.load(Ordering::Relaxed) {
        let pipe = unsafe {
            CreateNamedPipeW(
                PCWSTR(wname.as_ptr()),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                4,
                65536,
                65536,
                0,
                None,
            )
        };
        if pipe == INVALID_HANDLE_VALUE {
            thread::sleep(std::time::Duration::from_millis(100));
            continue;
        }
        let connected = unsafe {
            ConnectNamedPipe(pipe, None).is_ok()
                || windows::core::Error::from_win32().code() == ERROR_PIPE_CONNECTED.to_hresult()
        };
        if !connected || stop.load(Ordering::Relaxed) {
            unsafe {
                let _ = CloseHandle(pipe);
            }
            if stop.load(Ordering::Relaxed) {
                break;
            }
            continue;
        }
        handle_client(pipe, model, overlay, tray_hwnd_raw);
        unsafe {
            let _ = FlushFileBuffers(pipe);
            let _ = DisconnectNamedPipe(pipe);
            let _ = CloseHandle(pipe);
        }
    }
}

fn read_exact_pipe(pipe: HANDLE, dst: &mut [u8]) -> bool {
    let mut off = 0;
    while off < dst.len() {
        let mut read = 0u32;
        let ok = unsafe { ReadFile(pipe, Some(&mut dst[off..]), Some(&mut read), None).is_ok() };
        if !ok || read == 0 {
            return false;
        }
        off += read as usize;
    }
    true
}

fn write_all_pipe(pipe: HANDLE, src: &[u8]) -> bool {
    let mut off = 0;
    while off < src.len() {
        let mut written = 0u32;
        let ok = unsafe { WriteFile(pipe, Some(&src[off..]), Some(&mut written), None).is_ok() };
        if !ok || written == 0 {
            return false;
        }
        off += written as usize;
    }
    true
}

fn handle_client(pipe: HANDLE, model: &Arc<Model>, overlay: &Arc<Overlay>, tray_hwnd_raw: isize) {
    // Length-prefixed framing: u32 LE byte length + UTF-8 JSON payload
    let mut len_buf = [0u8; 4];
    while read_exact_pipe(pipe, &mut len_buf) {
        let len = u32::from_le_bytes(len_buf) as usize;
        if len == 0 || len > MAX_MSG_BYTES {
            break;
        }
        let mut body = vec![0u8; len];
        if !read_exact_pipe(pipe, &mut body) {
            break;
        }
        let resp_bytes = match serde_json::from_slice::<IpcRequest>(&body) {
            Ok(IpcRequest::Ping) => serde_json::to_vec(&SimpleResponse { ok: true }).unwrap_or_default(),
            Ok(IpcRequest::GetState) => {
                let snap = model.snapshot();
                serde_json::to_vec(&StateResponse {
                    ok: true,
                    settings: snap.settings,
                    custom: snap.custom,
                    has_yarn: overlay.has_yarn.load(Ordering::Relaxed),
                    frames: overlay.frames.load(Ordering::Relaxed),
                })
                .unwrap_or_default()
            }
            Ok(IpcRequest::SetState { settings, custom }) => {
                let was_enabled = model.settings().enabled;
                let now_enabled = settings.enabled;
                model.update_from_ipc(settings, custom);
                if was_enabled != now_enabled {
                    if now_enabled {
                        overlay.start();
                    } else {
                        overlay.stop();
                    }
                }
                if tray_hwnd_raw != 0 {
                    unsafe {
                        let _ = PostMessageW(
                            HWND(tray_hwnd_raw as *mut c_void),
                            WM_TRAY_REFRESH,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
                serde_json::to_vec(&SimpleResponse { ok: true }).unwrap_or_default()
            }
            Ok(IpcRequest::ToggleYarn) => {
                overlay.toggle_yarn();
                serde_json::to_vec(&SimpleResponse { ok: true }).unwrap_or_default()
            }
            Err(_) => serde_json::to_vec(&SimpleResponse { ok: false }).unwrap_or_default(),
        };

        let out_len = (resp_bytes.len() as u32).to_le_bytes();
        if !write_all_pipe(pipe, &out_len) || !write_all_pipe(pipe, &resp_bytes) {
            break;
        }
    }
}
