use crate::maths::V4;
use crate::rig::{Prim, RigFrame, Uniforms};
use crate::surface::{RectI, Surface};
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11PixelShader,
    ID3D11RenderTargetView, ID3D11Texture2D, ID3D11VertexShader, D3D11_BIND_CONSTANT_BUFFER,
    D3D11_BIND_RENDER_TARGET, D3D11_BOX, D3D11_BUFFER_DESC, D3D11_CPU_ACCESS_READ,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE, D3D11_MAP_READ, D3D11_SDK_VERSION,
    D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, D3D11_VIEWPORT,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};

pub static VS_CSO: &[u8] = include_bytes!("../../assets/vs.cso");
pub static FS_CSO: &[u8] = include_bytes!("../../assets/fs.cso");

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GpuPrim {
    pub shape: Prim,
    pub body_box: V4,
    pub shadow_box: V4,
}

// Compile-time layout assertions matching C# & cat.hlsl
const _: () = {
    assert!(std::mem::size_of::<V4>() == 16);
    assert!(std::mem::size_of::<Prim>() == 80);
    assert!(std::mem::size_of::<GpuPrim>() == 112);
    assert!(std::mem::size_of::<Uniforms>() == 272);
};

struct Target {
    w: i32,
    h: i32,
    tex: ID3D11Texture2D,
    rtv: ID3D11RenderTargetView,
    staging: ID3D11Texture2D,
    used: i64,
    is_pet: bool,
}

pub struct Renderer {
    pub software: bool,
    pub dev: ID3D11Device,
    pub ctx: ID3D11DeviceContext,
    pub vs: ID3D11VertexShader,
    pub ps: ID3D11PixelShader,
    pub cb_u: ID3D11Buffer,
    pub cb_p: ID3D11Buffer,
    targets: Vec<Target>,
    clock: i64,
    prim_scratch: [GpuPrim; 100],
}

// SAFETY: Renderer is always accessed behind a Mutex.
unsafe impl Send for Renderer {}

static SHARED: OnceLock<Mutex<Renderer>> = OnceLock::new();

impl Renderer {
    pub fn shared() -> &'static Mutex<Renderer> {
        SHARED.get_or_init(|| {
            Mutex::new(Renderer::new().expect("Failed to initialize Direct3D 11 renderer"))
        })
    }

    pub fn new() -> Result<Self, String> {
        let (dev, ctx, software) = Self::create_device()?;
        let (vs, ps, cb_u, cb_p) = Self::create_pipeline(&dev)?;
        Ok(Self {
            software,
            dev,
            ctx,
            vs,
            ps,
            cb_u,
            cb_p,
            targets: Vec::with_capacity(6),
            clock: 0,
            prim_scratch: [GpuPrim::default(); 100],
        })
    }

    pub fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext, bool), String> {
        unsafe {
            let mut dev = None;
            let mut ctx = None;
            let hr = D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                Some(&mut ctx),
            );
            if hr.is_ok() {
                return Ok((dev.unwrap(), ctx.unwrap(), false));
            }
            let mut dev = None;
            let mut ctx = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                Some(&mut ctx),
            )
            .map_err(|e| format!("Starting Direct3D 11 (WARP) failed: {e}"))?;
            Ok((dev.unwrap(), ctx.unwrap(), true))
        }
    }

    pub fn create_pipeline(
        dev: &ID3D11Device,
    ) -> Result<(ID3D11VertexShader, ID3D11PixelShader, ID3D11Buffer, ID3D11Buffer), String> {
        unsafe {
            let mut vs = None;
            dev.CreateVertexShader(VS_CSO, None, Some(&mut vs))
                .map_err(|e| format!("CreateVertexShader failed: {e}"))?;
            let mut ps = None;
            dev.CreatePixelShader(FS_CSO, None, Some(&mut ps))
                .map_err(|e| format!("CreatePixelShader failed: {e}"))?;
            let cb_u = Self::make_cbuffer(dev, std::mem::size_of::<Uniforms>())?;
            let cb_p = Self::make_cbuffer(dev, std::mem::size_of::<GpuPrim>() * 100)?;
            Ok((vs.unwrap(), ps.unwrap(), cb_u, cb_p))
        }
    }

    fn make_cbuffer(dev: &ID3D11Device, size: usize) -> Result<ID3D11Buffer, String> {
        let aligned = ((size + 15) / 16 * 16) as u32;
        let desc = D3D11_BUFFER_DESC {
            ByteWidth: aligned,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
            StructureByteStride: 0,
        };
        let mut buf = None;
        unsafe {
            dev.CreateBuffer(&desc, None, Some(&mut buf))
                .map_err(|e| format!("CreateBuffer({aligned}) failed: {e}"))?;
        }
        Ok(buf.unwrap())
    }

    pub fn reset(&mut self) -> Result<(), String> {
        self.targets.clear();
        let (dev, ctx, software) = Self::create_device()?;
        let (vs, ps, cb_u, cb_p) = Self::create_pipeline(&dev)?;
        self.software = software;
        self.dev = dev;
        self.ctx = ctx;
        self.vs = vs;
        self.ps = ps;
        self.cb_u = cb_u;
        self.cb_p = cb_p;
        Ok(())
    }

    pub fn trim_non_pet_targets(&mut self) {
        unsafe {
            self.ctx.OMSetRenderTargets(None, None);
        }
        self.targets.retain(|t| t.is_pet);
    }

    fn target_index(&mut self, w: i32, h: i32, is_overlay: bool) -> Result<usize, String> {
        if let Some(idx) = self.targets.iter().position(|t| t.w == w && t.h == h) {
            self.clock += 1;
            self.targets[idx].used = self.clock;
            if is_overlay {
                for t in &mut self.targets {
                    t.is_pet = false;
                }
                self.targets[idx].is_pet = true;
            }
            return Ok(idx);
        }

        let mut bytes: i64 = 8 * w as i64 * h as i64;
        for old in &self.targets {
            bytes += 8 * old.w as i64 * old.h as i64;
        }
        while self.targets.len() >= 6 || (self.targets.len() > 1 && bytes > 16 * 1024 * 1024) {
            self.targets.sort_by_key(|t| t.used);
            let old = self.targets.remove(0);
            bytes -= 8 * old.w as i64 * old.h as i64;
        }

        let desc = D3D11_TEXTURE2D_DESC {
            Width: w as u32,
            Height: h as u32,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let staging_desc = D3D11_TEXTURE2D_DESC {
            Usage: D3D11_USAGE_STAGING,
            BindFlags: 0,
            CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
            ..desc
        };

        let (tex, rtv, staging) = unsafe {
            let mut tex = None;
            self.dev
                .CreateTexture2D(&desc, None, Some(&mut tex))
                .map_err(|e| format!("CreateTexture2D failed: {e}"))?;
            let tex = tex.unwrap();

            let mut staging = None;
            self.dev
                .CreateTexture2D(&staging_desc, None, Some(&mut staging))
                .map_err(|e| format!("CreateTexture2D(staging) failed: {e}"))?;
            let staging = staging.unwrap();

            let mut rtv = None;
            self.dev
                .CreateRenderTargetView(&tex, None, Some(&mut rtv))
                .map_err(|e| format!("CreateRenderTargetView failed: {e}"))?;
            let rtv = rtv.unwrap();
            (tex, rtv, staging)
        };

        if is_overlay {
            for t in &mut self.targets {
                t.is_pet = false;
            }
        }
        self.clock += 1;
        self.targets.push(Target {
            w,
            h,
            tex,
            rtv,
            staging,
            used: self.clock,
            is_pet: is_overlay,
        });
        Ok(self.targets.len() - 1)
    }

    pub fn prepare_frame(
        f: &RigFrame,
        w: i32,
        h: i32,
        scale: f32,
        ox: f32,
        oy: f32,
        out_prims: &mut [GpuPrim; 100],
    ) -> (Uniforms, D3D11_VIEWPORT, RectI) {
        let mut u = f.u;
        let n = f.prims.len().min(100);
        u.view.x = scale;
        u.view.y = h as f32;
        u.view.z = n as f32;
        u.head_c.x -= ox;
        u.head_c.y -= oy;

        let mut x0 = w as f32;
        let mut y0 = h as f32;
        let mut x1 = 0.0f32;
        let mut y1 = 0.0f32;
        let mut blend = 0.0f32;
        let mut sx0 = f32::MAX;
        let mut sy0 = f32::MAX;
        let mut sx1 = f32::MIN;
        let mut sy1 = f32::MIN;

        let mut include = |p: V4, sx: f32, sy: f32| {
            let r = p.w;
            let shadow = 0.85 * r;
            x0 = x0.min((p.x - r) * scale);
            x1 = x1.max((p.x + r) * scale);
            y0 = y0.min((p.y - r) * scale);
            y1 = y1.max((p.y + r) * scale);
            sx0 = sx0.min(sx - shadow);
            sx1 = sx1.max(sx + shadow);
            sy0 = sy0.min(sy - shadow / 2.1);
            sy1 = sy1.max(sy + shadow / 2.1);
        };

        let bounds = |ax: f32, ay: f32, bx: f32, by: f32, radius: f32| -> V4 {
            V4::new(
                (ax + bx) * 0.5,
                (ay + by) * 0.5,
                (ax - bx).abs() * 0.5 + radius + 0.02,
                (ay - by).abs() * 0.5 + radius + 0.02,
            )
        };

        for i in 0..n {
            let mut q = f.prims[i];
            q.a.x -= ox;
            q.a.y -= oy;
            q.b.x -= ox;
            q.b.y -= oy;
            q.sh.x -= ox;
            q.sh.y -= oy;
            q.sh.z -= ox;
            q.sh.w -= oy;
            let radius = q.a.w.max(q.b.w);
            out_prims[i] = GpuPrim {
                shape: q,
                body_box: bounds(q.a.x, q.a.y, q.b.x, q.b.y, radius),
                shadow_box: bounds(q.sh.x, q.sh.y * 2.1, q.sh.z, q.sh.w * 2.1, radius * 0.85),
            };
            blend = blend.max(q.up.w);
            include(q.a, q.sh.x, q.sh.y);
            include(q.b, q.sh.z, q.sh.w);
        }

        u.bounds = V4::new(sx0 - 16.0, sy0 - 8.0, sx1 + 16.0, sy1 + 8.0);
        let pad = (blend + u.p1.y.max(0.0) + 3.5) * scale + 2.0;
        let left = (((x0 - pad).min(u.bounds.x * scale - 2.0) as f64).floor() as i32).max(0) & !1;
        let top = (((h as f32 - (y1 + pad).max(u.bounds.w * scale + 2.0)) as f64).floor() as i32)
            .max(0)
            & !1;
        let right = (((x1 + pad).max(u.bounds.z * scale + 2.0) as f64).ceil() as i32).min(w);
        let bottom = (((h as f32 - (y0 - pad).min(u.bounds.y * scale - 2.0)) as f64).ceil() as i32)
            .min(h);

        let vp = D3D11_VIEWPORT {
            TopLeftX: left as f32,
            TopLeftY: top as f32,
            Width: (right - left).max(1) as f32,
            Height: (bottom - top).max(1) as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        let extent = RectI::from_xywh(0, 0, w, h).intersect(RectI::from_ltrb(left, top, right, bottom));
        (u, vp, extent)
    }

    pub fn draw(&mut self, f: &RigFrame, to: &mut Surface, scale: f32, ox: f32, oy: f32) -> Result<(), String> {
        if self.try_draw(f, to, scale, ox, oy) {
            return Ok(());
        }
        self.reset()?;
        if self.try_draw(f, to, scale, ox, oy) {
            Ok(())
        } else {
            Err("The graphics driver stopped responding".into())
        }
    }

    fn try_draw(&mut self, f: &RigFrame, to: &mut Surface, scale: f32, ox: f32, oy: f32) -> bool {
        let (u, vp, extent) =
            Self::prepare_frame(f, to.w, to.h, scale, ox, oy, &mut self.prim_scratch);
        let Ok(idx) = self.target_index(to.w, to.h, to.overlay) else {
            return false;
        };

        let dirty = if to.painted.is_empty() {
            RectI::from_xywh(0, 0, to.w, to.h)
        } else if extent.is_empty() {
            to.painted
        } else {
            to.painted.union(extent)
        };

        unsafe {
            self.ctx.UpdateSubresource(
                &self.cb_u,
                0,
                None,
                &u as *const Uniforms as *const c_void,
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

            let t = &self.targets[idx];
            let clear = [0.0f32; 4];
            self.ctx.ClearRenderTargetView(&t.rtv, &clear);
            self.ctx.OMSetRenderTargets(Some(&[Some(t.rtv.clone())]), None);
            self.ctx.RSSetViewports(Some(&[vp]));
            self.ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.ctx.VSSetShader(&self.vs, None);
            self.ctx.PSSetShader(&self.ps, None);
            self.ctx
                .PSSetConstantBuffers(0, Some(&[Some(self.cb_u.clone()), Some(self.cb_p.clone())]));
            self.ctx.Draw(3, 0);

            let box_src = D3D11_BOX {
                left: dirty.left as u32,
                top: dirty.top as u32,
                front: 0,
                right: dirty.right as u32,
                bottom: dirty.bottom as u32,
                back: 1,
            };
            self.ctx.CopySubresourceRegion(
                &t.staging,
                0,
                0,
                0,
                0,
                &t.tex,
                0,
                Some(&box_src),
            );

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if self
                .ctx
                .Map(&t.staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .is_err()
            {
                return false;
            }
            let row_bytes = (dirty.width() as usize) * 4;
            let dst_base = to.bits.add(((dirty.top * to.w + dirty.left) * 4) as usize);
            let src_base = mapped.pData as *const u8;
            let src_pitch = mapped.RowPitch as usize;
            let dst_pitch = (to.w as usize) * 4;
            for y in 0..(dirty.height() as usize) {
                std::ptr::copy_nonoverlapping(
                    src_base.add(y * src_pitch),
                    dst_base.add(y * dst_pitch),
                    row_bytes,
                );
            }
            self.ctx.Unmap(&t.staging, 0);
            to.painted = extent;
            to.transferred = dirty;
        }
        true
    }
}
