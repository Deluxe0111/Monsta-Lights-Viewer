//! Mobile CPU meshes. Reuse the viewer's asset readers and character data.
use aurora_assets::{MeshFace, Skeleton, SkinInfo};
use glam::{Mat4, Quat, Vec3};
use std::sync::LazyLock;

macro_rules! character {
    ($name:literal) => { include_bytes!(concat!("../../crates/aurora-viewer/assets/character/", $name)) };
}

pub type Bindings=std::sync::Arc<Vec<(usize,Mat4)>>;
pub struct Face {
    pub skin:Vec<[[u8;4];2]>,
    pub points: Vec<[f32;3]>,
    pub normals: Vec<[f32;3]>,
    pub uvs: Vec<[f32;2]>,
    pub indices: Vec<u16>,
}
#[derive(Default)]
pub struct Model {
    pub faces: Vec<Face>,
    pub rigged: bool,
    pub bind:Bindings,
    pub overrides:Option<SkinInfo>,
}

impl Model {
    pub fn bytes(&self) -> usize {
        self.faces.iter().map(|f| (f.points.len()+f.normals.len())*12 + f.indices.len()*2+(f.uvs.len()+f.skin.len())*8).sum()
    }
}

static SKELETON: LazyLock<Option<Skeleton>> = LazyLock::new(||
    Skeleton::parse(character!("avatar_skeleton.xml")).ok());

pub fn skeleton()->&'static Skeleton { SKELETON.as_ref().expect("packaged skeleton") }

fn pack(j:[u8;4],weights:[f32;4])->[[u8;4];2] {
    let sum=weights.iter().sum::<f32>();
    let w=weights.map(|v|(v*255./sum.max(0.00001)).round() as u8);
    [j,w]
}

// Lower the arms from the reference T-pose with the same shoulder transform
// for base vertices, clothing bones and rigid attachment anchors.
pub fn rest_pose(sk:&Skeleton, index:usize) -> Mat4 {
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
fn pose_body(m:&mut aurora_assets::LlmMesh,skin:&mut Vec<[[u8;4];2]>) {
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
    let index=|i:usize|slots.get(i).copied().flatten().unwrap_or(root) as u8;
    for (i,p) in m.positions.iter_mut().enumerate() {
        let w=m.weights.get(i).copied().unwrap_or(0.).max(0.);
        skin.push(pack([index(w as usize),index((w as usize).saturating_add(1)),0,0],
            [1.-w.fract(),w.fract(),0.,0.]));
        *p=(Vec3::from_array(*p)-pelvis).to_array();
    }
}

fn joint(name: &str) -> Option<Mat4> {
    let sk = SKELETON.as_ref()?;
    let pelvis = sk.joints.get(sk.find("mPelvis")?)?.world_position();
    let i = sk.find(name)?;
    Some(Mat4::from_translation(-pelvis) * rest_pose(sk,i) * sk.joints[i].world)
}

// Same attachment definitions as scene/avatar.rs. HUD points never enter the world.
static ANCHORS: LazyLock<std::collections::HashMap<u8,(Vec3,Quat,usize,Vec3,Quat)>> = LazyLock::new(|| {
    let xml = include_str!("../../crates/aurora-viewer/assets/character/avatar_lad.xml");
    let mut out = std::collections::HashMap::new();
    for tag in xml.split("<attachment_point").skip(1) {
        let Some((attrs,_)) = tag.split_once('>') else { continue };
        let attr = |key:&str| attrs.split_once(&format!("{key}=\"")).and_then(|(_,r)| r.split_once('"')).map(|(v,_)| v);
        let Some(id) = attr("id").and_then(|v| v.parse::<u8>().ok()) else { continue };
        if (31..=38).contains(&id) { continue; }
        let Some(bone)=attr("joint").and_then(|name|skeleton().find(name)) else {continue};
        let Some(m) = attr("joint").and_then(joint) else { continue };
        let vector = |name| {
            let mut xyz = attr(name).unwrap_or("").split_whitespace().filter_map(|s| s.parse::<f32>().ok());
            Vec3::new(xyz.next().unwrap_or_default(),xyz.next().unwrap_or_default(),xyz.next().unwrap_or_default())
        };
        let (_,r,_) = m.to_scale_rotation_translation();
        // LLVOAvatar::initAttachmentPoints uses XYZ, not the skeleton's Maya convention.
        let v=vector("rotation")*std::f32::consts::PI/180.;
        let q=Quat::from_euler(glam::EulerRot::XYZ,v.x,v.y,v.z);
        let p=vector("position");
        out.insert(id,(m.transform_point3(p),r*q,bone,p,q));
    }
    out
});

pub fn anchor(point:u8) -> Option<(Vec3,Quat)> { ANCHORS.get(&point).map(|a|(a.0,a.1)) }
pub fn bone_anchor(point:u8)->Option<(usize,Vec3,Quat)> { ANCHORS.get(&point).map(|a|(a.2,a.3,a.4)) }

#[cfg(test)]
pub static BODY: LazyLock<Model> = LazyLock::new(||body(&[]));
pub fn body(values:&[u8])->Model {
    let weights=crate::shape::PARAMS.effective_weights(values);
    let mut faces = Vec::new();
    for (file,bytes) in [("avatar_head.llm",character!("avatar_head.llm").as_slice()),
        ("avatar_upper_body.llm",character!("avatar_upper_body.llm").as_slice()),
        ("avatar_lower_body.llm",character!("avatar_lower_body.llm").as_slice())] {
        if let Ok(mut m) = aurora_assets::parse_llm(bytes) {
            crate::shape::morph(file,&mut m,&weights);
            let mut skin=Vec::new();
            pose_body(&mut m,&mut skin);
            faces.push(Face {skin, points: m.positions, uvs: m.uvs, normals: m.normals,
                indices: m.faces.into_iter().flatten().collect() });
        }
    }
    let sk=skeleton();
    let origin=Mat4::from_translation(sk.joints[sk.find("mPelvis").unwrap()].world_position());
    let bind=sk.joints.iter().enumerate().map(|(i,j)|(i,j.world.inverse()*origin)).collect();
    Model {faces,rigged:true,overrides:None,bind:std::sync::Arc::new(bind)}
}

pub fn prim(params: &aurora_prim::VolumeParams,lod:u8) -> Model {
    let faces = aurora_prim::generate_volume(params, match lod {3=>4.,2=>2.5,_=>1.5}).faces.into_iter().map(|f| Face {
        skin:Vec::new(),points: f.positions, uvs: f.uvs, normals: f.normals, indices: f.indices,
    }).collect();
    Model { faces, ..Default::default() }
}

// Only reconcile near-parallel normals on coincident, identically weighted
// vertices of one asset. Any crease in the group vetoes the entire merge.
fn smooth_splits(faces:&mut [Face]){
    let count=faces.iter().map(|f|f.skin.len()).sum::<usize>();
    if count>200_000{return;}
    let mut groups=std::collections::HashMap::with_capacity(count);
    let key=|p:[f32;3],w:[[u8;4];2]|(p.map(|x|if x==0.{0}else{x.to_bits()}),w);
    for f in faces.iter(){
        for ((&p,&w),&n) in f.points.iter().zip(&f.skin).zip(&f.normals){
            let n=Vec3::from_array(n).normalize_or_zero();
            let (first,sum,num)=groups.entry(key(p,w)).or_insert((n,Vec3::ZERO,0i32));
            if first.dot(n)<0.984808 { *num=-1; }
            if *num>=0 { *sum+=n; *num+=1; }
        }
    }
    for f in faces{
        for ((&p,&w),n) in f.points.iter().zip(&f.skin).zip(&mut f.normals){
            if let Some((_,sum,num))=groups.get(&key(p,w)){
                if *num>1 { *n=sum.normalize_or_zero().to_array(); }
            }
        }
    }
}

#[test]
fn rigged_splits_respect_creases_and_weights(){
    let face=|u:f32| Face{points:vec![[0.;3],[1.;3],[2.;3]],skin:vec![[[0;4],[255,0,0,0]];3],
        normals:vec![[0.,0.,1.];3],uvs:vec![[u,0.];3],indices:vec![0,1,2]};
    let mut f=[face(0.),face(1.)];
    f[1].normals=vec![[0.1,0.,1.],[1.,0.,0.],[0.1,0.,1.]];
    f[1].skin[2][0][0]=1;
    smooth_splits(&mut f);
    assert_eq!(f[0].normals[0],f[1].normals[0]);
    assert_ne!(f[0].uvs[0],f[1].uvs[0]);
    for i in 1..3 { assert_ne!(f[0].normals[i],f[1].normals[i]); }
}

// Keep bind-space data shared between wearers. The GPU applies each wearer's palette.
pub fn imported(faces: Vec<MeshFace>, skin: Option<SkinInfo>) -> Model {
    let rig=&crate::motion::RIG;
    let bind:Vec<_>=skin.as_ref().map(|s|s.joint_names.iter().take(s.inverse_bind.len().min(256)).enumerate().map(|(i,name)| {
        (*rig.names.get(name).unwrap_or(&rig.pelvis),s.bind_pose(i).unwrap_or(s.bind_shape))
    }).collect()).unwrap_or_default();
    let mut rigged=false;
    let mut faces:Vec<Face>=faces.into_iter().map(|f| {
        let mut skin=Vec::new();
        if !bind.is_empty() && !f.positions.is_empty() && f.weights.len()==f.positions.len() && f.joints.len()==f.positions.len() {
            rigged=true;
            for (j,w) in f.joints.iter().zip(&f.weights) {
                let mut weights=*w;
                for k in 0..4 {
                    if j[k] as usize>=bind.len() || !weights[k].is_finite() || weights[k]<0. {
                        weights[k]=0.;
                    }
                }
                skin.push(pack(*j,weights));
            }
        }
        Face {skin,points:f.positions,uvs:f.uvs,normals:f.normals,indices:f.indices}
    }).collect();
    if rigged { smooth_splits(&mut faces); }
    let overrides=skin.filter(|s|!s.alt_inverse_bind.is_empty());
    Model {faces,rigged,overrides,bind:std::sync::Arc::new(bind)}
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
