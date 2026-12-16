//! # tests
//!
//! **Author:** Joachim Danmayr
//! **Date:** 2026-11-25
//!
//! ## License
//! Copyright 2026 Joachim Danmayr.
//! Licensed under the **PolyForm Noncommercial License 1.0.0**.

use super::infer::{taper_mask, tile_starts};
use super::*;
use crate::weights::{ModelMetadata, NamedTensor};

use crate::test_support::{cellpose_sam_file, tiny_cellpose_sam_config as tiny_config};

fn tiny_model() -> CellposeSam {
    CellposeSam::from_bytes(&cellpose_sam_file(&tiny_config()), &Device::flex()).unwrap()
}

fn cells(width: usize, height: usize) -> Vec<f32> {
    (0..width * height)
        .map(|i| {
            let (x, y) = ((i % width) as f32, (i / width) as f32);
            let (dx, dy) = (x % 13.0 - 6.0, y % 11.0 - 5.0);
            if dx * dx + dy * dy < 16.0 { 0.9 } else { 0.1 }
        })
        .collect()
}

/// The network at `w x h`, the pixels as they are (as before the move).
fn settings(w: usize, h: usize) -> CellposeSamParams {
    CellposeSamParams {
        normalization: Normalization::None,
        net_width: w,
        net_height: h,
        input_channels: 3,
        replicate_gray_channel: false,
        probability_threshold: 0.5,
        flow_iterations: 200,
        flow_threshold: 0.4,
        min_object_size: 15,
        cellpose_dynamics: true,
    }
}

/// `pre` and `infer`, as the engine runs them (here without a slot).
fn raw(
    net: &CellposeSam,
    image: Image<'_>,
    params: &CellposeSamParams,
) -> Result<CellposeSamRaw, NnError> {
    let (input, _) = CellposeSam::pre(&net.to_header(), image, params)?;
    net.infer(&input)
}

fn image(data: &[f32], width: usize, height: usize) -> Image<'_> {
    Image {
        width,
        height,
        channels: 1,
        data,
    }
}

#[test]
fn tiles_cover_the_side_as_cellpose_makes_them() {
    assert_eq!(tile_starts(100, 256), [0]);
    assert_eq!(tile_starts(256, 256), [0]);
    // 1024: ceil(1.2 * 1024 / 256) = 5 tiles over 768 px.
    assert_eq!(tile_starts(1024, 256), [0, 192, 384, 576, 768]);
    let starts = tile_starts(300, 256);
    assert_eq!((starts.first(), starts.last()), (Some(&0), Some(&44)));
    let mask = taper_mask(256);
    assert!(mask[128 * 256 + 128] > 0.99 && mask[0] > 0.0 && mask[0] < 0.01);
}

/// One tile (an image of the tile size): the network's output, the cell
/// logit through the sigmoid - the taper cancels out.
#[test]
fn one_tile_is_the_network_output() {
    let net = tiny_model();
    let pixels = cells(32, 32);
    let out = raw(&net, image(&pixels, 32, 32), &settings(32, 32)).unwrap();
    let mut tile = vec![0.0; 3 * 32 * 32];
    tile[..32 * 32].copy_from_slice(&pixels);
    let raw = net.forward_tile(&tile, 3);
    assert_eq!(raw.len(), 3 * 32 * 32);
    let close = |a: &[f32], b: &[f32]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
    assert!(close(&out.flow_y, &raw[..1024]));
    assert!(close(&out.flow_x, &raw[1024..2048]));
    let prob: Vec<f32> = raw[2048..]
        .iter()
        .map(|v| 1.0 / (1.0 + (-v).exp()))
        .collect();
    assert!(close(&out.cell_prob, &prob));
}

/// Zero-filled channels add nothing (the patch embedding has no bias per
/// channel): any channel count gives the same; replicating changes it.
#[test]
fn zero_filled_channels_add_nothing_and_replicated_ones_do() {
    let net = tiny_model();
    let pixels = cells(32, 32);
    let run = |input_channels, replicate_gray_channel| {
        let s = CellposeSamParams {
            input_channels,
            replicate_gray_channel,
            ..settings(32, 32)
        };
        raw(&net, image(&pixels, 32, 32), &s).unwrap()
    };
    let one = run(1, false);
    let three = run(3, false);
    let d = one
        .flow_y
        .iter()
        .zip(&three.flow_y)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    assert!(d < 1e-5, "{d}");
    assert_ne!(run(3, true), three);
    assert_eq!(
        run(9, true),
        run(3, true),
        "clamped to the model's channels"
    );
}

/// Smaller than a tile, odd, several tiles, resized: every output is the
/// net size, finite, the probability in 0..1.
#[test]
fn any_size_gives_the_net_size() {
    let net = tiny_model();
    for (w, h, nw, nh) in [
        (10, 7, 10, 7),
        (45, 33, 45, 33),
        (100, 70, 100, 70),
        (40, 40, 64, 50),
    ] {
        let pixels = cells(w, h);
        let out = raw(&net, image(&pixels, w, h), &settings(nw, nh)).unwrap();
        for plane in [&out.flow_y, &out.flow_x, &out.cell_prob] {
            assert_eq!(plane.len(), nw * nh, "{w}x{h} -> {nw}x{nh}");
            assert!(plane.iter().all(|v| v.is_finite()));
        }
        assert!(out.cell_prob.iter().all(|p| (0.0..=1.0).contains(p)));
    }
    assert!(raw(&net, image(&[], 0, 0), &settings(1, 1)).is_err());
}

/// A wrong shape in the file is refused.
#[test]
fn a_misshaped_tensor_is_refused() {
    let net_config = CellposeSamConfig {
        embed_dim: 32,
        ..tiny_config()
    };
    // tiny_model's file with another config: every block's shapes differ.
    let bytes = {
        let net = tiny_model();
        let _ = net;
        let metadata = ModelMetadata {
            arch: ARCH.into(),
            arch_version: ARCH_VERSION,
            config: serde_json::to_string(&net_config).unwrap(),
            preprocessing: None,
            info: Default::default(),
        };
        crate::weights::to_bytes(
            &[NamedTensor {
                name: "encoder.pos_embed".into(),
                shape: vec![1],
                values: vec![0.0],
            }],
            &metadata,
        )
        .unwrap()
    };
    assert!(matches!(
        CellposeSam::from_bytes(&bytes, &Device::flex()),
        Err(NnError::InvalidModelFile(_))
    ));
}

fn read_f32(path: &Path) -> Vec<f32> {
    std::fs::read(path)
        .unwrap()
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect()
}

/// cpsam_v2 converted (`tools/convert_cellpose_sam.py`) against Cellpose's
/// own `CPSAM` (PyTorch, f32, CPU) on the converter's reference tiles: gray
/// zero-filled, gray replicated, one channel. Release build (the network is
/// ~0.7 TFLOP per tile): `cargo test --release --target
/// x86_64-unknown-linux-gnu -p evanalyzer_nn --lib real_cpsam -- --ignored --nocapture`.
#[test]
#[ignore = "needs tests/cellpose-sam (cpsam_v2 converted + references)"]
fn real_cpsam_gives_cellposes_output() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/cellpose-sam");
    let net = CellposeSam::load(&dir.join("cpsam_v2.safetensors"), &Device::flex(), false).unwrap();
    assert_eq!(net.config(), &CellposeSamConfig::vit_l());
    for (i, channels) in [(0, 3), (1, 3), (2, 1)] {
        let reference = dir.join("reference");
        let input = read_f32(&reference.join(format!("tile{i}.input.f32")));
        let expected = read_f32(&reference.join(format!("tile{i}.output.f32")));
        let start = std::time::Instant::now();
        let out = net.forward_tile(&input, channels);
        let secs = start.elapsed().as_secs_f64();
        let scale = expected.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let max = out
            .iter()
            .zip(&expected)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        let plane = 256 * 256;
        let flips = out[2 * plane..]
            .iter()
            .zip(&expected[2 * plane..])
            .filter(|(a, b)| (**a > 0.0) != (**b > 0.0))
            .count();
        eprintln!(
            "tile{i}: {secs:.2} s, max |diff| {max:.2e} of values up to {scale:.1}, cell flips {flips}"
        );
        assert!(
            max < 1e-2 * scale.max(1.0) && flips <= plane / 1000,
            "tile{i}: max {max}, flips {flips}"
        );
    }
}

/// `infer` (resize, channel fill, tiles, blending, sigmoid) on cpsam_v2
/// against the libtorch engine as the app ran it (the removed `crates/ai` example
/// `cellpose_reference`): one tile, an odd size, a resize, 1024² in 25
/// tiles. Two references:
///
/// - `reference-f32/`: the engine with a TorchScript of the original f32
///   weights (traced from Cellpose's `CPSAM`) - the same network, so the
///   app path (tiles, blending, resize) is compared: strict;
/// - `reference/`: the engine with the TorchScript the app shipped
///   (the removed `docs/convert_cellpose.py`, which loads through
///   `CellposeModel` and so rounds the weights to bfloat16 first - 0.044
///   off Cellpose's f32 network already in PyTorch): within that rounding.
///
/// Release build, see `real_cpsam_gives_cellposes_output`.
#[test]
#[ignore = "needs tests/cellpose-sam (cpsam_v2 converted + libtorch engine references)"]
fn real_cpsam_infer_gives_the_libtorch_engines_output() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/cellpose-sam");
    let net = CellposeSam::load(&dir.join("cpsam_v2.safetensors"), &Device::flex(), false).unwrap();
    // (name, width, height, net width, net height, replicate)
    for (name, w, h, nw, nh, replicate) in [
        ("cells256-zero", 256, 256, 256, 256, false),
        ("cells300x200-replicate", 300, 200, 300, 200, true),
        ("cells300x200-resized", 300, 200, 450, 300, false),
        ("cells1024-replicate", 1024, 1024, 1024, 1024, true),
    ] {
        let input = read_f32(&dir.join("reference-f32").join(format!("{name}.input.f32")));
        let s = CellposeSamParams {
            net_width: nw,
            net_height: nh,
            input_channels: 3,
            replicate_gray_channel: replicate,
            ..settings(0, 0)
        };
        let start = std::time::Instant::now();
        let out = raw(&net, image(&input, w, h), &s).unwrap();
        let secs = start.elapsed().as_secs_f64();
        let ours = [out.flow_y, out.flow_x, out.cell_prob].concat();
        let n = nw * nh;
        let max = |a: &[f32], b: &[f32]| {
            a.iter()
                .zip(b)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0f32, f32::max)
        };
        // (reference, flows, probability, flips per pixel)
        for (reference, flow_tol, prob_tol, flips_tol) in [
            ("reference-f32", 1e-3, 1e-4, 0.0),
            ("reference", 0.1, 0.05, 1e-4),
        ] {
            let engine = read_f32(&dir.join(reference).join(format!("{name}.engine.f32")));
            let (flow, prob) = (
                max(&ours[..2 * n], &engine[..2 * n]),
                max(&ours[2 * n..], &engine[2 * n..]),
            );
            let flips = ours[2 * n..]
                .iter()
                .zip(&engine[2 * n..])
                .filter(|(a, b)| (**a > 0.5) != (**b > 0.5))
                .count();
            eprintln!(
                "{name} vs {reference}: {secs:.1} s, flows max |diff| {flow:.2e}, probability {prob:.2e}, flips {flips} of {n}"
            );
            assert!(
                flow < flow_tol && prob < prob_tol && flips as f64 <= flips_tol * n as f64,
                "{name} vs {reference}"
            );
        }
    }
}

/// The GPU path (matrix products and convolutions in f16, as `load` sets it
/// on a GPU) against Cellpose's f32 network run by the libtorch engine
/// (`reference-f32/`): within the tolerances the shipped bf16-rounded model
/// meets (measured 2026-11-26 at 1024²: flows 3.7e-2, probability 3.2e-3,
/// 23 flips of 1,048,576; the shipped model 1.8e-2, 5.4e-3, 61). Needs a
/// discrete GPU; release build.
#[test]
#[ignore = "needs tests/cellpose-sam and a discrete GPU"]
fn real_cpsam_in_f16_on_the_gpu_stays_within_the_bf16_rounding() {
    use burn::tensor::DeviceKind;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/cellpose-sam");
    let device = Device::wgpu(DeviceKind::DiscreteGpu(0));
    let net = CellposeSam::load(&dir.join("cpsam_v2.safetensors"), &device, true).unwrap();
    for (name, w, h, replicate) in [
        ("cells300x200-replicate", 300, 200, true),
        ("cells1024-replicate", 1024, 1024, true),
    ] {
        let input = read_f32(&dir.join("reference-f32").join(format!("{name}.input.f32")));
        let s = CellposeSamParams {
            net_width: w,
            net_height: h,
            input_channels: 3,
            replicate_gray_channel: replicate,
            ..settings(0, 0)
        };
        let out = raw(&net, image(&input, w, h), &s).unwrap();
        let ours = [out.flow_y, out.flow_x, out.cell_prob].concat();
        let engine = read_f32(&dir.join("reference-f32").join(format!("{name}.engine.f32")));
        let n = w * h;
        let max = |a: &[f32], b: &[f32]| {
            a.iter()
                .zip(b)
                .map(|(a, b)| (a - b).abs())
                .fold(0.0f32, f32::max)
        };
        let (flow, prob) = (
            max(&ours[..2 * n], &engine[..2 * n]),
            max(&ours[2 * n..], &engine[2 * n..]),
        );
        let flips = ours[2 * n..]
            .iter()
            .zip(&engine[2 * n..])
            .filter(|(a, b)| (**a > 0.5) != (**b > 0.5))
            .count();
        eprintln!("{name} f16: flows {flow:.2e}, probability {prob:.2e}, flips {flips} of {n}");
        assert!(
            flow < 0.1 && prob < 0.05 && flips as f64 <= 1e-4 * n as f64,
            "{name}"
        );
    }
}

/// The resize to the network's size (now in `pre`, plain Rust) against
/// burn's `interpolate` the network ran before (bilinear, align_corners =
/// false) on the CPU: the same values, down and up.
#[test]
fn the_resize_is_burns_bilinear_interpolation() {
    use burn::tensor::module::interpolate;
    use burn::tensor::ops::{InterpolateMode, InterpolateOptions};
    let (w, h) = (300, 200);
    let pixels = cells(w, h);
    for to in [(450, 300), (150, 100), (97, 211), (300, 200)] {
        let ours = pre::resize_bilinear(&pixels, (w, h), to);
        let x = Tensor::<4>::from_data(
            TensorData::new(pixels.clone(), [1, 1, h, w]),
            &Device::flex(),
        );
        let theirs: Vec<f32> = interpolate(
            x,
            InterpolateOptions::new(InterpolateMode::Bilinear)
                .with_align_corners(false)
                .with_output_size([to.1, to.0]),
        )
        .into_data()
        .try_to_vec()
        .unwrap();
        assert_eq!(*ours, *theirs, "{to:?}");
    }
}

/// `normalize99`: the 1st and 99th percentile become 0 and 1, applied while
/// the tiles are filled - the same answer, to the bit, as the image
/// normalized up front; a tile without contrast becomes 0.
#[test]
fn normalizing_on_the_way_equals_normalizing_up_front() {
    let net = tiny_model();
    let pixels: Vec<f32> = cells(64, 48).iter().map(|v| v * 0.02 + 0.003).collect();
    let range = crate::libs::percentile::percentiles(&pixels, &[1.0, 99.0]).unwrap();
    let affine = pre::Affine {
        offset: range[0],
        scale: 1.0 / (range[1] - range[0]),
    };
    let normalized: Vec<f32> = pixels.iter().map(|&v| affine.at(v)).collect();
    let default = CellposeSamParams {
        normalization: Normalization::ModelDefault,
        ..settings(64, 48)
    };
    assert_eq!(
        raw(&net, image(&pixels, 64, 48), &default).unwrap(),
        raw(&net, image(&normalized, 64, 48), &settings(64, 48)).unwrap()
    );
    let flat = vec![0.25f32; 64 * 48];
    assert_eq!(
        raw(&net, image(&flat, 64, 48), &default).unwrap(),
        raw(&net, image(&vec![0.0; 64 * 48], 64, 48), &settings(64, 48)).unwrap(),
        "no contrast: all 0"
    );
}

/// Through the engine: pre, infer in a slot, post - the labels of post on
/// `infer`'s answer, at the image's size when the network ran smaller.
#[test]
fn the_engine_runs_pre_infer_and_post() {
    use crate::runtime::{DeviceSelection, Engine, EngineConfig};
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("cellpose.safetensors");
    std::fs::write(&path, cellpose_sam_file(&tiny_config())).unwrap();
    assert_eq!(
        CellposeSam::header(&path).unwrap(),
        tiny_model().to_header()
    );
    let engine = Engine::new(&EngineConfig {
        devices: DeviceSelection::Cpu,
        gpu_slots: 1,
        cores: 2,
    });
    let (w, h) = (80, 60);
    let pixels = cells(w, h);
    let params = CellposeSamParams {
        probability_threshold: 0.0,
        flow_threshold: 0.0,
        min_object_size: 0,
        ..settings(40, 30)
    };
    let mut out = vec![9u32; w * h];
    let written = engine
        .run::<CellposeSam>(&path, image(&pixels, w, h), &params, &mut out)
        .unwrap();
    let Written::Instances(n) = written else {
        panic!("{written:?}")
    };
    assert!(out.iter().all(|&l| l <= n));
    let answer = raw(&tiny_model(), image(&pixels, w, h), &params).unwrap();
    let plan = CellposeSamPlan {
        image: (w, h),
        net: (40, 30),
    };
    let mut expected = vec![0u32; w * h];
    CellposeSam::post(answer, plan, &params, &mut expected).unwrap();
    assert_eq!(out, expected);
}

/// Cellpose 4.2.1's flows and cell probability (core's fixture):
/// `(width, height, flow_y, flow_x, cell_prob)`.
fn cellpose_fixture() -> (usize, usize, Vec<f32>, Vec<f32>, Vec<f32>) {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../core/tests/cellpose_postprocessing.json");
    let fixture: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let f32s = |key: &str| -> Vec<f32> {
        fixture[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap() as f32)
            .collect()
    };
    let cell_prob = f32s("cellprob_logit")
        .iter()
        .map(|l| 1.0 / (1.0 + (-l).exp()))
        .collect();
    (
        fixture["width"].as_u64().unwrap() as usize,
        fixture["height"].as_u64().unwrap() as usize,
        f32s("flow_y"),
        f32s("flow_x"),
        cell_prob,
    )
}

/// The dynamics on `device` against the CPU loop on Cellpose's fixture
/// (core's test checks the CPU loop's masks against Cellpose's): `(end
/// points that differ, mask pixels that differ)`.
fn dynamics_on_device_vs_cpu(device: &Device) -> (usize, usize) {
    let (w, h, fy, fx, prob) = cellpose_fixture();
    let cells = post::cell_pixels(&prob, 0.5);
    let cpu = post::follow_flows_interpolated(&fy, &fx, &cells, w, h, 200);
    let ours = super::dynamics_gpu::follow_flows_interpolated(device, &fy, &fx, &cells, w, h, 200)
        .unwrap();
    let ends = cpu.iter().zip(&ours).filter(|(a, b)| a != b).count();
    let cpu_masks = post::masks_from_seeds(&cpu, &cells, w, h);
    let masks = post::masks_from_seeds(&ours, &cells, w, h);
    (
        ends,
        cpu_masks.iter().zip(&masks).filter(|(a, b)| a != b).count(),
    )
}

#[test]
fn dynamics_as_tensor_ops_give_the_cpu_loops_masks() {
    let (ends, masks) = dynamics_on_device_vs_cpu(&Device::flex());
    println!("flex: {ends} end points, {masks} mask pixels differ");
    assert_eq!(masks, 0);
}

#[test]
#[ignore = "needs a discrete GPU"]
fn dynamics_on_the_gpu_give_the_cpu_loops_masks() {
    crate::configure_gpu(None);
    let device = Device::wgpu(burn::tensor::DeviceKind::DiscreteGpu(0));
    let (ends, masks) = dynamics_on_device_vs_cpu(&device);
    println!("gpu: {ends} end points, {masks} mask pixels differ");
    assert_eq!(masks, 0);
}
