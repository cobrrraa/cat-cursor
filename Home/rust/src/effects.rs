use crate::lang;
use crate::maths::{abs, clamp01, cos, frac, max, sin, PI, V3};
use crate::model;
use crate::pose::{Act, Animator, Pose};
use crate::renderer::Renderer;
use crate::rig::{Rig, RigFrame};
use crate::style::{Animal, Style};
use crate::surface::{RectI, Surface};
use crate::toys::Plaything;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Factory, ID2D1RenderTarget, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_CENTER,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{HBITMAP, HDC};
use windows::Win32::Graphics::GdiPlus::{
    CombineModeIntersect, FillModeAlternate, GdipAddPathArc, GdipAddPathBezier, GdipAddPathEllipse,
    GdipAddPathLine, GdipAddPathPolygon, GdipAddPathString, GdipClosePathFigure,
    GdipCreateBitmapFromScan0, GdipCreateFontFamilyFromName, GdipCreateFromHDC, GdipCreateHBITMAPFromBitmap,
    GdipCreateHICONFromBitmap, GdipCreateImageAttributes, GdipCreateMatrix, GdipCreatePath,
    GdipCreatePen1, GdipCreateSolidFill, GdipCreateTexture, GdipDeleteBrush, GdipDeleteFontFamily,
    GdipDeleteGraphics, GdipDeleteMatrix, GdipDeletePath, GdipDeletePen, GdipDisposeImage,
    GdipDisposeImageAttributes, GdipDrawBezier, GdipDrawEllipse, GdipDrawImagePointsRect,
    GdipDrawImageRect, GdipDrawImageRectI, GdipDrawLine, GdipDrawLines, GdipDrawPath,
    GdipFillEllipse, GdipFillPath, GdipGetGenericFontFamilySansSerif, GdipGetImageGraphicsContext,
    GdipGetImageHeight, GdipGetImageWidth, GdipGetPathWorldBounds, GdipLoadImageFromFile,
    GdipResetWorldTransform, GdipRestoreGraphics, GdipRotateMatrix, GdipRotateWorldTransform,
    GdipSaveGraphics, GdipScaleWorldTransform, GdipSetClipPath, GdipSetImageAttributesColorMatrix,
    GdipSetInterpolationMode, GdipSetPenEndCap, GdipSetPenLineJoin, GdipSetPenStartCap,
    GdipSetPixelOffsetMode, GdipSetSmoothingMode, GdipStartPathFigure, GdipStringFormatGetGenericTypographic,
    GdipTransformPath, GdipTranslateWorldTransform, GdiplusStartup, GdiplusStartupInput,
    GdiplusStartupOutput, ColorAdjustTypeDefault, ColorMatrix, ColorMatrixFlagsDefault, GpBitmap,
    GpBrush, GpFontFamily, GpGraphics, GpImage, GpImageAttributes, Matrix as GpMatrix, GpPath, GpPen,
    PointF as GpPointF, RectF as GpRectF, GpSolidFill, GpStringFormat, GpTexture,
    InterpolationModeHighQualityBicubic, LineCapRound, LineJoinRound, MatrixOrderPrepend,
    PixelOffsetModeHalf, SmoothingModeAntiAlias, Status, UnitPixel, UnitWorld, WrapModeTile,
};
const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;
use windows::Win32::UI::WindowsAndMessaging::HICON;

static GDIP_INIT: OnceLock<usize> = OnceLock::new();

pub fn ensure_gdiplus() {
    GDIP_INIT.get_or_init(|| unsafe {
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: windows::Win32::Foundation::FALSE,
            SuppressExternalCodecs: windows::Win32::Foundation::FALSE,
        };
        let mut token: usize = 0;
        let mut output = GdiplusStartupOutput::default();
        let _ = GdiplusStartup(&mut token, &input, &mut output);
        token
    });
}

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn fade_argb(argb: u32, k: f64) -> u32 {
    let a = ((argb >> 24) & 255) as f64;
    let na = (a * k.clamp(0.0, 1.0)) as u32;
    (na << 24) | (argb & 0x00FF_FFFF)
}

fn grey_argb(w: f64, k: f64) -> u32 {
    let c = (w * 255.0) as u32;
    let a = (255.0 * k.clamp(0.0, 1.0)) as u32;
    (a << 24) | (c << 16) | (c << 8) | c
}

const WHITE_HALO: u32 = 0xFFFA_FAF7;

unsafe fn setup_graphics(g: *mut GpGraphics, h: i32, scale: f32, ox: f32, oy: f32) {
    let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let _ = GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let _ = GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
    let _ = GdipResetWorldTransform(g);
    let _ = GdipTranslateWorldTransform(g, -ox * scale, h as f32 + oy * scale, MatrixOrderPrepend);
    let _ = GdipScaleWorldTransform(g, scale, -scale, MatrixOrderPrepend);
}

unsafe fn make_round_pen(argb: u32, width: f32) -> *mut GpPen {
    let mut pen: *mut GpPen = std::ptr::null_mut();
    let _ = GdipCreatePen1(argb, width, UnitWorld, &mut pen);
    if !pen.is_null() {
        let _ = GdipSetPenStartCap(pen, LineCapRound);
        let _ = GdipSetPenEndCap(pen, LineCapRound);
        let _ = GdipSetPenLineJoin(pen, LineJoinRound);
    }
    pen
}

unsafe fn make_solid_brush(argb: u32) -> *mut GpSolidFill {
    let mut br: *mut GpSolidFill = std::ptr::null_mut();
    let _ = GdipCreateSolidFill(argb, &mut br);
    br
}

unsafe fn create_font_family(name: &str) -> *mut GpFontFamily {
    let w = wide_null(name);
    let mut fam: *mut GpFontFamily = std::ptr::null_mut();
    if GdipCreateFontFamilyFromName(PCWSTR(w.as_ptr()), std::ptr::null_mut(), &mut fam) == Status(0)
        && !fam.is_null()
    {
        return fam;
    }
    std::ptr::null_mut()
}

unsafe fn bubble_font_family(s: &str) -> *mut GpFontFamily {
    let lang_code = lang::current_code();
    for ch in s.chars() {
        let c = ch as u32;
        let name = if (0x3040..0x3100).contains(&c) {
            Some("Yu Gothic UI")
        } else if (0x2E80..0xA000).contains(&c) || (0xFF00..0xFFEF).contains(&c) {
            if lang_code.starts_with("ja") {
                Some("Yu Gothic UI")
            } else {
                Some("Microsoft YaHei")
            }
        } else if (0xAC00..0xD7B0).contains(&c) {
            Some("Malgun Gothic")
        } else if (0x0900..0x0E00).contains(&c) {
            Some("Nirmala UI")
        } else if (0x0E00..0x0F00).contains(&c) {
            Some("Leelawadee UI")
        } else {
            None
        };
        if let Some(n) = name {
            let fam = create_font_family(n);
            if !fam.is_null() {
                return fam;
            }
            let mut gen: *mut GpFontFamily = std::ptr::null_mut();
            let _ = GdipGetGenericFontFamilySansSerif(&mut gen);
            return gen;
        }
    }
    for n in ["Comic Sans MS", "Segoe Print", "Segoe UI Black", "Segoe UI"] {
        let fam = create_font_family(n);
        if !fam.is_null() {
            return fam;
        }
    }
    let mut gen: *mut GpFontFamily = std::ptr::null_mut();
    let _ = GdipGetGenericFontFamilySansSerif(&mut gen);
    gen
}

pub fn effects_active(a: &Animator) -> bool {
    a.toy_show > 0.02
        || matches!(
            a.act,
            Act::LeftPaw
                | Act::RightPaw
                | Act::BothPaws
                | Act::Sleep
                | Act::Meow
                | Act::Purr
                | Act::Fall
        )
}

unsafe fn draw_lines(g: *mut GpGraphics, pts: &[GpPointF], argb: u32, w: f32, halo: Option<u32>) {
    if let Some(h) = halo {
        let p = make_round_pen(h, w + 2.4);
        if !p.is_null() {
            let _ = GdipDrawLines(g, p, pts.as_ptr(), pts.len() as i32);
            let _ = GdipDeletePen(p);
        }
    }
    let p = make_round_pen(argb, w);
    if !p.is_null() {
        let _ = GdipDrawLines(g, p, pts.as_ptr(), pts.len() as i32);
        let _ = GdipDeletePen(p);
    }
}

unsafe fn draw_oval(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, stroke: f32, al: f64) {
    let br = make_solid_brush(fade_argb(0xFFFF_FFFF, al));
    let _ = GdipFillEllipse(g, br as *mut GpBrush, x, y, w, h);
    let _ = GdipDeleteBrush(br as *mut GpBrush);

    let mut pen: *mut GpPen = std::ptr::null_mut();
    let _ = GdipCreatePen1(grey_argb(0.04, al), stroke, UnitWorld, &mut pen);
    if !pen.is_null() {
        let _ = GdipDrawEllipse(g, pen, x, y, w, h);
        let _ = GdipDeletePen(pen);
    }
    if w > 30.0 {
        let mut pen2: *mut GpPen = std::ptr::null_mut();
        let _ = GdipCreatePen1(grey_argb(0.04, al), stroke * 0.55, UnitWorld, &mut pen2);
        if !pen2.is_null() {
            // Inflate(0.6, -1), Offset(1.1, -0.8)
            let qx = x - 0.6 + 1.1;
            let qy = y + 1.0 - 0.8;
            let qw = w + 1.2;
            let qh = h - 2.0;
            let _ = GdipDrawEllipse(g, pen2, qx, qy, qw, qh);
            let _ = GdipDeletePen(pen2);
        }
    }
}

unsafe fn measure_text_width(s: &str, size: f32) -> f32 {
    let fam = bubble_font_family(s);
    if fam.is_null() {
        return 40.0;
    }
    let mut path: *mut GpPath = std::ptr::null_mut();
    let _ = GdipCreatePath(FillModeAlternate, &mut path);
    let mut fmt: *mut GpStringFormat = std::ptr::null_mut();
    let _ = GdipStringFormatGetGenericTypographic(&mut fmt);
    let w: Vec<u16> = s.encode_utf16().collect();
    let r = GpRectF {
        X: 0.0,
        Y: 0.0,
        Width: 0.0,
        Height: 0.0,
    };
    let _ = GdipAddPathString(path, PCWSTR(w.as_ptr()), w.len() as i32, fam, 1, size, &r, fmt);
    let mut bounds = GpRectF::default();
    let _ = GdipGetPathWorldBounds(path, &mut bounds, std::ptr::null(), std::ptr::null());
    let _ = GdipDeletePath(path);
    let _ = GdipDeleteFontFamily(fam);
    bounds.Width
}

unsafe fn draw_text(
    g: *mut GpGraphics,
    s: &str,
    x: f32,
    y: f32,
    size: f32,
    argb: u32,
    halo: Option<u32>,
    tilt: f32,
) {
    if s.is_empty() || ((argb >> 24) & 255) == 0 {
        return;
    }
    let fam = bubble_font_family(s);
    if fam.is_null() {
        return;
    }
    let mut path: *mut GpPath = std::ptr::null_mut();
    let _ = GdipCreatePath(FillModeAlternate, &mut path);
    let mut fmt: *mut GpStringFormat = std::ptr::null_mut();
    let _ = GdipStringFormatGetGenericTypographic(&mut fmt);
    let w: Vec<u16> = s.encode_utf16().collect();
    let r = GpRectF {
        X: 0.0,
        Y: 0.0,
        Width: 0.0,
        Height: 0.0,
    };
    let _ = GdipAddPathString(path, PCWSTR(w.as_ptr()), w.len() as i32, fam, 1, size, &r, fmt);
    let mut b = GpRectF::default();
    let _ = GdipGetPathWorldBounds(path, &mut b, std::ptr::null(), std::ptr::null());
    let mut st = 0u32;
    let _ = GdipSaveGraphics(g, &mut st);
    let _ = GdipTranslateWorldTransform(g, x, y, MatrixOrderPrepend);
    let _ = GdipRotateWorldTransform(g, tilt * 57.3, MatrixOrderPrepend);
    let _ = GdipScaleWorldTransform(g, 1.0, -1.0, MatrixOrderPrepend);
    let _ = GdipTranslateWorldTransform(g, -b.X - b.Width / 2.0, -b.Y - b.Height / 2.0, MatrixOrderPrepend);
    if let Some(h) = halo {
        let a_ratio = ((argb >> 24) & 255) as f64 / 255.0 * 0.9;
        let p = make_round_pen(fade_argb(h, a_ratio), size * 0.2);
        if !p.is_null() {
            let _ = GdipDrawPath(g, p, path);
            let _ = GdipDeletePen(p);
        }
    }
    let br = make_solid_brush(argb);
    let _ = GdipFillPath(g, br as *mut GpBrush, path);
    let _ = GdipDeleteBrush(br as *mut GpBrush);
    let _ = GdipRestoreGraphics(g, st);
    let _ = GdipDeletePath(path);
    let _ = GdipDeleteFontFamily(fam);
}

unsafe fn draw_shape(g: *mut GpGraphics, path: *mut GpPath, c: u32, halo: u32) {
    let pen = make_round_pen(halo, 2.4);
    if !pen.is_null() {
        let _ = GdipDrawPath(g, pen, path);
        let _ = GdipDeletePen(pen);
    }
    let br = make_solid_brush(c);
    let _ = GdipFillPath(g, br as *mut GpBrush, path);
    let _ = GdipDeleteBrush(br as *mut GpBrush);
}

unsafe fn draw_heart(g: *mut GpGraphics, x: f32, y: f32, r: f32, c: u32, halo: u32) {
    let q = |a: f32, b: f32| (x + a * r, y + b * r);
    let mut p: *mut GpPath = std::ptr::null_mut();
    let _ = GdipCreatePath(FillModeAlternate, &mut p);
    let (x0, y0) = q(0.0, -0.9);
    let (x1, y1) = q(-1.5, 0.1);
    let (x2, y2) = q(-0.8, 1.25);
    let (x3, y3) = q(0.0, 0.5);
    let (x4, y4) = q(0.8, 1.25);
    let (x5, y5) = q(1.5, 0.1);
    let _ = GdipAddPathBezier(p, x0, y0, x1, y1, x2, y2, x3, y3);
    let _ = GdipAddPathBezier(p, x3, y3, x4, y4, x5, y5, x0, y0);
    let _ = GdipClosePathFigure(p);
    draw_shape(g, p, c, halo);
    let _ = GdipDeletePath(p);
}

unsafe fn draw_star(g: *mut GpGraphics, x: f32, y: f32, r: f32, c: u32, halo: u32) {
    let mut pts = [GpPointF::default(); 10];
    for i in 0..10 {
        let q = i as f64 / 10.0 * 2.0 * std::f64::consts::PI + std::f64::consts::PI / 2.0;
        let k = if i % 2 == 0 { r } else { r * 0.48 };
        pts[i] = GpPointF {
            X: x + q.cos() as f32 * k,
            Y: y + q.sin() as f32 * k,
        };
    }
    let mut p: *mut GpPath = std::ptr::null_mut();
    let _ = GdipCreatePath(FillModeAlternate, &mut p);
    let _ = GdipAddPathPolygon(p, pts.as_ptr(), 10);
    draw_shape(g, p, c, halo);
    let _ = GdipDeletePath(p);
}

unsafe fn make_oval_path(x: f32, y: f32, rx: f32, ry: f32) -> *mut GpPath {
    let mut p: *mut GpPath = std::ptr::null_mut();
    let _ = GdipCreatePath(FillModeAlternate, &mut p);
    let _ = GdipAddPathEllipse(p, x - rx, y - ry, 2.0 * rx, 2.0 * ry);
    p
}

unsafe fn add_bow(p: *mut GpPath, ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) {
    let _ = GdipAddPathBezier(
        p,
        ax,
        ay,
        ax + (bx - ax) * 2.0 / 3.0,
        ay + (by - ay) * 2.0 / 3.0,
        cx + (bx - cx) * 2.0 / 3.0,
        cy + (by - cy) * 2.0 / 3.0,
        cx,
        cy,
    );
}

unsafe fn make_arc_path(ax: f32, ay: f32, bx: f32, by: f32, cx: f32, cy: f32) -> *mut GpPath {
    let mut p: *mut GpPath = std::ptr::null_mut();
    let _ = GdipCreatePath(FillModeAlternate, &mut p);
    add_bow(p, ax, ay, bx, by, cx, cy);
    p
}

unsafe fn paint_toy(toy: Plaything, g: *mut GpGraphics, t: f32) {
    let mut all: Vec<*mut GpPath> = Vec::new();
    let edge = |paths: &[*mut GpPath]| {
        let pen = make_round_pen(WHITE_HALO, 3.6);
        for &p in paths {
            let _ = GdipDrawPath(g, pen, p);
        }
        let _ = GdipDeletePen(pen);
    };
    let fill = |p: *mut GpPath, hex: &str| {
        let br = make_solid_brush(Style::argb(hex, 1.0));
        let _ = GdipFillPath(g, br as *mut GpBrush, p);
        let _ = GdipDeleteBrush(br as *mut GpBrush);
        let pen = make_round_pen(0x3800_0000, 0.7);
        let _ = GdipDrawPath(g, pen, p);
        let _ = GdipDeletePen(pen);
    };
    let line = |p: *mut GpPath, hex: &str, w: f32, al: f64| {
        let pen = make_round_pen(Style::argb(hex, al), w);
        let _ = GdipDrawPath(g, pen, p);
        let _ = GdipDeletePen(pen);
    };

    match toy {
        Plaything::Mouse => {
            let wag = sin(t * 14.0) * 3.0;
            let w = 1.2 + abs(cos(t * 9.0)) * 3.4;
            let mut tail: *mut GpPath = std::ptr::null_mut();
            let _ = GdipCreatePath(FillModeAlternate, &mut tail);
            let _ = GdipAddPathBezier(tail, -10.0, -2.0, -15.0, -5.0, -18.0, 5.0 - wag, -23.0, 1.0 + wag);
            all.push(tail);

            let mut body: *mut GpPath = std::ptr::null_mut();
            let _ = GdipCreatePath(FillModeAlternate, &mut body);
            let _ = GdipAddPathBezier(body, 13.0, -2.0, 8.0, 11.0, -11.0, 12.0, -11.0, -4.0);
            let _ = GdipAddPathBezier(body, -11.0, -4.0, -9.0, -6.0, 10.0, -6.0, 13.0, -2.0);
            let _ = GdipClosePathFigure(body);
            all.push(body);

            let mut key: *mut GpPath = std::ptr::null_mut();
            let _ = GdipCreatePath(FillModeAlternate, &mut key);
            let _ = GdipAddPathLine(key, -3.0, 6.0, -3.0, 10.0);
            let _ = GdipStartPathFigure(key);
            let _ = GdipAddPathEllipse(key, -3.0 - w, 10.0, w, 4.4);
            let _ = GdipStartPathFigure(key);
            let _ = GdipAddPathEllipse(key, -3.0, 10.0, w, 4.4);
            all.push(key);

            let ear = make_oval_path(3.5, 6.0, 3.6, 3.8);
            all.push(ear);
            edge(&[tail, body, ear, key]);
            line(tail, "E58B98", 1.8, 1.0);
            line(key, "D9A02B", 1.7, 1.0);
            fill(body, "9AA6B5");
            fill(ear, "B9C3CF");
            for (ox, oy, rx, ry, col) in [
                (3.7, 5.8, 2.0, 2.2, "F0A9B4"),
                (8.0, 1.6, 1.2, 1.4, "1D1D1F"),
                (13.0, -1.6, 1.4, 1.3, "E58B98"),
            ] {
                let ov = make_oval_path(ox, oy, rx, ry);
                all.push(ov);
                fill(ov, col);
            }
        }
        Plaything::Feather => {
            let f = sin(t * 11.0) * 0.06;
            let turns = [-0.62 - f, 0.62 + f, 0.0];
            let mut l = Vec::new();
            for i in 0..3 {
                let n = if i == 2 { 19.0 } else { 15.0 };
                let mut p: *mut GpPath = std::ptr::null_mut();
                let _ = GdipCreatePath(FillModeAlternate, &mut p);
                let _ = GdipAddPathBezier(p, 0.0, 0.0, -6.5, -n * 0.35, -4.0, -n * 0.9, 0.0, -n);
                let _ = GdipAddPathBezier(p, 0.0, -n, 4.0, -n * 0.9, 6.5, -n * 0.35, 0.0, 0.0);
                let _ = GdipClosePathFigure(p);
                let mut m: *mut GpMatrix = std::ptr::null_mut();
                let _ = GdipCreateMatrix(&mut m);
                let _ = GdipRotateMatrix(m, turns[i] * 57.29578, MatrixOrderPrepend);
                let _ = GdipTransformPath(p, m);
                let _ = GdipDeleteMatrix(m);
                all.push(p);
                l.push(p);
            }
            let bead = make_oval_path(0.0, 0.0, 2.8, 2.8);
            all.push(bead);
            edge(&[l[0], l[1], l[2], bead]);
            let cols = ["37A6A0", "F0A33A", "E0567A"];
            for i in 0..3 {
                fill(l[i], cols[i]);
            }
            for q in turns {
                let mut p: *mut GpPath = std::ptr::null_mut();
                let _ = GdipCreatePath(FillModeAlternate, &mut p);
                let _ = GdipAddPathLine(p, 0.0, 0.0, sin(q) * 11.0, -cos(q) * 11.0);
                all.push(p);
                line(p, "FFFFFF", 0.9, 0.7);
            }
            fill(bead, "7A4B2E");
        }
        Plaything::Fish => {
            let w = sin(t * 13.0) * 2.0;
            let mut fin: *mut GpPath = std::ptr::null_mut();
            let _ = GdipCreatePath(FillModeAlternate, &mut fin);
            let _ = GdipAddPathLine(fin, -8.0, 0.0, -16.5, 6.5 + w);
            add_bow(fin, -16.5, 6.5 + w, -12.5, w, -16.5, -6.5 + w);
            let _ = GdipClosePathFigure(fin);
            all.push(fin);

            let mut body: *mut GpPath = std::ptr::null_mut();
            let _ = GdipCreatePath(FillModeAlternate, &mut body);
            let _ = GdipAddPathBezier(body, 14.0, 0.0, 8.0, 10.5, -4.0, 9.0, -10.0, 0.0);
            let _ = GdipAddPathBezier(body, -10.0, 0.0, -4.0, -9.0, 8.0, -10.5, 14.0, 0.0);
            let _ = GdipClosePathFigure(body);
            all.push(body);

            edge(&[fin, body]);
            fill(fin, "F08A4B");
            fill(body, "4FA9D8");
            for x in [-4.5f32, -0.5, 3.5] {
                let a = make_arc_path(x, 4.6, x + 2.6, 0.0, x, -4.6);
                all.push(a);
                line(a, "FFFFFF", 1.2, 0.75);
            }
            let mut eye: *mut GpPath = std::ptr::null_mut();
            let _ = GdipCreatePath(FillModeAlternate, &mut eye);
            let _ = GdipAddPathLine(eye, 7.6, 3.0, 10.0, 0.6);
            let _ = GdipStartPathFigure(eye);
            let _ = GdipAddPathLine(eye, 10.0, 3.0, 7.6, 0.6);
            all.push(eye);
            line(eye, "1D1D1F", 1.1, 1.0);
        }
        _ => {
            let k = model::accent_hex();
            let o = make_oval_path(0.0, 0.0, 8.5, 8.5);
            all.push(o);
            let mut end: *mut GpPath = std::ptr::null_mut();
            let _ = GdipCreatePath(FillModeAlternate, &mut end);
            let _ = GdipAddPathBezier(end, 6.0, -6.0, 10.0, -11.0, 12.0, -1.0, 17.0, -5.0);
            all.push(end);
            edge(&[o, end]);
            line(end, k, 1.5, 1.0);
            fill(o, k);
            let mut st = 0u32;
            let _ = GdipSaveGraphics(g, &mut st);
            let _ = GdipSetClipPath(g, o, CombineModeIntersect);
            for (ax, ay, bx, by, cx, cy) in [
                (-2.0, -8.0, -6.0, -1.0, -1.0, 8.0),
                (2.0, -8.0, -1.0, -1.0, 4.0, 7.0),
            ] {
                let q = make_arc_path(ax, ay, bx, by, cx, cy);
                all.push(q);
                line(q, "000000", 1.0, 0.25);
            }
            for (ax, ay, bx, by, cx, cy) in [
                (-8.0, 3.0, 1.0, 8.0, 8.0, 1.0),
                (-8.0, -1.0, 1.0, 4.0, 8.0, -2.0),
                (-7.0, -5.0, 1.0, 0.0, 7.0, -5.0),
            ] {
                let q = make_arc_path(ax, ay, bx, by, cx, cy);
                all.push(q);
                line(q, "FFFFFF", 1.0, 0.6);
            }
            let _ = GdipRestoreGraphics(g, st);
        }
    }
    for p in all {
        let _ = GdipDeletePath(p);
    }
}

unsafe fn draw_toys(g: *mut GpGraphics, a: &Animator) {
    let s = a.toy.at(a.toy_time);
    let h = a.heading;
    let k = a.toy_show;
    let on = |v: V3| -> GpPointF {
        GpPointF {
            X: 120.0 + v.x * cos(h) - v.y * sin(h),
            Y: 58.0 + (v.x * sin(h) + v.y * cos(h)) * 0.42 + v.z * 0.9075,
        }
    };
    let p = on(s.p);
    let low = on(V3::new(s.p.x, s.p.y, 0.0));
    let far = max(0.4, 1.0 - s.p.z / 90.0);
    let w = if a.toy == Plaything::Fish { 26.0 } else { 19.0 };
    let sh_br = make_solid_brush(((clamp01(0.15 * k * far) * 255.0) as u32) << 24);
    let _ = GdipFillEllipse(g, sh_br as *mut GpBrush, low.X - w / 2.0 * far + 2.0, low.Y - 4.0, w * far, 6.5 * far);
    let _ = GdipDeleteBrush(sh_br as *mut GpBrush);

    if a.toy == Plaything::Feather {
        let top = GpPointF {
            X: 120.0 + (p.X - 120.0) * 0.45,
            Y: Rig::CANVAS_H - 4.0,
        };
        let q_pt = |q: f32| GpPointF {
            X: p.X + (top.X - p.X) * q * q,
            Y: p.Y + (top.Y - p.Y) * q,
        };
        for i in 0..14 {
            let a0 = q_pt(i as f32 / 14.0);
            let a1 = q_pt((i + 1) as f32 / 14.0);
            let alpha = clamp01((1.0 - i as f32 / 14.0) * 0.9 * k) as f64;
            let pen = make_round_pen(Style::argb("8A6A5A", alpha), 1.3);
            let _ = GdipDrawLine(g, pen, a0.X, a0.Y, a1.X, a1.Y);
            let _ = GdipDeletePen(pen);
        }
    }
    if k < 0.02 {
        return;
    }
    let mut st = 0u32;
    let _ = GdipSaveGraphics(g, &mut st);
    let _ = GdipTranslateWorldTransform(g, p.X, p.Y, MatrixOrderPrepend);
    let _ = GdipScaleWorldTransform(g, k * if s.back { -1.0 } else { 1.0 }, k, MatrixOrderPrepend);
    let _ = GdipRotateWorldTransform(
        g,
        s.turn * (if cos(h) <= 0.0 { -1.0 } else { 1.0 }) * 57.29578,
        MatrixOrderPrepend,
    );
    paint_toy(a.toy, g, a.toy_time);
    let _ = GdipRestoreGraphics(g, st);
}

pub unsafe fn draw_effects(g: *mut GpGraphics, a: &Animator, f: &RigFrame, s: &Style, bones: bool) {
    let t = a.t;
    let hx = f.head.x;
    let hy = f.head.y;
    let top = f.ear_top.y;
    let accent = Style::argb(&s.accent, 1.0);
    if a.toy_show > 0.02 {
        draw_toys(g, a);
    }
    match a.act {
        Act::LeftPaw | Act::RightPaw | Act::BothPaws => {
            let k = (t - 0.09) / 0.3;
            if k > 0.0 && k < 1.0 {
                let way = ((a.heading as f64).sin() * 0.42).atan2((a.heading as f64).cos());
                for i in -2..=2 {
                    let q = way + i as f64 * 0.5;
                    let r0 = 9.0 + 7.0 * k;
                    let r1 = r0 + 7.0 * (1.0 - k * 0.6);
                    let ux = q.cos() as f32;
                    let uy = q.sin() as f32 * 0.75;
                    let pts = [
                        GpPointF { X: f.paw.x + ux * r0, Y: f.paw.y + uy * r0 },
                        GpPointF { X: f.paw.x + ux * r1, Y: f.paw.y + uy * r1 },
                    ];
                    draw_lines(g, &pts, grey_argb(0.1, (1.0 - k) as f64), 1.7, Some(fade_argb(WHITE_HALO, 0.8 * (1.0 - k) as f64)));
                }
            }
        }
        Act::Sleep if t > 1.2 => {
            for i in 0..3 {
                let k = ((t - 1.2) / 2.7 + i as f32 / 3.0) % 1.0;
                draw_text(
                    g,
                    "Z",
                    hx + 12.0 + 17.0 * k + (k as f64 * 7.0).sin() as f32 * 2.0,
                    top + 2.0 + 36.0 * k,
                    9.0 + 9.0 * k,
                    grey_argb(0.15, (k as f64 * 6.0).min(1.0) * (1.0 - k as f64)),
                    Some(WHITE_HALO),
                    0.15,
                );
            }
        }
        Act::Meow => {
            let pop = (t / 0.13).min(1.0);
            let fade = ((t - 0.88) / 0.22).max(0.0);
            let size = 0.97 * (if pop < 1.0 { pop * 1.12 } else { 1.0 }) * (1.0 - fade * 0.35);
            let al = (1.0 - fade) as f64;
            if size > 0.05 {
                let left = if (a.heading as f64).cos() > 0.2 { 1.0f32 } else { -1.0f32 };
                let says = s.says();
                let w = (measure_text_width(&says, 23.0) + 28.0).max(60.0);
                let half = w / 2.0 * size;
                let x = (hx + left * 26.0).max(half + 4.0).min(Rig::CANVAS_W - half - 4.0);
                let y = (top + 24.0).min(Rig::CANVAS_H - 21.0);
                let mut st = 0u32;
                let _ = GdipSaveGraphics(g, &mut st);
                let _ = GdipTranslateWorldTransform(g, x, y, MatrixOrderPrepend);
                let _ = GdipScaleWorldTransform(g, size, size, MatrixOrderPrepend);
                for (dx, dy, r) in [(-left * 14.0, -24.0f32, 4.2f32), (-left * 18.0, -32.0, 2.6)] {
                    draw_oval(g, dx - r, dy - r * 0.85, 2.0 * r, 1.7 * r, 2.0, al);
                }
                let _ = GdipRotateWorldTransform(
                    g,
                    ((t as f64 * 18.0).sin() as f32 * 0.02 + 0.02) * 57.3,
                    MatrixOrderPrepend,
                );
                draw_oval(g, -w / 2.0, -17.0, w, 34.0, 3.0, al);
                draw_text(g, &says, 0.0, 0.0, 23.0, grey_argb(0.04, al), None, 0.03);
                let _ = GdipRestoreGraphics(g, st);
            }
        }
        Act::Purr => {
            for i in 0..4 {
                let k = t / 1.5 - i as f32 * 0.16;
                if k <= 0.0 || k >= 1.0 {
                    continue;
                }
                draw_heart(
                    g,
                    hx + (if i % 2 == 0 { 1.0 } else { -1.0 }) * (17.0 + i as f32 * 4.0)
                        + (k as f64 * 8.0).sin() as f32 * 2.0,
                    top - 8.0 + 34.0 * k,
                    5.5 + (i % 3) as f32 * 1.6,
                    fade_argb(accent, (1.0 - k * k) as f64),
                    fade_argb(WHITE_HALO, (1.0 - k * k) as f64),
                );
            }
            let v = (t as f64 * 45.0).sin() as f32;
            for side in [-1.0f32, 1.0f32] {
                for i in 0..2 {
                    let x = 120.0 + side * ((if i == 0 { 46.0 } else { 51.0 }) + v);
                    let c = x + side * 10.0 / 3.0;
                    let pen = make_round_pen(grey_argb(0.45, if i == 0 { 0.75 } else { 0.35 }), 1.6);
                    let _ = GdipDrawBezier(g, pen, x, 82.0, c, 89.3, c, 96.7, x, 104.0);
                    let _ = GdipDeletePen(pen);
                }
            }
        }
        Act::Fall if t > 0.8 => {
            let fade = ((t as f64 - 0.8) * 5.0).min(1.0) * ((2.6 - t as f64) * 4.0).max(0.0).min(1.0);
            for i in 0..5 {
                let q = i as f64 / 5.0 * 2.0 * std::f64::consts::PI + t as f64 * 4.0;
                draw_star(
                    g,
                    hx + q.cos() as f32 * 23.0,
                    hy + 27.0 + q.sin() as f32 * 7.0,
                    4.2 - q.sin() as f32,
                    fade_argb(accent, fade),
                    fade_argb(WHITE_HALO, fade),
                );
            }
        }
        _ => {}
    }

    if !bones {
        return;
    }
    let cols = ["E8536B", "4FB3E0", "E8536B", "4FB3E0", "9A6BE8", "E5B437", "62D08C", "62D08C"];
    let white_br = make_solid_brush(0xFFFF_FFFF);
    for (i, bone) in f.bones.iter().enumerate() {
        let col = Style::argb(cols[i % 8], 1.0);
        let pts: Vec<GpPointF> = bone.iter().map(|p| GpPointF { X: p.x, Y: p.y }).collect();
        draw_lines(g, &pts, col, 1.3, None);
        let mut pen: *mut GpPen = std::ptr::null_mut();
        let _ = GdipCreatePen1(col, 0.7, UnitWorld, &mut pen);
        for q in &pts {
            let _ = GdipFillEllipse(g, white_br as *mut GpBrush, q.X - 1.5, q.Y - 1.5, 3.0, 3.0);
            let _ = GdipDrawEllipse(g, pen, q.X - 1.5, q.Y - 1.5, 3.0, 3.0);
        }
        let _ = GdipDeletePen(pen);
    }
    let _ = GdipDeleteBrush(white_br as *mut GpBrush);
}

// ---- ColorText via Direct2D + DirectWrite for Emoji ----
fn draw_color_emoji(to: &mut Surface, text: &str, size: f32) {
    unsafe {
        let Ok(d2): Result<ID2D1Factory, _> = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) else {
            return;
        };
        let Ok(dw): Result<IDWriteFactory, _> = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) else {
            return;
        };
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        let Ok(rt) = d2.CreateDCRenderTarget(&props) else {
            return;
        };
        let rc = RECT {
            left: 0,
            top: 0,
            right: to.w,
            bottom: to.h,
        };
        if rt.BindDC(to.dc, &rc).is_err() {
            return;
        }
        let fam = wide_null("Segoe UI Emoji");
        let loc = wide_null("en-us");
        let Ok(fmt) = dw.CreateTextFormat(
            PCWSTR(fam.as_ptr()),
            None,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            PCWSTR(loc.as_ptr()),
        ) else {
            return;
        };
        let _ = fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
        let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        let black = D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };
        let Ok(rt_base): Result<ID2D1RenderTarget, _> = rt.cast() else {
            return;
        };
        let Ok(brush) = rt_base.CreateSolidColorBrush(&black, None) else {
            return;
        };
        let box_rc = D2D_RECT_F {
            left: -100.0,
            top: 0.0,
            right: to.w as f32 + 100.0,
            bottom: to.h as f32,
        };
        let txt: Vec<u16> = text.encode_utf16().collect();
        rt.BeginDraw();
        rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));
        rt.DrawText(
            &txt,
            &fmt,
            &box_rc,
            &brush,
            D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
            DWRITE_MEASURING_MODE_NATURAL,
        );
        let _ = rt.EndDraw(None, None);
        Surface::gdi_flush();
    }
}

// ---- Sticker Cache ----
struct StickerEntry {
    bmp: *mut GpBitmap,
    _pixels: Vec<u8>,
}
unsafe impl Send for StickerEntry {}
impl Drop for StickerEntry {
    fn drop(&mut self) {
        unsafe {
            if !self.bmp.is_null() {
                let _ = GdipDisposeImage(self.bmp as *mut GpImage);
            }
        }
    }
}

static STICKER_CACHE: OnceLock<Mutex<(HashMap<String, StickerEntry>, Option<String>)>> = OnceLock::new();

fn sticker_cache() -> &'static Mutex<(HashMap<String, StickerEntry>, Option<String>)> {
    STICKER_CACHE.get_or_init(|| Mutex::new((HashMap::new(), None)))
}

unsafe fn make_sticker(s: &Style, store_folder: &Path) -> StickerEntry {
    ensure_gdiplus();
    const N: i32 = 360;
    let pixels = vec![0u8; (N * N * 4) as usize];
    let mut out_bmp: *mut GpBitmap = std::ptr::null_mut();
    let _ = GdipCreateBitmapFromScan0(N, N, N * 4, PIXEL_FORMAT_32BPP_PARGB, Some(pixels.as_ptr()), &mut out_bmp);

    if let Ok(mut art) = Surface::new(N, N, false) {
        art.clear();
        let mut done = false;
        if let Some(ref img_name) = s.image_file {
            if let Some(fname) = Path::new(img_name).file_name() {
                let full = store_folder.join(fname);
                if full.exists() {
                    let wpath = wide_null(&full.to_string_lossy());
                    let mut img: *mut GpImage = std::ptr::null_mut();
                    if GdipLoadImageFromFile(PCWSTR(wpath.as_ptr()), &mut img) == Status(0) && !img.is_null() {
                        let mut iw = 0u32;
                        let mut ih = 0u32;
                        let _ = GdipGetImageWidth(img, &mut iw);
                        let _ = GdipGetImageHeight(img, &mut ih);
                        if iw > 0 && ih > 0 {
                            let k = (300.0 / iw as f32).min(300.0 / ih as f32);
                            let w = iw as f32 * k;
                            let h = ih as f32 * k;
                            let mut q: *mut GpGraphics = std::ptr::null_mut();
                            let _ = GdipCreateFromHDC(art.dc, &mut q);
                            let _ = GdipSetInterpolationMode(q, InterpolationModeHighQualityBicubic);
                            let _ = GdipDrawImageRect(q, img, 180.0 - w / 2.0, 330.0 - h, w, h);
                            let _ = GdipDeleteGraphics(q);
                            done = true;
                        }
                        let _ = GdipDisposeImage(img);
                    }
                }
            }
        }
        if !done {
            let em = if s.emoji.is_empty() { "\u{1F43E}" } else { &s.emoji };
            draw_color_emoji(&mut art, em, 230.0);
        }

        let mut art_bmp: *mut GpBitmap = std::ptr::null_mut();
        let _ = GdipCreateBitmapFromScan0(N, N, N * 4, PIXEL_FORMAT_32BPP_PARGB, Some(art.bits as *const u8), &mut art_bmp);
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        let _ = GdipGetImageGraphicsContext(out_bmp as *mut GpImage, &mut g);

        let (er, eg, eb) = Style::parse_rgb(&s.outline);
        let width = 10.0 * s.outline_width;
        let cm = ColorMatrix {
            m: [
                0.0, 0.0, 0.0, 0.0, 0.0,
                0.0, 0.0, 0.0, 0.0, 0.0,
                0.0, 0.0, 0.0, 0.0, 0.0,
                0.0, 0.0, 0.0, 1.0, 0.0,
                er as f32 / 255.0, eg as f32 / 255.0, eb as f32 / 255.0, 0.0, 1.0,
            ],
        };
        let mut attr: *mut GpImageAttributes = std::ptr::null_mut();
        let _ = GdipCreateImageAttributes(&mut attr);
        let _ = GdipSetImageAttributesColorMatrix(attr, ColorAdjustTypeDefault, true, &cm, std::ptr::null(), ColorMatrixFlagsDefault);
        for i in 0..32 {
            let q = i as f64 / 32.0 * 2.0 * std::f64::consts::PI;
            let x = q.cos() as f32 * width;
            let y = q.sin() as f32 * width;
            let pts = [
                GpPointF { X: x, Y: y },
                GpPointF { X: x + N as f32, Y: y },
                GpPointF { X: x, Y: y + N as f32 },
            ];
            let _ = GdipDrawImagePointsRect(
                g,
                art_bmp as *mut GpImage,
                pts.as_ptr(),
                3,
                0.0,
                0.0,
                N as f32,
                N as f32,
                UnitPixel,
                attr,
                0,
                std::ptr::null_mut(),
            );
        }
        let _ = GdipDisposeImageAttributes(attr);
        let _ = GdipDrawImageRectI(g, art_bmp as *mut GpImage, 0, 0, N, N);
        let _ = GdipDeleteGraphics(g);
        let _ = GdipDisposeImage(art_bmp as *mut GpImage);
    }

    StickerEntry {
        bmp: out_bmp,
        _pixels: pixels,
    }
}

unsafe fn use_sticker<F: FnOnce(*mut GpImage)>(s: &Style, store_folder: &Path, f: F) {
    let key = format!(
        "{}|{}|{}|{}",
        s.emoji,
        s.image_file.as_deref().unwrap_or(""),
        s.outline,
        s.outline_width
    );
    let mut guard = sticker_cache().lock().unwrap();
    if !guard.0.contains_key(&key) {
        if guard.0.len() >= 8 {
            let keep_key = guard.1.clone();
            guard.0.retain(|k, _| keep_key.as_deref() == Some(k.as_str()));
        }
        let entry = make_sticker(s, store_folder);
        guard.0.insert(key.clone(), entry);
    }
    guard.1 = Some(key.clone());
    if let Some(entry) = guard.0.get(&key) {
        f(entry.bmp as *mut GpImage);
    }
}

unsafe fn draw_sticker_live(g: *mut GpGraphics, a: &Animator, s: &Style, store_folder: &Path) {
    let t = a.t as f64;
    let time = a.time as f64;
    let w = a.phase as f64 * 2.0 * std::f64::consts::PI;
    let left = if (a.heading as f64).cos() <= 0.0 { 1.0 } else { -1.0 };
    let (mut x, mut y, mut rot, mut sx, mut sy) = (0.0, 0.0, 0.0, 1.0, 1.0);
    match a.act {
        Act::Walk | Act::Drag => {
            y = w.sin().abs() * 9.0;
            rot = w.sin() * 0.12;
            sy = 1.0 + (w * 2.0).sin() * 0.05;
            sx = 2.0 - sy;
        }
        Act::Run => {
            y = w.sin().abs() * 16.0;
            rot = left * 0.2 + w.sin() * 0.08;
            sy = 1.0 + w.sin().abs() * 0.1;
            sx = 2.0 - sy;
        }
        Act::LeftPaw | Act::RightPaw | Act::BothPaws => {
            let k = if t < 0.07 { t / 0.07 } else { (1.0 - (t - 0.07) / 0.3).max(0.0) };
            sy = 1.0 - 0.25 * k;
            sx = 1.0 + 0.2 * k;
            rot = left * 0.18 * k;
        }
        Act::Fall => {
            rot = if t < 0.8 {
                t / 0.8 * 4.0 * std::f64::consts::PI
            } else {
                std::f64::consts::PI * 0.5 * left * ((2.6 - t) * 3.0).clamp(0.0, 1.0)
            };
            y = if t < 0.8 { 8.0 } else { 0.0 };
        }
        Act::Purr => {
            rot = (time * 12.0).sin() * 0.12;
            x = (time * 40.0).sin() * 0.8;
        }
        Act::Roll => {
            rot = a.roll_angle as f64 * left;
        }
        Act::Sleep => {
            let k = (t * 2.0).min(1.0);
            sy = 1.0 - 0.28 * k + (time * 1.6).sin() * 0.03;
            sx = 1.0 + 0.14 * k;
        }
        Act::Meow => {
            sy = 1.0 + (t.min(1.0) * std::f64::consts::PI).sin() * 0.14;
            sx = 2.0 - sy;
        }
        Act::Stretch | Act::Wake => {
            sx = 1.0 + (t.min(1.0) * std::f64::consts::PI).sin() * 0.22;
            sy = 2.0 - sx;
        }
        Act::Loading => {
            rot = (time * 3.0).sin() * 0.15;
        }
        Act::Play => {
            rot = left * 0.08 + (time * 8.0).sin() * 0.1;
            y = (time * 4.0).sin().abs() * 7.0;
            sy = 1.0 + (time * 8.0).sin() * 0.05;
            sx = 2.0 - sy;
        }
        _ => {
            sy = 1.0 + (time * 2.4).sin() * 0.025;
            sx = 2.0 - sy;
        }
    }
    const D: f32 = 78.0;
    let spin = matches!(a.act, Act::Roll | Act::Fall);
    let foot = if spin {
        0.5
    } else if s.image_file.is_none() {
        0.2
    } else {
        0.08
    };
    let sh = make_solid_brush(0x2100_0000);
    let _ = GdipFillEllipse(g, sh as *mut GpBrush, 122.0 - 28.0 * sx as f32, 50.0, 60.0 * sx as f32, 16.0);
    let _ = GdipDeleteBrush(sh as *mut GpBrush);

    let mut st = 0u32;
    let _ = GdipSaveGraphics(g, &mut st);
    let _ = GdipTranslateWorldTransform(
        g,
        120.0 + x as f32,
        58.0 + y as f32 + if spin { D * 0.42 } else { 0.0 },
        MatrixOrderPrepend,
    );
    let _ = GdipRotateWorldTransform(g, (rot * 57.29578) as f32, MatrixOrderPrepend);
    let _ = GdipScaleWorldTransform(g, sx as f32, sy as f32, MatrixOrderPrepend);
    use_sticker(s, store_folder, |img| {
        let px = -D / 2.0;
        let py = -D * foot;
        let pts = [
            GpPointF { X: px, Y: py + D },
            GpPointF { X: px + D, Y: py + D },
            GpPointF { X: px, Y: py },
        ];
        let _ = GdipDrawImagePointsRect(
            g,
            img,
            pts.as_ptr(),
            3,
            0.0,
            0.0,
            360.0,
            360.0,
            UnitPixel,
            std::ptr::null(),
            0,
            std::ptr::null_mut(),
        );
    });
    let _ = GdipRestoreGraphics(g, st);
}

pub fn frame_pose(a: &Animator, s: &Style) -> Pose {
    if s.is_lyutsik() {
        Rig::lyutsik_pose(a.pose, a.act, a.t, a.toy_show)
    } else {
        a.pose
    }
}

/// Renders one live frame to `to`, reusing `frame` to avoid heap allocations in the hot loop.
pub fn render_live(
    to: &mut Surface,
    a: &Animator,
    s: &Style,
    scale: f32,
    ox: f32,
    oy: f32,
    bones: bool,
    frame: &mut RigFrame,
    store_folder: &Path,
) -> Result<(), String> {
    let pic = s.animal == Animal::Picture;
    let spinner = if a.act == Act::Loading { frac(a.time * 1.1) } else { -1.0 };
    Rig::build(frame_pose(a, s), s, a.heading + a.spin(), a.eyes(), spinner, a.time, 1.0, frame, bones);
    if pic {
        to.clear();
    } else {
        let mut r = Renderer::shared().lock().unwrap();
        r.draw(frame, to, scale, ox, oy)?;
    }
    if !pic && !bones && !effects_active(a) {
        return Ok(());
    }
    to.painted = RectI::from_xywh(0, 0, to.w, to.h);
    ensure_gdiplus();
    unsafe {
        let mut bmp: *mut GpBitmap = std::ptr::null_mut();
        let _ = GdipCreateBitmapFromScan0(
            to.w,
            to.h,
            to.w * 4,
            PIXEL_FORMAT_32BPP_PARGB,
            Some(to.bits as *const u8),
            &mut bmp,
        );
        if !bmp.is_null() {
            let mut g: *mut GpGraphics = std::ptr::null_mut();
            let _ = GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g);
            if !g.is_null() {
                setup_graphics(g, to.h, scale, ox, oy);
                if pic {
                    draw_sticker_live(g, a, s, store_folder);
                }
                draw_effects(g, a, frame, s, bones && !pic);
                let _ = GdipDeleteGraphics(g);
            }
            let _ = GdipDisposeImage(bmp as *mut GpImage);
        }
    }
    Ok(())
}

/// Renders the interactive Yarn ball into `to` (matching `Yarn.Paint()`).
pub fn paint_yarn_ball(to: &mut Surface, s_scale: f64, spin: f64, red: bool) {
    ensure_gdiplus();
    to.clear();
    unsafe {
        let mut bmp: *mut GpBitmap = std::ptr::null_mut();
        let _ = GdipCreateBitmapFromScan0(
            to.w,
            to.h,
            to.w * 4,
            PIXEL_FORMAT_32BPP_PARGB,
            Some(to.bits as *const u8),
            &mut bmp,
        );
        if bmp.is_null() {
            return;
        }
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        let _ = GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g);
        if g.is_null() {
            let _ = GdipDisposeImage(bmp as *mut GpImage);
            return;
        }
        setup_graphics(g, to.h, s_scale as f32, 0.0, 0.0);
        const R: f32 = 16.0;
        let gold_argb = Style::argb(if red { "C23A54" } else { "E5B437" }, 1.0);
        let dark_argb = Style::argb(if red { "8E2239" } else { "B98A1E" }, 1.0);
        let gold = make_solid_brush(gold_argb);
        let ground = make_solid_brush(0x2400_0000);
        let white_br = make_solid_brush(0xFFFF_FFFF);
        let white_pen = make_round_pen(0xFFFF_FFFF, 4.6);
        let thread_pen = make_round_pen(gold_argb, 2.0);
        let mut dark_pen: *mut GpPen = std::ptr::null_mut();
        let _ = GdipCreatePen1(dark_argb, 1.1, UnitWorld, &mut dark_pen);

        let _ = GdipFillEllipse(g, ground as *mut GpBrush, 20.0, 11.0, 34.0, 11.0);
        let _ = GdipDrawBezier(g, white_pen, 38.0, 18.0, 48.0, 8.0, 52.0, 22.0, 61.0, 15.0);
        let _ = GdipFillEllipse(
            g,
            white_br as *mut GpBrush,
            32.0 - R - 1.8,
            32.0 - R - 1.8,
            2.0 * R + 3.6,
            2.0 * R + 3.6,
        );
        let _ = GdipDrawBezier(g, thread_pen, 38.0, 18.0, 48.0, 8.0, 52.0, 22.0, 61.0, 15.0);
        let _ = GdipFillEllipse(g, gold as *mut GpBrush, 32.0 - R, 32.0 - R, 2.0 * R, 2.0 * R);

        let mut clip: *mut GpPath = std::ptr::null_mut();
        let _ = GdipCreatePath(FillModeAlternate, &mut clip);
        let _ = GdipAddPathEllipse(clip, 32.0 - R + 0.4, 32.0 - R + 0.4, 2.0 * R - 0.8, 2.0 * R - 0.8);
        let _ = GdipSetClipPath(g, clip, CombineModeIntersect);

        for (turn, lines) in [(0.5f64, 5), (-1.0, 4), (2.2, 4)] {
            let mut st = 0u32;
            let _ = GdipSaveGraphics(g, &mut st);
            let _ = GdipTranslateWorldTransform(g, 32.0, 32.0, MatrixOrderPrepend);
            let _ = GdipRotateWorldTransform(g, ((turn - spin) * 57.29578) as f32, MatrixOrderPrepend);
            for i in 0..lines {
                let q = 3.0 + i as f32 * 3.2;
                let _ = GdipDrawBezier(
                    g,
                    dark_pen,
                    -R,
                    q - 5.0,
                    -R / 3.0,
                    q + 3.0,
                    R * 0.23,
                    q + 3.7,
                    R * 0.7,
                    q - 3.0,
                );
            }
            let _ = GdipRestoreGraphics(g, st);
        }

        let _ = GdipDeletePath(clip);
        let _ = GdipDeletePen(dark_pen);
        let _ = GdipDeletePen(thread_pen);
        let _ = GdipDeletePen(white_pen);
        let _ = GdipDeleteBrush(white_br as *mut GpBrush);
        let _ = GdipDeleteBrush(ground as *mut GpBrush);
        let _ = GdipDeleteBrush(gold as *mut GpBrush);
        let _ = GdipDeleteGraphics(g);
        let _ = GdipDisposeImage(bmp as *mut GpImage);
    }
}

/// Renders a head HICON for the system tray (matching `Still.Head`).
pub fn render_head_hicon(s: &Style, px: i32, store_folder: &Path) -> Option<HICON> {
    ensure_gdiplus();
    let px = px.max(16);
    if s.animal == Animal::Picture {
        let pixels = vec![0u8; (px * px * 4) as usize];
        unsafe {
            let mut bmp: *mut GpBitmap = std::ptr::null_mut();
            let _ = GdipCreateBitmapFromScan0(px, px, px * 4, PIXEL_FORMAT_32BPP_PARGB, Some(pixels.as_ptr()), &mut bmp);
            let mut g: *mut GpGraphics = std::ptr::null_mut();
            let _ = GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g);
            let _ = GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
            use_sticker(s, store_folder, |img| {
                let _ = GdipDrawImageRectI(g, img, 0, 0, px, px);
            });
            let _ = GdipDeleteGraphics(g);
            let mut hicon = HICON::default();
            let ok = GdipCreateHICONFromBitmap(bmp, &mut hicon) == Status(0);
            let _ = GdipDisposeImage(bmp as *mut GpImage);
            return if ok { Some(hicon) } else { None };
        }
    }

    let side = if s.animal == Animal::Bunny { 106.0 } else { 78.0 };
    let scale = px as f32 / side + 0.0001;
    let ox = 120.0 - side / 2.0;
    let oy = 92.0;
    let mut a = Animator::new();
    a.heading = -1.75;
    a.play(Act::Sit, true);
    a.seek(0.0);
    a.pose.head_pitch = 0.3;
    a.pose.head_roll = 0.1;
    a.pose.eye_open = 1.0;
    a.pose.ear_back = 0.0;

    let mut surf = Surface::new(px, px, false).ok()?;
    let mut frame = RigFrame::new();
    Rig::build(frame_pose(&a, s), s, a.heading, a.eyes(), -1.0, 0.0, 0.0, &mut frame, false);
    {
        let mut r = Renderer::shared().lock().unwrap();
        r.draw(&frame, &mut surf, scale, ox, oy).ok()?;
    }
    unsafe {
        let mut bmp: *mut GpBitmap = std::ptr::null_mut();
        let _ = GdipCreateBitmapFromScan0(px, px, px * 4, PIXEL_FORMAT_32BPP_PARGB, Some(surf.bits as *const u8), &mut bmp);
        let mut hicon = HICON::default();
        let ok = GdipCreateHICONFromBitmap(bmp, &mut hicon) == Status(0);
        let _ = GdipDisposeImage(bmp as *mut GpImage);
        if ok { Some(hicon) } else { None }
    }
}

/// Renders a round badge HBITMAP for tray menu thumbnails (matching `Still.Badge` / `Studio.ThumbPicture`).
pub fn render_badge_hbitmap(s: &Style, px: i32, store_folder: &Path) -> Option<HBITMAP> {
    ensure_gdiplus();
    let pixels = vec![0u8; (px * px * 4) as usize];
    unsafe {
        let mut bmp: *mut GpBitmap = std::ptr::null_mut();
        let _ = GdipCreateBitmapFromScan0(px, px, px * 4, PIXEL_FORMAT_32BPP_PARGB, Some(pixels.as_ptr()), &mut bmp);
        let mut g: *mut GpGraphics = std::ptr::null_mut();
        let _ = GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g);
        let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        let _ = GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
        let _ = GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        let bg_hex = if model::RED_THEME.load(std::sync::atomic::Ordering::Relaxed) { "D9566D" } else { "F3CB57" };
        let bg = make_solid_brush(Style::argb(bg_hex, 1.0));
        let _ = GdipFillEllipse(g, bg as *mut GpBrush, 0.0, 0.0, px as f32, px as f32);
        let _ = GdipDeleteBrush(bg as *mut GpBrush);

        if s.animal == Animal::Picture {
            use_sticker(s, store_folder, |img| {
                let p = px as f32;
                let _ = GdipDrawImageRect(g, img, p * 0.12, p * 0.12, p * 0.76, p * 0.76);
            });
        } else {
            let side = if s.animal == Animal::Bunny { 124.0 } else { 96.0 };
            let oy = if s.animal == Animal::Bunny { 78.0 } else { 74.0 };
            let scale = px as f32 / side + 0.0001;
            let ox = 120.0 - side / 2.0;
            let mut a = Animator::new();
            a.heading = -1.75;
            a.play(Act::Sit, true);
            a.seek(0.0);
            a.pose.head_pitch = 0.3;
            a.pose.head_roll = 0.1;
            a.pose.eye_open = 1.0;
            a.pose.ear_back = 0.0;
            a.pose.tail_side = 0.0;
            a.pose.tail_up = 0.0;
            if let Ok(mut surf) = Surface::new(px, px, false) {
                let mut frame = RigFrame::new();
                Rig::build(frame_pose(&a, s), s, a.heading, a.eyes(), -1.0, 0.0, 0.0, &mut frame, false);
                let ok = {
                    let mut r = Renderer::shared().lock().unwrap();
                    r.draw(&frame, &mut surf, scale, ox, oy).is_ok()
                };
                if ok {
                    let mut head_bmp: *mut GpBitmap = std::ptr::null_mut();
                    let _ = GdipCreateBitmapFromScan0(px, px, px * 4, PIXEL_FORMAT_32BPP_PARGB, Some(surf.bits as *const u8), &mut head_bmp);
                    let mut tex: *mut GpTexture = std::ptr::null_mut();
                    let _ = GdipCreateTexture(head_bmp as *mut GpImage, WrapModeTile, &mut tex);
                    let _ = GdipFillEllipse(g, tex as *mut GpBrush, 0.0, 0.0, px as f32, px as f32);
                    let _ = GdipDeleteBrush(tex as *mut GpBrush);
                    let _ = GdipDisposeImage(head_bmp as *mut GpImage);
                }
            }
        }
        let _ = GdipDeleteGraphics(g);
        let mut hbm = HBITMAP::default();
        let ok = GdipCreateHBITMAPFromBitmap(bmp, &mut hbm, 0) == Status(0);
        let _ = GdipDisposeImage(bmp as *mut GpImage);
        if ok { Some(hbm) } else { None }
    }
}

#[allow(dead_code)]
fn _unused_imports_guard(_: HDC, _: PWSTR, _: f32) -> f32 {
    let _ = GdipAddPathArc;
    PI
}
