// Experimental forward pass. Shares the base shader's palette and rotation.
@group(0) @binding(5) var details: texture_2d_array<f32>;
struct Lights {
    eye:vec4<f32>,
    sun:vec4<f32>,
    factors:vec4<f32>,
    lamps:array<vec4<f32>,16>,
    probe:vec4<f32>,
}
@group(0) @binding(6) var<uniform> lights: Lights;
@group(0) @binding(8) var room: texture_cube<f32>;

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
    let st = face_st(uv0,position,colour,scale.xyz,offset.w);
    let uv = vec3<f32>(st,1.0);
    var out: LitVertex;
    out.world = world;
    out.clip = view_projection * vec4<f32>(world,1.0);
    out.normal = unit(rotate(q,posed.n / scale.xyz));
    out.uv = vec2<f32>(dot(u.xyz,uv),dot(v.xyz,uv));
    out.tint = tint;
    out.layers = vec3<u32>(u32(scale.w),u32(offset.w)&3u,u32(angles.w));
    out.maps = vec4<f32>(coord(st,normal_tr,angles.x),coord(st,mr_tr,angles.y));
    out.glow = coord(st,glow_tr,angles.z);
    out.factors = factors;
    return out;
}

@fragment fn fs_lit(in: LitVertex) -> @location(0) vec4<f32> {return shade_lit(in,false);}
@fragment fn fs_lit_solid(in: LitVertex) -> @location(0) vec4<f32> {return shade_lit(in,true);}

// Smooth response at the roughness boundary and soften high-frequency
// reflections on curved surfaces without changing fullbright or emission.
fn room_colour(ray:vec3<f32>,rough:f32)->vec3<f32>{
    let spread=0.12*rough*rough;
    let d=vec2<f32>(spread,-spread);
    return 0.25*(
        textureSampleLevel(room,filtering,ray+d.xxx,0.0).rgb +
        textureSampleLevel(room,filtering,ray+d.xyy,0.0).rgb +
        textureSampleLevel(room,filtering,ray+d.yxy,0.0).rgb +
        textureSampleLevel(room,filtering,ray+d.yyx,0.0).rgb);
}

fn shade_lit(in: LitVertex,solid:bool) -> vec4<f32> {
    let dx = dpdx(in.uv);
    let dy = dpdy(in.uv);
    let px = dpdx(in.world);
    let py = dpdy(in.world);
    let mx = dpdx(in.maps);
    let my = dpdy(in.maps);
    let ex = dpdx(in.glow);
    let ey = dpdy(in.glow);
    let layer = i32(in.layers.x);
    let pixel = sample_base(layer,in.uv,dx,dy);
    let alpha = opacity(pixel.a,in.tint.w);
    let geo = unit(in.normal);
    let nx = dpdx(geo);
    let ny = dpdy(geo);
    let variance = min(0.12,0.25*(dot(nx,nx)+dot(ny,ny)));
    if solid && alpha<0.999 { discard; }
    if layer != 0 && pixel.a < in.tint.w { discard; }
    let base = pixel.rgb * in.tint.rgb;
    if in.layers.y == 2u { return vec4<f32>(base,alpha); }

    let ids = in.layers.z;
    let bump = i32(ids & 63u);
    let mr = i32((ids >> 6u) & 63u);
    let glow = i32(ids >> 12u);
    var n = geo;
    let det = mx.x*my.y - my.x*mx.y;
    if bump != 0 && abs(det) > 1e-14 {
        let map_n = textureSampleGrad(details,filtering,in.maps.xy,bump-1,mx.xy,my.xy).rgb*2.0-1.0;
        let tangent = (px*my.y-py*mx.y)*sign(det);
        let t = unit(tangent-n*dot(n,tangent));
        let b = cross(n,t)*sign(dot(cross(n,t),(py*mx.x-px*my.x)*sign(det)));
        if dot(t,t)>0.99 && dot(b,b)>0.99 && dot(map_n,map_n)>0.0001 {
            n = unit(t*map_n.x + b*map_n.y + n*map_n.z);
        }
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
    let sun = lights.sun.xyz;
    let half_dir = unit(sun + unit(lights.eye.xyz-in.world));
    let direct = max(dot(n,sun),0.0)*lights.sun.w;
    let ambient = mix(vec3<f32>(0.34,0.32,0.31),vec3<f32>(0.58,0.61,0.66),0.5+0.5*n.z);
    let rough = sqrt(clamp(surface.y*surface.y+variance,0.0009,1.0));
    let smoothness = 1.0-rough;
    let shine = pow(max(dot(n,half_dir),0.0),4.0+96.0*smoothness*smoothness);
    let specular = mix(vec3<f32>(0.04),base,surface.x);
    var irradiance = ambient*lights.factors.x + direct*0.54;
    for(var i=0u; i<u32(lights.factors.w); i++){
        let pos = lights.lamps[2u*i];
        let lamp = lights.lamps[2u*i+1u];
        let delta = pos.xyz-in.world;
        let fall = max(1.0-length(delta)/pos.w,0.0);
        irradiance += lamp.rgb*lamp.a*fall*fall*max(dot(n,unit(delta)),0.0);
    }
    let diffuse = base*irradiance*(1.0-0.35*surface.x);
    var result = diffuse+specular*shine*direct*(0.3+2.0*smoothness);
    if lights.factors.z>0.0 && smoothness>0.1 {
        let v = unit(lights.eye.xyz-in.world);
        let ray = reflect(-v,n);
        let reflected = room_colour(ray,rough);
        let fresnel = specular + (vec3<f32>(1.0)-specular)*pow(1.0-clamp(dot(n,v),0.0,1.0),5.0);
        let weight = lights.factors.z*smoothness*smoothness*smoothstep(0.1,0.35,smoothness);
        result = result*(1.0-weight*surface.x*0.6)+reflected*fresnel*weight;
    }
    // Roll off bright lighting by luminance peak, preserving hue.
    let peak = max(max(result.r,result.g),result.b);
    let excess = max(peak-0.75,0.0);
    let gain = min(1.0,(0.75+excess/(1.0+4.0*excess))/max(peak,0.0001));
    return vec4<f32>(result*gain+emission*lights.factors.y,alpha);
}
