use std::ffi::c_void;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RectI {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RectI {
    pub const EMPTY: Self = Self {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };

    #[inline]
    pub fn from_ltrb(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    #[inline]
    pub fn from_xywh(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        }
    }

    #[inline]
    pub fn width(self) -> i32 {
        (self.right - self.left).max(0)
    }

    #[inline]
    pub fn height(self) -> i32 {
        (self.bottom - self.top).max(0)
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    #[inline]
    pub fn intersect(self, other: Self) -> Self {
        let l = self.left.max(other.left);
        let t = self.top.max(other.top);
        let r = self.right.min(other.right);
        let b = self.bottom.min(other.bottom);
        if r <= l || b <= t {
            Self::EMPTY
        } else {
            Self::from_ltrb(l, t, r, b)
        }
    }

    #[inline]
    pub fn union(self, other: Self) -> Self {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Self::from_ltrb(
            self.left.min(other.left),
            self.top.min(other.top),
            self.right.max(other.right),
            self.bottom.max(other.bottom),
        )
    }
}

/// A 32bpp premultiplied BGRA DIB section that both GPU readback and GDI+ can write to.
pub struct Surface {
    pub w: i32,
    pub h: i32,
    pub bits: *mut u8,
    pub dc: HDC,
    dib: HBITMAP,
    old: HGDIOBJ,
    pub painted: RectI,
    pub transferred: RectI,
    pub overlay: bool,
}

unsafe impl Send for Surface {}

impl Surface {
    pub fn new(w: i32, h: i32, overlay: bool) -> Result<Self, String> {
        unsafe {
            let dc = CreateCompatibleDC(HDC::default());
            if dc.is_invalid() {
                return Err("CreateCompatibleDC failed".into());
            }
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h, // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let dib = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(|e| format!("CreateDIBSection({w}x{h}) failed: {e}"))?;
            if dib.is_invalid() || bits.is_null() {
                let _ = DeleteDC(dc);
                return Err(format!("CreateDIBSection({w}x{h}) returned null"));
            }
            let old = SelectObject(dc, dib);
            Ok(Self {
                w,
                h,
                bits: bits as *mut u8,
                dc,
                dib,
                old,
                painted: RectI::EMPTY,
                transferred: RectI::EMPTY,
                overlay,
            })
        }
    }

    pub fn clear(&mut self) {
        let len = (self.w as usize) * (self.h as usize) * 4;
        unsafe {
            std::ptr::write_bytes(self.bits, 0, len);
        }
    }

    pub fn pixels(&self) -> &[u8] {
        let len = (self.w as usize) * (self.h as usize) * 4;
        unsafe { std::slice::from_raw_parts(self.bits, len) }
    }

    pub fn gdi_flush() {
        unsafe {
            let _ = GdiFlush();
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.dib);
            let _ = DeleteDC(self.dc);
        }
    }
}
