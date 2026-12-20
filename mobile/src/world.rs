//! Convert a bounded set of nearby scene nodes into one indexed mobile draw.
use crate::surface::{Used, Images, Paint};
use aurora_assets::material::PbrOverride;
use uuid::Uuid;
use crate::{model::{self, Model}, scene::Vertex, stream::Stream};
use aurora_net::{NetClient,objects::ObjectUpdate};
use aurora_prim::{VolumeParams,TextureEntry,params::LL_PCODE_VOLUME};
use glam::{Vec3,Quat};
use std::{collections::HashMap,sync::Arc};

pub struct Node {
    pub position: Vec3,
    pub rotation: Quat,
    pub parent: u32,
    pub avatar: bool,
    pub size: Vec3,
    pub volume: VolumeParams,
    pub te: Option<Arc<TextureEntry>>,
    pub point: u8,
    pub materials: Vec<(u8,Uuid)>,
    pub id: Uuid,
}

impl Node {
    pub fn from(o:ObjectUpdate) -> Option<Self> {
        if !o.is_avatar() && o.pcode != LL_PCODE_VOLUME { return None; }
        if !o.position.is_finite() || !o.rotation.is_finite() || !o.scale.is_finite() { return None; }
        Some(Self {position:o.position,rotation:o.rotation,parent:o.parent_id,avatar:o.is_avatar(),
            point:o.attachment_point(),id:o.full_id,materials:o.extra.render_materials,size:o.scale,volume:o.volume,te:o.texture_entry})
    }
}

#[derive(Default)]
pub struct Batch {
    pub used: Used,
    pub cached: usize,
    pub points: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub self_end: u32,
    pub loaded: usize,
    pub total: usize,
    pub avatars: usize,
}

#[derive(Clone,Copy,Default)]
struct Pose { p:Vec3, q:Quat }
impl Pose {
    fn child(self,p:Vec3,q:Quat) -> Self {
        Self { p:self.p+self.q*p, q:self.q*q }
    }
}

fn resolve(nodes:&HashMap<u32,Node>,id:u32,depth:u8) -> Option<(Pose,Option<(u32,Pose)>)> {
    if depth > 12 { return None; }
    let n = nodes.get(&id)?;
    let (mut base,owner) = if n.parent==0 { (Pose::default(),None) }
        else { resolve(nodes,n.parent,depth+1)? };
    if !n.avatar && nodes.get(&n.parent).is_some_and(|p| p.avatar) {
        if (31..=38).contains(&n.point) { return None; }
        if let Some((p,q)) = model::anchor(n.point) { base = base.child(p,q); }
    }
    let pose = base.child(n.position,n.rotation);
    Some((pose,if n.avatar { Some((id,pose)) } else { owner }))
}

pub fn agent_position(nodes:&HashMap<u32,Node>,id:u32) -> Option<Vec3> {
    resolve(nodes,id,0).map(|r| r.0.p)
}

struct Surface<'a> {
    node: Option<&'a Node>,
    bakes: Option<&'a TextureEntry>,
    overrides: Option<&'a HashMap<u8,PbrOverride>>,
    body: bool,
    limit: usize,
}

impl Batch {
    fn draw(&mut self, net:&NetClient, images:&mut Images, model:&Model, pose:Pose, scale:Vec3, look:&Surface) {
        let scale = scale.clamp(Vec3::splat(0.001),Vec3::splat(256.));
        for (i,f) in model.faces.iter().enumerate() {
            if f.indices.is_empty() || self.points.len()+f.points.len()>look.limit ||
                self.indices.len()+f.indices.len()>look.limit*4 { continue; }
            let mat = look.node.and_then(|n|n.materials.iter().find(|(face,_)| *face as usize==i).map(|x|x.1));
            let ov = look.overrides.and_then(|v|v.get(&(i as u8)));
            let paint = if look.body {
                let mut tf=aurora_prim::TextureFace::default();
                if let Some(te)=look.bakes { tf.texture=te.face(i+8).texture; }
                images.surface(net,&mut self.used,tf,None,None,None)
            } else if let Some(n)=look.node {
                let tf=n.te.as_ref().map(|t|*t.face(i)).unwrap_or_default();
                images.surface(net,&mut self.used,tf,mat,ov,look.bakes)
            } else { Paint::legacy(Default::default()) };
            if paint.hidden { continue; }
            let colour = if look.body && paint.layer==0 { Vec3::new(0.48,0.51,0.60) } else { paint.colour };
            let base = self.points.len() as u32;
            for (j,p) in f.points.iter().enumerate() {
                let normal = Vec3::from_array(f.normals.get(j).copied().unwrap_or([0.,0.,1.]));
                let normal = (pose.q * (normal/scale)).normalize_or_zero();
                let light = if paint.fullbright {1.} else {
                    0.48 + 0.43*normal.dot(Vec3::new(-0.45,-0.6,0.66)).max(0.) + 0.09*normal.z
                };
                self.points.push(Vertex {position:(pose.p + pose.q*(Vec3::from_array(*p)*scale)).to_array(),
                    surface:paint.uv(f.uvs.get(j).copied().unwrap_or_default()),
                    colour:(colour*light).to_array()});
            }
            for tri in f.indices.chunks_exact(3) {
                if tri.iter().all(|i| (*i as usize)<f.points.len()) {
                    self.indices.extend(tri.iter().map(|i| base+u32::from(*i)));
                }
            }
        }
    }
}

#[derive(Default)]
pub struct World {
    pub nodes: HashMap<u32,Node>,
    pub stream: Stream,
    pub images: Images,
    pub appearances: HashMap<Uuid,Arc<TextureEntry>>,
    pub overrides: HashMap<u32,HashMap<u8,PbrOverride>>,
    prims: Vec<(VolumeParams,Model)>,
}

impl World {
    pub fn clear(&mut self,net:&NetClient) {
        self.nodes.clear();
        self.stream.clear(net);
        self.images.clear(net);
        self.appearances.clear();
        self.overrides.clear();
    }

    pub fn build(&mut self,net:&NetClient,origin:Vec3,local:Option<u32>,yaw:f32) -> Batch {
        let mut out = Batch::default();
        let body = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2-yaw);
        let mut queue = Vec::new();
        for (&id,n) in &self.nodes {
            let Some((pose,owner)) = resolve(&self.nodes,id,0) else { continue };
            let own = owner.is_some_and(|(a,_)| Some(a)==local);
            let distance = (owner.map_or(pose.p,|(_,p)|p.p)-origin).length_squared();
            if !distance.is_finite() || distance > 48.*48. { continue; }
            let priority = if own {0} else if n.avatar {1} else {2};
            let direction = pose.p-origin;
            let extent = n.size.max_element().clamp(0.25,20.);
            let behind = direction.dot(body*Vec3::X) < -3.35-extent;
            let score = (1.+distance)/(extent*extent) * if behind {8.} else {1.};
            queue.push((priority,score,id,pose,owner));
        }
        queue.sort_unstable_by(|a,b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        let own_pose = Pose { p:Vec3::ZERO,q:body };
        let bakes = |id:u32| self.nodes.get(&id).and_then(|avatar|
            self.appearances.get(&avatar.id).or(avatar.te.as_ref()).map(|te|te.as_ref()));
        let own = Surface {node:None,bakes:local.and_then(bakes),overrides:None,body:true,limit:120_000};
        out.draw(net,&mut self.images,&model::BODY,own_pose,Vec3::ONE,&own);
        out.self_end = out.indices.len() as u32;
        let mut generated = 0;
        for (priority,_,id,mut pose,owner) in queue.into_iter().take(3000) {
            let n = &self.nodes[&id];
            pose.p -= origin;
            if n.avatar {
                if priority!=0 {
                    out.avatars+=1;
                    if out.avatars<=12 {
                        let other=Surface {node:None,bakes:bakes(id),overrides:None,body:true,limit:195_000};
                        out.draw(net,&mut self.images,&model::BODY,pose,Vec3::ONE,&other);
                    }
                }
                continue;
            }
            // Reserve most geometry for the room, even when a single attachment
            // is denser than all of the surrounding architecture.
            let look=Surface {
                node:Some(n),bakes:owner.and_then(|(a,_)|bakes(a)),
                overrides:self.overrides.get(&id),body:false,
                limit:if priority==0 {120_000} else if owner.is_some() {310_000} else {540_000},
            };
            let before=out.indices.len();
            if let Some(sculpt) = n.volume.sculpt {
                if !sculpt.is_mesh() { continue; }
                out.total+=1;
                let far=owner.is_none() && pose.p.length_squared()>100. && n.size.max_element()<5.;
                let Some(m) = self.stream.get(net,sculpt.texture,far) else { continue };
                out.cached+=1;
                if m.rigged && owner.is_some() {
                    let (_,mut anchor) = owner.unwrap_or_default();
                    anchor.p-=origin;
                    if priority==0 { anchor = own_pose; }
                    out.draw(net,&mut self.images,m,anchor,Vec3::ONE,&look);
                } else {
                    out.draw(net,&mut self.images,m,pose,n.size,&look);
                }
                if out.indices.len()>before { out.loaded+=1; }
            } else {
                let index = if let Some(i) = self.prims.iter().position(|(v,_)| *v==n.volume) { i }
                else {
                    if generated>=32 { continue; }
                    if self.prims.len()>=384 { self.prims.remove(0); }
                    generated+=1;
                    self.prims.push((n.volume,model::prim(&n.volume)));
                    self.prims.len()-1
                };
                out.draw(net,&mut self.images,&self.prims[index].1,pose,n.size,&look);
            }
            if priority==0 { out.self_end = out.indices.len() as u32; }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn node(parent:u32,position:Vec3) -> Node {
        Node {parent,position,rotation:Quat::IDENTITY,avatar:false,size:Vec3::ONE,
            volume:aurora_prim::RawShape::default().to_params(),point:0,te:None,id:Uuid::nil(),materials:Vec::new()}
    }
    #[test]
    fn links_rotate_without_scaling_and_cycles_stop() {
        let mut nodes = HashMap::new();
        let mut parent = node(0,Vec3::X);
        parent.rotation=Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        parent.size=Vec3::splat(4.);
        nodes.insert(1,parent);
        nodes.insert(2,node(1,Vec3::X));
        assert!((agent_position(&nodes,2).unwrap()-Vec3::X-Vec3::Y).length()<0.001);
        nodes.get_mut(&1).unwrap().parent=2;
        assert!(agent_position(&nodes,2).is_none());
    }
    #[test]
    fn live_batch_separates_local_and_remote_avatars() {
        let mut w = World::default();
        let mut remote = node(0,Vec3::Y*3.);
        remote.avatar = true;
        w.nodes.insert(2,remote);
        let mut pillar = node(0,Vec3::Y*5.);
        pillar.volume = aurora_prim::RawShape { path_curve: 0x10,profile_curve: 0,
            path_scale_x:100,path_scale_y:100,..Default::default() }.to_params();
        w.nodes.insert(3,pillar);
        let net = NetClient::new_mobile().unwrap();
        let result = w.build(&net,Vec3::ZERO,None,0.);
        assert_eq!(result.avatars,1);
        assert!(result.self_end>0 && result.indices.len() > result.self_end as usize*2);
        assert!(result.indices.iter().all(|i| (*i as usize)<result.points.len()));
        assert!(result.points.iter().all(|p| p.position.iter().all(|x| x.is_finite())));
    }
    #[test]
    fn hud_and_missing_parents_stay_out_of_world() {
        let mut nodes=HashMap::new();
        let mut hud=node(2,Vec3::ZERO);
        hud.point=31;
        nodes.insert(1,hud);
        assert!(resolve(&nodes,1,0).is_none());
        let mut av=node(0,Vec3::ZERO);
        av.avatar=true;
        nodes.insert(2,av);
        assert!(resolve(&nodes,1,0).is_none());
    }
}
