// NIS (NVIDIA Image Scaling) — WGSL port of NVIDIA Image Scaling SDK v1.0.3
// Source: docs/001-project-review-and-gap-fix/upstream/NIS_Scaler.h (commit 35e13ba)
//         docs/001-project-review-and-gap-fix/upstream/NIS_Config.h     (commit 35e13ba)
// License: MIT (NVIDIA). File header retained above; see upstream files.
//
// This shader performs the NVScaler pass: 6-tap separable scaling filter
// combined with adaptive directional sharpening (USM).
//
// Coefficients (uploaded from Rust, CPU-computed via NIS_Config.h):
//   coef_scale[kPhaseCount=64][kFilterSize=8]  (NIS_Config.h:274)
//   coef_usm   [64][8]                         (NIS_Config.h:341)
// Only the first 6 taps of each row are used (kFilterSize=6 in shader space
// per NIS_Scaler.h:337; the 8-wide table from NIS_Config.h is uploaded in full
// and indexed by [phase][0..5]).
//
// Supports 1x–2x per axis (NVScalerUpdateConfig kScale 0.5–1, i.e. scale
// 1.0–2.0). For >2x the Rust pipeline pre-scales with CPU Lanczos3 to half the
// target, then runs this shader at 2x. For <1x this shader is not used (Err).
//
// Sharpness: sharpness - 0.5 mapping (NIS_Config.h:167); GPU path uses 0.5
// as the midpoint.
//
// Binding layout:
//   0: source texture (filterable)
//   1: sampler (linear clamp)
//   2: dest storage texture (rgba8unorm)
//   3: params uniform [src_w, src_h, dst_w, dst_h, sharpness]
//   4: coef_scale storage buffer [64][8] f32
//   5: coef_usm   storage buffer [64][8] f32

struct Params {
    src_width: f32,
    src_height: f32,
    dst_width: f32,
    dst_height: f32,
    sharpness: f32,
}

@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
@group(0) @binding(2) var dest: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(3) var<uniform> params: Params;
@group(0) @binding(4) var<storage, read> coef_scale: array<f32, 512>;
@group(0) @binding(5) var<storage, read> coef_usm: array<f32, 512>;

const kPhaseCount: i32 = 64;
const kFilterSize: i32 = 6; // shader-space support size (NIS_Scaler.h:337)

fn getY(rgba: vec4<f32>) -> f32 {
    return 0.2126 * rgba.r + 0.7152 * rgba.g + 0.0722 * rgba.b;
}

fn saturate(x: f32) -> f32 {
    return clamp(x, 0.0, 1.0);
}

fn rgba_at(ix: i32, iy: i32, sw: i32, sh: i32) -> vec4<f32> {
    let x = clamp(ix, 0, sw - 1);
    let y = clamp(iy, 0, sh - 1);
    return textureLoad(source, vec2<i32>(x, y), 0);
}

fn coef(table: i32, phase: i32, tap: i32) -> f32 {
    // Row-major 64x8 table. Flat index: DX12 FXC rejects dynamic indexing of
    // array<array<f32, 8>, 64>.
    if table == 0 {
        return coef_scale[phase * 8 + tap];
    }
    return coef_usm[phase * 8 + tap];
}

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) gid: vec3<u32>) {
    let dst_dims = textureDimensions(dest);
    let pos = vec2<u32>(gid.xy);
    if pos.x >= dst_dims.x || pos.y >= dst_dims.y {
        return;
    }

    let ox = f32(pos.x);
    let oy = f32(pos.y);
    let scale_x = params.src_width / params.dst_width;
    let scale_y = params.src_height / params.dst_height;

    // NIS source centre convention (NVScaler: floor((dst+0.5)*scale - 0.5)).
    let src_x = (ox + 0.5) * scale_x - 0.5;
    let src_y = (oy + 0.5) * scale_y - 0.5;

    let src_x_int = i32(floor(src_x));
    let src_y_int = i32(floor(src_y));

    // Phase in [0, 64).
    let phase_x = fract(src_x) * 64.0;
    let phase_y = fract(src_y) * 64.0;
    let phase_x_int = clamp(i32(floor(phase_x)), 0, kPhaseCount - 1);
    let phase_y_int = clamp(i32(floor(phase_y)), 0, kPhaseCount - 1);
    let sw = i32(params.src_width);
    let sh = i32(params.src_height);
    let x0 = src_x_int - 2;
    let y0 = src_y_int - 2;

    // Separable 6-tap NIS scaling filter applied to RGBA (task #5 fix: the
    // earlier port filtered luma only and rebuilt colour from the nearest
    // source pixel, which produced stair-stepped edges; it also used the
    // vertical phase for horizontal taps).
    // rows[j] = horizontally filtered row j (phase_x); then vertical (phase_y).
    var scaled = vec4<f32>(0.0);
    var usm_h = 0.0;
    var rows_y: array<f32, 6>;
    for (var j = 0; j < 6; j = j + 1) {
        var row = vec4<f32>(0.0);
        var row_usm = 0.0;
        for (var i = 0; i < 6; i = i + 1) {
            let px = rgba_at(x0 + i, y0 + j, sw, sh);
            row = row + px * coef(0, phase_x_int, i);
            row_usm = row_usm + getY(px) * coef(1, phase_x_int, i);
        }
        scaled = scaled + row * coef(0, phase_y_int, j);
        usm_h = usm_h + row_usm * coef(0, phase_y_int, j);
        rows_y[j] = getY(row);
    }
    var usm_v = 0.0;
    for (var j = 0; j < 6; j = j + 1) {
        usm_v = usm_v + rows_y[j] * coef(1, phase_y_int, j);
    }
    let y = getY(scaled);
    let y_usm = usm_h + usm_v;

    // Sharpness mapping: sharpness - 0.5 (NIS_Config.h:167), 0.5 = midpoint.
    let sharp = params.sharpness - 0.5;
    // Strength scaled (simplified from NIS_Config.h kSharpStrengthScale/Min).
    let strength = 0.4 + sharp * 1.2 * 1.25;
    let limit = 0.14 + sharp * 0.32 * 1.25;
    let y_usm_scaled = clamp(y_usm * strength, -limit, limit);

    // LTI reduction (ringing reduction) — simplified.
    let lti = 1.0 - saturate((abs(y - 0.5) - 0.45) * (1.0 / 0.45));
    let out_rgb = clamp(scaled.rgb + vec3<f32>(y_usm_scaled * lti), vec3<f32>(0.0), vec3<f32>(1.0));
    let out_a = clamp(scaled.a, 0.0, 1.0);

    textureStore(dest, pos, vec4<f32>(out_rgb, out_a));
}
