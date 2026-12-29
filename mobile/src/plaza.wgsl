@group(0) @binding(0) var<uniform> view_projection: mat4x4<f32>;
@group(0) @binding(1) var textures: texture_2d_array<f32>;
@group(0) @binding(4) var overflow_maps: texture_2d_array<f32>;
@group(0) @binding(2) var filtering: sampler;

@group(0) @binding(3) var<storage,read> bones: array<mat4x4<f32>>;

@group(0) @binding(7) var avatars: texture_2d_array<f32>;

// Match desktop planarProjection before applying the face's UV transform.
fn face_st(uv:vec2<f32>, pos:vec3<f32>, normal:vec3<f32>, scale:vec3<f32>, flags:f32)->vec2<f32> {
    if flags < 4.0 { return uv; }
    let n = normal * inverseSqrt(max(dot(normal,normal),1e-16));
    var b = vec3<f32>(1.0,0.0,0.0);
    if abs(n.x) >= 0.5 {
        b = vec3<f32>(0.0,sign(n.x),0.0);
    } else if n.y > 0.0 { b = -b; }
    let p = pos * abs(scale);
    return vec2<f32>(0.5+2.0*dot(b,p),0.5-2.0*dot(cross(b,n),p));
}

fn sample_base(layer:i32,uv:vec2<f32>,dx:vec2<f32>,dy:vec2<f32>)->vec4<f32>{
    if layer >= 512 {return textureSampleGrad(avatars,filtering,uv,layer-512,dx,dy);}
    if layer >= 256 {return textureSampleGrad(overflow_maps,filtering,uv,layer-256,dx,dy);}
    if layer != 0 {return textureSampleGrad(textures,filtering,uv,layer,dx,dy);}
    return vec4<f32>(1.0);
}

fn opacity(pixel:f32,cutoff:f32)->f32{
    if cutoff<0.0 {return -cutoff*pixel;}
    return 1.0;
}

struct Varying {
    @builtin(position) clip: vec4<f32>,
    @location(0) colour: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) @interpolate(flat) layer: i32,
    @location(3) @interpolate(flat) cutoff: f32,
};

fn rotate(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    return v + 2.0 * cross(q.xyz, cross(q.xyz,v) + q.w * v);
}

struct PoseVertex { p: vec3<f32>, n: vec3<f32> }
fn deform(position:vec3<f32>,colour:vec3<f32>,joints:vec4<u32>,weights:vec4<f32>,start:f32,count:f32) -> PoseVertex {
    var p = position;
    var local_n = colour;
    if start > 0.0 {
        var sum = 0.0;
        var point = vec3<f32>(0.0);
        var direction = vec3<f32>(0.0);
        for (var k=0u; k<4u; k++) {
            if weights[k] > 0.0 && joints[k] < u32(count) {
                let m = bones[u32(start)+joints[k]];
                point += (m*vec4<f32>(position,1.0)).xyz*weights[k];
                direction += (m*vec4<f32>(colour,0.0)).xyz*weights[k];
                sum += weights[k];
            }
        }
        if sum > 0.0 {
            p = point/sum;
            local_n = direction/sum;
        }
    }
    return PoseVertex(p,local_n);
}

@vertex fn vs(@location(0) position: vec3<f32>, @location(1) colour: vec3<f32>,
              @location(2) uv0: vec2<f32>, @location(9) joints: vec4<u32>, @location(10) weights: vec4<f32>, @location(3) offset: vec4<f32>,
              @location(4) q: vec4<f32>, @location(5) scale: vec4<f32>,
              @location(6) tint: vec4<f32>, @location(7) u: vec4<f32>, @location(8) v: vec4<f32>) -> Varying {
    var out: Varying;
    out.clip = view_projection * vec4<f32>(position, 1.0);
    out.colour = colour;
    out.uv = uv0;
    out.layer = 0;
    out.cutoff = 0.0;
    if offset.w > 0.0 {
        let posed = deform(position,colour,joints,weights,u.w,v.w);
        let p = posed.p;
        let local_n = posed.n;
        var world = offset.xyz + rotate(q,p * scale.xyz);
        var normal = rotate(q,local_n / scale.xyz);
        out.clip = view_projection * vec4<f32>(world,1.0);
        let n = normal * inverseSqrt(max(dot(normal,normal),0.0000000001));
        let light = 0.48 + 0.43 * max(dot(n,vec3<f32>(-0.45,-0.6,0.66)),0.0) + 0.09*n.z;
        out.colour = tint.rgb * select(light,1.0,(u32(offset.w) & 3u) == 2u);
        let uv = vec3<f32>(face_st(uv0,position,colour,scale.xyz,offset.w),1.0);
        out.uv = vec2<f32>(dot(u.xyz,uv),dot(v.xyz,uv));
        out.layer = i32(scale.w);
        out.cutoff = tint.w;
    }
    return out;
}

@fragment fn fs(in: Varying) -> @location(0) vec4<f32> {return shade_base(in,false);}
@fragment fn fs_solid(in: Varying) -> @location(0) vec4<f32> {return shade_base(in,true);}

fn shade_base(in: Varying,solid:bool) -> vec4<f32> {
    let dx = dpdx(in.uv);
    let dy = dpdy(in.uv);
    let pixel = sample_base(in.layer,in.uv,dx,dy);
    if (in.layer != 0 && pixel.a < in.cutoff) { discard; }
    if solid && in.cutoff < 0.0 && opacity(pixel.a,in.cutoff)<0.999 {discard;}
    let base = select(pixel.rgb, vec3<f32>(1.0), in.layer == 0);
    return vec4<f32>(in.colour * base, opacity(pixel.a,in.cutoff));
}
