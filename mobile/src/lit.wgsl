// Experimental forward pass. Shares the base shader's palette and rotation.
@group(0) @binding(5) var details: texture_2d_array<f32>;
@group(0) @binding(6) var<uniform> eye: vec4<f32>;

struct LitVertex {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) @interpolate(flat) tint: vec4<f32>,
    @location(4) @interpolate(flat) layers: vec3<u32>,
    @location(5) maps: vec4<f32>,
    @location(6) glow: vec2<f32>,
    @location(7) @interpolate(flat) factors: vec4<f32>,
}

fn coord(uv:vec2<f32>, tr:vec4<f32>, angle:f32) -> vec2<f32> {
    let p = vec2<f32>(uv.x,1.0-uv.y)*tr.zw;
    let c = cos(angle);
    let s = sin(angle);
    return vec2<f32>(p.x*c+p.y*s,-p.x*s+p.y*c)+tr.xy;
}

fn unit(v:vec3<f32>) -> vec3<f32> {
    return v * inverseSqrt(max(dot(v,v),1e-16));
}

@vertex fn vs_lit(@location(0) position: vec3<f32>, @location(1) colour: vec3<f32>,
              @location(2) uv0: vec2<f32>, @location(9) joints: vec4<u32>, @location(10) weights: vec4<f32>, @location(3) offset: vec4<f32>,
              @location(4) q: vec4<f32>, @location(5) scale: vec4<f32>,
              @location(6) tint: vec4<f32>, @location(7) u: vec4<f32>, @location(8) v: vec4<f32>,
              @location(11) normal_tr: vec4<f32>, @location(12) mr_tr: vec4<f32>,
              @location(13) glow_tr: vec4<f32>, @location(14) angles: vec4<f32>,
              @location(15) factors: vec4<f32>) -> LitVertex {
    let posed = deform(position,colour,joints,weights,u.w,v.w);
    let world = offset.xyz + rotate(q,posed.p * scale.xyz);
    let uv = vec3<f32>(uv0,1.0);
    var out: LitVertex;
    out.world = world;
    out.clip = view_projection * vec4<f32>(world,1.0);
    out.normal = unit(rotate(q,posed.n / scale.xyz));
    out.uv = vec2<f32>(dot(u.xyz,uv),dot(v.xyz,uv));
    out.tint = tint;
    out.layers = vec3<u32>(u32(scale.w),u32(offset.w),u32(angles.w));
    out.maps = vec4<f32>(coord(uv0,normal_tr,angles.x),coord(uv0,mr_tr,angles.y));
    out.glow = coord(uv0,glow_tr,angles.z);
    out.factors = factors;
    return out;
}

@fragment fn fs_lit(in: LitVertex) -> @location(0) vec4<f32> {
    let dx = dpdx(in.uv);
    let dy = dpdy(in.uv);
    let px = dpdx(in.world);
    let py = dpdy(in.world);
    let mx = dpdx(in.maps);
    let my = dpdy(in.maps);
    let ex = dpdx(in.glow);
    let ey = dpdy(in.glow);
    let layer = i32(in.layers.x);
    var pixel = vec4<f32>(1.0);
    if layer >= 256 {
        pixel = textureSampleGrad(overflow_maps, filtering, in.uv, layer-256, dx, dy);
    } else if layer != 0 {
        pixel = textureSampleGrad(textures, filtering, in.uv, layer, dx, dy);
    }
    if layer != 0 && pixel.a < in.tint.w { discard; }
    let base = pixel.rgb * in.tint.rgb;
    if in.layers.y == 2u { return vec4<f32>(base,1.0); }

    let ids = in.layers.z;
    let bump = i32(ids & 63u);
    let mr = i32((ids >> 6u) & 63u);
    let glow = i32(ids >> 12u);
    var n = unit(in.normal);
    let det = mx.x*my.y - my.x*mx.y;
    if bump != 0 && abs(det) > 1e-14 {
        let map_n = textureSampleGrad(details,filtering,in.maps.xy,bump-1,mx.xy,my.xy).rgb*2.0-1.0;
        let tangent = (px*my.y-py*mx.y)*sign(det);
        let t = unit(tangent-n*dot(n,tangent));
        let b = cross(n,t)*sign(dot(cross(n,t),(py*mx.x-px*my.x)*sign(det)));
        n = unit(t*map_n.x + b*map_n.y + n*map_n.z);
    }
    var surface = in.factors.xy;
    if mr != 0 {
        surface *= textureSampleGrad(details,filtering,in.maps.zw,mr-1,mx.zw,my.zw).bg;
    }
    let rg = u32(in.factors.z);
    var emission = vec3<f32>(f32(rg & 255u)/255.0,f32(rg >> 8u)/255.0,in.factors.w);
    if glow != 0 {
        // Approximate sRGB decode in the shared linear data bank.
        let e = textureSampleGrad(details,filtering,in.glow,glow-1,ex,ey).rgb;
        emission *= e*e;
    }
    let sun = vec3<f32>(-0.45,-0.60,0.66);
    let half_dir = unit(sun + unit(eye.xyz-in.world));
    let direct = max(dot(n,sun),0.0);
    let ambient = mix(vec3<f32>(0.34,0.32,0.31),vec3<f32>(0.58,0.61,0.66),0.5+0.5*n.z);
    let smoothness = 1.0-clamp(surface.y,0.0,1.0);
    let shine = pow(max(dot(n,half_dir),0.0),4.0+96.0*smoothness*smoothness);
    let specular = mix(vec3<f32>(0.04),base,surface.x);
    let diffuse = base*(ambient+direct*0.54)*(1.0-0.35*surface.x);
    return vec4<f32>(diffuse+specular*shine*direct*(0.3+2.7*smoothness)+emission,1.0);
}
