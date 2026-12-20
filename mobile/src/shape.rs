//! Mobile read-only subset of aurora-viewer/src/scene/{shape,morph}.rs.

use aurora_assets::Skeleton;
use aurora_llsd::xml;
use glam::Vec3;
use std::collections::{BTreeMap, HashMap};

const SEX_FEMALE: u8 = 1;
const SEX_MALE: u8 = 2;
const SEX_BOTH: u8 = 3;
/// "male" driver parameter.
const PARAM_MALE: i32 = 80;
/// "Hover" (raises the whole avatar).
const PARAM_HOVER: i32 = 11001;

#[derive(Debug, Clone)]
struct Driven {
    id: i32,
    min1: f32,
    max1: f32,
    max2: f32,
    min2: f32,
}

#[derive(Debug, Clone)]
struct BoneDelta {
    joint: usize,
    scale: Vec3,
    offset: Option<Vec3>,
}

#[derive(Debug, Clone)]
enum Kind {
    Skeleton(Vec<BoneDelta>),
    Driver(Vec<Driven>),
    Other,
}

#[derive(Debug, Clone)]
struct Param {
    group: u8,
    min: f32,
    max: f32,
    default: f32,
    sex: u8,
    kind: Kind,
}

/// The parameter definitions of `avatar_lad.xml`.
#[derive(Debug, Default)]
pub struct ShapeParams {
    params: BTreeMap<i32, Param>,
    /// Ids of the parameters sent in AvatarAppearance, in message order.
    transmitted: Vec<i32>,
}
/// Skeleton of one avatar: local joint positions and scales.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub local_pos: Vec<Vec3>,
    pub scale: Vec<Vec3>,
    pub male: bool,
    /// Hover parameter (m).
    pub hover: f32,
}

fn vec3(s: &str) -> Option<Vec3> {
    let v: Vec<f32> = s.split_whitespace().filter_map(|p| p.parse().ok()).collect();
    (v.len() == 3).then(|| Vec3::new(v[0], v[1], v[2]))
}

fn f32_attr(e: &xml::Element, name: &str) -> Option<f32> {
    e.attr(name).and_then(|v| v.trim().parse().ok())
}

/// U8_to_F32 (llquantize.h).
fn u8_to_f32(v: u8, lower: f32, upper: f32) -> f32 {
    let delta = upper - lower;
    let val = v as f32 / 255.0 * delta + lower;
    if val.abs() < delta / 255.0 { 0.0 } else { val }
}

impl ShapeParams {
    /// Parse every `<param>` of the file (skeleton, meshes, layers and
    /// drivers). Bones are resolved against the skeleton; scale deltas are
    /// inherited by the bones' collision volumes, as LLPolySkeletalDistortion::setInfo.
    pub fn parse(lad: &[u8], sk: &Skeleton, rig: &Rig) -> ShapeParams {
        let mut out = ShapeParams::default();
        let Ok(root) = xml::parse(lad) else {

            return out;
        };
        let mut stack = vec![&root];
        while let Some(el) = stack.pop() {
            // Shared parameters keep their first template, as LLCharacter's
            // addSharedVisualParam. The head's Eye Pop precedes the eyelash
            // copy, which has a wider internal range and must not redefine it.
            if el.name == "param"
                && let Some(id) = el.attr("id").and_then(|v| v.trim().parse::<i32>().ok())
                && let Some(param) = Self::parse_param(el, sk, rig)
            {
                out.params.entry(id).or_insert(param);
            }
            stack.extend(el.elements().collect::<Vec<_>>().into_iter().rev());
        }
        out.transmitted = out
            .params
            .iter()
            .filter(|(_, p)| p.group == 0 || p.group == 3)
            .map(|(id, _)| *id)
            .collect();

        out
    }

    fn parse_param(e: &xml::Element, sk: &Skeleton, rig: &Rig) -> Option<Param> {
        let min = f32_attr(e, "value_min").unwrap_or(0.0);
        let max = f32_attr(e, "value_max").unwrap_or(1.0);
        let default = f32_attr(e, "value_default").map(|d| d.clamp(min, max)).unwrap_or(0.0);
        let sex = match e.attr("sex").unwrap_or("both") {
            "male" => SEX_MALE,
            "female" => SEX_FEMALE,
            _ => SEX_BOTH,
        };
        let group = e.attr("group").and_then(|g| g.trim().parse().ok()).unwrap_or(0);
        let kind = if let Some(s) = e.child("param_skeleton") {
            let mut deltas: Vec<BoneDelta> = Vec::new();
            let mut set = |joint: usize, scale: Vec3, offset: Option<Vec3>| {
                // later entries for the same joint replace earlier ones (map)
                match deltas.iter_mut().find(|d| d.joint == joint) {
                    Some(d) => {
                        d.scale = scale;
                        if offset.is_some() {
                            d.offset = offset;
                        }
                    }
                    None => deltas.push(BoneDelta { joint, scale, offset }),
                }
            };
            for b in s.elements().filter(|b| b.name == "bone") {
                let (Some(name), Some(scale)) = (b.attr("name"), b.attr("scale").and_then(vec3)) else {
                    continue;
                };
                let Some(&j) = rig.names.get(name) else {
                    continue;
                };
                let offset = b.attr("offset").and_then(vec3);
                set(j, scale, offset);
                // collision volumes inherit the scale deformation
                for (ci, child) in sk.joints.iter().enumerate().take(rig.len()) {
                    if child.parent == Some(j) && child.is_collision_volume {
                        set(ci, child.scale * scale, None);
                    }
                }
            }
            Kind::Skeleton(deltas)
        } else if let Some(m) = e.child("param_morph").filter(|m| m.elements().any(|v| v.name == "volume_morph")) {
            // body morphs also scale / move collision volumes: what fitted
            // meshes follow (LLPolyMorphTarget volume morphs)
            let deltas = m
                .elements()
                .filter(|v| v.name == "volume_morph")
                .filter_map(|v| {
                    let joint = *rig.names.get(v.attr("name")?)?;
                    Some(BoneDelta {
                        joint,
                        scale: v.attr("scale").and_then(vec3).unwrap_or(Vec3::ZERO),
                        offset: v.attr("pos").and_then(vec3),
                    })
                })
                .collect();
            Kind::Skeleton(deltas)
        } else if let Some(d) = e.child("param_driver") {
            let driven = d
                .elements()
                .filter(|x| x.name == "driven")
                .filter_map(|x| {
                    let id = x.attr("id")?.trim().parse().ok()?;
                    let min1 = f32_attr(x, "min1").unwrap_or(min);
                    let max1 = f32_attr(x, "max1").unwrap_or(max);
                    let max2 = f32_attr(x, "max2").unwrap_or(max1);
                    let min2 = f32_attr(x, "min2").unwrap_or(max1);
                    Some(Driven {
                        id,
                        min1,
                        max1,
                        max2,
                        min2,
                    })
                })
                .collect();
            Kind::Driver(driven)
        } else {
            Kind::Other
        };
        Some(Param {
            group,
            min,
            max,
            default,
            sex,
            kind,
        })
    }

    fn driven_weight(driver: &Param, d: &Driven, driven: &Param, input: f32) -> f32 {
        let (dmin, dmax) = (driven.min, driven.max);
        if input <= d.min1 {
            if d.min1 == d.max1 && d.min1 <= driver.min { dmax } else { dmin }
        } else if input <= d.max1 {
            let t = (input - d.min1) / (d.max1 - d.min1);
            dmin + t * (dmax - dmin)
        } else if input <= d.max2 {
            dmax
        } else if input <= d.min2 {
            let t = (input - d.max2) / (d.min2 - d.max2);
            dmax + t * (dmin - dmax)
        } else if d.max2 >= driver.max {
            dmax
        } else {
            dmin
        }
    }

    /// LLVisualParam::setWeight (clamped) and LLDriverParam::setWeight.
    fn set_weight(&self, weights: &mut HashMap<i32, f32>, id: i32, w: f32, depth: u32) {
        let Some(p) = self.params.get(&id) else {
            return;
        };
        let w = if w.is_finite() { w.clamp(p.min, p.max) } else { p.default };
        weights.insert(id, w);
        if depth > 4 {
            return;
        }
        if let Kind::Driver(list) = &p.kind {
            for d in list {
                if let Some(dp) = self.params.get(&d.id) {
                    let dw = Self::driven_weight(p, d, dp, w);
                    self.set_weight(weights, d.id, dw, depth + 1);
                }
            }
        }
    }

    /// Weights of every parameter from the AvatarAppearance values (empty:
    /// defaults).
    pub fn weights(&self, values: &[u8]) -> HashMap<i32, f32> {
        let mut weights: HashMap<i32, f32> = self.params.iter().map(|(id, p)| (*id, p.default)).collect();
        // drivers push their default weight to what they drive
        for (id, p) in &self.params {
            if matches!(p.kind, Kind::Driver(_)) {
                self.set_weight(&mut weights, *id, p.default, 0);
            }
        }
        for (id, v) in self.transmitted.iter().zip(values) {
            if let Some(p) = self.params.get(id) {
                self.set_weight(&mut weights, *id, u8_to_f32(*v, p.min, p.max), 0);
            }
        }
        weights
    }

    /// The weight each parameter really has for these AvatarAppearance
    /// values: one made for the other sex keeps its default weight
    /// (LLPolyMorphTarget::apply, like the skeleton parameters below).
    pub fn effective_weights(&self, values: &[u8]) -> HashMap<i32, f32> {
        self.effective(self.weights(values))
    }

    fn effective(&self, mut weights: HashMap<i32, f32>) -> HashMap<i32, f32> {
        let male = weights.get(&PARAM_MALE).copied().unwrap_or(0.0) > 0.5;
        let sex = if male { SEX_MALE } else { SEX_FEMALE };
        for (id, p) in &self.params {
            if p.sex & sex == 0 {
                weights.insert(*id, p.default);
            }
        }
        weights
    }

    /// The avatar's skeleton for these AvatarAppearance values.
    pub fn shape(&self, values: &[u8], rig: &Rig) -> Shape {
        let weights = self.weights(values);
        self.shape_weights(weights, rig)
    }
    pub fn shape_weights(&self, weights: HashMap<i32, f32>, rig: &Rig) -> Shape {
        let male = weights.get(&PARAM_MALE).copied().unwrap_or(0.0) > 0.5;
        let sex = if male { SEX_MALE } else { SEX_FEMALE };
        let mut local_pos = rig.local_pos.clone();
        let mut scale = rig.scale.clone();
        for (id, p) in &self.params {
            let Kind::Skeleton(deltas) = &p.kind else {
                continue;
            };
            let w = if p.sex & sex != 0 {
                weights.get(id).copied().unwrap_or(p.default)
            } else {
                p.default
            };
            if w == 0.0 {
                continue;
            }
            for d in deltas {
                if let Some(s) = scale.get_mut(d.joint) {
                    *s += d.scale * w;
                }
                if let (Some(o), Some(p)) = (d.offset, local_pos.get_mut(d.joint)) {
                    *p += o * w;
                }
            }
        }
        Shape {
            local_pos,
            scale,
            male,
            hover: weights.get(&PARAM_HOVER).copied().unwrap_or(0.0),
        }
    }
}

/// LLAvatarAppearance::computeBodySize: (pelvis to foot, body height).
pub fn body_size(rig: &Rig, local_pos: &[Vec3], scale: &[Vec3]) -> (f32, f32) {
    let j = |n: &str| rig.names.get(n).copied();
    let pos = |n: &str| j(n).and_then(|i| local_pos.get(i)).copied().unwrap_or(Vec3::ZERO);
    let sc = |n: &str| j(n).and_then(|i| scale.get(i)).copied().unwrap_or(Vec3::ONE);
    let pelvis_to_foot = pos("mHipLeft").z * sc("mPelvis").z
        - pos("mKneeLeft").z * sc("mHipLeft").z
        - pos("mAnkleLeft").z * sc("mKneeLeft").z
        - pos("mFootLeft").z * sc("mAnkleLeft").z;
    let height = pelvis_to_foot
        + std::f32::consts::SQRT_2 * (pos("mSkull").z * sc("mHead").z)
        + pos("mHead").z * sc("mNeck").z
        + pos("mNeck").z * sc("mChest").z
        + pos("mChest").z * sc("mTorso").z
        + pos("mTorso").z * sc("mPelvis").z;
    (pelvis_to_foot, height)
}

use std::collections::HashSet;
use std::sync::LazyLock;
use crate::motion::Rig;
pub fn mesh_params(lad: &[u8]) -> HashMap<String, Vec<(i32, String)>> {
    let mut out: HashMap<String, Vec<(i32, String)>> = HashMap::new();
    let Ok(root) = xml::parse(lad) else {
        return out;
    };
    // (wherever the parser puts the document's root)
    let (mut meshes, mut masked) = (Vec::new(), HashSet::new());
    let mut stack = vec![&root];
    while let Some(el) = stack.pop() {
        for c in el.elements() {
            match c.name.as_str() {
                "mesh" => meshes.push(c),
                "morph_masks" => masked.extend(c.elements().filter_map(|m| m.attr("morph_name"))),
                _ => stack.push(c),
            }
        }
    }
    for mesh in meshes {
        let Some(file) = mesh.attr("file_name") else {
            continue;
        };
        for p in mesh.elements().filter(|p| p.name == "param" && p.child("param_morph").is_some()) {
            let (Some(id), Some(name)) = (p.attr("id").and_then(|v| v.trim().parse::<i32>().ok()), p.attr("name")) else {
                continue;
            };
            if !masked.contains(name) {
                out.entry(file.to_owned()).or_default().push((id, name.to_owned()));
            }
        }
    }
    out
}
const LAD:&[u8]=include_bytes!("../../crates/aurora-viewer/assets/character/avatar_lad.xml");
pub static PARAMS:LazyLock<ShapeParams>=LazyLock::new(||ShapeParams::parse(LAD,crate::model::skeleton(),&crate::motion::RIG));
static MORPHS:LazyLock<HashMap<String,Vec<(i32,String)>>>=LazyLock::new(||mesh_params(LAD));

pub fn morph(file:&str,m:&mut aurora_assets::LlmMesh,weights:&HashMap<i32,f32>) {
    let Some(params)=MORPHS.get(file) else {return};
    let mut seen=HashSet::new();
    for (id,name) in params {
        let Some(&w)=weights.get(id) else {continue};
        if w==0. {continue;}
        let Some(d)=m.morphs.iter().find(|d| &d.name==name) else {continue};
        if !seen.insert(id) {continue;}
        for (k,&index) in d.vertex_indices.iter().enumerate() {
            let j=index as usize;
            if let Some(p)=m.positions.get_mut(j) {
                *p=(Vec3::from_array(*p)+Vec3::from_array(d.d_positions[k])*w).to_array();
            }
            if let Some(n)=m.normals.get_mut(j) {
                *n=(Vec3::from_array(*n)+Vec3::from_array(d.d_normals[k])*(0.65*w)).to_array();
            }
            if let Some(uv)=m.uvs.get_mut(j) {
                uv[0]+=d.d_uvs[k][0]*w;
                uv[1]+=d.d_uvs[k][1]*w;
            }
        }
    }
}
