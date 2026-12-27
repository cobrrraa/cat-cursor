use crate::surface::Surface;
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::OnceLock;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, HDC, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::{
    GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER,
    RIDEV_INPUTSINK, RIDEV_REMOVE, RID_INPUT, RIM_TYPEMOUSE,
};
use windows::Win32::UI::Shell::SHQueryUserNotificationState;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetSystemMetrics, GetWindowLongPtrW, PeekMessageW, RegisterClassW, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow, GWLP_USERDATA,
    HWND_MESSAGE, HWND_TOPMOST, MSG, PM_REMOVE, SM_SWAPBUTTON, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSENDCHANGING, SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_CAPTURECHANGED,
    WM_ERASEBKGND, WM_INPUT, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE,
    WM_NCHITTEST, WM_RBUTTONDOWN, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const HTTRANSPARENT: isize = -1;
const MA_NOACTIVATE: isize = 3;

static LAYER_CLASS_REGISTERED: OnceLock<()> = OnceLock::new();
static EARS_CLASS_REGISTERED: OnceLock<()> = OnceLock::new();

fn hinstance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None).unwrap_or_default().into() }
}

unsafe extern "system" fn layer_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE),
        WM_NCHITTEST => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
            if ptr == 0 {
                // Non-interactive (click-through)
                return LRESULT(HTTRANSPARENT);
            }
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_CAPTURECHANGED | WM_RBUTTONDOWN => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut BallEvents;
            if !ptr.is_null() {
                let ev = &mut *ptr;
                match msg {
                    WM_MOUSEMOVE => {
                        if (wparam.0 & 1) == 0 {
                            ev.local_held = false;
                        }
                    }
                    WM_LBUTTONDOWN => {
                        ev.local_held = true;
                        ev.grabbed = true;
                    }
                    WM_LBUTTONUP | WM_CAPTURECHANGED => {
                        ev.local_held = false;
                    }
                    WM_RBUTTONDOWN => {
                        ev.away = true;
                        return LRESULT(0);
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn ensure_layer_class() {
    LAYER_CLASS_REGISTERED.get_or_init(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(layer_wnd_proc),
            hInstance: hinstance(),
            lpszClassName: w!("CatCursorRustLayer"),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });
}

#[derive(Default)]
pub struct BallEvents {
    pub local_held: bool,
    pub grabbed: bool,
    pub away: bool,
}

pub struct Layer {
    pub hwnd: HWND,
    surface: Option<Surface>,
    ball_events: Option<Box<BallEvents>>,
}

impl Layer {
    pub fn new(clickable: bool) -> Result<Self, String> {
        ensure_layer_class();
        let mut ex = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        if !clickable {
            ex |= WS_EX_TRANSPARENT;
        }
        let hwnd = unsafe {
            CreateWindowExW(
                ex,
                w!("CatCursorRustLayer"),
                w!("Cat Cursor layer"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                hinstance(),
                None,
            )
            .map_err(|e| format!("CreateWindowExW(Layer) failed: {e}"))?
        };
        let ball_events = if clickable {
            let mut b = Box::new(BallEvents::default());
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut *b as *mut BallEvents as isize);
            }
            Some(b)
        } else {
            None
        };
        Ok(Self {
            hwnd,
            surface: None,
            ball_events,
        })
    }

    pub fn ball_events_mut(&mut self) -> Option<&mut BallEvents> {
        self.ball_events.as_deref_mut()
    }

    pub fn canvas(&mut self, w: i32, h: i32) -> Result<&mut Surface, String> {
        let need_new = match self.surface {
            Some(ref s) => s.w != w || s.h != h,
            None => true,
        };
        if need_new {
            self.surface = Some(Surface::new(w, h, true)?);
        }
        Ok(self.surface.as_mut().unwrap())
    }

    pub fn present(&mut self, x: i32, y: i32, alpha: f64) -> Result<(), ()> {
        let Some(ref s) = self.surface else {
            return Ok(());
        };
        let at = POINT { x, y };
        let zero = POINT { x: 0, y: 0 };
        let size = SIZE { cx: s.w, cy: s.h };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (255.0 * alpha.clamp(0.0, 1.0)).round() as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        Surface::gdi_flush();
        let ok = unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                HDC::default(),
                Some(&at),
                Some(&size),
                s.dc,
                Some(&zero),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
            .is_ok()
        };
        if !ok {
            self.show(false);
            return Err(());
        }
        Ok(())
    }

    pub fn show(&self, on: bool) {
        unsafe {
            let _ = ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }

    pub fn raise(&self) {
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOSENDCHANGING,
            );
        }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.is_invalid() {
                SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(self.hwnd);
            }
        }
        self.surface = None;
    }
}

// ---- Raw Input Mouse Listener (never registers for keyboard) ----
#[derive(Default)]
pub struct EarsState {
    pub left: i32,
    pub right: i32,
    pub other: i32,
    pub primary: bool,
    pub secondary: bool,
    pub middle: bool,
    pub scroll: f64,
}

unsafe extern "system" fn ears_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_INPUT {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut EarsState;
        if !ptr.is_null() {
            let mut buf = [0u8; 128];
            let mut size = buf.len() as u32;
            let head = std::mem::size_of::<RAWINPUTHEADER>() as u32;
            let read = GetRawInputData(
                HRAWINPUT(lparam.0 as *mut c_void),
                RID_INPUT,
                Some(buf.as_mut_ptr() as *mut c_void),
                &mut size,
                head,
            );
            if read != u32::MAX && read as usize >= (head as usize + 8) && (read as usize) <= buf.len() {
                let raw = &*(buf.as_ptr() as *const RAWINPUT);
                if raw.header.dwType == RIM_TYPEMOUSE.0 {
                    let f = raw.data.mouse.Anonymous.Anonymous.usButtonFlags;
                    let d = raw.data.mouse.Anonymous.Anonymous.usButtonData as i16;
                    let st = &mut *ptr;
                    if (f & 1) != 0 { st.left += 1; st.primary = true; }
                    if (f & 2) != 0 { st.primary = false; }
                    if (f & 4) != 0 { st.right += 1; st.secondary = true; }
                    if (f & 8) != 0 { st.secondary = false; }
                    if (f & 0x10) != 0 { st.other += 1; st.middle = true; }
                    if (f & 0x20) != 0 { st.middle = false; }
                    if (f & 0xC00) != 0 {
                        st.scroll += d as f64 / 120.0 * 6.0;
                    }
                }
            }
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn ensure_ears_class() {
    EARS_CLASS_REGISTERED.get_or_init(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(ears_wnd_proc),
            hInstance: hinstance(),
            lpszClassName: w!("CatCursorRustEars"),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });
}

pub struct Ears {
    hwnd: HWND,
    pub state: Box<EarsState>,
}

impl Ears {
    pub fn new() -> Result<Self, String> {
        ensure_ears_class();
        let mut state = Box::new(EarsState::default());
        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                w!("CatCursorRustEars"),
                PCWSTR::null(),
                Default::default(),
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                None,
                hinstance(),
                None,
            )
            .map_err(|e| format!("CreateWindowExW(Ears) failed: {e}"))?
        };
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut *state as *mut EarsState as isize);
            let dev = [RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: 2, // Mouse ONLY, never keyboard
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: hwnd,
            }];
            if RegisterRawInputDevices(&dev, std::mem::size_of::<RAWINPUTDEVICE>() as u32).is_err() {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let _ = DestroyWindow(hwnd);
                return Err("Windows не разрешила события мыши".into());
            }
        }
        Ok(Self { hwnd, state })
    }
}

impl Drop for Ears {
    fn drop(&mut self) {
        unsafe {
            let dev = [RAWINPUTDEVICE {
                usUsagePage: 1,
                usUsage: 2,
                dwFlags: RIDEV_REMOVE,
                hwndTarget: HWND::default(),
            }];
            let _ = RegisterRawInputDevices(&dev, std::mem::size_of::<RAWINPUTDEVICE>() as u32);
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

// ---- Win32 Utilities ----

pub fn pump_messages(budget: usize) {
    unsafe {
        let mut msg = MSG::default();
        for _ in 0..budget {
            if !PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub fn get_cursor_pos() -> Option<POINT> {
    let mut pt = POINT::default();
    unsafe {
        if GetCursorPos(&mut pt).is_ok() {
            Some(pt)
        } else {
            None
        }
    }
}

pub fn dpi_scale(pt: POINT) -> f64 {
    unsafe {
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut x = 0u32;
        let mut y = 0u32;
        if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut x, &mut y).is_ok() && x > 0 {
            x as f64 / 96.0
        } else {
            1.0
        }
    }
}

pub fn monitor_work_rect(pt: POINT) -> RECT {
    unsafe {
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut info).as_bool() {
            info.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        }
    }
}

pub fn buttons_swapped() -> bool {
    unsafe { GetSystemMetrics(SM_SWAPBUTTON) != 0 }
}

pub fn dwm_flush() -> bool {
    unsafe { DwmFlush().is_ok() }
}

/// Returns true if the overlay should be hidden (locked screen, presentation, fullscreen D3D).
pub fn query_shell_blocked() -> bool {
    unsafe {
        match SHQueryUserNotificationState() {
            Ok(state) => {
                let v = state.0;
                !(5..=7).contains(&v)
            }
            Err(_) => true,
        }
    }
}

#[allow(dead_code)]
fn _unused_refcell(_: RefCell<()>) {}
