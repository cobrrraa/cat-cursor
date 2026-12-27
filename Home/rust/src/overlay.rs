use crate::dcomp::DCompLayer;
use crate::effects::{paint_yarn_ball, render_live};
use crate::follower::{Follower, MouseSample};
use crate::maths::{hypot_f64, random, P2};
use crate::model::{self, Model};
use crate::pose::Act;
use crate::rig::{Rig, RigFrame};
use crate::toys::Plaything;
use crate::win_layer::{
    buttons_swapped, dpi_scale, dwm_flush, get_cursor_pos, monitor_work_rect, pump_messages,
    query_shell_blocked, Ears, Layer,
};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::POINT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderBackend {
    Layered,
    Composition,
}

struct Yarn {
    win: Option<Layer>,
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    spin: f64,
    lx: f64,
    ly: f64,
    s: f64,
    grabbed: bool,
    gone: bool,
    red: bool,
}

impl Yarn {
    const R: f64 = 17.0;

    fn new() -> Self {
        Self {
            win: None,
            x: 0.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            spin: 0.0,
            lx: 0.0,
            ly: 0.0,
            s: 1.0,
            grabbed: false,
            gone: false,
            red: true,
        }
    }

    fn present(&self) -> bool {
        self.win.is_some()
    }

    fn moving(&self) -> bool {
        self.win.is_some() && (self.grabbed || hypot_f64(self.vx, self.vy) > 3.0)
    }

    fn toss(&mut self) {
        let Some(p) = get_cursor_pos() else { return; };
        self.s = dpi_scale(p);
        self.gone = false;
        if self.win.is_none() {
            if let Ok(layer) = Layer::new(true) {
                self.win = Some(layer);
            }
        }
        self.x = p.x as f64;
        self.lx = p.x as f64;
        self.y = p.y as f64;
        self.ly = p.y as f64;
        let dir = if random(0.0, 1.0) < 0.5 { 1.0 } else { -1.0 };
        self.vx = random(380.0, 620.0) * dir * self.s;
        self.vy = random(-300.0, 300.0) * self.s;
        self.paint();
        if let Some(ref w) = self.win {
            w.show(true);
            w.raise();
        }
    }

    fn remove(&mut self) {
        self.win = None;
        self.grabbed = false;
    }

    fn step(&mut self, dt: f64, p: POINT, held: bool) {
        let Some(ref mut w) = self.win else { return; };
        if let Some(ev) = w.ball_events_mut() {
            if ev.grabbed {
                self.grabbed = true;
                self.vx = 0.0;
                self.vy = 0.0;
                ev.grabbed = false;
            }
            if ev.away {
                self.gone = true;
                ev.away = false;
            }
        }
        if self.gone {
            self.remove();
            return;
        }
        let local_held = self
            .win
            .as_mut()
            .and_then(|w| w.ball_events_mut())
            .map(|e| e.local_held)
            .unwrap_or(false);

        let px = (p.x as f64 - self.lx) / dt;
        let py = (p.y as f64 - self.ly) / dt;
        let r = Self::R * self.s;
        self.lx = p.x as f64;
        self.ly = p.y as f64;
        let was = self.moving();

        if self.grabbed {
            if held || local_held {
                self.vx += (px - self.vx) * 0.35;
                self.vy += (py - self.vy) * 0.35;
                self.spin += (p.x as f64 - self.x) / r;
                self.x = p.x as f64;
                self.y = p.y as f64;
            } else {
                self.grabbed = false;
                let s = hypot_f64(self.vx, self.vy);
                let top = 1600.0 * self.s;
                if s > top {
                    self.vx *= top / s;
                    self.vy *= top / s;
                }
            }
        } else {
            let ox = self.x - p.x as f64;
            let oy = self.y - p.y as f64;
            let d = hypot_f64(ox, oy);
            let sp = hypot_f64(px, py);
            if !held && d < r + 4.0 && sp > 420.0 * self.s {
                let n = d.max(1.0);
                let push = (sp * 0.45).min(700.0 * self.s);
                self.vx = ox / n * push * 0.4 + px / sp * push;
                self.vy = oy / n * push * 0.4 + py / sp * push;
            }
            self.x += self.vx * dt;
            self.y += self.vy * dt;
            self.spin += self.vx * dt / r;
            let f = (-1.5 * dt).exp();
            self.vx *= f;
            self.vy *= f;
            if hypot_f64(self.vx, self.vy) < 3.0 {
                self.vx = 0.0;
                self.vy = 0.0;
            }
            let b = monitor_work_rect(POINT {
                x: self.x as i32,
                y: self.y as i32,
            });
            if self.x < b.left as f64 + r {
                self.x = b.left as f64 + r;
                self.vx = self.vx.abs() * 0.7;
            }
            if self.x > b.right as f64 - r {
                self.x = b.right as f64 - r;
                self.vx = -self.vx.abs() * 0.7;
            }
            if self.y < b.top as f64 + r {
                self.y = b.top as f64 + r;
                self.vy = self.vy.abs() * 0.7;
            }
            if self.y > b.bottom as f64 - r {
                self.y = b.bottom as f64 - r;
                self.vy = -self.vy.abs() * 0.7;
            }
        }

        let cur_red = model::RED_THEME.load(Ordering::Relaxed);
        if self.moving() || was || self.red != cur_red {
            self.paint();
        }
    }

    fn paint(&mut self) {
        self.red = model::RED_THEME.load(Ordering::Relaxed);
        let n = (64.0 * self.s) as i32;
        if let Some(ref mut w) = self.win {
            if let Ok(c) = w.canvas(n, n) {
                paint_yarn_ball(c, self.s, self.spin, self.red);
            }
            let _ = w.present(
                (self.x - n as f64 / 2.0) as i32,
                (self.y - n as f64 / 2.0) as i32,
                1.0,
            );
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BenchCursor {
    Real,
    Static,
    Moving,
}

pub struct Overlay {
    model: Arc<Model>,
    backend: RenderBackend,
    ignore_shell_block: bool,
    bench_cursor: BenchCursor,
    stop: Arc<AtomicBool>,
    pub has_yarn: Arc<AtomicBool>,
    toss: Arc<AtomicBool>,
    pub frames: Arc<AtomicU64>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Overlay {
    pub fn new(
        model: Arc<Model>,
        backend: RenderBackend,
        ignore_shell_block: bool,
        bench_cursor: BenchCursor,
    ) -> Self {
        Self {
            model,
            backend,
            ignore_shell_block,
            bench_cursor,
            stop: Arc::new(AtomicBool::new(false)),
            has_yarn: Arc::new(AtomicBool::new(false)),
            toss: Arc::new(AtomicBool::new(false)),
            frames: Arc::new(AtomicU64::new(0)),
            thread: Mutex::new(None),
        }
    }

    pub fn toggle_yarn(&self) {
        if !self.stop.load(Ordering::Relaxed) {
            self.toss.store(true, Ordering::SeqCst);
        }
    }

    pub fn start(&self) {
        let mut guard = self.thread.lock().unwrap();
        if let Some(ref h) = *guard {
            if !h.is_finished() {
                return;
            }
        }
        self.stop.store(false, Ordering::SeqCst);
        let model = self.model.clone();
        let backend = self.backend;
        let ignore_shell_block = self.ignore_shell_block;
        let bench_cursor = self.bench_cursor;
        let stop = self.stop.clone();
        let has_yarn = self.has_yarn.clone();
        let toss = self.toss.clone();
        let frames = self.frames.clone();

        let handle = thread::Builder::new()
            .name("Home pet".into())
            .spawn(move || {
                let mut failures = 0;
                while !stop.load(Ordering::Relaxed) {
                    match run_loop(
                        &model,
                        backend,
                        ignore_shell_block,
                        bench_cursor,
                        &stop,
                        &has_yarn,
                        &toss,
                        &frames,
                        &mut failures,
                    ) {
                        Ok(()) => break,
                        Err(()) => {
                            failures += 1;
                            if failures >= 6 {
                                break;
                            }
                            thread::sleep(Duration::from_millis(120));
                        }
                    }
                }
            })
            .expect("spawn overlay thread");
        *guard = Some(handle);
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.toss.store(false, Ordering::SeqCst);
        let mut guard = self.thread.lock().unwrap();
        if let Some(h) = guard.take() {
            let _ = h.join();
        }
    }
}

fn run_loop(
    model: &Arc<Model>,
    backend: RenderBackend,
    ignore_shell_block: bool,
    bench_cursor: BenchCursor,
    stop: &Arc<AtomicBool>,
    has_yarn: &Arc<AtomicBool>,
    toss: &Arc<AtomicBool>,
    frames: &Arc<AtomicU64>,
    failures: &mut i32,
) -> Result<(), ()> {
    let mut yarn = Yarn::new();
    let mut ears: Option<Ears> = None;

    let mut layered_win: Option<Layer> = None;
    let mut dcomp_win: Option<DCompLayer> = None;
    let mut active_backend = backend;

    if active_backend == RenderBackend::Composition {
        match DCompLayer::new(240, 220) {
            Ok(dc) => dcomp_win = Some(dc),
            Err(_) => {
                // Automatic fallback to stable UpdateLayeredWindow
                active_backend = RenderBackend::Layered;
            }
        }
    }
    if active_backend == RenderBackend::Layered {
        layered_win = Some(Layer::new(false).map_err(|_| ())?);
    }

    let mut follower = Follower::new();
    let mut rig_frame = RigFrame::new();
    let start_instant = Instant::now();
    let mut next_frame_at = start_instant;
    let mut before = 0.0f64;
    let mut scale_dpi = 1.0f64;
    let mut next_check = 0.0f64;
    let mut visible = false;
    let mut swapped = false;

    // Async shell notification check (matches Overlay.cs CheckShell)
    let shell_pending = Arc::new(AtomicBool::new(false));
    let allowed_until_ms = Arc::new(AtomicI64::new(0));

    let show_win = |lw: &Option<Layer>, dw: &Option<DCompLayer>, on: bool| {
        if let Some(ref w) = lw {
            w.show(on);
        }
        if let Some(ref w) = dw {
            w.show(on);
        }
    };

    while !stop.load(Ordering::Relaxed) {
        pump_messages(128);
        let now = start_instant.elapsed().as_secs_f64();
        let dt = (now - before).clamp(0.001, 0.05);
        before = now;
        let check = now >= next_check;
        if check {
            next_check = now + 0.2;
            if !shell_pending.swap(true, Ordering::SeqCst) {
                let pend = shell_pending.clone();
                let until = allowed_until_ms.clone();
                let t0 = start_instant;
                thread::spawn(move || {
                    let t_now = t0.elapsed().as_millis() as i64;
                    let blk = query_shell_blocked();
                    until.store(if blk { 0 } else { t_now + 500 }, Ordering::SeqCst);
                    pend.store(false, Ordering::SeqCst);
                });
            }
        }

        let now_ms = start_instant.elapsed().as_millis() as i64;
        let blocked = !ignore_shell_block && now_ms >= allowed_until_ms.load(Ordering::Relaxed);
        if stop.load(Ordering::Relaxed) {
            break;
        }

        let cursor = match bench_cursor {
            BenchCursor::Real => get_cursor_pos(),
            BenchCursor::Static => Some(POINT { x: 640, y: 420 }),
            BenchCursor::Moving => Some(POINT {
                x: (640.0 + (now * 2.4).cos() * 260.0) as i32,
                y: (420.0 + (now * 1.9).sin() * 140.0) as i32,
            }),
        };
        if blocked || cursor.is_none() {
            if visible {
                show_win(&layered_win, &dcomp_win, false);
                visible = false;
            }
            ears = None;
            yarn.remove();
            has_yarn.store(false, Ordering::Relaxed);
            toss.store(false, Ordering::Relaxed);
            thread::sleep(Duration::from_millis(120));
            continue;
        }
        let at = cursor.unwrap();

        if check || !visible {
            scale_dpi = dpi_scale(at);
            swapped = buttons_swapped();
        }
        if !visible {
            follower.jump(P2::new(at.x as f64 / scale_dpi, -(at.y as f64) / scale_dpi));
        }

        let snap = model.snapshot();
        if !snap.settings.mouse_actions && ears.is_some() {
            ears = None;
        }
        if snap.settings.mouse_actions && ears.is_none() {
            if let Ok(e) = Ears::new() {
                ears = Some(e);
            }
        }
        if toss.swap(false, Ordering::SeqCst) {
            if yarn.present() {
                yarn.remove();
            } else {
                yarn.toss();
            }
        }

        let mut sample = MouseSample {
            p: P2::new(at.x as f64 / scale_dpi, -(at.y as f64) / scale_dpi),
            ..Default::default()
        };
        if let Some(ref mut e) = ears {
            let st = &mut *e.state;
            sample.left = if swapped { st.secondary } else { st.primary };
            sample.right = if swapped { st.primary } else { st.secondary };
            sample.other = st.middle;
            sample.left_clicks = if swapped { st.right } else { st.left };
            sample.right_clicks = if swapped { st.left } else { st.right };
            sample.other_clicks = st.other;
            sample.scroll = st.scroll;
            st.left = 0;
            st.right = 0;
            st.other = 0;
            st.scroll = 0.0;
        }

        let k = snap.settings.size / 100.0;
        follower.size = k;
        follower.allow_sleep = snap.settings.naps;
        follower.toy = Plaything::read(&snap.settings.toy);
        follower.step(dt, sample);

        let z = scale_dpi * k * follower.shrink;
        let mut x0 = follower.pos.x * scale_dpi - Rig::ORIGIN_X as f64 * z;
        let mut y0 = -follower.pos.y * scale_dpi + Rig::ORIGIN_Y as f64 * z;
        let style = &snap.current;
        if style.is_lyutsik() {
            let shift = Rig::lyutsik_offset(style, follower.anim.heading);
            x0 -= shift.x as f64 * z;
            y0 += shift.y as f64 * z;
        }
        let left = x0.floor() as i32;
        let bottom = y0.ceil() as i32;
        let cw = (Rig::CANVAS_W as f64 * z).ceil() as i32 + 1;
        let ch = (Rig::CANVAS_H as f64 * z).ceil() as i32 + 1;
        let ox = ((left as f64 - x0) / z) as f32;
        let oy = ((y0 - bottom as f64) / z) as f32;

        if let Some(ref mut lw) = layered_win {
            let surf = lw.canvas(cw, ch).map_err(|_| ())?;
            render_live(
                surf,
                &follower.anim,
                style,
                z as f32,
                ox,
                oy,
                false,
                &mut rig_frame,
                model.store_folder(),
            )
            .map_err(|_| ())?;
            lw.present(left, bottom - ch, snap.settings.opacity)?;
        } else if let Some(ref mut dw) = dcomp_win {
            dw.render_and_present(
                left,
                bottom - ch,
                cw,
                ch,
                snap.settings.opacity,
                &follower.anim,
                style,
                z as f32,
                ox,
                oy,
                &mut rig_frame,
                model.store_folder(),
                1, // VSync via Flip SwapChain (no extra DwmFlush needed!)
            )
            .map_err(|_| ())?;
        }

        if !visible {
            show_win(&layered_win, &dcomp_win, true);
            visible = true;
        }
        frames.fetch_add(1, Ordering::Relaxed);
        yarn.step(dt, at, sample.left);
        has_yarn.store(yarn.present(), Ordering::Relaxed);
        *failures = 0;

        if follower.anim.act == Act::Sleep && follower.idle > 45.0 && !yarn.moving() {
            thread::sleep(Duration::from_millis(40));
            next_frame_at = Instant::now();
        } else {
            if active_backend == RenderBackend::Layered && !dwm_flush() {
                thread::sleep(Duration::from_millis(10));
            }
            let limit = snap.settings.fps_limit;
            if limit > 0 {
                let period = Duration::from_secs_f64(1.0 / limit as f64);
                let now_inst = Instant::now();
                if next_frame_at + period * 2 < now_inst {
                    next_frame_at = now_inst + period;
                } else {
                    next_frame_at += period;
                }
                while !stop.load(Ordering::Relaxed) {
                    let cur = Instant::now();
                    if cur + Duration::from_micros(2500) >= next_frame_at {
                        break;
                    }
                    if !dwm_flush() {
                        let rem = next_frame_at.saturating_duration_since(cur);
                        thread::sleep(rem.min(Duration::from_millis(4)));
                    }
                }
            } else {
                next_frame_at = Instant::now();
            }
        }
    }

    yarn.remove();
    has_yarn.store(false, Ordering::Relaxed);
    Ok(())
}
