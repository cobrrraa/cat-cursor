use cat_cursor_home_rust::dcomp::DCompLayer;
use cat_cursor_home_rust::effects::{render_head_hicon, render_live};
use cat_cursor_home_rust::maths::V4;
use cat_cursor_home_rust::model::{Model, Store};
use cat_cursor_home_rust::pose::{Act, Animator, ALL_ACTS};
use cat_cursor_home_rust::renderer::Renderer;
use cat_cursor_home_rust::rig::RigFrame;
use cat_cursor_home_rust::style::{Animal, Style};
use cat_cursor_home_rust::surface::Surface;
use cat_cursor_home_rust::win_layer::dwm_flush;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::time::Instant;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

// Minimal self-contained SHA-256 + Base64 so we have zero extra dependencies
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[4 * i], chunk[4 * i + 1], chunk[4 * i + 2], chunk[4 * i + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for i in 0..8 {
        out[4 * i..4 * i + 4].copy_from_slice(&h[i].to_be_bytes());
    }
    out
}

fn base64_encode(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((n >> 18) & 63) as usize] as char);
        out.push(TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    out
}

/// Exact .NET `System.Random(int seed)` (Knuth subtractive generator) so the 690 randomized
/// visual-verification frames in `Probe.cs` receive BIT-IDENTICAL random inputs!
struct DotNetRandom {
    seed_array: [i32; 56],
    inext: usize,
    inextp: usize,
}

impl DotNetRandom {
    fn new(seed: i32) -> Self {
        const MSEED: i32 = 161803398;
        const MBIG: i32 = i32::MAX;
        let mut seed_array = [0i32; 56];
        let subtraction = if seed == i32::MIN { i32::MAX } else { seed.abs() };
        let mut mj = MSEED - subtraction;
        seed_array[55] = mj;
        let mut mk = 1i32;
        for i in 1..55 {
            let ii = (21 * i) % 55;
            seed_array[ii] = mk;
            mk = mj - mk;
            if mk < 0 {
                mk += MBIG;
            }
            mj = seed_array[ii];
        }
        for _ in 1..5 {
            for i in 1..56 {
                seed_array[i] = seed_array[i].wrapping_sub(seed_array[1 + (i + 30) % 55]);
                if seed_array[i] < 0 {
                    seed_array[i] += MBIG;
                }
            }
        }
        Self {
            seed_array,
            inext: 0,
            inextp: 21,
        }
    }

    fn internal_sample(&mut self) -> i32 {
        let mut loc_inext = self.inext + 1;
        let mut loc_inextp = self.inextp + 1;
        if loc_inext >= 56 {
            loc_inext = 1;
        }
        if loc_inextp >= 56 {
            loc_inextp = 1;
        }
        let mut ret = self.seed_array[loc_inext] - self.seed_array[loc_inextp];
        if ret == i32::MAX {
            ret -= 1;
        }
        if ret < 0 {
            ret += i32::MAX;
        }
        self.seed_array[loc_inext] = ret;
        self.inext = loc_inext;
        self.inextp = loc_inextp;
        ret
    }

    fn next_double(&mut self) -> f64 {
        self.internal_sample() as f64 * (1.0 / i32::MAX as f64)
    }
}

fn mem_mb() -> (f64, f64) {
    unsafe {
        let mut pmc = PROCESS_MEMORY_COUNTERS_EX::default();
        pmc.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        if GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut pmc as *mut PROCESS_MEMORY_COUNTERS_EX as *mut _,
            pmc.cb,
        )
        .is_ok()
        {
            (
                pmc.WorkingSetSize as f64 / 1048576.0,
                pmc.PrivateUsage as f64 / 1048576.0,
            )
        } else {
            (0.0, 0.0)
        }
    }
}

fn cpu_seconds() -> f64 {
    unsafe {
        let mut c = Default::default();
        let mut e = Default::default();
        let mut k = Default::default();
        let mut u = Default::default();
        if GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u).is_ok() {
            let kt = ((k.dwHighDateTime as u64) << 32) | (k.dwLowDateTime as u64);
            let ut = ((u.dwHighDateTime as u64) << 32) | (u.dwLowDateTime as u64);
            (kt + ut) as f64 * 1e-7
        } else {
            0.0
        }
    }
}

fn fmt_ru_f32(v: f32) -> String {
    format!("{v}").replace('.', ",")
}

fn verify_frames(out_path: &str, store_dir: &PathBuf) {
    let styles: Vec<Style> = Style::builtins()
        .into_iter()
        .filter(|s| s.animal != Animal::Picture)
        .collect();
    let f = File::create(out_path).expect("create frames output");
    let mut w = BufWriter::new(f);
    let mut rig_frame = RigFrame::new();

    for z in [0.36f32, 0.61, 1.0, 1.817, 0.52, 1.5] {
        let tw = (240.0 * z) as i32 + 1;
        let th = (220.0 * z) as i32 + 1;
        let mut target = Surface::new(tw, th, false).expect("surface");
        for s in &styles {
            for &a in &ALL_ACTS {
                let mut anim = Animator::new();
                anim.heading = -0.23 - (a as i32) as f32 * 0.54;
                anim.play(a, true);
                anim.seek(0.32);
                render_live(&mut target, &anim, s, z, -0.67, -0.11, false, &mut rig_frame, store_dir)
                    .expect("render_live");
                Surface::gdi_flush();
                let hash = base64_encode(&sha256(target.pixels()));
                writeln!(w, "{} {} {} {}", s.id, a.as_str(), fmt_ru_f32(z), hash).unwrap();
            }
        }
    }

    let mut rng = DotNetRandom::new(31);
    for z in [0.36f32, 1.15, 2.1] {
        let tw = (240.0 * z) as i32 + 1;
        let th = (220.0 * z) as i32 + 1;
        let mut target = Surface::new(tw, th, false).expect("surface");
        for i in 0..230usize {
            let mut s = styles[i % styles.len()].clone();
            s.body_length = (0.65 + rng.next_double() * 0.65) as f32;
            s.chub = (0.7 + rng.next_double() * 0.6) as f32;
            s.outline_width = (rng.next_double() * 4.0) as f32;
            let mut anim = Animator::new();
            anim.heading = (rng.next_double() * 6.28) as f32;
            anim.play(Act::from_index(i % 17), true);
            anim.seek((rng.next_double() * 0.74) as f32);
            render_live(
                &mut target,
                &anim,
                &s,
                z,
                -0.4,
                -0.12,
                i % 11 == 0,
                &mut rig_frame,
                store_dir,
            )
            .expect("render_live");
            Surface::gdi_flush();
            let hash = base64_encode(&sha256(target.pixels()));
            writeln!(w, "{} {} {} {}", i, s.id, fmt_ru_f32(z), hash).unwrap();
        }
    }
    w.flush().unwrap();
}

fn bench_rate_layered(z: f32, store_dir: &PathBuf, csv: Option<&mut BufWriter<File>>) {
    let tw = (240.0 * z) as i32 + 1;
    let th = (220.0 * z) as i32 + 1;
    let mut surface = Surface::new(tw, th, true).expect("surface");
    let mut anim = Animator::new();
    anim.play(Act::Run, true);
    let style = Style::builtins()[0].clone();
    let mut rig_frame = RigFrame::new();
    let ncpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;

    for j in 0..90 {
        anim.heading = j as f32 * 0.014;
        anim.step(1.0 / 180.0);
        render_live(&mut surface, &anim, &style, z, 0.0, 0.0, false, &mut rig_frame, store_dir).unwrap();
        dwm_flush();
    }

    let mut csv_opt = csv;
    for pass in 0..2 {
        let mut bytes: u64 = 0;
        let cpu0 = cpu_seconds();
        let mut draw_us_total = 0.0f64;
        let mut intervals_ms = Vec::with_capacity(360);
        let t0 = Instant::now();
        let mut prev = t0;
        const N: usize = 360;
        for i in 0..N {
            let s0 = Instant::now();
            anim.heading = i as f32 * 0.014;
            anim.step(1.0 / 180.0);
            render_live(&mut surface, &anim, &style, z, 0.0, 0.0, false, &mut rig_frame, store_dir).unwrap();
            let r = surface.transferred;
            bytes += 4 * r.width() as u64 * r.height() as u64;
            let draw_us = s0.elapsed().as_secs_f64() * 1e6;
            draw_us_total += draw_us;
            dwm_flush();
            let now = Instant::now();
            let dt_ms = now.duration_since(prev).as_secs_f64() * 1000.0;
            prev = now;
            intervals_ms.push(dt_ms);
            if pass == 1 {
                if let Some(ref mut w) = csv_opt {
                    let _ = writeln!(w, "layered,{},{},{:.3},{:.1}", z, i, dt_ms, draw_us);
                }
            }
        }
        let elapsed = t0.elapsed().as_secs_f64();
        let cpu_used = cpu_seconds() - cpu0;
        let full_bytes = 4 * tw as u64 * th as u64;
        intervals_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let p50 = intervals_ms[intervals_ms.len() / 2];
        let p95 = intervals_ms[(intervals_ms.len() * 95) / 100];
        let p99 = intervals_ms[(intervals_ms.len() * 99) / 100];
        let low1_fps = 1000.0 / p99.max(0.001);
        let dropped = intervals_ms.iter().filter(|&&x| x > 8.3).count();
        println!(
            "layered pass={} scale={} fps={:.2} low1={:.1} p50={:.2}ms p95={:.2}ms p99={:.2}ms drop={} cpu={:.3}% drawUs={:.1} region={:.2}% fullBytes={}",
            pass,
            z,
            N as f64 / elapsed,
            low1_fps,
            p50,
            p95,
            p99,
            dropped,
            cpu_used * 100.0 / elapsed / ncpus,
            draw_us_total / N as f64,
            bytes as f64 * 100.0 / N as f64 / full_bytes as f64,
            full_bytes
        );
    }
}

fn bench_rate_dcomp(z: f32, store_dir: &PathBuf, csv: Option<&mut BufWriter<File>>) {
    let tw = (240.0 * z) as i32 + 1;
    let th = (220.0 * z) as i32 + 1;
    let mut dc = DCompLayer::new(tw, th).expect("DCompLayer");
    let mut anim = Animator::new();
    anim.play(Act::Run, true);
    let style = Style::builtins()[0].clone();
    let mut rig_frame = RigFrame::new();
    let ncpus = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;

    for j in 0..90 {
        anim.heading = j as f32 * 0.014;
        anim.step(1.0 / 180.0);
        dc.render_and_present(-4000, -4000, tw, th, 1.0, &anim, &style, z, 0.0, 0.0, &mut rig_frame, store_dir, 1).unwrap();
    }

    let mut csv_opt = csv;
    for pass in 0..2 {
        let cpu0 = cpu_seconds();
        let mut intervals_ms = Vec::with_capacity(360);
        let t0 = Instant::now();
        let mut prev = t0;
        const N: usize = 360;
        for i in 0..N {
            let s0 = Instant::now();
            anim.heading = i as f32 * 0.014;
            anim.step(1.0 / 180.0);
            dc.render_and_present(-4000, -4000, tw, th, 1.0, &anim, &style, z, 0.0, 0.0, &mut rig_frame, store_dir, 1).unwrap();
            let now = Instant::now();
            let dt_ms = now.duration_since(prev).as_secs_f64() * 1000.0;
            let frame_us = s0.elapsed().as_secs_f64() * 1e6;
            prev = now;
            intervals_ms.push(dt_ms);
            if pass == 1 {
                if let Some(ref mut w) = csv_opt {
                    let _ = writeln!(w, "dcomp,{},{},{:.3},{:.1}", z, i, dt_ms, frame_us);
                }
            }
        }
        let elapsed = t0.elapsed().as_secs_f64();
        let cpu_used = cpu_seconds() - cpu0;
        intervals_ms.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let p50 = intervals_ms[intervals_ms.len() / 2];
        let p95 = intervals_ms[(intervals_ms.len() * 95) / 100];
        let p99 = intervals_ms[(intervals_ms.len() * 99) / 100];
        let low1_fps = 1000.0 / p99.max(0.001);
        let dropped = intervals_ms.iter().filter(|&&x| x > 8.3).count();
        println!(
            "dcomp pass={} scale={} fps={:.2} low1={:.1} p50={:.2}ms p95={:.2}ms p99={:.2}ms drop={} cpu={:.3}%",
            pass,
            z,
            N as f64 / elapsed,
            low1_fps,
            p50,
            p95,
            p99,
            dropped,
            cpu_used * 100.0 / elapsed / ncpus,
        );
    }
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let args: Vec<String> = std::env::args().collect();
    let frames_out = args.get(1).map(|s| s.as_str()).unwrap_or("rust_frames.txt");
    let skip_dcomp = args.iter().any(|a| a == "--no-dcomp");
    let frame_times_path = args.iter().find_map(|a| a.strip_prefix("--frame-times="));
    let mut csv_writer = frame_times_path.map(|p| {
        let mut w = BufWriter::new(File::create(p).expect("create frame-times csv"));
        let _ = writeln!(w, "backend,scale,frame,interval_ms,draw_us");
        w
    });

    let start = Instant::now();
    let (ws0, priv0) = mem_mb();
    println!("empty WS={:.2}MiB private={:.2}MiB", ws0, priv0);

    let data_dir = Store::default_folder().join("probe");
    let model = Model::load(data_dir.clone());
    let software = Renderer::shared().lock().unwrap().software;
    if let Some(h) = render_head_hicon(&model.current_style(), 32, &data_dir) {
        unsafe {
            let _ = DestroyIcon(h);
        }
    }
    let start_ms = start.elapsed().as_millis();
    let (ws1, priv1) = mem_mb();
    println!(
        "startMs={} software={} WS={:.2}MiB private={:.2}MiB",
        start_ms, software, ws1, priv1
    );

    for z in [0.36f32, 0.52, 0.93, 1.0, 1.5, 1.817] {
        bench_rate_layered(z, &data_dir, csv_writer.as_mut());
    }

    if !skip_dcomp {
        for z in [0.52f32, 1.0, 1.817] {
            bench_rate_dcomp(z, &data_dir, csv_writer.as_mut());
        }
    }

    if let Some(ref mut w) = csv_writer {
        let _ = w.flush();
    }

    verify_frames(frames_out, &data_dir);
    let (ws2, priv2) = mem_mb();
    println!("done WS={:.2}MiB private={:.2}MiB PASS", ws2, priv2);
    let _ = V4::default();
}
