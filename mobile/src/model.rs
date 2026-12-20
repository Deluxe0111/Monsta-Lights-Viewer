//! Mobile CPU meshes. Reuse the viewer's asset readers and character data.
use aurora_assets::{MeshFace, Skeleton, SkinInfo};
use glam::{Mat4, Quat, Vec3};
use std::sync::LazyLock;

macro_rules! character {
    ($name:literal) => { include_bytes!(concat!("../../crates/aurora-viewer/assets/character/", $name)) };
}

pub struct Face {
    pub points: Vec<[f32;3]>,
    pub normals: Vec<[f32;3]>,
    pub uvs: Vec<[f32;2]>,
    pub indices: Vec<u16>,
}
#[derive(Default)]
pub struct Model {
    pub faces: Vec<Face>,
    pub rigged: bool,
}

impl Model {
    pub fn bytes(&self) -> usize {
        self.faces.iter().map(|f| (f.points.len()+f.normals.len())*12 + f.indices.len()*2+f.uvs.len()*8).sum()
    }
}

static SKELETON: LazyLock<Option<Skeleton>> = LazyLock::new(||
    Skeleton::parse(character!("avatar_skeleton.xml")).ok());

// Lower the arms from the reference T-pose with the same shoulder transform
// for base vertices, clothing bones and rigid attachment anchors.
fn rest_pose(sk:&Skeleton, index:usize) -> Mat4 {
    let mut cursor = Some(index);
    while let Some(j) = cursor {
        let bone = &sk.joints[j];
        let angle = match bone.name.as_str() {
            "mShoulderLeft" => -1.23,
            "mShoulderRight" => 1.23,
            _ => { cursor = bone.parent; continue; }
        };
        let pivot = bone.world_position();
        return Mat4::from_translation(pivot)*Mat4::from_rotation_x(angle)*Mat4::from_translation(-pivot);
    }
    Mat4::IDENTITY
}

// LLM weights index adjacent entries in the depth-first render list.
// See aurora-viewer/src/scene/avatar.rs render_list and llm_skin.
fn pose_body(m:&mut aurora_assets::LlmMesh) {
    let Some(sk) = SKELETON.as_ref() else { return };
    let Some(root) = sk.find("mPelvis") else { return };
    let pelvis = sk.joints[root].world_position();
    let mut slots = Vec::new();
    for (i,j) in sk.joints.iter().enumerate() {
        if j.is_collision_volume || !m.joint_names.contains(&j.name) { continue; }
        let mut ancestor = j.parent;
        while let Some(a) = ancestor {
            if sk.joints[a].support=="base" { break; }
            ancestor = sk.joints[a].parent;
        }
        if slots.last()!=Some(&ancestor) { slots.push(ancestor); }
        slots.push(Some(i));
    }
    let palette: Vec<_> = slots.into_iter().map(|j| j.map_or(Mat4::IDENTITY, |i| rest_pose(sk,i))).collect();
    for (i,p) in m.positions.iter_mut().enumerate() {
        let w = m.weights.get(i).copied().unwrap_or(0.).max(0.);
        let a = palette.get(w as usize).copied().unwrap_or(Mat4::IDENTITY);
        let b = palette.get((w as usize).saturating_add(1)).copied().unwrap_or(a);
        let point = Vec3::from_array(*p);
        *p = (a.transform_point3(point).lerp(b.transform_point3(point),w.fract()) - pelvis).to_array();
        if let Some(n) = m.normals.get_mut(i) {
            let normal = Vec3::from_array(*n);
            *n = a.transform_vector3(normal).lerp(b.transform_vector3(normal),w.fract()).normalize_or_zero().to_array();
        }
    }
}

fn joint(name: &str) -> Option<Mat4> {
    let sk = SKELETON.as_ref()?;
    let pelvis = sk.joints.get(sk.find("mPelvis")?)?.world_position();
    let i = sk.find(name)?;
    Some(Mat4::from_translation(-pelvis) * rest_pose(sk,i) * sk.joints[i].world)
}

// Same attachment definitions as scene/avatar.rs. HUD points never enter the world.
static ANCHORS: LazyLock<std::collections::HashMap<u8,(Vec3,Quat)>> = LazyLock::new(|| {
    let xml = include_str!("../../crates/aurora-viewer/assets/character/avatar_lad.xml");
    let mut out = std::collections::HashMap::new();
    for tag in xml.split("<attachment_point").skip(1) {
        let Some((attrs,_)) = tag.split_once('>') else { continue };
        let attr = |key:&str| attrs.split_once(&format!("{key}=\"")).and_then(|(_,r)| r.split_once('"')).map(|(v,_)| v);
        let Some(id) = attr("id").and_then(|v| v.parse::<u8>().ok()) else { continue };
        if (31..=38).contains(&id) { continue; }
        let Some(m) = attr("joint").and_then(joint) else { continue };
        let vector = |name| {
            let mut xyz = attr(name).unwrap_or("").split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            Vec3::new(xyz.next().unwrap_or_default(),xyz.next().unwrap_or_default(),xyz.next().unwrap_or_default())
        };
        let (_,r,_) = m.to_scale_rotation_translation();
        out.insert(id,(m.transform_point3(vector("position")),r * aurora_assets::skeleton::maya_q_xyz(vector("rotation"))));
    }
    out
});

pub fn anchor(point:u8) -> Option<(Vec3,Quat)> { ANCHORS.get(&point).copied() }

// A neutral solid base bridges the interval before avatar attachments arrive.
pub static BODY: LazyLock<Model> = LazyLock::new(|| {
    let mut faces = Vec::new();
    for bytes in [character!("avatar_head.llm").as_slice(), character!("avatar_upper_body.llm").as_slice(),
                  character!("avatar_lower_body.llm").as_slice()] {
        if let Ok(mut m) = aurora_assets::parse_llm(bytes) {
            pose_body(&mut m);
            faces.push(Face { points: m.positions, uvs: m.uvs, normals: m.normals,
                indices: m.faces.into_iter().flatten().collect() });
        }
    }
    Model { faces, rigged: false }
});

pub fn prim(params: &aurora_prim::VolumeParams,lod:u8) -> Model {
    let faces = aurora_prim::generate_volume(params, match lod {3=>4.,2=>2.5,_=>1.5}).faces.into_iter().map(|f| Face {
        points: f.positions, uvs: f.uvs, normals: f.normals, indices: f.indices,
    }).collect();
    Model { faces, rigged: false }
}

// Skin once into the neutral skeleton. Animated palettes and shape morphs come later.
pub fn imported(faces: Vec<MeshFace>, skin: Option<SkinInfo>) -> Model {
    let palette: Vec<_> = skin.as_ref().map(|s| s.joint_names.iter().enumerate().map(|(i,name)| {
        joint(name).unwrap_or(Mat4::IDENTITY) * s.bind_pose(i).unwrap_or(s.bind_shape)
    }).collect()).unwrap_or_default();
    let mut rigged = false;
    let faces = faces.into_iter().map(|mut f| {
        if !palette.is_empty() && !f.weights.is_empty() {
            rigged = true;
            for (i, (js, ws)) in f.joints.iter().zip(&f.weights).enumerate() {
                let Some(p) = f.positions.get_mut(i) else { break };
                let n = f.normals.get(i).copied().unwrap_or([0.,0.,1.]);
                let (mut point,mut normal,mut weight) = (Vec3::ZERO,Vec3::ZERO,0.);
                for (j,w) in js.iter().zip(ws) {
                    if *w <= 0. { continue; }
                    if let Some(m) = palette.get(*j as usize) {
                        point += m.transform_point3(Vec3::from_array(*p)) * *w;
                        normal += m.transform_vector3(Vec3::from_array(n)) * *w;
                        weight += *w;
                    }
                }
                if weight > 0. && point.is_finite() {
                    *p = (point / weight).to_array();
                    if let Some(n) = f.normals.get_mut(i) { *n = normal.normalize_or_zero().to_array(); }
                }
            }
        }
        Face { points: f.positions, uvs: f.uvs, normals: f.normals, indices: f.indices }
    }).collect();
    Model { faces, rigged }
}

#[test]
fn packaged_character_has_three_parts_and_world_anchors() {
    assert_eq!(BODY.faces.len(),3);
    for face in &BODY.faces {
        assert!(!face.indices.is_empty());
        assert!(face.indices.iter().all(|i| (*i as usize) < face.points.len()));
    }
    let (min,max) = BODY.faces.iter().flat_map(|f| f.points.iter()).fold((0f32,0f32),
        |(lo,hi),p| (lo.min(p[2]),hi.max(p[2])));
    assert!(min < -0.85 && max > 0.6 && max < 1.0, "body height {min}..{max}");
    assert!(anchor(1).is_some() && anchor(2).is_some() && anchor(31).is_none());
    assert!(joint("mPelvis").unwrap().transform_point3(Vec3::ZERO).length() < 0.001);
}
