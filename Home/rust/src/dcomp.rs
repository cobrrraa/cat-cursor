use crate::effects::{effects_active, frame_pose, render_live};
use crate::pose::{Act, Animator};
use crate::renderer::{GpuPrim, Renderer};
use crate::rig::{Rig, RigFrame};
use crate::style::{Animal, Style};
use crate::surface::Surface;
use std::ffi::c_void;
use std::path::Path;
use std::sync::OnceLock;
use windows::core::{w, Interface};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11PixelShader, ID3D11RenderTargetView,
    ID3D11Texture2D, ID3D11VertexShader,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionEffectGroup, IDCompositionTarget,
    IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIFactory2, IDXGISwapChain1, IDXGISwapChain2, DXGI_PRESENT,
    DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT,
    DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::WaitForSingleObjectEx;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SetWindowPos, ShowWindow,
    HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOSENDCHANGING, SWP_NOZORDER, SW_HIDE, SW_SHOWNOACTIVATE,
    WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const HTTRANSPARENT: isize = -1;
const MA_NOACTIVATE: isize = 3;

static DCOMP_CLASS_REGISTERED: OnceLock<()> = OnceLock::new();

fn hinstance() -> HINSTANCE {
    unsafe { GetModuleHandleW(None).unwrap_or_default().into() }
}

unsafe extern "system" fn dcomp_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE),
        WM_NCHITTEST => LRESULT(HTTRANSPARENT),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn ensure_dcomp_class() {
    DCOMP_CLASS_REGISTERED.get_or_init(|| unsafe {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(dcomp_wnd_proc),
            hInstance: hinstance(),
            lpszClassName: w!("CatCursorRustDComp"),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);
    });
}

/// Experimental Stage 8 DirectComposition renderer:
/// Direct3D 11 -> DXGI Composition Swap Chain (Flip Discard + Premultiplied Alpha) -> DirectComposition -> DWM.
/// Zero CPU readback on pure 3D frames!
pub struct DCompLayer {
    pub hwnd: HWND,
    pub software: bool,
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    cb_u: ID3D11Buffer,
    cb_p: ID3D11Buffer,
    dcomp: IDCompositionDevice,
    _target: IDCompositionTarget,
    visual: IDCompositionVisual,
    effect: IDCompositionEffectGroup,
    swap_chain: IDXGISwapChain1,
    rtv: ID3D11RenderTargetView,
    backbuffer: ID3D11Texture2D,
    waitable: HANDLE,
    pub w: i32,
    pub h: i32,
    last_x: i32,
    last_y: i32,
    last_opacity: f32,
    prim_scratch: [GpuPrim; 100],
    gdi_fallback: Option<Surface>,
}

impl DCompLayer {
    pub fn new(w: i32, h: i32) -> Result<Self, String> {
        ensure_dcomp_class();
        let w = w.max(2);
        let h = h.max(2);
        let ex = WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_LAYERED
            | WS_EX_TOPMOST
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | WS_EX_TRANSPARENT;
        let hwnd = unsafe {
            CreateWindowExW(
                ex,
                w!("CatCursorRustDComp"),
                w!("Cat Cursor DComp"),
                WS_POPUP,
                0,
                0,
                w,
                h,
                None,
                None,
                hinstance(),
                None,
            )
            .map_err(|e| format!("CreateWindowExW(DComp) failed: {e}"))?
        };

        let (dev, ctx, software) = Renderer::create_device()?;
        let (vs, ps, cb_u, cb_p) = Renderer::create_pipeline(&dev)?;

        unsafe {
            let dxgi_dev: IDXGIDevice = dev.cast().map_err(|e| format!("IDXGIDevice cast: {e}"))?;
            let adapter = dxgi_dev.GetAdapter().map_err(|e| format!("GetAdapter: {e}"))?;
            let factory: IDXGIFactory2 = adapter
                .GetParent()
                .map_err(|e| format!("GetParent(IDXGIFactory2): {e}"))?;

            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w as u32,
                Height: h as u32,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                Stereo: false.into(),
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT.0 as u32,
            };

            let swap_chain = factory
                .CreateSwapChainForComposition(&dev, &desc, None)
                .map_err(|e| format!("CreateSwapChainForComposition: {e}"))?;

            let waitable = if let Ok(sc2) = swap_chain.cast::<IDXGISwapChain2>() {
                let _ = sc2.SetMaximumFrameLatency(1);
                sc2.GetFrameLatencyWaitableObject()
            } else {
                HANDLE::default()
            };

            let backbuffer: ID3D11Texture2D = swap_chain
                .GetBuffer(0)
                .map_err(|e| format!("GetBuffer(0): {e}"))?;
            let mut rtv = None;
            dev.CreateRenderTargetView(&backbuffer, None, Some(&mut rtv))
                .map_err(|e| format!("CreateRenderTargetView: {e}"))?;
            let rtv = rtv.unwrap();

            let dcomp: IDCompositionDevice =
                DCompositionCreateDevice(&dxgi_dev).map_err(|e| format!("DCompositionCreateDevice: {e}"))?;
            let target = dcomp
                .CreateTargetForHwnd(hwnd, true)
                .map_err(|e| format!("CreateTargetForHwnd: {e}"))?;
            let visual = dcomp.CreateVisual().map_err(|e| format!("CreateVisual: {e}"))?;
            let effect = dcomp
                .CreateEffectGroup()
                .map_err(|e| format!("CreateEffectGroup: {e}"))?;
            effect.SetOpacity2(1.0).map_err(|e| format!("SetOpacity: {e}"))?;
            visual.SetEffect(&effect).map_err(|e| format!("SetEffect: {e}"))?;
            visual.SetContent(&swap_chain).map_err(|e| format!("SetContent: {e}"))?;
            target.SetRoot(&visual).map_err(|e| format!("SetRoot: {e}"))?;
            dcomp.Commit().map_err(|e| format!("Commit: {e}"))?;

            Ok(Self {
                hwnd,
                software,
                dev,
                ctx,
                vs,
                ps,
                cb_u,
                cb_p,
                dcomp,
                _target: target,
                visual,
                effect,
                swap_chain,
                rtv,
                backbuffer,
                waitable,
                w,
                h,
                last_x: i32::MIN,
                last_y: i32::MIN,
                last_opacity: 1.0,
                prim_scratch: [GpuPrim::default(); 100],
                gdi_fallback: None,
            })
        }
    }

    pub fn resize(&mut self, w: i32, h: i32) -> Result<(), String> {
        let w = w.max(2);
        let h = h.max(2);
        if self.w == w && self.h == h {
            return Ok(());
        }
        unsafe {
            self.ctx.OMSetRenderTargets(None, None);
            // Release old backbuffer & rtv before ResizeBuffers
            let dummy_desc = windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC {
                Width: 1,
                Height: 1,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: windows::Win32::Graphics::Direct3D11::D3D11_USAGE_DEFAULT,
                BindFlags: windows::Win32::Graphics::Direct3D11::D3D11_BIND_RENDER_TARGET.0 as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut tmp_tex = None;
            let _ = self.dev.CreateTexture2D(&dummy_desc, None, Some(&mut tmp_tex));
            let tmp_tex = tmp_tex.unwrap();
            let mut tmp_rtv = None;
            let _ = self.dev.CreateRenderTargetView(&tmp_tex, None, Some(&mut tmp_rtv));
            self.rtv = tmp_rtv.unwrap();
            self.backbuffer = tmp_tex;

            self.swap_chain
                .ResizeBuffers(
                    2,
                    w as u32,
                    h as u32,
                    DXGI_FORMAT_B8G8R8A8_UNORM,
                    DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT,
                )
                .map_err(|e| format!("ResizeBuffers({w}x{h}): {e}"))?;
            let bb: ID3D11Texture2D = self
                .swap_chain
                .GetBuffer(0)
                .map_err(|e| format!("GetBuffer after resize: {e}"))?;
            let mut new_rtv = None;
            self.dev
                .CreateRenderTargetView(&bb, None, Some(&mut new_rtv))
                .map_err(|e| format!("CreateRenderTargetView after resize: {e}"))?;
            self.backbuffer = bb;
            self.rtv = new_rtv.unwrap();
            self.w = w;
            self.h = h;
            self.last_x = i32::MIN;
        }
        Ok(())
    }

    /// Renders and presents one frame via DirectComposition.
    /// Pure 3D frames have ZERO CPU readback!
    /// Frames with GDI+ effects or Picture/Sticker upload the composited surface to the swapchain.
    pub fn render_and_present(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        opacity: f64,
        anim: &Animator,
        style: &Style,
        scale: f32,
        ox: f32,
        oy: f32,
        frame: &mut RigFrame,
        store_folder: &Path,
        sync_interval: u32,
    ) -> Result<(), String> {
        self.resize(w, h)?;

        if !self.waitable.is_invalid() {
            unsafe {
                WaitForSingleObjectEx(self.waitable, 50, false);
            }
        }

        let op = opacity.clamp(0.0, 1.0) as f32;
        if (op - self.last_opacity).abs() > 1e-4 {
            unsafe {
                let _ = self.effect.SetOpacity2(op);
                let _ = self.dcomp.Commit();
            }
            self.last_opacity = op;
        }

        let need_pos = x != self.last_x || y != self.last_y;
        if need_pos {
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    x,
                    y,
                    self.w,
                    self.h,
                    SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOSENDCHANGING,
                );
            }
            self.last_x = x;
            self.last_y = y;
        }

        let needs_gdi = style.animal == Animal::Picture || effects_active(anim);
        if needs_gdi {
            let need_surf = match self.gdi_fallback {
                Some(ref s) => s.w != self.w || s.h != self.h,
                None => true,
            };
            if need_surf {
                self.gdi_fallback = Some(Surface::new(self.w, self.h, false)?);
            }
            let surf = self.gdi_fallback.as_mut().unwrap();
            render_live(surf, anim, style, scale, ox, oy, false, frame, store_folder)?;
            Surface::gdi_flush();
            unsafe {
                self.ctx.UpdateSubresource(
                    &self.backbuffer,
                    0,
                    None,
                    surf.bits as *const c_void,
                    (self.w * 4) as u32,
                    0,
                );
            }
        } else {
            let spinner = if anim.act == Act::Loading {
                crate::maths::frac(anim.time * 1.1)
            } else {
                -1.0
            };
            Rig::build(
                frame_pose(anim, style),
                style,
                anim.heading + anim.spin(),
                anim.eyes(),
                spinner,
                anim.time,
                1.0,
                frame,
                false,
            );
            let (u, vp, _extent) = Renderer::prepare_frame(
                frame,
                self.w,
                self.h,
                scale,
                ox,
                oy,
                &mut self.prim_scratch,
            );
            unsafe {
                self.ctx.UpdateSubresource(
                    &self.cb_u,
                    0,
                    None,
                    &u as *const crate::rig::Uniforms as *const c_void,
                    0,
                    0,
                );
                self.ctx.UpdateSubresource(
                    &self.cb_p,
                    0,
                    None,
                    self.prim_scratch.as_ptr() as *const c_void,
                    0,
                    0,
                );
                let clear = [0.0f32; 4];
                self.ctx.ClearRenderTargetView(&self.rtv, &clear);
                self.ctx.OMSetRenderTargets(Some(&[Some(self.rtv.clone())]), None);
                self.ctx.RSSetViewports(Some(&[vp]));
                self.ctx
                    .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                self.ctx.VSSetShader(&self.vs, None);
                self.ctx.PSSetShader(&self.ps, None);
                self.ctx.PSSetConstantBuffers(
                    0,
                    Some(&[Some(self.cb_u.clone()), Some(self.cb_p.clone())]),
                );
                self.ctx.Draw(3, 0);
            }
        }

        unsafe {
            let hr = self.swap_chain.Present(sync_interval, DXGI_PRESENT(0));
            if hr.is_err() {
                return Err(format!("SwapChain Present failed: 0x{:08X}", hr.0 as u32));
            }
        }
        Ok(())
    }

    pub fn show(&self, on: bool) {
        unsafe {
            let _ = ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }
}

impl Drop for DCompLayer {
    fn drop(&mut self) {
        unsafe {
            let _ = self.visual.SetContent(None);
            let _ = self.dcomp.Commit();
            if !self.waitable.is_invalid() {
                let _ = CloseHandle(self.waitable);
            }
            if !self.hwnd.is_invalid() {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}
