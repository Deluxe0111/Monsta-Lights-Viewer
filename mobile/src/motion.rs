//! Per-avatar appearance and simulator motion state. Only palettes change between draws.
use crate::{model::{self,Bindings,Model},shape::{self,Shape,PARAMS}};
use aurora_assets::Animation;
use crate::joint_overrides::JointOverrides;
use aurora_net::{NetClient,FetchRequest,FetchResult,Lane};
use glam::{Mat4,Quat,Vec3};
use std::{collections::HashMap,sync::{Arc,LazyLock},time::Instant};
use uuid::Uuid;

pub const MAX_MATRICES:usize=65536;
pub const START:u64=1<<62;
pub struct Rig {
    pub names:HashMap<String,usize>,
    pub local_pos:Vec<Vec3>,
    pub scale:Vec<Vec3>,
    pub pelvis:usize,
    rot:Vec<Quat>,
}
impl Rig {pub fn len(&self)->usize {self.scale.len()}}
pub static RIG:LazyLock<Rig>=LazyLock::new(||{
    let sk=model::skeleton();
    let mut names=HashMap::new();
    for (i,j) in sk.joints.iter().enumerate() {
        names.insert(j.name.clone(),i);
        for a in &j.aliases {names.entry(a.clone()).or_insert(i);}
    }
    Rig {names,pelvis:sk.find("mPelvis").unwrap(),
        local_pos:sk.joints.iter().map(|j|j.pos).collect(),
        scale:sk.joints.iter().map(|j|j.scale).collect(),
        rot:sk.joints.iter().map(|j|aurora_assets::skeleton::maya_q_xyz(j.rot_euler_deg)).collect()}
});

pub const ANIM_WALK: Uuid = uuid::uuid!("6ed24bd8-91aa-4b12-ccc7-c97c857ab4e0");
pub const ANIM_RUN: Uuid = uuid::uuid!("05ddbff8-aaa9-92a1-2b74-8fe77a29b445");
pub(crate) fn walk_run_asset(id: Uuid, male: bool) -> Uuid {

    match (id, male) {
        (ANIM_WALK, true) => uuid::uuid!("33339176-7ddc-9397-94a4-bf3403cbc8f5"),
        (ANIM_WALK, false) => uuid::uuid!("d60c41d2-7c24-7074-d3fa-6101cea22a51"),
        (ANIM_RUN, true) => uuid::uuid!("1ab1b236-cd08-21e6-0cbc-0d923fc6eca2"),
        (ANIM_RUN, false) => uuid::uuid!("85995026-eade-5d78-d364-94a64512cb66"),
        _ => id,
    }
}

// The reference viewer's static asset cache supplies these native clips.
// Embed the same files so default locomotion needs no asset-server request.
const GAITS: [(Uuid, &[u8]); 4] = [
    (
        uuid::uuid!("33339176-7ddc-9397-94a4-bf3403cbc8f5"),
        include_bytes!("../../crates/aurora-viewer/assets/animations/locomotion/33339176-7ddc-9397-94a4-bf3403cbc8f5.animatn"),
    ),
    (
        uuid::uuid!("d60c41d2-7c24-7074-d3fa-6101cea22a51"),
        include_bytes!("../../crates/aurora-viewer/assets/animations/locomotion/d60c41d2-7c24-7074-d3fa-6101cea22a51.animatn"),
    ),
    (
        uuid::uuid!("1ab1b236-cd08-21e6-0cbc-0d923fc6eca2"),
        include_bytes!("../../crates/aurora-viewer/assets/animations/locomotion/1ab1b236-cd08-21e6-0cbc-0d923fc6eca2.animatn"),
    ),
    (
        uuid::uuid!("85995026-eade-5d78-d364-94a64512cb66"),
        include_bytes!("../../crates/aurora-viewer/assets/animations/locomotion/85995026-eade-5d78-d364-94a64512cb66.animatn"),
    ),
];


static LOCOMOTION:LazyLock<HashMap<Uuid,Arc<Animation>>>=LazyLock::new(||
    GAITS.iter().filter_map(|(id,b)|Some((*id,Arc::new(aurora_assets::parse_animation(b).ok()?)))).collect());

#[derive(Default)]
pub struct Motions {
    pub basic:bool,
    values:HashMap<Uuid,Vec<u8>>,
    bodies:HashMap<Uuid,(Arc<Shape>,Arc<Model>)>,
    playing:HashMap<Uuid,Vec<(Uuid,i32,Instant,Uuid)>>,
    // Keep stopped sequence IDs until a fresh play replaces them. Reliable
    // simulator snapshots can arrive after our parent changed.
    stopped:HashMap<Uuid,Vec<(Uuid,i32)>>,
    travel:HashMap<Uuid,(Vec3,Option<Instant>,Instant)>,
    pending:HashMap<u64,Uuid>,
    assets:HashMap<Uuid,Arc<Animation>>,
    failed:HashMap<Uuid,Instant>,
    serial:u64,
}

#[derive(Clone)]
struct Actor {
    overrides:JointOverrides,
    shape:Arc<Shape>,
    seated:bool,
    clips:Vec<(Instant,Arc<Animation>)>,
}

impl Motions {
    pub fn clear(&mut self,net:&NetClient) {
        for k in self.pending.keys() {net.fetcher.cancel(*k);}
        *self=Self{serial:self.serial,..Default::default()};
    }
    pub fn appearance(&mut self,id:Uuid,bytes:&[u8]) {
        if bytes.is_empty() || self.values.get(&id).is_some_and(|v|v==bytes) {return;}
        if self.values.len()>=512 {self.values.clear(); self.bodies.clear();}
        self.values.insert(id,bytes.to_vec());
        self.bodies.remove(&id);
    }
    pub fn release_seat(&mut self,id:Uuid,sources:&std::collections::HashSet<Uuid>)->Vec<Uuid>{
        let Some(playing)=self.playing.get_mut(&id) else{return vec![]};
        let mut stops=Vec::new();
        let retired=self.stopped.entry(id).or_default();
        playing.retain(|&(clip,seq,_,source)|{
            if source.is_nil() || source==id || !sources.contains(&source){return true}
            if !stops.contains(&clip){stops.push(clip);}
            retired.push((clip,seq));
            false
        });
        if retired.len()>128{retired.drain(..retired.len()-128);}
        stops
    }
    pub fn update(&mut self,id:Uuid,list:Vec<(Uuid,i32)>,sources:&[Uuid]) {
        if list.is_empty(){self.playing.remove(&id);return}
        if self.playing.len()>=512 && !self.playing.contains_key(&id){
            if let Some(other)=self.playing.keys().next().copied(){self.playing.remove(&other);self.stopped.remove(&other);}
        }
        if self.stopped.len()>512{self.stopped.retain(|k,_|self.playing.contains_key(k));}
        let stopped=self.stopped.get(&id);
        let old=self.playing.entry(id).or_default();
        let now=Instant::now();
        *old=list.into_iter().take(64).enumerate().filter_map(|(i,(clip,seq))|{
            if stopped.is_some_and(|s|s.contains(&(clip,seq))){return None}
            let prior=old.iter().find(|t|t.0==clip);
            let start=prior.filter(|t|t.1==seq).map_or(now,|t|t.2);
            let source=sources.get(i).copied().or_else(||prior.map(|t|t.3)).unwrap_or_default();
            Some((clip,seq,start,source))
        }).collect();
    }
    pub fn accept(&mut self,r:FetchResult) {
        let Some(id)=self.pending.remove(&r.key) else {return};
        if let Ok(bytes)=r.data && matches!(r.status,200|206) && r.offset==0 && bytes.len()<=2*1024*1024
            && let Ok(a)=aurora_assets::parse_animation(&bytes) {
            // Start short one-shots on arrival, rather than losing them in the fetch queue.
            if !a.looping {
                let now=Instant::now();
                for list in self.playing.values_mut(){
                    for entry in list.iter_mut().filter(|t|t.0==id){entry.2=now;}
                }
            }
            if self.assets.len()>=128 {
                if let Some(old)=self.assets.iter().find(|(_,a)|Arc::strong_count(a)==1).map(|(k,_)|*k)
                    .or_else(||self.assets.keys().next().copied()){self.assets.remove(&old);}
            }
            self.failed.remove(&id);
            self.assets.insert(id,Arc::new(a));
        } else {self.failed.insert(id,Instant::now());}
    }
    fn clip(&mut self,net:&NetClient,base:Option<&str>,id:Uuid)->Option<Arc<Animation>> {
        if let Some(a)=LOCOMOTION.get(&id).or_else(||self.assets.get(&id)) {return Some(a.clone());}
        let base=base?;
        if id.is_nil() || self.pending.len()>=8 || self.pending.values().any(|k|*k==id)
            || self.failed.get(&id).is_some_and(|t|t.elapsed().as_secs()<10) {return None;}
        self.serial+=1;
        let key=START+self.serial;
        let join=if base.contains('?') {"&"} else if base.ends_with('/') {"?"} else {"/?"};
        net.fetcher.request(FetchRequest {key,url:format!("{base}{join}animatn_id={id}"),
            range:None,priority:3.,lane:Lane::Urgent,accept:"*/*"});
        self.pending.insert(key,id);
        None
    }
    pub fn actor(&mut self,net:&NetClient,base:Option<&str>,id:Uuid,p:Vec3,seat:Option<(Uuid,Uuid)>,frame:&mut Frame)->(usize,Arc<Model>) {
        if self.bodies.len()>=48 && !self.bodies.contains_key(&id) {self.bodies.clear();self.travel.clear();}
        let bytes=self.values.get(&id).map_or(&[][..],Vec::as_slice);
        let (shape,body)=self.bodies.entry(id).or_insert_with(||
            (Arc::new(PARAMS.shape(bytes,&RIG)),Arc::new(model::body(bytes)))).clone();
        let now=Instant::now();
        let (prev,last,since)=self.travel.entry(id).or_insert((p,None,now));
        let step=(p-*prev).truncate().length();
        if step>0.015 && step<4. {
            if last.is_none_or(|t|t.elapsed().as_millis()>350) {*since=now;}
            *last=Some(now); *prev=p;
        }
        if step>=4. {*last=None; *prev=p;}
        let seated=seat.is_some();
        if seated {*last=None;*prev=p;}
        let walking=!seated && last.is_some_and(|t|t.elapsed().as_millis()<350);
        let start=*since;
        let mut list=self.playing.get(&id).cloned().unwrap_or_default();
        if seated {list.retain(|t|!matches!(t.0,ANIM_WALK|ANIM_RUN));}
        if self.basic {list.retain(|t|matches!(t.0,ANIM_WALK|ANIM_RUN));}
        if walking && !list.iter().any(|t|matches!(t.0,ANIM_WALK|ANIM_RUN)) {
            list.insert(0,(ANIM_WALK,0,start,Uuid::nil()));
        }
        // Fetch furniture first. Apply it last on equal joint priorities.
        // A more recent animation wins ties within the same source class.
        if frame.actors.is_empty(){frame.requested_local=list.len();}
        let from_seat=|source:Uuid|!source.is_nil() && source!=id && seat.is_some_and(|(part,root)|source==part || source==root);
        list.sort_by_key(|t|(from_seat(t.3),t.2));
        let mut clips:Vec<_>=list.into_iter().rev().filter_map(|(clip,_,start,_)|{
            let a=self.clip(net,base,walk_run_asset(clip,shape.male))?;
            Some((start,a))
        }).collect();
        clips.reverse();
        let index=frame.actors.len();
        frame.actors.push(Actor{overrides:JointOverrides::new(&RIG),shape,seated,clips});
        (index,body)
    }
}

impl Actor {
    fn pose(&self,now:Instant)->Vec<Mat4> {
        let sk=model::skeleton();
        let rig=&*RIG;
        let mut rot=rig.rot.clone();
        let mut pos=self.shape.local_pos.clone();
        let mut scale=self.shape.scale.clone();
        self.overrides.apply(rig,&mut pos,&mut scale);
        let (foot,height)=shape::body_size(rig,&pos,&scale);
        let mut priorities=vec![(i32::MIN,i32::MIN);rig.len()];
        for (name,angle) in [("mShoulderLeft",-1.23),("mShoulderRight",1.23)] {
            if let Some(&i)=rig.names.get(name) {rot[i]=Quat::from_rotation_x(angle)*rot[i];}
        }
        // A chair still needs a seated rest pose while the asset streams.
        // Actual joint tracks replace these rotations independently.
        if self.seated {
            for (name,angle) in [("mHipLeft",-1.45),("mHipRight",-1.45),("mKneeLeft",1.45),("mKneeRight",1.45)]{
                if let Some(&i)=rig.names.get(name){rot[i]=Quat::from_rotation_y(angle)*rot[i];}
            }
        }
        for (start,clip) in &self.clips {
            let elapsed=now.saturating_duration_since(*start).as_secs_f64();
            if !clip.looping && elapsed>clip.duration as f64 {continue;}
            let weight=clip.weight(elapsed).clamp(0.,1.);
            let t=clip.local_time(elapsed) as f32;
            for motion in &clip.joints {
                let Some(&j)=rig.names.get(&motion.joint_name) else {continue};
                let prio=if motion.priority<0 {clip.base_priority} else {motion.priority};
                if prio>=priorities[j].0 && let Some(q)=motion.rotation_at_loop(t,clip.loop_range())
                    && q.is_finite() && q.length_squared()>0.5 {
                    rot[j]=rot[j].slerp(q.normalize(),weight);
                    priorities[j].0=prio;
                }
                // Preserve the shaped and fitted skeleton's local bone lengths.
                // Only the pelvis can translate the whole avatar.
                if j==rig.pelvis && prio>=priorities[j].1 && let Some(p)=motion.position_at_loop(t,clip.loop_range())
                    && p.is_finite() && p.length_squared()<=9. {
                    let target=rig.local_pos[j]+p;
                    pos[j]=pos[j].lerp(target,weight);
                    priorities[j].1=prio;
                }
            }
        }
        // The simulator has already placed a seated avatar at its sit target.
        let dz=if self.seated{0.}else{foot-height*0.5+self.shape.hover+self.overrides.pelvis_fixup()};
        let mut matrices=Vec::with_capacity(rig.len());
        for (i,j) in sk.joints.iter().enumerate() {
            if let Some(parent)=j.parent {
                pos[i]=pos[parent]+rot[parent]*(pos[i]*scale[parent]);
                rot[i]=(rot[parent]*rot[i]).normalize();
            } else {
                pos[i]+=Vec3::Z*dz-rig.local_pos[rig.pelvis];
            }
            matrices.push(Mat4::from_scale_rotation_translation(scale[i],rot[i],pos[i]));
        }
        matrices
    }
}

#[derive(Clone,Default)]
pub struct Frame {
    actors:Vec<Actor>,
    requested_local:usize,
    bindings:Vec<(usize,Bindings,Mat4)>,
    count:usize,
}
impl Frame {
    pub fn override_joints(&mut self,actor:usize,id:Uuid,skin:&aurora_assets::SkinInfo) {
        self.actors[actor].overrides.add(&RIG,id,skin);
    }
    pub fn seated_clips(&self)->Option<(usize,usize)> {
        self.actors.first().filter(|a|a.seated).map(|a|(a.clips.len(),self.requested_local))
    }
    pub fn moving(&self)->bool {
        self.actors.iter().any(|a|a.clips.iter().any(|(start,c)|c.looping || start.elapsed().as_secs_f32()<=c.duration))
    }
    pub fn bind(&mut self,actor:usize,bind:Bindings,root:Mat4)->f32 {
        if bind.is_empty() || self.count+bind.len()>=MAX_MATRICES {return 0.;}
        let first=self.count+1;
        self.count+=bind.len();
        self.bindings.push((actor,bind,root));
        first as f32
    }
    pub fn matrices(&self,now:Instant)->Vec<[f32;16]> {
        let poses:Vec<_>=self.actors.iter().map(|a|a.pose(now)).collect();
        let mut data=Vec::with_capacity(self.count+1);
        data.push(Mat4::IDENTITY.to_cols_array());
        for (actor,bind,root) in &self.bindings {
            for &(bone,inverse) in bind.iter() {
                let m=*root*poses[*actor][bone]*inverse;
                data.push(if m.is_finite(){m}else{Mat4::IDENTITY}.to_cols_array());
            }
        }
        data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shape_values_move_vertices_and_fitted_bones() {
        assert!(RIG.len()<=256);
        let low=vec![0;256];
        let high=vec![255;256];
        let a=PARAMS.shape(&low,&RIG);
        let b=PARAMS.shape(&high,&RIG);
        assert_ne!(a.scale,b.scale);
        assert_ne!(a.male,b.male);
        let head=&model::body(&low).faces[0];
        let other=&model::body(&high).faces[0];
        assert_ne!(head.points,other.points);
        assert_eq!(head.skin.len(),head.points.len());
    }

    #[test]
    fn walking_changes_the_pose_and_repeated_events_preserve_phase() {
        assert_eq!(LOCOMOTION.len(),4);
        let mut motions=Motions::default();
        let id=Uuid::from_u128(123);
        motions.update(id,vec![(ANIM_WALK,7)],&[]);
        let start=motions.playing[&id][0].2;
        motions.update(id,vec![(ANIM_WALK,7)],&[]);
        assert_eq!(motions.playing[&id][0].2,start);
        let shape=Arc::new(PARAMS.shape(&[],&RIG));
        let clip=LOCOMOTION[&walk_run_asset(ANIM_WALK,shape.male)].clone();
        let actor=Actor{seated:false,overrides:JointOverrides::new(&RIG),shape,clips:vec![(start,clip)]};
        let a=actor.pose(start+std::time::Duration::from_millis(500));
        let b=actor.pose(start+std::time::Duration::from_millis(730));
        assert!(a.iter().chain(&b).all(|m|m.is_finite()));
        assert_ne!(a[RIG.names["mKneeLeft"]],b[RIG.names["mKneeLeft"]]);
        motions.update(id,vec![],&[]);
        assert!(!motions.playing.contains_key(&id));
    }

    #[test]
    fn stand_retires_only_seat_sequences_even_after_sparse_updates(){
        let mut m=Motions::default();
        let [me,seat,child,ao,sit,hands,stand]=[1,2,3,4,5,6,7].map(Uuid::from_u128);
        let sources=std::collections::HashSet::from([seat,child]);
        m.update(me,vec![(sit,1),(hands,1),(stand,7)],&[seat,child,ao]);
        let list=vec![(sit,2),(hands,2),(stand,7)];
        m.update(me,list.clone(),&[seat]);
        assert_eq!(m.release_seat(me,&sources),vec![sit,hands]);
        m.update(me,list,&[seat,child,ao]);
        assert_eq!(m.playing[&me].len(),1);
        assert_eq!(m.playing[&me][0].0,stand);
        assert!(m.release_seat(me,&sources).is_empty());
        m.update(me,vec![(sit,3)],&[seat]);
        assert_eq!(m.playing[&me][0].0,sit);
    }

    #[test]
    fn seated_motion_prefers_chair_source_and_drops_stale_walk(){
        let net=NetClient::new_mobile().unwrap();
        let mut m=Motions::default();
        let (avatar,seat,chair,ao)=(Uuid::from_u128(1),Uuid::from_u128(2),Uuid::from_u128(3),Uuid::from_u128(4));
        let clip=LOCOMOTION[&walk_run_asset(ANIM_RUN,false)].clone();
        m.assets.insert(chair,clip.clone());
        m.assets.insert(ao,LOCOMOTION[&walk_run_asset(ANIM_WALK,false)].clone());
        m.update(avatar,vec![(chair,1),(ao,2),(ANIM_WALK,3)],&[seat,avatar]);
        let mut f=Frame::default();
        m.actor(&net,None,avatar,Vec3::ZERO,Some((Uuid::from_u128(5),seat)),&mut f);
        assert_eq!(f.seated_clips(),Some((2,2)));
        assert!(Arc::ptr_eq(&f.actors[0].clips[1].1,&clip));
        m.update(avatar,vec![],&[]);
        m.actor(&net,None,avatar,Vec3::ZERO,Some((Uuid::from_u128(5),seat)),&mut f);
        m.actor(&net,None,avatar,Vec3::ZERO,None,&mut f);
        let now=Instant::now();
        let knee=RIG.names["mKneeLeft"];
        assert_ne!(f.actors[1].pose(now)[knee],f.actors[2].pose(now)[knee]);
    }

    #[test]
    fn gait_vertices_remain_close_to_the_wearer() {
        let body=model::body(&[]);
        let start=Instant::now();
        for clip in LOCOMOTION.values() {
            let mut frame=Frame::default();
            frame.actors.push(Actor{seated:false,overrides:JointOverrides::new(&RIG),
                shape:Arc::new(PARAMS.shape(&[],&RIG)),clips:vec![(start,clip.clone())]});
            let base=frame.bind(0,body.bind.clone(),Mat4::IDENTITY) as usize;
            for step in 0..12 {
                let palette=frame.matrices(start+std::time::Duration::from_millis(step*100));
                let bones:Vec<_>=palette[base..].iter().map(Mat4::from_cols_array).collect();
                for face in &body.faces {
                    let mut positions=Vec::new();
                    for (p,[indices,weights]) in face.points.iter().zip(&face.skin) {
                        let mut q=Vec3::ZERO;
                        let mut sum=0.;
                        for k in 0..4 {
                            let m=Mat4::from_cols_array(&palette[base+indices[k] as usize]);
                            q+=m.transform_point3(Vec3::from_array(*p))*weights[k] as f32;
                            sum+=weights[k] as f32;
                        }
                        q/=sum;
                        assert!(q.is_finite() && q.length()<2.,"outlier {q:?}");
                        let cpu=crate::gpu::deform(crate::scene::Vertex{position:*p,colour:[0.,0.,1.],
                            uv:[0.;2],joints:*indices,weights:*weights},&bones);
                        assert!(q.distance(Vec3::from_array(cpu.position))<0.0001);
                        positions.push(q);
                    }
                    for tri in face.indices.chunks_exact(3) {
                        for k in 0..3 {
                            let (a,b)=(tri[k] as usize,tri[(k+1)%3] as usize);
                            let rest=Vec3::from_array(face.points[a]).distance(Vec3::from_array(face.points[b]));
                            let posed=positions[a].distance(positions[b]);
                            assert!(posed<=rest*3.+0.08,"edge stretched from {rest} to {posed}");
                        }
                    }
                }
            }
        }
    }
}
