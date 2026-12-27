use crate::effects::{render_badge_hbitmap, render_head_hicon};
use crate::ipc::{IpcServer, WM_OPEN_EDITOR, WM_TRAY_REFRESH};
use crate::lang;
use crate::model::Model;
use crate::overlay::Overlay;
use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{DeleteObject, HBITMAP};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics,
    GetWindowLongPtrW, MessageBoxW, PostQuitMessage, RegisterClassW, SetForegroundWindow,
    SetMenuItemBitmaps, SetWindowLongPtrW, TrackPopupMenuEx, TranslateMessage, GWLP_USERDATA,
    HICON, HMENU, MB_ICONWARNING, MB_OK, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR,
    MF_STRING, MSG, SM_CXSMICON, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    WM_APP, WM_ENDSESSION, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
};

const WM_TRAY_ICON: u32 = WM_APP + 1;
const ID_TOGGLE_PET: usize = 1001;
const ID_TOGGLE_YARN: usize = 1002;
const ID_OPEN_EDITOR: usize = 1003;
const ID_EXIT: usize = 1004;
const ID_STYLE_BASE: usize = 2000;

static TRAY_CLASS_REGISTERED: OnceLock<()> = OnceLock::new();

fn hinstance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None).unwrap_or_default().into() }
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

struct TrayContext {
    model: Arc<Model>,
    overlay: Arc<Overlay>,
    ipc: Option<Arc<IpcServer>>,
    hicon: HICON,
    drawn_key: String,
    empty_core: bool,
}

impl TrayContext {
    fn update_icon(&mut self, hwnd: HWND, add: bool) {
        let style = self.model.current_style();
        let key = style.key();
        if !add && self.drawn_key == key {
            return;
        }
        self.drawn_key = key;

        let new_icon = if self.empty_core {
            HICON::default()
        } else {
            let sm = unsafe { GetSystemMetrics(SM_CXSMICON).max(16) };
            render_head_hicon(&style, sm, self.model.store_folder()).unwrap_or_default()
        };

        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_MESSAGE | NIF_TIP | if !new_icon.is_invalid() { NIF_ICON } else { Default::default() },
            uCallbackMessage: WM_TRAY_ICON,
            hIcon: new_icon,
            ..Default::default()
        };
        #[cfg(feature = "production")]
        let tip_str = "Cat Cursor • Дом";
        #[cfg(not(feature = "production"))]
        let tip_str = "Cat Cursor • Дом (Rust)";
        let tip: Vec<u16> = tip_str.encode_utf16().collect();
        for (i, &c) in tip.iter().take(nid.szTip.len() - 1).enumerate() {
            nid.szTip[i] = c;
        }
        unsafe {
            let _ = Shell_NotifyIconW(if add { NIM_ADD } else { NIM_MODIFY }, &nid);
            if !self.hicon.is_invalid() {
                let _ = DestroyIcon(self.hicon);
            }
        }
        self.hicon = new_icon;
    }

    fn show_menu(&mut self, hwnd: HWND) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return; };
            let Ok(sub) = CreatePopupMenu() else {
                let _ = DestroyMenu(menu);
                return;
            };
            let snap = self.model.snapshot();
            let toggle_text = wide_null(&lang::l(if snap.settings.enabled { "menu.off" } else { "menu.on" }));
            let _ = AppendMenuW(menu, MF_STRING, ID_TOGGLE_PET, PCWSTR(toggle_text.as_ptr()));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            // Lazy-populated styles submenu with on-demand thumbnails
            let all = self.model.all_styles();
            let mut bitmaps: Vec<HBITMAP> = Vec::with_capacity(all.len());
            for (idx, s) in all.iter().enumerate() {
                let title = wide_null(&s.title().replace('&', "&&"));
                let flags = MF_STRING
                    | if s.id == snap.current.id { MF_CHECKED } else { Default::default() };
                let cmd_id = ID_STYLE_BASE + idx;
                let _ = AppendMenuW(sub, flags, cmd_id, PCWSTR(title.as_ptr()));
                if !self.empty_core {
                    if let Some(hbm) = render_badge_hbitmap(s, 28, self.model.store_folder()) {
                        let _ = SetMenuItemBitmaps(sub, cmd_id as u32, Default::default(), hbm, hbm);
                        bitmaps.push(hbm);
                    }
                }
            }
            let style_label = wide_null(&lang::l("menu.style"));
            let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(style_label.as_ptr()));

            let yarn_label = wide_null(&lang::l(if self.overlay.has_yarn.load(Ordering::Relaxed) {
                "menu.yarnAway"
            } else {
                "menu.yarnThrow"
            }));
            let yarn_flags = MF_STRING
                | if !snap.settings.enabled { MF_GRAYED } else { Default::default() };
            let _ = AppendMenuW(menu, yarn_flags, ID_TOGGLE_YARN, PCWSTR(yarn_label.as_ptr()));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            let cust_label = wide_null(&lang::l("menu.customize"));
            let _ = AppendMenuW(menu, MF_STRING, ID_OPEN_EDITOR, PCWSTR(cust_label.as_ptr()));
            let exit_label = wide_null("Выйти перед игрой");
            let _ = AppendMenuW(menu, MF_STRING, ID_EXIT, PCWSTR(exit_label.as_ptr()));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(hwnd);
            let cmd = TrackPopupMenuEx(
                menu,
                (TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_LEFTALIGN | TPM_BOTTOMALIGN).0,
                pt.x,
                pt.y,
                hwnd,
                None,
            )
            .0 as usize;

            let _ = DestroyMenu(menu);
            for hbm in bitmaps {
                let _ = DeleteObject(hbm);
            }

            if cmd == ID_TOGGLE_PET {
                let next = !self.model.settings().enabled;
                self.model.toggle(next);
                if !self.empty_core {
                    if next {
                        self.overlay.start();
                    } else {
                        self.overlay.stop();
                    }
                }
            } else if cmd == ID_TOGGLE_YARN {
                self.overlay.toggle_yarn();
            } else if cmd == ID_OPEN_EDITOR {
                if let Some(ref ipc) = self.ipc {
                    if let Err(err) = ipc.open_editor(&self.model.store_folder().to_path_buf(), &[]) {
                        let w_msg = wide_null(&err);
                        let w_title = wide_null("Cat Cursor • Дом");
                        MessageBoxW(hwnd, PCWSTR(w_msg.as_ptr()), PCWSTR(w_title.as_ptr()), MB_OK | MB_ICONWARNING);
                    }
                }
            } else if cmd == ID_EXIT {
                self.overlay.stop();
                PostQuitMessage(0);
            } else if cmd >= ID_STYLE_BASE && cmd < ID_STYLE_BASE + all.len() {
                let chosen = &all[cmd - ID_STYLE_BASE];
                self.model.select(&chosen.id);
                self.update_icon(hwnd, false);
            }
        }
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TrayContext;
    if !ptr.is_null() {
        let ctx = &mut *ptr;
        match msg {
            WM_TRAY_ICON => {
                let ev = (lparam.0 & 0xFFFF) as u32;
                if ev == WM_LBUTTONUP {
                    if let Some(ref ipc) = ctx.ipc {
                        if let Err(err) = ipc.open_editor(&ctx.model.store_folder().to_path_buf(), &[]) {
                            let w_msg = wide_null(&err);
                            let w_title = wide_null("Cat Cursor • Дом");
                            MessageBoxW(hwnd, PCWSTR(w_msg.as_ptr()), PCWSTR(w_title.as_ptr()), MB_OK | MB_ICONWARNING);
                        }
                    }
                } else if ev == WM_RBUTTONUP {
                    ctx.show_menu(hwnd);
                }
                return LRESULT(0);
            }
            WM_OPEN_EDITOR => {
                if let Some(ref ipc) = ctx.ipc {
                    let _ = ipc.open_editor(&ctx.model.store_folder().to_path_buf(), &[]);
                }
                return LRESULT(0);
            }
            WM_TRAY_REFRESH => {
                ctx.update_icon(hwnd, false);
                return LRESULT(0);
            }
            WM_ENDSESSION => {
                ctx.overlay.stop();
                ctx.model.save();
                return LRESULT(0);
            }
            _ => {}
        }
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

pub struct TrayHost {
    pub hwnd: HWND,
    ctx: Box<TrayContext>,
}

impl TrayHost {
    pub fn new(model: Arc<Model>, overlay: Arc<Overlay>, empty_core: bool) -> Result<Self, String> {
        TRAY_CLASS_REGISTERED.get_or_init(|| unsafe {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(tray_wnd_proc),
                hInstance: hinstance(),
                lpszClassName: w!("CatCursorRustTray"),
                ..Default::default()
            };
            let _ = RegisterClassW(&wc);
        });

        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                w!("CatCursorRustTray"),
                w!("Cat Cursor Rust Tray"),
                Default::default(),
                0,
                0,
                0,
                0,
                None,
                None,
                hinstance(),
                None,
            )
            .map_err(|e| format!("CreateWindowExW(Tray) failed: {e}"))?
        };

        let mut ctx = Box::new(TrayContext {
            model,
            overlay,
            ipc: None,
            hicon: HICON::default(),
            drawn_key: String::new(),
            empty_core,
        });
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, &mut *ctx as *mut TrayContext as isize);
        }
        ctx.update_icon(hwnd, true);
        Ok(Self { hwnd, ctx })
    }

    pub fn set_ipc(&mut self, ipc: Arc<IpcServer>) {
        self.ctx.ipc = Some(ipc);
    }

    pub fn open_editor(&self, extra_args: &[&str]) -> Result<(), String> {
        if let Some(ref ipc) = self.ctx.ipc {
            ipc.open_editor(&self.ctx.model.store_folder().to_path_buf(), extra_args)
        } else {
            Ok(())
        }
    }

    pub fn run_message_loop(&self) {
        unsafe {
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

impl Drop for TrayHost {
    fn drop(&mut self) {
        unsafe {
            let nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: 1,
                ..Default::default()
            };
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            if !self.ctx.hicon.is_invalid() {
                let _ = DestroyIcon(self.ctx.hicon);
            }
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

#[allow(dead_code)]
fn _unused_hmenu(_: HMENU) {}
