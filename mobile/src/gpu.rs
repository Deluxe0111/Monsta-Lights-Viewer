use crate::surface::{BANK,LAYERS, LEVELS, SIDE, Pixels};
use crate::scene::{Vertex, plaza};
use std::sync::Arc;
use wgpu::{self as w, util::DeviceExt};
use winit::window::Window;

use glam::{Mat4,Quat,Vec3};
use std::time::Instant;
use uuid::Uuid;

#[derive(Clone,Copy)]
struct Travel {
    velocity:Vec3, from:Vec3, to:Vec3, facing:Quat, target:Quat, start:Instant, seconds:f32,
}
impl Travel {
    fn new(p:Vec3,q:Quat,now:Instant)->Self{
        Self{velocity:Vec3::ZERO,from:p,to:p,facing:q,target:q,start:now,seconds:0.}
    }
    fn sample(&self,now:Instant)->(Vec3,Quat){
        let dt=now.saturating_duration_since(self.start).as_secs_f32();
        // Coast briefly through packet jitter, then settle at the last confirmed fix.
        // Ease out over 100 ms. Do not reverse during a short network gap.
        let brake=(dt-0.18).clamp(0.,0.10);
        let settle=((dt-0.35)/0.35).clamp(0.,1.);
        let coast=(dt.min(0.18)+brake*(1.-5.*brake))*(1.-settle*settle*(3.-2.*settle));
        let predicted=self.to+self.velocity*coast;
        if dt>=self.seconds {return (predicted,self.target)}
        let t=dt/self.seconds;
        (predicted+(self.from-self.to)*(1.-t),self.facing.slerp(self.target,t))
    }
    fn update(&mut self,p:Vec3,q:Quat,now:Instant){
        if self.to==p && self.target==q {return}
        self.packet(p,q,Vec3::ZERO,now);
    }
    fn packet(&mut self,p:Vec3,q:Quat,v:Vec3,now:Instant){
        if !p.is_finite() || !q.is_finite() || q.length_squared()<0.5 {return}
        let q=q.normalize();
        let velocity=if v.is_finite() && v.length_squared()>0.0025 {v.clamp_length_max(10.)}else{Vec3::ZERO};
        if p==self.to && q==self.target && velocity==Vec3::ZERO && self.velocity==velocity{return}
        let (old,r)=self.sample(now);
        if old.distance_squared(p)>16. {
            *self=Self::new(p,q,now);
            return
        }
        let dt=now.saturating_duration_since(self.start).as_secs_f32();
        let seconds=if velocity!=Vec3::ZERO {0.10} else {dt.clamp(0.065,0.16)};
        *self=Self{velocity,from:old,to:p,facing:r,target:q,start:now,seconds};
    }
}

fn place(mut item:crate::world::Instance,root:(Vec3,Quat),joint:Option<(Mat4,Vec3,Quat)>)->crate::world::Instance {
    let mut p=Vec3::from_array([item[0][0],item[0][1],item[0][2]]);
    let mut q=Quat::from_array(item[1]);
    if let Some((m,offset,turn))=joint {
        // Scale the point's offset only. A fitted wrist must never flatten the prop.
        let (_,rotation,_)=m.to_scale_rotation_translation();
        let r=if rotation.is_finite(){rotation.normalize()*turn}else{turn};
        p=m.transform_point3(offset)+r*p;
        q=r*q;
        item[4][3]=0.;
    }
    item[0][..3].copy_from_slice(&(root.0+root.1*p).to_array());
    item[1]=(root.1*q).normalize().to_array();
    item
}

use crate::world::{FaceKey,Block,Batch};

struct Slot {
    block:std::sync::Weak<Block>,
    base:i32,
    indices:std::ops::Range<u32>,
}

// Keep rigid vertices independent of animated buffers and distance-sorted instances.
// Append newly admitted faces. Compact only when the unused tail runs out.
#[derive(Default)]
struct Scenery {
    buffers:Option<(w::Buffer,w::Buffer)>,
    slots:std::collections::HashMap<FaceKey,Slot>,
    vertices:u32,
    indices:u32,
}

impl Scenery {
    fn sync(&mut self,device:&w::Device,queue:&w::Queue,scene:&Batch) {
        if scene.scenery.is_empty() { *self=Self::default(); return }
        self.slots.retain(|key,slot|scene.scenery.get(key)
            .is_some_and(|b|slot.block.ptr_eq(&Arc::downgrade(b))));
        let stride=std::mem::size_of::<Vertex>() as u64;
        let (mut v,mut i)=(self.vertices as u64,self.indices as u64);
        for (key,_) in &scene.static_draws {
            if !self.slots.contains_key(key) {
                let b=&scene.scenery[key];
                v+=b.points.len() as u64;
                i+=b.indices.len() as u64;
            }
        }
        if scene.static_draws.is_empty(){return}
        if self.buffers.as_ref().is_none_or(|(vb,ib)|vb.size()<v*stride || ib.size()<i*4) {
            let (mut nv,mut ni)=(0u64,0u64);
            for (key,_) in &scene.static_draws {
                let b=&scene.scenery[key];
                nv+=b.points.len() as u64;
                ni+=b.indices.len() as u64;
            }
            let make=|label,size:u64,usage|device.create_buffer(&w::BufferDescriptor{
                label:Some(label),size,usage:usage|w::BufferUsages::COPY_DST,mapped_at_creation:false,
            });
            let capacity=|needed:u64,old:u64|old.max((needed+needed/3+4095)&!4095);
            let (old_v,old_i)=self.buffers.as_ref().map_or((0,0),|(a,b)|(a.size(),b.size()));
            self.buffers=Some((
                make("Scenery vertices",capacity(nv*stride,old_v),w::BufferUsages::VERTEX),
                make("Scenery triangles",capacity(ni*4,old_i),w::BufferUsages::INDEX),
            ));
            self.slots.clear();
            self.vertices=0;
            self.indices=0;
        }
        let (vb,ib)=self.buffers.as_ref().unwrap();
        for (key,_) in &scene.static_draws {
            if self.slots.contains_key(key){continue}
            let block=&scene.scenery[key];
            let end=self.indices+block.indices.len() as u32;
            queue.write_buffer(vb,self.vertices as u64*stride,bytemuck::cast_slice(&block.points));
            queue.write_buffer(ib,self.indices as u64*4,bytemuck::cast_slice(&block.indices));
            self.slots.insert(*key,Slot{block:Arc::downgrade(block),base:self.vertices as i32,indices:self.indices..end});
            self.vertices+=block.points.len() as u32;
            self.indices=end;
        }
    }
}

pub struct Gpu {
    scenery:Scenery,
    travel:std::collections::HashMap<Uuid,Travel>,
    posed:Vec<Mat4>,
    worn:Vec<crate::world::Instance>,
    surface: w::Surface<'static>,
    device: w::Device,
    queue: w::Queue,
    config: w::SurfaceConfiguration,
    depth: Option<w::TextureView>,
    spheres:Option<crate::sphere::Spheres>,
    lit: Option<Lit>,
    high:High,
    alpha:Option<(w::RenderPipeline,w::BindGroup)>,
    opaque:Vec<DrawSpan>,
    glass:Vec<DrawSpan>,
    pipeline: w::RenderPipeline,
    camera: w::Buffer,
    bones:w::Buffer,
    pub motion:crate::motion::Frame,
    cpu_scene:Option<Arc<crate::world::Batch>>,
    scratch:Vec<Vertex>,
    last_pose:Option<std::time::Instant>,
    was_moving:bool,
    group: w::BindGroup,
    textures: [w::Texture;2],
    uploaded: Vec<std::sync::Weak<Pixels>>,
    vertices: w::Buffer,
    count: u32,
    indices: Option<w::Buffer>,
    indexed: Option<Vec<crate::world::Draw>>,
    instances:w::Buffer,
}

// As in LLSkinningUtil::initSkinningMatrixPalette, combine joint and
// inverse-bind transforms before blending. Work from immutable bind vertices.
pub(crate) fn deform(v:Vertex,bones:&[glam::Mat4])->Vertex{
    let p=glam::Vec3::from_array(v.position);
    let n=glam::Vec3::from_array(v.colour);
    let mut point=glam::Vec3::ZERO;
    let mut normal=glam::Vec3::ZERO;
    let mut sum=0.;
    for k in 0..4 {
        let w=v.weights[k] as f32;
        if w==0. {continue}
        let Some(m)=bones.get(v.joints[k] as usize) else{continue};
        point+=m.transform_point3(p)*w;
        normal+=m.transform_vector3(n)*w;
        sum+=w;
    }
    if sum==0. || !point.is_finite() || !normal.is_finite(){return v}
    Vertex{position:(point/sum).to_array(),colour:(normal/sum).to_array(),..v}
}

pub(crate) fn upload_skin(scene:&crate::world::Batch,matrices:&[glam::Mat4],scratch:&mut Vec<Vertex>,
               mut upload:impl FnMut(usize,&[Vertex])){
    scratch.clear();
    let mut start=0;
    for (range,palette) in &scene.skin_ranges {
        let Some(bones)=matrices.get(palette.clone()) else{continue};
        // Merge adjacent faces without rewriting scenery between avatars.
        if !scratch.is_empty() && (range.start!=start+scratch.len() || scratch.len()>=65536){
            upload(start,scratch);
            scratch.clear();
        }
        if scratch.is_empty(){start=range.start;}
        scratch.extend(scene.points[range.clone()].iter().map(|v|deform(*v,bones)));
    }
    if !scratch.is_empty(){upload(start,scratch);}
}

// Avoid queuing another full scenery upload for a pose or camera change.
// Emit contiguous runs only. The caller invalidates reused CPU-skinned ranges.
fn changed_blocks(old:&[u8],new:&[u8],mut write:impl FnMut(usize,&[u8])){
    const BLOCK:usize=256*1024;
    let mut start=None;
    for (i,bytes) in new.chunks(BLOCK).enumerate(){
        let offset=i*BLOCK;
        if old.get(offset..offset+bytes.len())!=Some(bytes){
            start.get_or_insert(offset);
        }else if let Some(first)=start.take(){
            write(first,&new[first..offset]);
        }
    }
    if let Some(first)=start {write(first,&new[first..]);}
}

impl Gpu {
    pub async fn new(window: Arc<Window>) -> Result<Self, Box<dyn std::error::Error>> {
        let instance = w::Instance::new(&w::InstanceDescriptor {
            backends: w::Backends::VULKAN,
            ..Default::default()
        });
        let surface = instance.create_surface(window)?;
        let adapter = instance.request_adapter(&w::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }).await.ok_or("No Vulkan surface adapter")?;
        let config = surface.get_default_config(&adapter, 1, 1).ok_or("No surface format")?;
        let (device, queue) = adapter.request_device(&w::DeviceDescriptor {
            required_limits: w::Limits {max_storage_buffers_per_shader_stage:1,..w::Limits::downlevel_defaults().using_resolution(adapter.limits())},
            ..Default::default()
        }, None).await?;
        let high=High::new(&device,1,2);
        let (pipeline,camera,textures,group,bones) = colour_pass(&device,config.format,&high.bank);
        let mesh = plaza();
        let vertices = device.create_buffer_init(&w::util::BufferInitDescriptor {
            label: Some("Plaza"), contents: bytemuck::cast_slice(&mesh), usage: w::BufferUsages::VERTEX | w::BufferUsages::COPY_DST,
        });
        let instances=instance_buffer(&device,1);
        Ok(Self { scenery:Scenery::default(),travel:Default::default(),posed:Vec::new(),worn:Vec::new(),instances,cpu_scene:None,scratch:Vec::new(),last_pose:None,was_moving:false,
            surface, device, queue, config, depth: None, spheres:None, lit:None, high, alpha:None,opaque:vec![],glass:vec![], pipeline, camera, bones, motion:Default::default(),
            group, textures, uploaded:vec![std::sync::Weak::new();LAYERS], vertices, indices: None, indexed: None, count: mesh.len() as u32,
        })
    }

    pub fn world(&mut self, scene:Arc<crate::world::Batch>) {
        let (size,count)=if scene.used.high.is_empty(){(1,2)}else{(scene.used.size,scene.used.count)};
        if self.high.bank.width()!=size || self.high.uploaded.len()!=count as usize{
            self.high=High::new(&self.device,size,count);
            self.group=make_group(&self.device,&self.pipeline,&self.textures,&self.camera,&self.bones,&self.high.bank,None);
            self.lit=None;self.alpha=None;
        }
        self.high.update(&self.queue,&scene.used);
        if self.lit.is_some()==scene.lighting.is_empty(){self.alpha=None;}
        if scene.lighting.is_empty(){self.lit=None;}else{
            let lit=self.lit.get_or_insert_with(||Lit::new(&self.device,self.config.format,&self.textures,&self.camera,&self.bones,&self.high.bank));
            lit.update(&self.device,&self.queue,&scene);
            if scene.light_data[1][2]>0.{
                lit.probe.get_or_insert_with(||Probe::new(&self.device,&self.pipeline,&self.textures,&self.bones,&self.high.bank));
            }else{lit.probe=None;}
        }
        // Each batch retains its exact images even across eviction and surface recreation.
        for (&slot,p) in &scene.used.layers {
            let last = &mut self.uploaded[slot as usize];
            if last.ptr_eq(&Arc::downgrade(p)) { continue; }
            let bank=slot as usize/BANK;
            for (level,data) in p.0.iter().enumerate().skip(bank) {
                let edge=SIDE >> level;
                self.queue.write_texture(w::TexelCopyTextureInfo {
                    texture:&self.textures[bank],mip_level:(level-bank) as u32,origin:w::Origin3d{x:0,y:0,z:slot%BANK as u32},
                    aspect:w::TextureAspect::All,
                },data,w::TexelCopyBufferLayout {offset:0,bytes_per_row:Some(edge*4),rows_per_image:Some(edge)},
                w::Extent3d {width:edge,height:edge,depth_or_array_layers:1});
            }
            *last=Arc::downgrade(p);
        }
        let now=Instant::now();
        let mut tracks=std::mem::take(&mut self.travel);
        let previous=self.cpu_scene.take();
        // CPU skinning writes the posed ranges again before the first draw.
        // If the range layout changed, the old GPU bytes are no longer comparable.
        let old=previous.as_ref().filter(|s|s.skin_ranges==scene.skin_ranges)
            .map_or(&[][..],|s|bytemuck::cast_slice(&s.points));
        self.replace_from(&scene.points,old);
        for &(id,p,q) in &scene.roots {
            let mut t=tracks.remove(&id).unwrap_or_else(||Travel::new(p,q,now));
            if !id.is_nil() && (t.to.distance_squared(p)>0.000001 || t.target.dot(q).abs()<0.99999){t.update(p,q,now);}
            self.travel.insert(id,t);
        }
        self.motion=scene.motion.clone();
        self.indexed = Some(scene.draws.clone());
        self.scenery.sync(&self.device,&self.queue,&scene);
        self.opaque.clear();self.glass.clear();
        for (idx,range,own) in &scene.draws{
            split_draw(DrawSpan{scenery:false,own:*own,base:0,indices:idx.clone(),instances:range.clone()},
                &scene.instances,&mut self.opaque,&mut self.glass);
        }
        for (key,range) in &scene.static_draws{
            let slot=&self.scenery.slots[key];
            split_draw(DrawSpan{scenery:true,own:false,base:slot.base,indices:slot.indices.clone(),instances:range.clone()},
                &scene.instances,&mut self.opaque,&mut self.glass);
        }
        if !self.glass.is_empty() && self.alpha.is_none(){
            let pipeline=pipeline_for(&self.device,self.config.format,self.lit.is_some(),true);
            let group=make_group(&self.device,&pipeline,&self.textures,&self.camera,&self.bones,&self.high.bank,
                self.lit.as_ref().map(|l|(&l.maps,&l.eye,&l.cube)));
            self.alpha=Some((pipeline,group));
        }
        if scene.indices.is_empty() && scene.static_draws.is_empty() { return; }
        let transforms:&[u8]=bytemuck::cast_slice(&scene.instances);
        if self.instances.size()<transforms.len() as u64 {
            self.instances=instance_buffer(&self.device,scene.instances.len().next_power_of_two());
        }
        self.queue.write_buffer(&self.instances,0,transforms);
        if scene.indices.is_empty() {self.cpu_scene=Some(scene);return}
        let data: &[u8] = bytemuck::cast_slice(&scene.indices);
        let resized=self.indices.as_ref().is_none_or(|b| b.size()<data.len() as u64);
        if resized {
            self.indices = Some(self.device.create_buffer(&w::BufferDescriptor {
                label: Some("Region triangles"), size: (data.len() as u64).next_power_of_two(),
                usage: w::BufferUsages::INDEX | w::BufferUsages::COPY_DST, mapped_at_creation:false,
            }));
        }
        if let Some(b) = &self.indices {
            let old=previous.as_ref().filter(|_|!resized).map_or(&[][..],|s|bytemuck::cast_slice(&s.indices));
            changed_blocks(old,data,|offset,bytes|self.queue.write_buffer(b,offset as u64,bytes));
        }
        self.cpu_scene=Some(scene);
    }

    pub fn replace(&mut self, data: &[Vertex]) {self.lit=None;self.alpha=None;self.opaque.clear();self.glass.clear();
        if self.high.bank.width()>1{self.high=High::new(&self.device,1,2);self.group=make_group(&self.device,&self.pipeline,&self.textures,&self.camera,&self.bones,&self.high.bank,None);}
        self.scenery=Scenery::default();self.replace_from(data,&[]);}
    fn replace_from(&mut self,data:&[Vertex],mut old:&[u8]) {
        self.travel.clear();
        self.cpu_scene=None;
        self.last_pose=None;
        self.motion=Default::default();
        self.indexed = None;
        self.count = data.len() as u32;
        if data.is_empty() { return; }
        let bytes = bytemuck::cast_slice(data);
        if self.vertices.size() < bytes.len() as u64 {
            old=&[];
            self.vertices = self.device.create_buffer(&w::BufferDescriptor {
                label: Some("Live region"), size: (bytes.len() as u64).next_power_of_two(),
                usage: w::BufferUsages::VERTEX | w::BufferUsages::COPY_DST, mapped_at_creation: false,
            });
        }
        changed_blocks(old,bytes,|offset,part|self.queue.write_buffer(&self.vertices,offset as u64,part));
    }

    pub fn ready(&self,width:u32,height:u32)->bool {
        self.depth.is_some() && self.config.width==width && self.config.height==height
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.depth = None;
        if width == 0 || height == 0 { return; }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(&self.device, &self.config);
        self.depth = Some(self.device.create_texture(&w::TextureDescriptor {
            label: Some("Depth"),
            size: w::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1, sample_count: 1, dimension: w::TextureDimension::D2,
            format: w::TextureFormat::Depth32Float,
            usage: w::TextureUsages::RENDER_ATTACHMENT | w::TextureUsages::TEXTURE_BINDING, view_formats: &[],
        }).create_view(&Default::default()));
    }

    pub fn steps(&mut self,steps:std::collections::HashMap<Uuid,(Vec3,Quat,Vec3)>,now:Instant){
        for (id,(p,q,v)) in steps {
            if let Some(t)=self.travel.get_mut(&id){t.packet(p,q,v,now);}
        }
    }

    pub fn local_motion(&self,p:Vec3,v:Vec3)->bool{
        v.length_squared()>0.0025 || self.travel.get(&Uuid::nil()).is_some_and(|t|t.to.distance_squared(p)>0.000001)
    }

    pub fn travelling(&self)->bool {
        let now=Instant::now();
        self.travel.values().any(|v|now.duration_since(v.start).as_secs_f32()<(if v.velocity!=Vec3::ZERO {0.70}else{v.seconds}))
    }

    pub fn draw(&mut self, mut matrix: glam::Mat4, first:bool, origin:Option<Vec3>,yaw:f32) -> Result<(), w::SurfaceError> {
        let Some(depth) = &self.depth else { return Err(w::SurfaceError::Outdated) };
        let inverse=matrix.inverse();
        let effects=crate::session::state().menu.rlv.frames(inverse);
        let size=(self.config.width,self.config.height);
        let frame = self.surface.get_current_texture()?;
        let view = frame.texture.create_view(&Default::default());
        if self.indexed.is_some() {
            let now=std::time::Instant::now();
            // Update rigid anchors and weighted vertices from the same instant.
            let period=std::time::Duration::from_nanos(33_333_333);
            let tick=self.last_pose.map_or(now,|last|{
                let due=last+period;
                if now.saturating_duration_since(due)>period {now}else{due}
            });
            let moving=self.motion.moving();
            let weighted=self.cpu_scene.as_ref().is_some_and(|s|!s.skin_ranges.is_empty());
            if self.last_pose.is_none() || (moving && (!weighted || now>=tick)) || (self.was_moving && !moving) {
                self.was_moving=moving;
                let data=self.motion.matrices(now);
                self.queue.write_buffer(&self.bones,0,bytemuck::cast_slice(&data));
                if let Some(scene)=&self.cpu_scene {
                    self.posed.clear();
                    self.posed.extend(data.iter().map(Mat4::from_cols_array));
                    upload_skin(scene,&self.posed,&mut self.scratch,|start,points|{
                        self.queue.write_buffer(&self.vertices,(start*std::mem::size_of::<Vertex>()) as u64,
                            bytemuck::cast_slice(points));
                    });
                }
                self.last_pose=Some(tick.min(now));
            }
        }
        if let Some(scene)=&self.cpu_scene && let Some(&(_,base,_))=scene.roots.first(){
            let now=Instant::now();
            let heading=scene.seat_rotation.unwrap_or_else(||Quat::from_rotation_z(std::f32::consts::FRAC_PI_2-yaw));
            let local=self.travel.get_mut(&Uuid::nil()).unwrap();
            local.update(origin.unwrap_or(base),Quat::IDENTITY,now);
            let eye=local.sample(now).0;
            matrix*=Mat4::from_translation(base-eye);
            let roots:Vec<_>=scene.roots.iter().map(|(id,_,_)|{
                if id.is_nil(){(eye-base,heading)}
                else {let (p,q)=self.travel[id].sample(now);(p-base,q)}
            }).collect();
            self.worn.clear();
            for (&i,&item) in scene.wearers.iter().zip(&scene.instances[1..]){
                let slot=(-item[4][3]) as usize;
                let joint=scene.anchors.get(&slot).and_then(|&(p,q)|self.posed.get(slot).map(|&m|(m,p,q)));
                self.worn.push(place(item,roots[i],joint));
            }
            crate::interaction::frame(scene,matrix,&roots,&self.worn,&self.posed,first);
            if !self.worn.is_empty(){
                self.queue.write_buffer(&self.instances,std::mem::size_of::<crate::world::Instance>() as u64,bytemuck::cast_slice(&self.worn));
            }
        }
        let target=if effects.is_empty(){
            self.spheres=None;
            &view
        }else{
            self.spheres.get_or_insert_with(||crate::sphere::Spheres::new(&self.device,self.config.format))
                .prepare(&self.device,size,self.config.format)
        };
        let mut encoder = self.device.create_command_encoder(&Default::default());
        if let Some(scene)=&self.cpu_scene {
            let worn=&self.worn;
            let z=|span:&DrawSpan|{
                let i=span.instances.start as usize;
                let item=worn.get(i-1).unwrap_or(&scene.instances[i]);
                (matrix*Vec3::from_slice(&item[0]).extend(1.)).w
            };
            self.glass.sort_unstable_by(|a,b|z(b).total_cmp(&z(a)).then(a.instances.start.cmp(&b.instances.start)));
        }
        if let (Some(lit),Some(scene))=(&mut self.lit,&self.cpu_scene) {
            let mut lights=scene.light_data;
            if let Some(probe)=&mut lit.probe{
                if effects.is_empty(){
                    probe.capture(&mut encoder,&self.queue,&lit.cube,&self.pipeline,&self.scenery,&self.instances,&self.opaque,scene);
                }else{probe.face=0;}
                if probe.face<6{lights[1][2]=0.;}
            }
            self.queue.write_buffer(&lit.eye,16,bytemuck::cast_slice(&lights));
            // Perspective projects the eye to (0,0,z,0), including reversed depth.
            let p=matrix.inverse()*glam::Vec4::Z;
            let origin=if p.w.abs()>1e-6 {p/p.w}else{glam::Vec4::ZERO};
            self.queue.write_buffer(&lit.eye,0,bytemuck::cast_slice(&origin.to_array()));
        }
        self.queue.write_buffer(&self.camera, 0, bytemuck::cast_slice(&matrix.to_cols_array()));
        {
            let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: target, resolve_target: None,
                    ops: w::Operations {
                        load: w::LoadOp::Clear(w::Color { r: 0.018, g: 0.028, b: 0.073, a: 1. }),
                        store: w::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: depth, stencil_ops: None,
                    depth_ops: Some(w::Operations { load: w::LoadOp::Clear(0.), store: if effects.is_empty(){w::StoreOp::Discard}else{w::StoreOp::Store} }),
                }),
                timestamp_writes: None, occlusion_query_set: None,
            });
            if let Some(lit)=&self.lit {
                pass.set_pipeline(&lit.pipeline);
                pass.set_bind_group(0,&lit.group,&[]);
                pass.set_vertex_buffer(2,lit.data.slice(..));
            }else{
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0,&self.group,&[]);
            }
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            pass.set_vertex_buffer(1,self.instances.slice(..));
            if self.indexed.is_some() {
                let mut bound=None;
                for (transparent,list) in [(false,&self.opaque),(true,&self.glass)]{
                    if transparent {
                        let Some((pipeline,group))=&self.alpha else{continue};
                        pass.set_pipeline(pipeline);
                        pass.set_bind_group(0,group,&[]);
                    }
                    for draw in list{
                        if first && draw.own{continue}
                        if bound!=Some(draw.scenery){
                            let (vb,ib)=if draw.scenery{
                                let Some((v,i))=&self.scenery.buffers else{continue};
                                (v,i)
                            }else{
                                let Some(i)=&self.indices else{continue};
                                (&self.vertices,i)
                            };
                            pass.set_vertex_buffer(0,vb.slice(..));
                            pass.set_index_buffer(ib.slice(..),w::IndexFormat::Uint32);
                            bound=Some(draw.scenery);
                        }
                        pass.draw_indexed(draw.indices.clone(),draw.base,draw.instances.clone());
                    }
                }
            } else { pass.draw(0..self.count, 0..1); }
        }
        if let Some(pass)=&mut self.spheres {
            pass.encode(&self.device,&self.queue,&mut encoder,depth,inverse,size,&effects,&view);
        }
        self.queue.submit([encoder.finish()]);
        frame.present();
        Ok(())
    }
}

#[test]
fn mobile_shader_validates() {
    let module=naga::front::wgsl::parse_str(include_str!("plaza.wgsl")).unwrap();
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(),naga::valid::Capabilities::empty())
        .validate(&module).unwrap();
    assert_eq!(std::mem::size_of::<Vertex>(),40);
}

fn instance_buffer(device:&w::Device,n:usize)->w::Buffer {
    device.create_buffer(&w::BufferDescriptor {
        label:Some("Face instances"),size:(n*std::mem::size_of::<crate::world::Instance>()) as u64,
        usage:w::BufferUsages::VERTEX | w::BufferUsages::COPY_DST,mapped_at_creation:false,
    })
}

fn pipeline_for(device:&w::Device,format:w::TextureFormat,lit:bool,blend:bool)->w::RenderPipeline {
        let shader = if lit {
            device.create_shader_module(w::ShaderModuleDescriptor {
                label:Some("Experimental lighting"),
                source:w::ShaderSource::Wgsl(concat!(include_str!("plaza.wgsl"),"\n",include_str!("lit.wgsl")).into()),
            })
        }else{device.create_shader_module(w::include_wgsl!("plaza.wgsl"))};
        let layouts=[w::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: w::VertexStepMode::Vertex,
                    attributes: &w::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 9 => Uint8x4, 10 => Unorm8x4],
                },w::VertexBufferLayout {
                    array_stride:std::mem::size_of::<crate::world::Instance>() as u64,
                    step_mode:w::VertexStepMode::Instance,
                    attributes:&w::vertex_attr_array![3=>Float32x4,4=>Float32x4,5=>Float32x4,6=>Float32x4,7=>Float32x4,8=>Float32x4],
                },w::VertexBufferLayout {
                    array_stride:std::mem::size_of::<crate::surface::Lighting>() as u64,
                    step_mode:w::VertexStepMode::Instance,
                    attributes:&w::vertex_attr_array![11=>Float32x4,12=>Float32x4,13=>Float32x4,14=>Float32x4,15=>Float32x4],
                }];
        device.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("Mobile base colour"), layout: None,
            vertex: w::VertexState {
                module: &shader, entry_point: Some(if lit {"vs_lit"}else{"vs"}), compilation_options: Default::default(),
                buffers: &layouts[..if lit {3}else{2}],
            },
            fragment: Some(w::FragmentState {
                module: &shader, entry_point: Some(match (lit,blend){
                    (true,true)=>"fs_lit",(true,false)=>"fs_lit_solid",
                    (false,true)=>"fs",(false,false)=>"fs_solid",
                }), compilation_options: Default::default(),
                targets: &[Some(w::ColorTargetState{format,
                    blend:blend.then_some(w::BlendState::ALPHA_BLENDING),write_mask:w::ColorWrites::ALL})],
            }),
            primitive: Default::default(),
            depth_stencil: Some(w::DepthStencilState {
                format: w::TextureFormat::Depth32Float,
                depth_write_enabled: !blend, depth_compare: w::CompareFunction::Greater,
                stencil: Default::default(), bias: Default::default(),
            }),
            multisample: Default::default(), multiview: None, cache: None,
        })
}

fn make_group(device:&w::Device,pipeline:&w::RenderPipeline,textures:&[w::Texture;2],
              camera:&w::Buffer,bones:&w::Buffer,high:&w::Texture,extra:Option<(&w::Texture,&w::Buffer,&w::Texture)>)->w::BindGroup {
        let view = textures[0].create_view(&w::TextureViewDescriptor {
            dimension:Some(w::TextureViewDimension::D2Array),..Default::default()
        });
        let overflow = textures[1].create_view(&w::TextureViewDescriptor {
            dimension:Some(w::TextureViewDimension::D2Array),..Default::default()
        });
        let sampler = device.create_sampler(&w::SamplerDescriptor {
            address_mode_u:w::AddressMode::Repeat, address_mode_v:w::AddressMode::Repeat,
            mag_filter:w::FilterMode::Linear,min_filter:w::FilterMode::Linear,mipmap_filter:w::FilterMode::Linear,
            ..Default::default()
        });
        let avatar_view=high.create_view(&w::TextureViewDescriptor{
            dimension:Some(w::TextureViewDimension::D2Array),..Default::default()
        });
        let cube_view=extra.map(|(_,_,tex)|tex.create_view(&w::TextureViewDescriptor{
            dimension:Some(w::TextureViewDimension::Cube),..Default::default()
        }));
        let detail_view=extra.map(|(tex,_,_)|tex.create_view(&w::TextureViewDescriptor {
            dimension:Some(w::TextureViewDimension::D2Array),..Default::default()
        }));
        let mut entries=vec![w::BindGroupEntry { binding: 0, resource: camera.as_entire_binding() },
                w::BindGroupEntry { binding:1,resource:w::BindingResource::TextureView(&view) },
                w::BindGroupEntry { binding:2,resource:w::BindingResource::Sampler(&sampler) },
                w::BindGroupEntry { binding:3,resource:bones.as_entire_binding() },
                w::BindGroupEntry { binding:4,resource:w::BindingResource::TextureView(&overflow) }];
        entries.push(w::BindGroupEntry{binding:7,resource:w::BindingResource::TextureView(&avatar_view)});
        if let (Some(v),Some((_,eye,_)),Some(cube))=(&detail_view,extra,&cube_view) {
            entries.push(w::BindGroupEntry{binding:8,resource:w::BindingResource::TextureView(cube)});
            entries.push(w::BindGroupEntry{binding:5,resource:w::BindingResource::TextureView(v)});
            entries.push(w::BindGroupEntry{binding:6,resource:eye.as_entire_binding()});
        }
        device.create_bind_group(&w::BindGroupDescriptor {
            label:None,layout:&pipeline.get_bind_group_layout(0),entries:&entries,
        })
}

// Layers >=512 belong to the opt-in avatar pool. Keep a tiny valid binding
// even with no upgrades so that changing scope never changes the mesh layout.
struct High{
    bank:w::Texture,
    uploaded:Vec<std::sync::Weak<Pixels>>,
}
impl High{
    fn new(device:&w::Device,size:u32,count:u32)->Self{
        let bank=device.create_texture(&w::TextureDescriptor{
            label:Some("Avatar upgrades"),size:w::Extent3d{width:size,height:size,depth_or_array_layers:count},
            mip_level_count:size.ilog2()+1,sample_count:1,dimension:w::TextureDimension::D2,
            format:w::TextureFormat::Rgba8UnormSrgb,
            usage:w::TextureUsages::COPY_DST|w::TextureUsages::TEXTURE_BINDING,view_formats:&[],
        });
        Self{bank,uploaded:vec![std::sync::Weak::new();count as usize]}
    }
    fn update(&mut self,queue:&w::Queue,used:&crate::surface::Used){
        for (&slot,p) in &used.high{
            let last=&mut self.uploaded[slot as usize];
            if last.ptr_eq(&Arc::downgrade(p)){continue}
            for (level,data) in p.0.iter().enumerate(){
                let edge=used.size>>level;
                queue.write_texture(w::TexelCopyTextureInfo{
                    texture:&self.bank,mip_level:level as u32,origin:w::Origin3d{x:0,y:0,z:slot},
                    aspect:w::TextureAspect::All,
                },data,w::TexelCopyBufferLayout{offset:0,bytes_per_row:Some(edge*4),rows_per_image:Some(edge)},
                w::Extent3d{width:edge,height:edge,depth_or_array_layers:1});
            }
            *last=Arc::downgrade(p);
        }
    }
}

#[derive(Clone)]
struct DrawSpan{
    scenery:bool,own:bool,indices:std::ops::Range<u32>,base:i32,instances:std::ops::Range<u32>,
}

fn split_draw(span:DrawSpan,instances:&[crate::world::Instance],solid:&mut Vec<DrawSpan>,glass:&mut Vec<DrawSpan>){
    let mut start=span.instances.start;
    for i in span.instances.clone(){
        if instances[i as usize][3][3]<0.{
            if start<i{solid.push(DrawSpan{instances:start..i,..span.clone()});}
            // A rigged applier can share the root and sort key of every
            // other layer. Establish depth for its opaque texels first.
            let layer=DrawSpan{instances:i..i+1,..span.clone()};
            if !span.scenery && instances[i as usize][3][3]<=-0.999{
                solid.push(layer.clone());
            }
            glass.push(layer);
            start=i+1;
        }
    }
    if start<span.instances.end{solid.push(DrawSpan{instances:start..span.instances.end,..span});}
}

// One face per update, looking outward from the avatar, never sampling the
// render target itself. Match WebGPU's +X,-X,+Y,-Y,+Z,-Z cube convention.
struct Probe{
    group:w::BindGroup,camera:w::Buffer,depth:w::TextureView,face:u32,last:Option<Instant>,
}
impl Probe{
    fn new(device:&w::Device,pipeline:&w::RenderPipeline,textures:&[w::Texture;2],bones:&w::Buffer,high:&w::Texture)->Self{
        let camera=device.create_buffer(&w::BufferDescriptor{
            label:Some("Probe camera"),size:64,mapped_at_creation:false,
            usage:w::BufferUsages::UNIFORM|w::BufferUsages::COPY_DST,
        });
        let group=make_group(device,pipeline,textures,&camera,bones,high,None);
        let depth=device.create_texture(&w::TextureDescriptor{
            label:Some("Probe depth"),size:w::Extent3d{width:128,height:128,depth_or_array_layers:1},
            mip_level_count:1,sample_count:1,dimension:w::TextureDimension::D2,
            format:w::TextureFormat::Depth32Float,usage:w::TextureUsages::RENDER_ATTACHMENT,view_formats:&[],
        }).create_view(&Default::default());
        Self{group,camera,depth,face:0,last:None}
    }

    fn capture(&mut self,encoder:&mut w::CommandEncoder,queue:&w::Queue,cube:&w::Texture,
        pipeline:&w::RenderPipeline,scenery:&Scenery,instances:&w::Buffer,draws:&[DrawSpan],scene:&Batch){
        if self.last.is_some_and(|t|t.elapsed().as_millis()<65){return}
        let Some((vb,ib))=&scenery.buffers else{return};
        let face=self.face%6;
        let (dir,up)=[(Vec3::X,Vec3::Y),(-Vec3::X,Vec3::Y),(Vec3::Y,-Vec3::Z),
            (-Vec3::Y,Vec3::Z),(Vec3::Z,Vec3::Y),(-Vec3::Z,Vec3::Y)][face as usize];
        // Ninety-degree reversed-Z projection. Cube U increases opposite
        // the camera's usual right vector. W is forward distance.
        let matrix=Mat4::from_cols(
            up.cross(dir).extend(0.),up.extend(0.),
            glam::Vec4::W*0.08,dir.extend(0.)
        ).transpose();
        queue.write_buffer(&self.camera,0,bytemuck::cast_slice(&matrix.to_cols_array()));
        let target=cube.create_view(&w::TextureViewDescriptor{
            dimension:Some(w::TextureViewDimension::D2),base_array_layer:face,array_layer_count:Some(1),..Default::default()
        });
        let mut pass=encoder.begin_render_pass(&w::RenderPassDescriptor{
            label:Some("Room capture"),timestamp_writes:None,occlusion_query_set:None,
            color_attachments:&[Some(w::RenderPassColorAttachment{view:&target,resolve_target:None,
                ops:w::Operations{load:w::LoadOp::Clear(w::Color{r:0.08,g:0.12,b:0.21,a:1.}),store:w::StoreOp::Store}})],
            depth_stencil_attachment:Some(w::RenderPassDepthStencilAttachment{view:&self.depth,stencil_ops:None,
                depth_ops:Some(w::Operations{load:w::LoadOp::Clear(0.),store:w::StoreOp::Discard})}),
        });
        pass.set_pipeline(pipeline);pass.set_bind_group(0,&self.group,&[]);
        pass.set_vertex_buffer(0,vb.slice(..));pass.set_vertex_buffer(1,instances.slice(..));
        pass.set_index_buffer(ib.slice(..),w::IndexFormat::Uint32);
        let right=dir.cross(up);
        for draw in draws.iter().filter(|d|d.scenery){
            let visible=draw.instances.clone().any(|i|{
                let item=&scene.instances[i as usize];
                let p=Vec3::from_slice(&item[0]);
                let radius=Vec3::from_slice(&item[2]).length()*0.5;
                let z=p.dot(dir);
                z+radius>0. && z-radius<48. && p.dot(up).abs().max(p.dot(right).abs())<=z+radius*1.415
            });
            if visible{pass.draw_indexed(draw.indices.clone(),draw.base,draw.instances.clone());}
        }
        self.face=self.face.wrapping_add(1);
        self.last=Some(Instant::now());
    }
}

struct Lit {
    cube:w::Texture,
    probe:Option<Probe>,
    pipeline:w::RenderPipeline,group:w::BindGroup,maps:w::Texture,eye:w::Buffer,data:w::Buffer,
    uploaded:Vec<std::sync::Weak<Pixels>>,
}

impl Lit {
    fn buffer(device:&w::Device,size:u64)->w::Buffer {
        device.create_buffer(&w::BufferDescriptor{
            label:Some("Material instances"),size,mapped_at_creation:false,
            usage:w::BufferUsages::VERTEX|w::BufferUsages::COPY_DST,
        })
    }

    fn new(device:&w::Device,format:w::TextureFormat,textures:&[w::Texture;2],camera:&w::Buffer,bones:&w::Buffer,high:&w::Texture)->Self {
        use crate::surface::DETAILS;
        let pipeline=pipeline_for(device,format,true,false);
        let maps=device.create_texture(&w::TextureDescriptor {
            label:Some("Linear material maps"),
            size:w::Extent3d{width:SIDE,height:SIDE,depth_or_array_layers:DETAILS as u32},
            mip_level_count:LEVELS,sample_count:1,dimension:w::TextureDimension::D2,
            format:w::TextureFormat::Rgba8Unorm,
            usage:w::TextureUsages::COPY_DST|w::TextureUsages::TEXTURE_BINDING,view_formats:&[],
        });
        let eye=device.create_buffer(&w::BufferDescriptor{
            label:Some("Lighting"),size:320,mapped_at_creation:false,
            usage:w::BufferUsages::UNIFORM|w::BufferUsages::COPY_DST,
        });
        let cube=device.create_texture(&w::TextureDescriptor{
            label:Some("Room reflection"),size:w::Extent3d{width:128,height:128,depth_or_array_layers:6},
            mip_level_count:1,sample_count:1,dimension:w::TextureDimension::D2,format,
            usage:w::TextureUsages::RENDER_ATTACHMENT|w::TextureUsages::TEXTURE_BINDING,view_formats:&[],
        });
        let group=make_group(device,&pipeline,textures,camera,bones,high,Some((&maps,&eye,&cube)));
        Self{pipeline,group,maps,eye,cube,probe:None,data:Self::buffer(device,160),uploaded:vec![std::sync::Weak::new();DETAILS]}
    }

    fn update(&mut self,device:&w::Device,queue:&w::Queue,scene:&crate::world::Batch){
        let bytes=bytemuck::cast_slice(&scene.lighting);
        if self.data.size()<bytes.len() as u64 {self.data=Self::buffer(device,bytes.len().next_power_of_two() as u64);}
        queue.write_buffer(&self.data,0,bytes);
        for (slot,p) in scene.used.detail.iter().enumerate(){
            let last=&mut self.uploaded[slot];
            if last.ptr_eq(&Arc::downgrade(p)){continue}
            for (level,data) in p.0.iter().enumerate(){
                let edge=SIDE>>level;
                queue.write_texture(w::TexelCopyTextureInfo{
                    texture:&self.maps,mip_level:level as u32,origin:w::Origin3d{x:0,y:0,z:slot as u32},
                    aspect:w::TextureAspect::All,
                },data,w::TexelCopyBufferLayout{offset:0,bytes_per_row:Some(edge*4),rows_per_image:Some(edge)},
                w::Extent3d{width:edge,height:edge,depth_or_array_layers:1});
            }
            *last=Arc::downgrade(p);
        }
    }
}

fn colour_pass(device:&w::Device,format:w::TextureFormat,high:&w::Texture) -> (w::RenderPipeline,w::Buffer,[w::Texture;2],w::BindGroup,w::Buffer) {
        let pipeline=pipeline_for(device,format,false,false);
        let camera = device.create_buffer(&w::BufferDescriptor {
            label: Some("Camera"), size: 64, mapped_at_creation: false,
            usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
        });
        let make_bank = |skip:u32| device.create_texture(&w::TextureDescriptor {
            label: Some("Colour layers"),
            size: w::Extent3d {width:SIDE>>skip,height:SIDE>>skip,depth_or_array_layers:BANK as u32},
            mip_level_count:LEVELS-skip, sample_count:1, dimension:w::TextureDimension::D2,
            format:w::TextureFormat::Rgba8UnormSrgb,
            usage:w::TextureUsages::COPY_DST | w::TextureUsages::TEXTURE_BINDING, view_formats:&[],
        });
        let textures=[make_bank(0),make_bank(1)];
        let bones=device.create_buffer(&w::BufferDescriptor {
            label:Some("Avatar joint palettes"),size:(crate::motion::MAX_MATRICES*64) as u64,
            usage:w::BufferUsages::STORAGE|w::BufferUsages::COPY_DST,mapped_at_creation:false,
        });
        let group=make_group(device,&pipeline,&textures,&camera,&bones,high,None);
        (pipeline,camera,textures,group,bones)
}

#[test]
fn layered_applier_depth(){
    let mut instances=[crate::world::Instance::default();4];
    instances[1][3][3]=-1.;
    instances[2][3][3]=-0.5;
    instances[3][3][3]=0.25;
    let span=DrawSpan{scenery:false,own:true,indices:0..3,base:0,instances:1..4};
    let (mut solid,mut glass)=(Vec::new(),Vec::new());
    split_draw(span,&instances,&mut solid,&mut glass);
    assert_eq!(solid.iter().map(|d|d.instances.clone()).collect::<Vec<_>>(),vec![1..2,3..4]);
    assert_eq!(glass.iter().map(|d|d.instances.clone()).collect::<Vec<_>>(),vec![1..2,2..3]);
}

// Exercise the same vertex format, texture array, bind group and shader as
// Android. CI uses Mesa's Vulkan driver and reads a pixel back from the pass.
#[cfg(target_os="linux")]
#[test]
fn textured_triangle_readback() {
    readback(false);
    readback(true);
}

#[cfg(all(test,target_os="linux"))]
fn readback(lighting:bool) {
    let instance=w::Instance::new(&w::InstanceDescriptor {backends:w::Backends::VULKAN,..Default::default()});
    let adapter=pollster::block_on(instance.request_adapter(&w::RequestAdapterOptions::default()))
        .expect("Vulkan adapter (install mesa-vulkan-drivers for headless tests)");
    let (device,queue)=pollster::block_on(adapter.request_device(&w::DeviceDescriptor {
        required_limits:w::Limits {max_storage_buffers_per_shader_stage:1,..w::Limits::downlevel_defaults().using_resolution(adapter.limits())},..Default::default()
    },None)).unwrap();
    let format=w::TextureFormat::Rgba8UnormSrgb;
    let high=High::new(&device,1,2);
    let (pipeline,camera,textures,group,bones)=colour_pass(&device,format,&high.bank);
    // Four different nonzero indices, packed bytes and a nonzero palette base.
    for (j,x) in [(1,0.),(3,1.),(9,2.),(17,3.)] {
        queue.write_buffer(&bones,(j+1)*64,bytemuck::cast_slice(&glam::Mat4::from_translation(glam::Vec3::X*x).to_cols_array()));
    }
    queue.write_buffer(&camera,0,bytemuck::cast_slice(&glam::Mat4::IDENTITY.to_cols_array()));
    let expected=[22u8,177,95,255];
    queue.write_texture(w::TexelCopyTextureInfo {
        texture:&textures[1],mip_level:0,origin:w::Origin3d{x:0,y:0,z:3},aspect:w::TextureAspect::All,
    }, &expected.repeat((SIDE*SIDE/4) as usize),
    w::TexelCopyBufferLayout {offset:0,bytes_per_row:Some(SIDE*2),rows_per_image:Some(SIDE/2)},
    w::Extent3d{width:SIDE/2,height:SIDE/2,depth_or_array_layers:1});
    let vertices=[[-1.,-1.,0.6],[3.,-1.,0.6],[-1.,3.,0.6]].map(|position| Vertex {
        position,colour:[1.;3],uv:[0.5,0.5],joints:[0;4],weights:[0;4],
    });
    let mut pool=Scenery::default();
    let mut snapshot=Batch::default();
    for face in 0..2 {
        let key=(Uuid::nil(),1,face);
        snapshot.scenery.insert(key,Arc::new(Block{points:vertices.to_vec(),indices:vec![0,1,2]}));
        snapshot.static_draws.push((key,1..2));
    }
    pool.sync(&device,&queue,&snapshot);
    let mut order=std::mem::take(&mut snapshot.static_draws);
    pool.sync(&device,&queue,&snapshot);
    order.reverse();
    snapshot.static_draws=order;
    pool.sync(&device,&queue,&snapshot);
    assert_eq!((pool.vertices,pool.indices),(6,6));
    assert_eq!(pool.slots[&snapshot.static_draws[0].0].base,3);
    pool.sync(&device,&queue,&Batch::default());
    assert!(pool.buffers.is_none());
    let mut skinned=vertices.clone();
    for v in &mut skinned {v.joints=[1,3,9,17];v.weights=[64;4];}
    let vertices=[vertices,skinned].concat();
    let buffer=device.create_buffer_init(&w::util::BufferInitDescriptor {
        label:None,contents:bytemuck::cast_slice(&vertices),usage:w::BufferUsages::VERTEX,
    });
    let instances=instance_buffer(&device,3);
    let live:crate::world::Instance=[[0.,0.,0.,2.],[0.,0.,0.,1.],[1.,1.,1.,259.],[1.,1.,1.,0.25],
        [1.,0.,0.,1.],[0.,1.,0.,18.]];
    let mut left=crate::world::Instance::default();
    let lit=lighting.then(||{
        let lit=Lit::new(&device,format,&textures,&camera,&bones,&high.bank);
        queue.write_buffer(&lit.eye,32,bytemuck::cast_slice(&[1f32,1.,0.,0.]));
        left=[[0.,0.,0.,1.],[0.,0.,0.,1.],[1.,1.,1.,0.],[0.,0.,0.,0.25],[0.;4],[0.;4]];
        let mut data=[crate::surface::Lighting::default();3];
        // Also validate the separate transparent material vertex stream.
        let mut lit=lit;
        lit.data=Lit::buffer(&device,240);
        // First layer of the linear bank drives green emission on the left.
        data[0][3][3]=4096.;
        data[0][4]=[0.,1.,65280.,0.];
        queue.write_buffer(&lit.data,0,bytemuck::cast_slice(&data));
        queue.write_texture(w::TexelCopyTextureInfo{
            texture:&lit.maps,mip_level:0,origin:w::Origin3d::ZERO,aspect:w::TextureAspect::All,
        },&vec![255;(SIDE*SIDE*4) as usize],
        w::TexelCopyBufferLayout{offset:0,bytes_per_row:Some(SIDE*4),rows_per_image:Some(SIDE)},
        w::Extent3d{width:SIDE,height:SIDE,depth_or_array_layers:1});
        lit
    });
    let blend=pipeline_for(&device,format,lighting,true);
    let blend_group=make_group(&device,&blend,&textures,&camera,&bones,&high.bank,lit.as_ref().map(|l|(&l.maps,&l.eye,&l.cube)));
    queue.write_texture(high.bank.as_image_copy(),&[255,0,0,255],
        w::TexelCopyBufferLayout{offset:0,bytes_per_row:Some(4),rows_per_image:Some(1)},
        w::Extent3d{width:1,height:1,depth_or_array_layers:1});
    let glass:crate::world::Instance=[[0.,0.,0.1,6.],[0.,0.,0.,1.],[1.,1.,1.,512.],[1.,1.,1.,-0.5],[1.,0.,0.,0.],[0.,1.,0.,0.]];
    queue.write_buffer(&instances,0,bytemuck::cast_slice(&[left,live,glass]));
    let size=w::Extent3d{width:4,height:4,depth_or_array_layers:1};
    let image=|format,usage| device.create_texture(&w::TextureDescriptor {
        label:None,size,mip_level_count:1,sample_count:1,dimension:w::TextureDimension::D2,
        format,usage,view_formats:&[],
    });
    let target=image(format,w::TextureUsages::RENDER_ATTACHMENT|w::TextureUsages::COPY_SRC);
    let mut spheres=crate::sphere::Spheres::new(&device,format);
    let colour=spheres.prepare(&device,(4,4),format);
    let depth=image(w::TextureFormat::Depth32Float,w::TextureUsages::RENDER_ATTACHMENT|w::TextureUsages::TEXTURE_BINDING).create_view(&Default::default());
    let output=device.create_buffer(&w::BufferDescriptor {
        label:None,size:1024,usage:w::BufferUsages::COPY_DST|w::BufferUsages::MAP_READ,mapped_at_creation:false,
    });
    let mut encoder=device.create_command_encoder(&Default::default());
    if let Some(lit)=&lit{
        let mut probe=Probe::new(&device,&pipeline,&textures,&bones,&high.bank);
        pool.sync(&device,&queue,&snapshot);
        probe.capture(&mut encoder,&queue,&lit.cube,&pipeline,&pool,&instances,&[],&snapshot);
        assert_eq!(probe.face,1);
    }
    {
        let mut pass=encoder.begin_render_pass(&w::RenderPassDescriptor {
            label:None,timestamp_writes:None,occlusion_query_set:None,
            color_attachments:&[Some(w::RenderPassColorAttachment {
                view:&colour,resolve_target:None,ops:w::Operations{load:w::LoadOp::Clear(w::Color::BLACK),store:w::StoreOp::Store},
            })],
            depth_stencil_attachment:Some(w::RenderPassDepthStencilAttachment{
                view:&depth,stencil_ops:None,depth_ops:Some(w::Operations{load:w::LoadOp::Clear(0.),store:w::StoreOp::Store}),
            }),
        });
        if let Some(lit)=&lit {
            pass.set_pipeline(&lit.pipeline);
            pass.set_bind_group(0,&lit.group,&[]);
            pass.set_vertex_buffer(2,lit.data.slice(..));
        }else{
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0,&group,&[]);
        }
        pass.set_vertex_buffer(0,buffer.slice(..));
        pass.set_vertex_buffer(1,instances.slice(..));
        pass.set_scissor_rect(0,0,2,4);
        pass.draw(0..3,0..1);
        pass.set_scissor_rect(2,0,2,4);
        pass.draw(3..6,1..2);
        pass.set_pipeline(&blend);pass.set_bind_group(0,&blend_group,&[]);
        pass.set_scissor_rect(1,0,1,1);
        pass.draw(0..3,2..3);
    }
    // Only the bottom-left sample is within this red vision sphere.
    let effect=crate::sphere::SphereEffect{origin:Vec3::new(-0.75,-0.75,0.5),mode:0,extend:2,
        params:[1.,0.,0.,0.],range:[1.,0.51,1.,0.51]};
    assert_eq!(spheres.encode(&device,&queue,&mut encoder,&depth,Mat4::IDENTITY,(4,4),&[effect],
        &target.create_view(&Default::default())),1);
    encoder.copy_texture_to_buffer(target.as_image_copy(),w::TexelCopyBufferInfo {
        buffer:&output,layout:w::TexelCopyBufferLayout {offset:0,bytes_per_row:Some(256),rows_per_image:Some(4)},
    },size);
    queue.submit([encoder.finish()]);
    let (tx,rx)=std::sync::mpsc::channel();
    output.slice(..).map_async(w::MapMode::Read,move |r| {let _=tx.send(r);});
    let _=device.poll(w::Maintain::Wait);
    rx.recv().unwrap().unwrap();
    let pixels=output.slice(..).get_mapped_range();
    // The translated triangle starts at clip x=0.5, between columns two and three.
    // Alpha blend in linear space: 50% green is ~188 sRGB.
    assert!(pixels[5].abs_diff(188)<=3 && pixels[4]>180,"blend {:?}",&pixels[4..8]);
    assert_eq!(&pixels[8..12],&[0,0,0,255]);
    assert_eq!(&pixels[..4],if lighting {&[0,255,0,255]}else{&[255;4]});
    assert_eq!(&pixels[768..772],&[255,0,0,255]);
    for (actual,want) in pixels[12..16].iter().zip(expected) { assert!(actual.abs_diff(want)<=2,"pixel {:?}",&pixels[12..16]); }
}

#[test]
fn movement_is_continuous_and_teleports_snap(){
    use std::time::Duration;
    let t=Instant::now();
    let mut track=Travel::new(Vec3::ZERO,Quat::IDENTITY,t);
    let arrival=t+Duration::from_millis(140);
    track.update(Vec3::X,Quat::from_rotation_z(1.),arrival);
    let mid=arrival+Duration::from_millis(70);
    let (p,r)=track.sample(mid);
    assert!((p.x-0.5).abs()<0.001);
    assert!(r.angle_between(Quat::from_rotation_z(0.5))<0.002);
    track.update(Vec3::X*2.,Quat::IDENTITY,mid);
    assert_eq!(track.sample(mid).0,p);
    track.update(Vec3::Y*12.,Quat::IDENTITY,mid);
    assert_eq!(track.sample(mid).0,Vec3::Y*12.);
}

#[test]
fn hand_attachment_inherits_rotation_without_squashing(){
    let mut item=crate::world::Instance::default();
    item[0]=[0.1,0.,0.,1.];
    item[1]=Quat::IDENTITY.to_array();
    item[2]=[0.3,0.1,0.05,7.];
    item[4][3]=-3.;
    let wrist=Mat4::from_scale_rotation_translation(Vec3::new(0.5,1.,2.),
        Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),Vec3::Z);
    let out=place(item,(Vec3::X*2.,Quat::IDENTITY),Some((wrist,Vec3::X*0.2,Quat::IDENTITY)));
    assert!((out[0][1]-0.2).abs()<0.0001);
    assert_eq!(out[0][0],2.);
    assert_eq!(out[2],item[2]);
    assert_eq!(out[4][3],0.);
}

#[test]
fn unchanged_geometry_produces_no_writes(){
    let mut bytes=vec![1u8;1024*1024];
    let old=bytes.clone();
    changed_blocks(&old,&bytes,|_,_|panic!("unchanged scenery uploaded"));
    bytes[300_000]=9;
    bytes[600_000]=10;
    let mut writes=Vec::new();
    changed_blocks(&old,&bytes,|start,b|writes.push((start,b.len())));
    assert_eq!(writes,[(262144,524288)]);
}

#[test]
fn packet_gap_coasts_then_stops(){
    use std::time::Duration;
    let t=Instant::now();
    let mut track=Travel::new(Vec3::ZERO,Quat::IDENTITY,t);
    track.packet(Vec3::ZERO,Quat::IDENTITY,Vec3::X*2.,t);
    let at=|ms|t+Duration::from_millis(ms);
    assert!((track.sample(at(150)).0.x-0.3).abs()<0.001);
    for ms in 180..350 {
        assert!(track.sample(at(ms+1)).0.x+1e-6>=track.sample(at(ms)).0.x);
    }
    assert!(track.sample(at(350)).0.x<=0.461);
    track.packet(Vec3::X*0.3,Quat::IDENTITY,Vec3::X*2.,at(150));
    assert!((track.sample(at(200)).0.x-0.4).abs()<0.001);
    assert_eq!(track.sample(at(900)).0,Vec3::X*0.3);
    track.packet(Vec3::X*0.4,Quat::IDENTITY,Vec3::ZERO,at(900));
    assert_eq!(track.sample(at(1200)).0,Vec3::X*0.4);
}
