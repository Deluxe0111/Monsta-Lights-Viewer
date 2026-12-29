//! Convert a bounded set of nearby scene nodes into indexed instanced draws.
use crate::surface::{Used, Images, Paint};
use aurora_assets::material::PbrOverride;
use uuid::Uuid;
use crate::{model::{self, Model}, scene::Vertex, stream::Stream};
use aurora_net::{NetClient,objects::ObjectUpdate};
use aurora_prim::{VolumeParams,TextureEntry,params::LL_PCODE_VOLUME};
use glam::{Vec3,Quat,Mat4};
use std::{collections::HashMap,sync::Arc};

pub struct Node {
    pub light:Option<aurora_prim::LightParams>,
    pub title:String,
    pub name:String,
    pub position: Vec3,
    pub rotation: Quat,
    pub parent: u32,
    pub avatar: bool,
    pub size: Vec3,
    pub volume: VolumeParams,
    pub te: Option<Arc<TextureEntry>>,
    pub point: u8,
    pub item: Option<Uuid>,
    pub materials: Vec<(u8,Uuid)>,
    pub id: Uuid,
}

impl Node {
    pub fn from(o:ObjectUpdate) -> Option<Self> {
        if !o.is_avatar() && o.pcode != LL_PCODE_VOLUME { return None; }
        if !o.position.is_finite() || !o.rotation.is_finite() || !o.scale.is_finite() { return None; }
        let name=if o.is_avatar() {
            let first=o.name_value("FirstName").unwrap_or_default();
            let last=o.name_value("LastName").filter(|s|s!="Resident").unwrap_or_default();
            format!("{first} {last}").trim().to_owned()
        } else {String::new()};
        Some(Self {light:o.extra.light,title:if o.is_avatar(){o.name_value("Title").unwrap_or_default()}else{String::new()},name,position:o.position,rotation:o.rotation,parent:o.parent_id,avatar:o.is_avatar(),
            item:o.name_value("AttachItemID").and_then(|s|s.trim().parse().ok()),point:o.attachment_point(),id:o.full_id,materials:o.extra.render_materials,size:o.scale,volume:o.volume,te:o.texture_entry})
    }
}



fn detail(distance:f32,extent:f32,worn:bool,near:f32)->u8 {
    if distance<=near {3}
    else if (worn && distance<=48.) || extent*6.>=distance {2}
    else {1}
}
// Use the closest point on the oriented bounds. A long wall can run
// alongside the camera even when its centre is in the next room.
fn surface_distance(delta:Vec3,rotation:Quat,size:Vec3)->f32 {
    ((rotation.conjugate()*delta).abs()-size.abs()*0.5).max(Vec3::ZERO).length()
}

// Reserve first choice of the room budget for broad panels and building
// shells. Use stable bands so turning or taking a step does not reorder
// the entire room. SL has no semantic "wall" flag.
fn room_rank(size:Vec3,gap:f32,resident:bool)->(u8,f32) {
    let mut sides=size.abs().to_array();
    sides.sort_unstable_by(f32::total_cmp);
    let [thin,width,length]=sides;
    let panel=length>=1.8 && width>=0.65 && thin<=width*0.45;
    let shell=length>=4. && width>=1.5;
    let class=if panel || shell {0} else if length>=1.8 || width>=0.8 {1} else {2};
    let distance=(gap-if resident {2.} else {0.}).max(0.);
    let score=if class==0 {(distance/4.).floor()} else {
        (distance*distance/(1.+length.min(3.))).floor()
    };
    (class,score)
}

pub type Instance = [[f32;4];6];
pub type Draw = (std::ops::Range<u32>,std::ops::Range<u32>,bool);
// Body indices and prim cache indices can coincide in the same batch.
// CPU-deformed geometry belongs to one palette, even for identical outfits.
type Key = (bool,bool,Uuid,usize,usize,usize,Option<usize>);
pub type FaceKey=(Uuid,usize,usize);
#[derive(Default)]
pub struct Block {
    pub points:Vec<Vertex>,
    pub indices:Vec<u32>,
}

pub type SkinRange=(std::ops::Range<usize>,std::ops::Range<usize>);

#[derive(Default)]
pub struct Batch {
    cpu_skin:bool,
    pub skin_ranges:Vec<SkinRange>,
    pub seat_rotation:Option<Quat>,
    pub roots:Vec<(Uuid,Vec3,Quat)>,
    pub wearers:Vec<usize>,
    pub anchors:HashMap<usize,(Vec3,Quat)>,
    pub motion:crate::motion::Frame,
    pub used: Used,
    pub cached: usize,
    pub points: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub instances: Vec<Instance>,
    pub draws: Vec<Draw>,
    pub scenery:HashMap<FaceKey,Arc<Block>>,
    pub static_draws:Vec<(FaceKey,std::ops::Range<u32>)>,
    pub sources:Vec<(Uuid,i32,usize)>,
    pub tags:Vec<(Uuid,String,String,f32)>,
    groups: HashMap<Key,(std::ops::Range<u32>,Vec<(Instance,Uuid,usize)>)>,
    pub light_data:[[f32;4];19],
    pub lighting:Vec<crate::surface::Lighting>,
    materials:Vec<crate::surface::Lighting>,
    work:usize,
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

// AnimationSourceList can name either the seat prim or its linkset root.
fn seat(nodes:&HashMap<u32,Node>,avatar:&Node)->Option<(Uuid,Uuid)>{
    if avatar.parent==0{return None}
    let Some(part)=nodes.get(&avatar.parent) else{return Some((Uuid::nil(),Uuid::nil()))};
    let mut root=part;
    for _ in 0..12 {
        let Some(next)=nodes.get(&root.parent) else{break};
        root=next;
    }
    Some((part.id,root.id))
}

fn link_root(nodes:&HashMap<u32,Node>,mut id:u32)->Option<u32>{
    for _ in 0..12{
        let n=nodes.get(&id)?;
        if n.avatar{return None}
        if n.parent==0{return Some(id)}
        id=n.parent;
    }
    None
}

impl World {
    pub fn leave_seat(&mut self,avatar:u32,new_parent:u32)->Vec<Uuid>{
        let Some(n)=self.nodes.get(&avatar) else{return vec![]};
        if !n.avatar || n.parent==0 || n.parent==new_parent{return vec![]}
        let Some(root)=link_root(&self.nodes,n.parent) else{return vec![]};
        let sources=self.nodes.iter().filter_map(|(&key,o)|
            (link_root(&self.nodes,key)==Some(root)).then_some(o.id)).collect();
        self.motions.release_seat(n.id,&sources)
    }

    pub fn remove_seat(&mut self,avatar:u32,killed:&[u32])->Vec<Uuid>{
        let Some(n)=self.nodes.get(&avatar) else{return vec![]};
        if n.parent==0 || !(killed.contains(&n.parent) || link_root(&self.nodes,n.parent).is_some_and(|k|killed.contains(&k))){return vec![]}
        let Some((pose,_))=resolve(&self.nodes,avatar,0) else{return vec![]};
        let stops=self.leave_seat(avatar,0);
        if let Some(n)=self.nodes.get_mut(&avatar){n.parent=0;n.position=pose.p;n.rotation=pose.q;}
        stops
    }
}

pub fn agent_position(nodes:&HashMap<u32,Node>,id:u32) -> Option<Vec3> {
    resolve(nodes,id,0).map(|r| r.0.p)
}

struct Surface<'a> {
    node: Option<&'a Node>,
    bakes: Option<&'a TextureEntry>,
    overrides: Option<&'a HashMap<u8,PbrOverride>>,
    body: bool,
    palette:f32,
    own:bool,
    actor:Option<usize>,
    hide:u8,
    geometry:(Uuid,usize),
}

impl Batch {
    // Like LLViewerJointAttachment::setupDrawable, keep each linked transform
    // local to the attachment point. Region coordinates never enter this chain.
    fn attach(&mut self,nodes:&HashMap<u32,Node>,id:u32,owner:u32,actor:usize)->Option<(Pose,usize)>{
        let mut n=nodes.get(&id)?;
        let mut link=Pose{p:n.position,q:n.rotation};
        for _ in 0..12 {
            if n.parent==owner {
                let (joint,p,q)=model::bone_anchor(n.point)?;
                let slot=self.motion.bind(actor,Arc::new(vec![(joint,Mat4::IDENTITY)]),Mat4::IDENTITY) as usize;
                if slot==0{return None}
                self.anchors.insert(slot,(p,q));
                return Some((link,slot))
            }
            n=nodes.get(&n.parent)?;
            link=Pose{p:n.position,q:n.rotation}.child(link.p,link.q);
        }
        None
    }
    // Count unique geometry once, but charge every instance for triangle work.
    fn fits(&self,asset:Uuid,lod:u8,m:&Model,budget:(usize,usize))->bool {
        let (mut points,mut indices)=budget;
        let mut groups=self.groups.len();
        let mut work=self.work;
        for (face,f) in m.faces.iter().enumerate() {
            if f.indices.is_empty(){continue}
            work+=f.indices.len();
            if work>30_000_000{return false}
            if self.groups.contains_key(&(false,false,asset,lod as usize,face,0,None)){continue}
            groups+=1;
            if groups>12288 || f.points.len()>points || f.indices.len()>indices{return false}
            points-=f.points.len();
            indices-=f.indices.len();
        }
        work>self.work
    }

    fn draw(&mut self, net:&NetClient, images:&mut Images, model:&Model, pose:Pose, scale:Vec3, look:&Surface, budget:&mut (usize,usize)) -> bool {
        let mut drawn=false;
        let scale = scale.clamp(Vec3::splat(0.001),Vec3::splat(256.));
        for (i,f) in model.faces.iter().enumerate() {
            if f.indices.is_empty() || self.work+f.indices.len()>30_000_000 { continue; }
            if look.body && look.hide & (1<<i)!=0 {continue}
            let cpu=self.cpu_skin && look.palette>0.;
            let base_palette=if cpu {look.palette as usize} else {0};
            let key=(look.own,look.body,look.geometry.0,look.geometry.1,i,base_palette,look.actor);
            if !self.groups.contains_key(&key) &&
                (f.points.len()>budget.0 || f.indices.len()>budget.1 || self.groups.len()>=12288) { continue; }
            let mat = look.node.and_then(|n|n.materials.iter().find(|(face,_)| *face as usize==i).map(|x|x.1));
            let ov = look.overrides.and_then(|v|v.get(&(i as u8)));
            let mut paint = if look.body {
                let mut tf=aurora_prim::TextureFace::default();
                if let Some(face)=look.bakes.and_then(|te|te.faces.get(i+8)) {tf=*face;}
                let mut body=images.surface(net,&mut self.used,tf,None,None,None);
                body.cutoff=0.5;
                body
            } else if let Some(n)=look.node {
                let tf=n.te.as_ref().map(|t|*t.face(i)).unwrap_or_default();
                images.surface(net,&mut self.used,tf,mat,ov,look.bakes)
            } else { Paint::legacy(Default::default()) };
            if paint.hidden { continue; }
            let tf=look.node.and_then(|n|n.te.as_ref()).map(|t|*t.face(i)).unwrap_or_default();
            if let Some(actor)=look.actor && let Some(tag)=self.tags.get(actor){
                images.avatar_map(&mut paint,tag.0,look.own,&mut self.used);
            }
            if look.actor.is_none() && !look.body {images.replace_object(net,&mut self.used,&mut paint);}
            let colour = if look.body && paint.layer==0 { Vec3::new(0.48,0.51,0.60) } else { paint.colour };
            let [u,v,layer,cutoff]=paint.uv([0.,0.]);
            let a=paint.uv([1.,0.]);
            let b=paint.uv([0.,1.]);
            let instance=[
                pose.p.extend((if paint.fullbright {2.} else {1.})+if tf.planar(){4.}else{0.}).to_array(),
                pose.q.to_array(), scale.extend(layer).to_array(), colour.extend(cutoff).to_array(),
                [a[0]-u,b[0]-u,u,if cpu {0.} else {look.palette}],[a[1]-v,b[1]-v,v,model.bind.len() as f32],
            ];
            let group=self.groups.entry(key).or_insert_with(|| {
                budget.0-=f.points.len();
                budget.1-=f.indices.len();
                let pack=|points:&mut Vec<Vertex>,indices:&mut Vec<u32>| {
                    let base=points.len() as u32;
                    for (j,p) in f.points.iter().enumerate() {
                        let [u,v]=f.uvs.get(j).copied().unwrap_or_default();
                        let [joints,weights]=f.skin.get(j).copied().unwrap_or_default();
                        points.push(Vertex {position:*p,colour:f.normals.get(j).copied().unwrap_or([0.,0.,1.]),
                            uv:[u,v],joints,weights});
                    }
                    for tri in f.indices.chunks_exact(3) {
                        if tri.iter().all(|i| (*i as usize)<f.points.len()) {
                            indices.extend(tri.iter().map(|i| base+u32::from(*i)));
                        }
                    }
                };
                if look.actor.is_none() && !look.body && look.node.is_some() {
                    let block=self.scenery.entry((key.2,key.3,i)).or_insert_with(|| {
                        let mut block=Block {points:Vec::with_capacity(f.points.len()),indices:Vec::with_capacity(f.indices.len())};
                        pack(&mut block.points,&mut block.indices);
                        Arc::new(block)
                    });
                    return (0..block.indices.len() as u32,Vec::new());
                }
                let base=self.points.len();
                let start=self.indices.len() as u32;
                pack(&mut self.points,&mut self.indices);
                if cpu && !f.skin.is_empty() {
                    self.skin_ranges.push((base..self.points.len(),base_palette..base_palette+model.bind.len()));
                }
                (start..self.indices.len() as u32,Vec::new())
            });
            if !group.0.is_empty() {
                let index=self.materials.len();
                if images.settings.lighting!=0 {
                    let mut data=images.lighting(&paint,&mut self.used);
                    if tf.shiny()>0 && !paint.is_pbr() && images.replacement.is_none(){
                        let gloss=tf.shiny() as f32/3.;
                        data[4][0]=0.35*gloss;data[4][1]=0.65-0.55*gloss;
                    }
                    self.materials.push(data);
                }
                group.1.push((instance,look.node.map_or(Uuid::nil(),|n|n.id),index));
                self.work+=f.indices.len();
                drawn=true;
            }
        }
        drawn
    }

    fn finish(&mut self) {
        // Instance zero is reserved for the offline plaza.
        self.instances.push(Default::default());
        if !self.materials.is_empty(){self.lighting.push(Default::default());}
        let mut groups:Vec<_>=self.groups.drain().collect();
        groups.sort_unstable_by_key(|(k,g)|(k.6.is_none(),g.0.start,*k));
        for ((own,body,asset,level,face,palette,actor),(indices,items)) in groups {
            if items.is_empty() { continue; }
            let start=self.instances.len() as u32;
            if let Some(a)=actor {self.wearers.resize(self.wearers.len()+items.len(),a);}
            for (item,id,index) in items {
                if !self.materials.is_empty(){self.lighting.push(self.materials[index]);}
                self.instances.push(item);
                self.sources.push((id,face as i32,palette));
            }
            let instances=start..self.instances.len() as u32;
            let key=(asset,level,face);
            if actor.is_none() && !body && self.scenery.contains_key(&key) {
                self.static_draws.push((key,instances));
            } else {
                self.draws.push((indices,instances,own));
            }
        }
        self.materials=Vec::new();
    }
}

#[derive(Default)]
pub struct World {
    pub settings:crate::settings::Settings,
    pub motions:crate::motion::Motions,
    pub nodes: HashMap<u32,Node>,
    pub stream: Stream,
    pub images: Images,
    pub appearances: HashMap<Uuid,Arc<TextureEntry>>,
    pub overrides: HashMap<u32,HashMap<u8,PbrOverride>>,
    prim_offset:usize,
    residents:HashMap<u32,(Uuid,(Uuid,usize))>,
    scenery:HashMap<FaceKey,Arc<Block>>,
    prims: Vec<(VolumeParams,u8,Model)>,
}

impl World {
    pub fn clear(&mut self,net:&NetClient) {
        self.motions.clear(net);
        self.nodes.clear();
        self.residents.clear();
        self.scenery.clear();
        self.stream.clear(net);
        self.images.clear(net);
        self.appearances.clear();
        self.overrides.clear();
    }

    pub fn build(&mut self,net:&NetClient,origin:Vec3,local:Option<u32>,yaw:f32) -> Batch {
        self.build_with_budget(net,origin,local,yaw,(1_600_000,8_500_000))
    }

    fn build_with_budget(&mut self,net:&NetClient,origin:Vec3,local:Option<u32>,yaw:f32,mut room:(usize,usize)) -> Batch {
        let mut previous=std::mem::take(&mut self.residents);
        let mut out = Batch{scenery:std::mem::take(&mut self.scenery),cpu_skin:self.settings.cpu_skin!=0,..Default::default()};
        self.images.begin_high(&mut out.used);
        let mut lights=Vec::new();
        let settings=self.settings;
        let (s,c)=(settings.sun_angle as f32).to_radians().sin_cos();
        out.light_data[0]=[0.75*c,0.75*s,0.66144,settings.sun_power as f32*0.01];
        out.light_data[1]=[settings.ambient as f32*0.01,settings.emission as f32*0.01,settings.reflection as f32*0.01,0.];
        self.images.reserve_override(net,&mut out.used);
        let near=self.settings.near as f32;
        self.stream.begin_view();
        let body = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2-yaw);
        let mut queue = Vec::new();
        let mut masks=HashMap::<u32,u8>::new();
        for (&id,n) in &self.nodes {
            let Some((pose,owner)) = resolve(&self.nodes,id,0) else { continue };
            let own = owner.is_some_and(|(a,_)| Some(a)==local);
            let distance = (owner.map_or(pose.p,|(_,p)|p.p)-origin).length_squared();
            let extent=n.size.abs().max_element().clamp(0.25,64.);
            let radius=if owner.is_some() {2.} else {extent*0.87};
            // Only already admitted objects can stay in the outer band.
            // Always re-resolve links and honour simulator removals and ID reuse.
            if owner.is_none() && distance<=(2.*self.settings.draw as f32+radius).powi(2)
                && let Some((uuid,geo))=previous.remove(&id)
                && uuid==n.id && geo.0==n.volume.sculpt.map_or(Uuid::nil(),|s|s.texture) {
                self.residents.insert(id,(uuid,geo));
            }
            if !distance.is_finite() || distance>(self.settings.draw as f32+radius).powi(2) { continue; }
            if !own && owner.is_some() && distance>(self.settings.avatar_range.min(self.settings.draw) as f32).powi(2) {continue;}
            if !n.avatar && let Some((a,_))=owner {
                *masks.entry(a).or_default()|=self.images.body_mask(n.te.as_deref(),&n.materials,self.overrides.get(&id));
            }
            if settings.lighting!=0 && settings.local_lights>0 && owner.is_none() &&
                let Some(l)=n.light && l.radius.is_finite() && l.radius>0. && l.color.iter().all(|v|v.is_finite()) && l.color[3]>0. {
                lights.push((distance,id,pose.p-origin,l));
            }
            let forward=(pose.p-origin).dot(body*Vec3::X)+self.settings.boom_m();
            let gap=if owner.is_none(){surface_distance(pose.p-origin,pose.q,n.size)}else{distance.sqrt()};
            // Keep the surrounding room eligible in all directions.
            let in_room=owner.is_none() && (gap<=near || distance<=(near+radius).powi(2));
            if owner.is_none() && !in_room && forward < -radius { continue; }
            let priority=if own {0} else if n.avatar {1} else if owner.is_some() && distance<=near*near {2}
                else if in_room {3}
                else if owner.is_some() {4} else {5};
            let (class,score)=if owner.is_some() {(0,distance)} else if in_room {
                room_rank(n.size,gap,self.residents.contains_key(&id))
            } else {
                let peripheral=forward+radius<distance.sqrt()*0.44;
                (0,(1.+distance)/(extent*extent)*if peripheral {12.} else {1.})
            };
            queue.push(((priority,class),score,id,pose,owner,gap));
        }
        queue.sort_unstable_by(|a,b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        out.seat_rotation=local.filter(|id|self.nodes.get(id).is_some_and(|n|n.parent!=0))
            .and_then(|id|resolve(&self.nodes,id,0)).map(|(pose,_)|pose.q)
            .filter(|q|q.is_finite() && q.length_squared()>0.5).map(|q|q.normalize());
        out.roots.push((Uuid::nil(),origin,out.seat_rotation.unwrap_or(body)));
        let bakes = |id:u32| self.nodes.get(&id).and_then(|avatar|
            self.appearances.get(&avatar.id).or(avatar.te.as_ref()).map(|te|te.as_ref()));
        let mut mine=(550_000,3_000_000);
        let mut others=(950_000,5_000_000);
        let mut visible=Vec::new();
        if let Some(id)=local {
            if let Some(te)=bakes(id) { self.images.register(self.nodes[&id].id,te); }
        }
        let mut actors=HashMap::new();
        let me=local.and_then(|id|self.nodes.get(&id));
        let tag=|n:&Node|(n.id,crate::menu::clean(&n.name),crate::menu::clean(&n.title),(n.size.z*0.5).clamp(0.85,2.5)+0.18);
        out.tags.push(me.map(tag).unwrap_or_default());
        let (actor,base)=self.motions.actor(net,self.images.base.as_deref(),me.map_or(Uuid::nil(),|n|n.id),
            origin,me.and_then(|n|seat(&self.nodes,n)),&mut out.motion);
        if let Some(id)=local {actors.insert(id,actor);}
        let palette=out.motion.bind(actor,base.bind.clone(),Mat4::IDENTITY);
        let own = Surface {actor:Some(actor),hide:local.and_then(|id|masks.get(&id)).copied().unwrap_or_default(),palette,node:None,bakes:local.and_then(bakes),overrides:None,body:true,own:true,geometry:(Uuid::nil(),0)};
        out.draw(net,&mut self.images,&base,Pose::default(),Vec3::ONE,&own,&mut mine);
        let mut generated = 0;
        for ((priority,class),_,id,mut pose,owner,gap) in queue.into_iter().take(12000) {
            let n = &self.nodes[&id];
            pose.p -= origin;
            if n.avatar {
                if priority!=0 {
                    out.avatars+=1;
                    if out.avatars<=self.settings.avatars as usize {
                        if let Some(te)=bakes(id) { self.images.register(n.id,te); }
                        let (actor,base)=self.motions.actor(net,self.images.base.as_deref(),n.id,pose.p+origin,seat(&self.nodes,n),&mut out.motion);
                        actors.insert(id,actor);
                        let palette=out.motion.bind(actor,base.bind.clone(),Mat4::IDENTITY);
                        out.tags.push(tag(n));
                        out.roots.push((n.id,pose.p+origin,pose.q));
                        let other=Surface {actor:Some(actor),hide:masks.get(&id).copied().unwrap_or_default(),palette,node:None,bakes:bakes(id),overrides:None,body:true,own:false,geometry:(Uuid::nil(),actor)};
                        out.draw(net,&mut self.images,&base,Pose::default(),Vec3::ONE,&other,&mut others);
                        visible.push(id);
                    }
                }
                continue;
            }
            if matches!(priority,2|4) && !owner.is_some_and(|(a,_)|visible.contains(&a)) { continue; }
            let budget=match priority {0=>&mut mine,2|4=>&mut others,_=>&mut room};
            let wearer=owner.and_then(|(a,_)|actors.get(&a).copied());
            if owner.is_some() && wearer.is_none(){continue}
            let mut look=Surface {
                actor:wearer,hide:0,
                palette:0.,
                node:Some(n),bakes:owner.and_then(|(a,_)|bakes(a)),
                overrides:self.overrides.get(&id),body:false,own:priority==0,
                geometry:(Uuid::nil(),0),
            };
            let distance=if priority==3 && class==0 {gap} else {owner.map_or(pose.p,|(_,p)|p.p-origin).length()};
            let lod=detail(distance,n.size.abs().max_element(),owner.is_some(),near);
            if let Some(sculpt) = n.volume.sculpt {
                if !sculpt.is_mesh() { continue; }
                look.geometry=(sculpt.texture,0);
                out.total+=1;
                let candidate=if owner.is_some() {
                    self.stream.get(net,sculpt.texture,lod)
                } else {
                    self.stream.fitting(net,sculpt.texture,lod,priority==3 && budget.0>=256 && budget.1>=768,|level,m|
                        out.fits(sculpt.texture,level,m,*budget))
                };
                let Some((level,m))=candidate else { continue };
                look.geometry.1=level as usize;
                out.cached+=1;
                let drawn=if m.rigged && owner.is_some() {
                    let (a,_) = owner.unwrap_or_default();
                    let Some(&actor)=actors.get(&a) else {continue};
                    if self.settings.joint_edits!=0 && let Some(skin)=&m.overrides {out.motion.override_joints(actor,sculpt.texture,skin);}
                    look.palette=out.motion.bind(actor,m.bind.clone(),Mat4::IDENTITY);
                    if look.palette==0. {continue;}
                    out.draw(net,&mut self.images,m,Pose::default(),Vec3::ONE,&look,budget)
                } else {
                    if let (Some(actor),Some((a,_)))=(wearer,owner){
                    let Some((p,index))=out.attach(&self.nodes,id,a,actor) else{continue};
                    pose=p;look.palette=-(index as f32);
                }
                    out.draw(net,&mut self.images,m,pose,n.size,&look,budget)
                };
                if drawn {
                    out.loaded+=1;
                    if owner.is_none(){self.residents.insert(id,(n.id,look.geometry));}
                }
            } else {
                let index = if let Some(i) = self.prims.iter().position(|(v,l,_)| *l==lod && *v==n.volume) { i }
                else {
                    if generated>=96 { continue; }
                    generated+=1;
                    self.prims.push((n.volume,lod,model::prim(&n.volume,lod)));
                    self.prims.len()-1
                };
                if let (Some(actor),Some((a,_)))=(wearer,owner){
                    let Some((p,index))=out.attach(&self.nodes,id,a,actor) else{continue};
                    pose=p;look.palette=-(index as f32);
                }
                look.geometry.1=self.prim_offset+index+1;
                if out.draw(net,&mut self.images,&self.prims[index].2,pose,n.size,&look,budget) && owner.is_none(){
                    self.residents.insert(id,(n.id,look.geometry));
                }
            }
        }
        let drop_count=self.prims.len().saturating_sub(1536);
        self.prim_offset+=drop_count;
        self.prims.drain(..drop_count);
        lights.sort_unstable_by(|a,b|a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        for (i,(_,_,p,l)) in lights.into_iter().take(settings.local_lights as usize).enumerate(){
            out.light_data[1][3]+=1.;
            out.light_data[2+i*2]=p.extend(l.radius.clamp(0.1,64.)).to_array();
            out.light_data[3+i*2]=l.color;
        }
        out.finish();
        self.images.finish_high(net,&out.used);
        self.images.finish_details(net,&out.used);
        let active:std::collections::HashSet<_>=out.static_draws.iter().map(|(k,_)|*k).collect();
        let retained:std::collections::HashSet<_>=self.residents.values().map(|v|v.1).collect();
        // Visible geometry has its own budget. Never let hidden faces displace it.
        let mut spare=24*1024*1024usize;
        out.scenery.retain(|key,block|{
            if active.contains(key) {return true}
            let bytes=block.points.capacity()*std::mem::size_of::<Vertex>()+block.indices.capacity()*4;
            if !retained.contains(&(key.0,key.1)) || bytes>spare {return false}
            spare-=bytes;
            true
        });
        self.scenery=out.scenery.clone();
        self.stream.resident=retained.into_iter().filter(|k|!k.0.is_nil()).map(|k|(k.0,k.1 as u8)).collect();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn node(parent:u32,position:Vec3) -> Node {
        Node {light:None,title:String::new(),name:String::new(),parent,position,rotation:Quat::IDENTITY,avatar:false,size:Vec3::ONE,
            volume:aurora_prim::RawShape::default().to_params(),point:0,item:None,te:None,id:Uuid::nil(),materials:Vec::new()}
    }
    #[test]
    fn wall_beats_clutter_under_pressure_in_both_directions() {
        let net=NetClient::new_mobile().unwrap();
        let mut w=World::default();
        w.settings.draw=128;
        w.settings.near=32;
        let mut wall=node(0,Vec3::Y*14.);
        wall.size=Vec3::new(8.,0.15,3.);
        wall.volume=aurora_prim::RawShape {path_curve:0x10,profile_curve:0,
            path_scale_x:100,path_scale_y:100,..Default::default()}.to_params();
        let model=model::prim(&wall.volume,3);
        let budget=(model.faces.iter().map(|f|f.points.len()).sum(),model.faces.iter().map(|f|f.indices.len()).sum());
        let mut ornament=node(0,Vec3::Y);
        ornament.volume=aurora_prim::RawShape {path_curve:0x10,profile_curve:1,
            path_scale_x:100,path_scale_y:100,..Default::default()}.to_params();
        ornament.size=Vec3::splat(0.3);
        w.nodes.insert(1,ornament);
        w.nodes.insert(2,wall);
        for (y,yaw) in [(0.,0.),(2.,std::f32::consts::PI),(-2.,1.)] {
            let batch=w.build_with_budget(&net,Vec3::Y*y,None,yaw,budget);
            assert!(w.residents.contains_key(&2));
            assert!(!w.residents.contains_key(&1));
            assert_eq!(batch.static_draws.len(),model.faces.iter().filter(|f|!f.indices.is_empty()).count());
        }
    }

    #[test]
    fn long_rotated_wall_uses_nearest_surface() {
        let gap=surface_distance(Vec3::new(2.,34.,0.),Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),Vec3::new(40.,0.2,4.));
        assert!((gap-14.128).abs()<0.01);
        assert_eq!(detail(gap,40.,false,32.),3);
    }

    #[test]
    fn scenery_returns_without_repacking_and_expires() {
        let net=NetClient::new_mobile().unwrap();
        let mut w=World::default();
        w.settings.draw=64;
        let mut n=node(0,Vec3::Y*60.);
        n.volume=aurora_prim::RawShape {path_curve:0x10,profile_curve:0,
            path_scale_x:100,path_scale_y:100,..Default::default()}.to_params();
        w.nodes.insert(1,n);
        let view=|w:&mut World,y:f32|w.build(&net,Vec3::Y*y,None,0.);
        assert!(view(&mut w,-20.).scenery.is_empty());
        let first=view(&mut w,0.);
        let key=first.static_draws[0].0;
        let hidden=view(&mut w,-60.);
        assert!(hidden.static_draws.is_empty());
        assert!(Arc::ptr_eq(&first.scenery[&key],&hidden.scenery[&key]));
        let back=view(&mut w,0.);
        assert!(Arc::ptr_eq(&first.scenery[&key],&back.scenery[&key]));
        assert!(view(&mut w,-75.).scenery.is_empty());
        assert!(!view(&mut w,0.).scenery.is_empty());
        w.nodes.remove(&1);
        assert!(view(&mut w,0.).scenery.is_empty());
    }
    #[test]
    fn rlv_child_locks_only_its_linkset_and_distance_uses_hit_point(){
        use aurora_net::{ChatMessage,ChatSourceType,ChatType};
        let mut w=World::default();
        for (id,parent) in [(1u32,0),(2,1),(3,2),(4,1),(5,0)]{
            let mut n=node(parent,Vec3::ZERO);
            n.id=Uuid::from_u128(id as u128);
            n.avatar=id==1;
            n.point=if id==2 {5}else{0};
            w.nodes.insert(id,n);
        }
        let me=w.nodes[&1].id;
        let mut r=crate::rlv::Rlva::default();
        r.enabled=true;
        let mut chat=ChatMessage{source_id:w.nodes[&3].id,owner_id:me,from_name:"Child".into(),
            source_type:ChatSourceType::Object,chat_type:ChatType::OwnerSay,position:Vec3::ZERO,
            message:"@detach=n,fartouch:2=n,getattach:left hand=20".into()};
        let replies=r.receive(&chat,me,&w,Some(1),1).unwrap();
        assert!(matches!(&replies[0],aurora_net::NetCommand::ChatReply{channel:20,message} if message=="1"));
        assert!(!r.action(&w,2,me,me,0.,10));
        assert!(r.action(&w,4,me,me,0.,10));
        assert!(!r.action(&w,5,Uuid::nil(),me,2.1,0));
        assert!(r.action(&w,5,Uuid::nil(),me,1.9,0));
        chat.message="@clear".into();
        r.receive(&chat,me,&w,Some(1),1).unwrap();
        assert!(r.action(&w,2,me,me,0.,10));
    }
    #[test]
    fn detail_protects_nearby_clothes_and_room() {
        assert_eq!(detail(23.,0.01,true,8.),2);
        assert_eq!(detail(23.,0.01,true,24.),3);
        assert_eq!(detail(20.,2.,false,24.),3);
        assert_eq!(detail(24.,0.1,false,24.),3);
        assert_eq!(detail(60.,1.,false,24.),1);
    }
    #[test]
    fn leaving_linked_furniture_excludes_wearables(){
        let mut w=World::default();
        for (id,parent,avatar) in [(1,0,false),(2,1,false),(3,1,false),(4,2,true),(5,4,false)]{
            let mut n=node(parent,Vec3::X);
            n.avatar=avatar;n.id=Uuid::from_u128(id as u128);
            w.nodes.insert(id,n);
        }
        let [part,me,ao,sit,walk]=[3,4,5,6,7].map(Uuid::from_u128);
        w.motions.update(me,vec![(sit,1),(walk,1)],&[part,ao]);
        assert!(w.leave_seat(4,2).is_empty());
        assert_eq!(w.remove_seat(4,&[1]),vec![sit]);
        assert_eq!(w.nodes[&4].parent,0);
        assert_eq!(w.nodes[&4].position,Vec3::X*3.);
    }
    #[test]
    fn seated_local_uses_linkset_and_sit_target_even_when_orbiting(){
        let net=NetClient::new_mobile().unwrap();
        let mut w=World::default();
        let mut chair=node(0,Vec3::ZERO);
        chair.id=Uuid::from_u128(9);
        chair.rotation=Quat::from_rotation_z(0.8);
        let mut child=node(1,Vec3::ZERO);
        child.id=Uuid::from_u128(10);
        let mut me=node(2,Vec3::ZERO);
        me.avatar=true;
        me.rotation=Quat::from_rotation_z(0.3);
        w.nodes.extend([(1,chair),(2,child),(3,me)]);
        assert_eq!(seat(&w.nodes,&w.nodes[&3]),Some((Uuid::from_u128(10),Uuid::from_u128(9))));
        for yaw in [0.,2.] {
            let batch=w.build(&net,Vec3::ZERO,Some(3),yaw);
            assert!(batch.seat_rotation.unwrap().angle_between(Quat::from_rotation_z(1.1))<0.001);
        }
        w.nodes.get_mut(&3).unwrap().parent=0;
        assert!(w.build(&net,Vec3::ZERO,Some(3),0.).seat_rotation.is_none());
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
        let mut distant=node(0,Vec3::Y*85.);
        distant.volume=pillar.volume.clone();
        let mut behind=node(0,-Vec3::Y*22.);
        behind.volume=pillar.volume.clone();
        w.nodes.insert(5,behind);
        w.nodes.insert(4,distant);
        w.nodes.insert(3,pillar);
        let net = NetClient::new_mobile().unwrap();
        let result = w.build(&net,Vec3::ZERO,None,0.);
        assert_eq!(result.avatars,1);
        assert_eq!(result.skin_ranges.len(),6);
        assert_ne!(result.skin_ranges[0].1,result.skin_ranges[3].1);
        let matrices:Vec<_>=result.motion.matrices(std::time::Instant::now()).iter().map(Mat4::from_cols_array).collect();
        crate::gpu::upload_skin(&result,&matrices,&mut Vec::new(),|_,points|{
            assert!(points.iter().all(|v|Vec3::from_array(v.position).length()<2.));
        });
        assert!(result.draws.iter().any(|d|d.2));
        assert!(result.static_draws.iter().any(|d|d.1.len()==2));
        for (_,range,_) in &result.draws {
            let actors=range.clone().filter(|i|result.instances[*i as usize][4][3]>0.).count();
            assert!(actors==0 || actors==range.len(),"body geometry mixed with scenery");
        }
        assert!(result.instances.iter().any(|v|v[0][1]==85.));
        assert!(result.instances.iter().any(|v|v[0][1]==-22.));
        assert!(w.prims.iter().any(|(_,lod,_)|*lod==3));
        assert!(w.prims.iter().any(|(_,lod,_)|*lod==1));
        assert!(result.indices.iter().all(|i| (*i as usize)<result.points.len()));
        assert!(result.points.iter().all(|p| p.position.iter().all(|x| x.is_finite())));
    }
    #[test]
    fn identical_worn_faces_keep_separate_palettes(){
        use crate::model::Face;
        let net=NetClient::new_mobile().unwrap();
        let mut images=Images::default();
        let mut batch=Batch{cpu_skin:true,..Default::default()};
        let mut budget=(100,100);
        let shape=Model{
            bind:Arc::new(vec![(0,Mat4::IDENTITY),(1,Mat4::IDENTITY)]),rigged:true,
            faces:vec![Face{points:vec![[0.,0.,0.],[0.,1.,0.],[0.,0.,1.]],
                skin:vec![[[0,1,2,255],[50,150,20,35]];3],indices:vec![0,1,2],
                normals:vec![[0.,0.,1.];3],uvs:Vec::new()}],..Default::default()
        };
        let look=Surface{actor:None,hide:0,node:None,bakes:None,overrides:None,body:false,own:false,
            palette:1.,geometry:(Uuid::from_u128(22),3)};
        for palette in [1.,3.] {
            let face=Surface{palette,..look};
            assert!(batch.draw(&net,&mut images,&shape,Pose::default(),Vec3::ONE,&face,&mut budget));
        }
        batch.finish();
        assert_eq!(batch.skin_ranges,vec![(0..3,1..3),(3..6,3..5)]);
        assert!(batch.instances.iter().all(|i|i[4][3]==0.));
        let mut scratch=Vec::new();
        for factor in [1.,-1.,1.] {
            let matrices=[0.,0.,1.,0.,-1.].map(|x|Mat4::from_translation(Vec3::X*(x*factor)));
            let mut calls=0;
            crate::gpu::upload_skin(&batch,&matrices,&mut scratch,|offset,vertices|{
                calls+=1;
                assert_eq!((offset,vertices.len()),(0,6));
                for (i,p) in vertices.iter().enumerate(){
                    assert_eq!(p.position[0],if i<3 {0.75*factor} else {-0.75*factor});
                    assert_eq!(p.colour,[0.,0.,1.]);
                }
            });
            assert_eq!(calls,1);
        }
    }
    #[test]
    fn hand_link_chain_stays_local_at_high_altitude(){
        let mut nodes=HashMap::new();
        let mut wearer=node(0,Vec3::new(150.,82.,1056.));
        wearer.avatar=true;
        nodes.insert(1,wearer);
        let mut prop=node(1,Vec3::X*0.1);
        prop.point=6;
        prop.rotation=Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        nodes.insert(2,prop);
        nodes.insert(3,node(2,Vec3::X*0.04));
        let mut batch=Batch::default();
        let (link,slot)=batch.attach(&nodes,3,1,0).unwrap();
        assert!(link.p.distance(Vec3::new(0.1,0.04,0.))<0.0001);
        assert_eq!(batch.anchors[&slot].0,Vec3::new(0.,-0.08,-0.02));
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
