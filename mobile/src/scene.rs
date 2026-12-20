//! Small offline slice of aurora-viewer/src/demo.rs, centred on its plaza.
//! Same Z-up coordinates, raw shape parameters and tessellator as the desktop viewer.
use aurora_prim::{RawShape, generate_volume, params::*};
use glam::{Quat, Vec3};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Vertex {
    position: [f32; 3],
    colour: [f32; 3],
}

pub fn plaza() -> Vec<Vertex> {
    let mut vertices = Vec::new();
    let mesh = |path_curve, profile_curve, path_scale_y, profile_hollow| {
        let raw = RawShape {
            path_curve, profile_curve, path_scale_x: 100, path_scale_y, profile_hollow,
            ..Default::default()
        };
        generate_volume(&raw.to_params(), 2.5)
    };
    let cylinder = mesh(LL_PCODE_PATH_LINE, LL_PCODE_PROFILE_CIRCLE, 100, 0);
    let sphere = mesh(LL_PCODE_PATH_CIRCLE, LL_PCODE_PROFILE_CIRCLE_HALF, 100, 0);
    let ring = mesh(LL_PCODE_PATH_CIRCLE, LL_PCODE_PROFILE_CIRCLE, 175, 0);
    let rim = mesh(LL_PCODE_PATH_LINE, LL_PCODE_PROFILE_CIRCLE, 100, 47500);
    let mut add = |shape: &aurora_prim::VolumeMesh, centre: Vec3, scale: Vec3,
                   rotation: Quat, colour: Vec3, lit: bool| {
        for face in &shape.faces {
            for &index in &face.indices {
                let i = usize::from(index);
                let p = Vec3::from_array(face.positions[i]);
                let normal = (rotation * (Vec3::from_array(face.normals[i]) / scale)).normalize_or_zero();
                let sun = Vec3::new(-0.45, -0.6, 0.66);
                let light = if lit { 0.32 + 0.68 * normal.dot(sun).max(0.0) } else { 1.0 };
                vertices.push(Vertex {
                    position: (centre + rotation * (p * scale)).to_array(),
                    colour: (colour * light).to_array(),
                });
            }
        }
    };
    let navy = Vec3::new(0.034, 0.052, 0.105);
    let violet = Vec3::new(0.44, 0.17, 0.92);
    let teal = Vec3::new(0.12, 0.89, 0.78);
    let id = Quat::IDENTITY;
    add(&cylinder, -Vec3::Z * 0.25, Vec3::new(24., 24., 0.5), id, navy, true);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::FRAC_PI_4;
        let p = Vec3::new(a.cos(), a.sin(), 0.) * 10.;
        let c = if i % 2 == 0 { violet } else { Vec3::new(0.11, 0.18, 0.62) };
        add(&cylinder, p + Vec3::Z * 2.75, Vec3::new(0.6, 0.6, 5.5), id, c, true);
        add(&sphere, p + Vec3::Z * 5.65, Vec3::splat(0.9), id, teal, false);
        add(&cylinder, p + Vec3::Z * 0.16, Vec3::new(1.3, 1.3, 0.32), id, c, true);
    }
    for radius in [2.8, 3.2, 9.2, 11.8] {
        add(&rim, Vec3::ZERO, Vec3::new(radius * 2., radius * 2., 0.018), id, teal * 0.52, false);
    }
    add(&ring, Vec3::Z * 3.65, Vec3::splat(5.), Quat::from_rotation_x(0.4), violet, true);
    add(&sphere, Vec3::Z * 3.65, Vec3::splat(1.35), id, teal, false);
    vertices
}

#[test]
fn plaza_contains_finite_triangles() {
    let vertices = plaza();
    assert!(vertices.len() > 300 && vertices.len() % 3 == 0);
    assert!(vertices.iter().all(|v| v.position.iter().all(|x| x.is_finite())));
}

// Draw root bounds until the live material and mesh decoders are connected.
pub fn live(items: &[crate::session::Marker]) -> Vec<Vertex> {
    let mut out = Vec::with_capacity(items.len() * 36);
    let eye = Vec3::Z * 0.65;
    for m in items {
        let extent = m.size.clamp(Vec3::splat(0.01), Vec3::splat(256.)) * 0.5;
        let local = m.rotation.conjugate() * (eye - m.position);
        if local.abs().cmplt(extent).all() { continue; }
        for (n, u, v) in [(Vec3::X,Vec3::Y,Vec3::Z),(Vec3::Y,Vec3::Z,Vec3::X),(Vec3::Z,Vec3::X,Vec3::Y)] {
            for sign in [-1.,1.] {
                let normal = n * sign;
                let light = 0.35 + 0.65 * (m.rotation * normal).dot(Vec3::new(-0.45,-0.6,0.66)).max(0.);
                for corner in [-u-v,u-v,u+v,-u-v,u+v,v-u] {
                    let p = m.position + m.rotation * ((normal + corner) * extent);
                    out.push(Vertex { position: p.to_array(), colour: (m.colour * light).to_array() });
                }
            }
        }
    }
    out
}

#[test]
fn bounds_skip_enclosing_shells() {
    let mut m = crate::session::Marker { position: Vec3::ZERO, size: Vec3::splat(4.),
        rotation: Quat::IDENTITY, colour: Vec3::ONE };
    assert!(live(&[m]).is_empty());
    m.position = Vec3::X * 5.;
    assert_eq!(live(&[m]).len(), 36);
}
