@group(0) @binding(0) var<uniform> view_projection: mat4x4<f32>;
@group(0) @binding(1) var textures: texture_2d_array<f32>;
@group(0) @binding(2) var filtering: sampler;

struct Varying {
    @builtin(position) clip: vec4<f32>,
    @location(0) colour: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) layer: i32,
    @location(3) @interpolate(flat) cutoff: f32,
};

@vertex fn vs(@location(0) position: vec3<f32>, @location(1) colour: vec3<f32>,
              @location(2) surface: vec4<f32>) -> Varying {
    var out: Varying;
    out.clip = view_projection * vec4<f32>(position, 1.0);
    out.colour = colour;
    out.uv = surface.xy;
    out.layer = i32(surface.z);
    out.cutoff = surface.w;
    return out;
}

@fragment fn fs(in: Varying) -> @location(0) vec4<f32> {
    let pixel = textureSample(textures, filtering, in.uv, in.layer);
    if (in.layer != 0 && pixel.a < in.cutoff) { discard; }
    let base = select(pixel.rgb, vec3<f32>(1.0), in.layer == 0);
    return vec4<f32>(in.colour * base, 1.0);
}
