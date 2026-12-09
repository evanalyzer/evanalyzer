//! # bench_cellpose_dynamics
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-12-08
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.
//!
//! Cellpose-SAM's post-processing speed on synthetic cells (discs of
//! diameter 30 on a jittered grid, flows pointing to their centers, length
//! 5 as the network predicts them): the dynamics alone (`ends`, on the CPU
//! or the discrete GPU) and the whole `post` (dynamics + seeds + flow
//! check + resize) on the CPU. Per run the median of `repeats` and a hash
//! of the result (old and new build must agree).
//!
//!   cargo build-linux -p evanalyzer_nn --example bench_cellpose_dynamics
//!   target/x86_64-unknown-linux-gnu/release/examples/bench_cellpose_dynamics \
//!     1362 1004 5 cpu|gpu|post

use burn::tensor::{Device, DeviceKind};
use evanalyzer_nn::Model;
use evanalyzer_nn::model::cellpose_sam::{
    CellposeSam, CellposeSamParams, CellposeSamPlan, CellposeSamRaw, flow_ends,
};
use std::hash::{Hash, Hasher};
use std::time::Instant;

fn synthetic(w: usize, h: usize) -> CellposeSamRaw {
    let (mut fy, mut fx, mut prob) = (
        vec![0.0f32; w * h],
        vec![0.0f32; w * h],
        vec![0.0f32; w * h],
    );
    let mut seed = 12345u64;
    let mut rand = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 33) as f32 / (1u64 << 31) as f32) - 0.5
    };
    let r = 15.0f32;
    let mut cy = 16.0;
    while cy < h as f32 {
        let mut cx = 16.0;
        while cx < w as f32 {
            let (y0, x0) = (cy + rand() * 6.0, cx + rand() * 6.0);
            for y in (y0 - r).max(0.0) as usize..((y0 + r) as usize + 1).min(h) {
                for x in (x0 - r).max(0.0) as usize..((x0 + r) as usize + 1).min(w) {
                    let (dy, dx) = (y0 - y as f32, x0 - x as f32);
                    let d = (dy * dy + dx * dx).sqrt();
                    if d <= r {
                        let i = y * w + x;
                        let s = if d > 0.5 { 5.0 / d } else { 0.0 };
                        fy[i] = dy * s;
                        fx[i] = dx * s;
                        prob[i] = 0.9;
                    }
                }
            }
            cx += 32.0;
        }
        cy += 32.0;
    }
    CellposeSamRaw {
        flow_y: fy,
        flow_x: fx,
        cell_prob: prob,
        flow_ends: None,
    }
}

fn hash<T: Hash>(v: &T) -> u64 {
    let mut s = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut s);
    s.finish()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let w: usize = args.get(1).map_or(1362, |s| s.parse().unwrap());
    let h: usize = args.get(2).map_or(1004, |s| s.parse().unwrap());
    let repeats: usize = args.get(3).map_or(5, |s| s.parse().unwrap());
    let mode = args.get(4).map_or("cpu", String::as_str);
    let iterations: usize = args.get(5).map_or(200, |s| s.parse().unwrap());
    let raw = synthetic(w, h);
    let params = CellposeSamParams {
        normalization: evanalyzer_nn::Normalization::None,
        net_width: w,
        net_height: h,
        input_channels: 3,
        replicate_gray_channel: true,
        probability_threshold: 0.5,
        flow_iterations: iterations,
        flow_threshold: 0.4,
        min_object_size: 15,
        cellpose_dynamics: true,
    };
    // As the engine does: no CubeCL disk cache.
    evanalyzer_nn::configure_gpu(None);
    let device = match args.get(6).map_or("dgpu", String::as_str) {
        "vcpu" => Device::wgpu(DeviceKind::Cpu),
        "flex" => Device::flex(),
        _ => Device::wgpu(DeviceKind::DiscreteGpu(0)),
    };
    if mode == "diff" {
        diff(&raw, (w, h), &params, &device);
        return;
    }
    let mut times = Vec::new();
    let mut digest = 0;
    // One warm-up run (GPU: kernel compile/autotune), then `repeats`.
    for i in 0..=repeats {
        let start = Instant::now();
        digest = match mode {
            "cpu" => hash(&flow_ends(&raw, (w, h), &params, None).unwrap()),
            "gpu" => hash(&flow_ends(&raw, (w, h), &params, Some(&device)).unwrap()),
            "probe" => {
                use burn::tensor::{Tensor, TensorData};
                let t = Tensor::<1>::from_data(TensorData::new(vec![1.0f32; 16], [16]), &device);
                let v = (t.clone() + t).into_data().try_to_vec::<f32>().unwrap();
                eprintln!("probe: {}", v[0]);
                0
            }
            "gpupost" | "post0" => {
                // gpupost: what `post` costs when `infer` ran the dynamics on
                // the GPU (ends computed before the clock starts).
                let mut raw = raw.clone();
                let mut params = params;
                if mode == "post0" {
                    params.flow_threshold = 0.0;
                } else {
                    raw.flow_ends = Some(flow_ends(&raw, (w, h), &params, Some(&device)).unwrap());
                }
                let plan = CellposeSamPlan {
                    image: (w, h),
                    net: (w, h),
                };
                let mut out = vec![0u32; w * h];
                let start = Instant::now();
                CellposeSam::post(raw, plan, &params, &mut out).unwrap();
                if i > 0 {
                    times.push(start.elapsed().as_secs_f64() * 1e3);
                }
                digest = hash(&out);
                continue;
            }
            "post" => {
                let plan = CellposeSamPlan {
                    image: (w, h),
                    net: (w, h),
                };
                let mut out = vec![0u32; w * h];
                CellposeSam::post(raw.clone(), plan, &params, &mut out).unwrap();
                hash(&out)
            }
            other => panic!("unknown mode {other}"),
        };
        if i > 0 {
            times.push(start.elapsed().as_secs_f64() * 1e3);
        }
    }
    times.sort_by(f64::total_cmp);
    println!(
        "{w}x{h} {mode}: median {:.1} ms (min {:.1}) hash {digest:016x}",
        times[times.len() / 2],
        times[0]
    );
}

/// CPU against GPU dynamics on the same image: end points, then the final
/// labels of `post` (pixels, and objects that are not the same set of
/// pixels in both).
fn diff(raw: &CellposeSamRaw, (w, h): (usize, usize), params: &CellposeSamParams, device: &Device) {
    let cpu_ends = flow_ends(raw, (w, h), params, None).unwrap();
    let gpu_ends = flow_ends(raw, (w, h), params, Some(device)).unwrap();
    let cells = raw
        .cell_prob
        .iter()
        .filter(|&&p| p >= params.probability_threshold)
        .count();
    let moved: Vec<usize> = (0..w * h).filter(|&i| cpu_ends[i] != gpu_ends[i]).collect();
    let far = moved
        .iter()
        .filter(|&&i| {
            let (a, b) = (cpu_ends[i], gpu_ends[i]);
            a.0.abs_diff(b.0) > 1 || a.1.abs_diff(b.1) > 1
        })
        .count();
    println!(
        "{w}x{h}: {} of {cells} cell pixels end elsewhere ({far} more than 1 px away)",
        moved.len()
    );
    let plan = CellposeSamPlan {
        image: (w, h),
        net: (w, h),
    };
    let mut cpu = vec![0u32; w * h];
    CellposeSam::post(raw.clone(), plan, params, &mut cpu).unwrap();
    let mut on_gpu = raw.clone();
    on_gpu.flow_ends = Some(gpu_ends);
    let mut gpu = vec![0u32; w * h];
    CellposeSam::post(on_gpu, plan, params, &mut gpu).unwrap();
    let n_cpu = cpu.iter().copied().max().unwrap_or(0) as usize;
    let n_gpu = gpu.iter().copied().max().unwrap_or(0) as usize;
    let differ = cpu.iter().zip(&gpu).filter(|(a, b)| a != b).count();
    // Objects whose pixels are not exactly one object on the other side.
    let mut cpu_to_gpu = vec![None::<u32>; n_cpu + 1];
    let mut bad = vec![false; n_cpu + 1];
    for (&c, &g) in cpu.iter().zip(&gpu) {
        if c == 0 {
            continue;
        }
        match cpu_to_gpu[c as usize] {
            None => cpu_to_gpu[c as usize] = Some(g),
            Some(prev) if prev != g => bad[c as usize] = true,
            _ => {}
        }
    }
    let mut gpu_owner = vec![None::<u32>; n_gpu + 1];
    for (&c, &g) in cpu.iter().zip(&gpu) {
        if g == 0 {
            continue;
        }
        match gpu_owner[g as usize] {
            None => gpu_owner[g as usize] = Some(c),
            Some(prev) if prev != c => {
                bad[c as usize] = true;
                bad[prev as usize] = true;
            }
            _ => {}
        }
    }
    let changed = bad[1..].iter().filter(|&&b| b).count();
    let different_ids = cpu_to_gpu[1..]
        .iter()
        .enumerate()
        .filter(|&(i, g)| !bad[i + 1] && *g != Some(i as u32 + 1))
        .count();
    println!(
        "  objects: CPU {n_cpu}, GPU {n_gpu}; {changed} CPU objects differ in shape; \
         label pixels differing: {differ} of {} ({:.4} %); same shape but other id: {different_ids}",
        w * h,
        100.0 * differ as f64 / (w * h) as f64
    );
}
