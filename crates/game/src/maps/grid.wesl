// Standard PBR fragment, with a world-space metric grid darkening the base color.
// Forward rendering only.

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
};

// Line widths in meters, and how much each kind darkens the surface.
const MINOR_SPACING: f32 = 1.0;
const MINOR_WIDTH: f32 = 0.025;
const MINOR_INK: f32 = 0.12;
const MAJOR_SPACING: f32 = 10.0;
const MAJOR_WIDTH: f32 = 0.06;
const MAJOR_INK: f32 = 0.28;

// Coverage of grid lines `spacing` apart and `width` wide at `uv` (meters), anti-aliased.
// Lines never get thinner than a pixel (their ink is scaled down instead) and fade out
// where a cell gets smaller than a few pixels: no moiré far away.
fn lines(uv: vec2<f32>, spacing: f32, width: f32) -> f32 {
    let cell = uv / spacing;
    let pixel = max(fwidth(cell), vec2<f32>(1e-5));
    let distance = abs(fract(cell - 0.5) - 0.5);
    let half = vec2<f32>(0.5 * width / spacing);
    let drawn = max(half, pixel * 0.5);
    let coverage = (1.0 - smoothstep(drawn - pixel * 0.5, drawn + pixel * 0.5, distance)) * (half / drawn);
    let fade = 1.0 - smoothstep(0.1, 0.35, max(pixel.x, pixel.y));
    return max(coverage.x, coverage.y) * fade;
}

fn grid_ink(position: vec3<f32>, normal: vec3<f32>) -> f32 {
    let n = abs(normal);
    var uv = position.xz;
    if n.x > n.y && n.x >= n.z {
        uv = position.zy;
    } else if n.z > n.y && n.z > n.x {
        uv = position.xy;
    }
    let minor = lines(uv, MINOR_SPACING, MINOR_WIDTH) * MINOR_INK;
    let major = lines(uv, MAJOR_SPACING, MAJOR_WIDTH) * MAJOR_INK;
    return max(minor, major);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr_input = pbr_input_from_standard_material(in, is_front);
    pbr_input.material.base_color = alpha_discard(
        pbr_input.material.flags,
        pbr_input.material.alpha_cutoff,
        pbr_input.material.base_color
    );
    let ink = grid_ink(in.world_position.xyz, in.world_normal);
    let base = pbr_input.material.base_color;
    pbr_input.material.base_color = vec4<f32>(base.rgb * (1.0 - ink), base.a);

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr_input);
    out.color = main_pass_post_lighting_processing(pbr_input, out.color);
    return out;
}
