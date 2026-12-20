@group(0) @binding(0) var<uniform> view_projection: mat4x4<f32>;

struct Varying {
    @builtin(position) clip: vec4<f32>,
    @location(0) colour: vec3<f32>,
};

@vertex fn vs(@location(0) position: vec3<f32>, @location(1) colour: vec3<f32>) -> Varying {
    var out: Varying;
    out.clip = view_projection * vec4<f32>(position, 1.0);
    out.colour = colour;
    return out;
}

@fragment fn fs(in: Varying) -> @location(0) vec4<f32> {
    return vec4<f32>(in.colour, 1.0);
}
