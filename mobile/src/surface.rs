//! One colour map per face. Texture and material replies share the mesh
//! fetcher, with the high bit reserved for this module. Decoding runs off-thread.
use aurora_assets::{AlphaMode, DecodedImage, PbrMaterial, TextureTransform, material::PbrOverride};
use aurora_net::{FetchRequest, FetchResult, Lane, NetClient, fetch::ByteRange};
use aurora_prim::{TextureEntry,TextureFace,te::{BLANK_TEXTURE,DEFAULT_TEXTURE}};
use glam::Vec3;
use std::{collections::{HashMap,HashSet},sync::{Arc,mpsc},time::{Instant,Duration}};
use uuid::Uuid;

pub const SIDE:u32 = 256;
pub const LEVELS:u32 = 9;
pub const BANK:usize = 256;
pub const LAYERS:usize = BANK*2;
const PREVIEW:u64 = 64*1024;
const MAX_IMAGE:u64 = 4*1024*1024;
const MAX_JOBS:usize = 16;

// Shared baked-texture placeholders from scene/avatar.rs.
pub const IMG_DEFAULT_AVATAR: Uuid = Uuid::from_u128(0xc228d1cf_4b5d_4ba8_84f4_899a0796aa97);
pub const IMG_INVISIBLE: Uuid = Uuid::from_u128(0x3a367d1c_bef1_6d43_7595_e88c1e3aadb3);
pub const BAKES: [(usize, &str, Uuid); 11] = [
    (8, "head", Uuid::from_u128(0x5a9f4a74_30f2_821c_b88d_70499d3e7183)),
    (9, "upper", Uuid::from_u128(0xae2de45c_d252_50b8_5c6e_19f39ce79317)),
    (10, "lower", Uuid::from_u128(0x24daea5f_0539_cfcf_047f_fbc40b2786ba)),
    (11, "eyes", Uuid::from_u128(0x52cc6bb6_2ee5_e632_d3ad_50197b1dcb8a)),
    (19, "skirt", Uuid::from_u128(0x43529ce8_7faa_ad92_165a_bc4078371687)),
    (20, "hair", Uuid::from_u128(0x09aac1fb_6bce_0bee_7d44_caac6dbb6c63)),
    (40, "leftarm", Uuid::from_u128(0xff62763f_d60a_9855_890b_0c96f8f8cd98)),
    (41, "leftleg", Uuid::from_u128(0x8e915e25_31d1_cc95_ae08_d58a47488251)),
    (42, "aux1", Uuid::from_u128(0x9742065b_19b5_297c_858a_29711d539043)),
    (43, "aux2", Uuid::from_u128(0x03642e83_2bd1_4eb9_34b4_4c47ed586d2d)),
    (44, "aux3", Uuid::from_u128(0xedd51b77_fc10_ce7a_4b3d_011dfc349e4f)),
];

pub struct Pixels(pub Vec<Vec<u8>>);

fn expand(src:&[u8]) -> [u8;4] {
    match src {
        [x] => [*x,*x,*x,255],
        [x,a] => [*x,*x,*x,*a],
        [r,g,b] => [*r,*g,*b,255],
        [r,g,b,a,..] => [*r,*g,*b,*a],
        _ => [255;4],
    }
}

fn pyramid(image:DecodedImage,target:u32) -> Option<Pixels> {
    let (w,h,n)=(image.width as usize,image.height as usize,image.components as usize);
    if w==0 || h==0 || n==0 || w>4096 || h>4096 || image.data.len()<w*h*n { return None; }
    let mut side=target as usize;
    let mut base=Vec::with_capacity(side*side*4);
    for y in 0..side {
        let row=((2*y+1)*h/(2*side))*w;
        for x in 0..side {
            let i=(row+(2*x+1)*w/(2*side))*n;
            base.extend_from_slice(&expand(&image.data[i..i+n]));
        }
    }
    let mut levels=vec![base];
    while side>1 {
        let prev=levels.last()?;
        let mut next=Vec::with_capacity(side*side);
        for y in (0..side).step_by(2) {
            for x in (0..side).step_by(2) {
                let a=(y*side+x)*4;
                let b=a+side*4;
                for k in 0..4 {
                    next.push(((u16::from(prev[a+k])+u16::from(prev[a+4+k])+
                        u16::from(prev[b+k])+u16::from(prev[b+4+k])+2)/4) as u8);
                }
            }
        }
        levels.push(next);
        side/=2;
    }
    Some(Pixels(levels))
}

fn decode(data:&[u8],preview:bool)->Option<Pixels>{decode_to(data,if preview{128}else{SIDE},SIDE)}
fn decode_to(data:&[u8],target:u32,size:u32)->Option<Pixels>{
    let info=aurora_assets::j2k_info(data)?;
    let edge=info.width.max(info.height);
    if edge==0 || edge>4096 { return None; }
    if size>SIDE && edge<=SIDE{return None}
    let discard=((edge as f32/target as f32).log2().floor().max(0.) as u8).min(5).min(info.levels);
    let image=aurora_assets::decode_j2k(data,discard).ok()?;
    pyramid(image,size)
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key { Material(Uuid), Texture(Uuid), Detail(Uuid), High(Uuid,u32) }
impl Key {
    fn disk(self)->String {match self{
        Key::Texture(id)|Key::Detail(id)|Key::High(id,_)=>format!("texture-{id}"),
        Key::Material(id)=>format!("material-{id}"),
    }}
}
struct Job { key:Key, prefix:Vec<u8>, bake:bool }
enum ResultData { Image(Option<Pixels>,Vec<u8>), Material(Option<PbrMaterial>) }

pub const DETAILS:usize=32;
pub type Lighting=[[f32;4];5];

#[derive(Default)]
pub struct Used {
    pub high:HashMap<u32,Arc<Pixels>>,
    pub size:u32,
    pub count:u32,
    candidates:HashMap<Uuid,(u8,usize)>,
    pub detail:Vec<Arc<Pixels>>,
    requested:HashMap<Uuid,u32>,
    missing:Vec<Uuid>,
    pub layers:HashMap<u32,Arc<Pixels>>,
    pub wanted:HashSet<Uuid>,
    pub pbr:usize,
}

pub struct Images {
    pub replacement:Option<Uuid>,
    pub settings:crate::settings::Settings,
    pub base:Option<String>,
    pub service:String,
    bakes:HashMap<Uuid,(Uuid,&'static str)>,
    fallback:HashSet<Uuid>,
    serial:u64,
    clock:u64,
    materials:HashMap<Uuid,PbrMaterial>,
    pub friends:HashSet<Uuid>,
    pub quality:HashMap<Uuid,bool>,
    upgraded:HashMap<Uuid,(u32,Arc<Pixels>)>,
    high_size:u32,
    translucent:HashSet<Uuid>,
    details:HashMap<Uuid,Arc<Pixels>>,
    slots:HashMap<Uuid,(u32,Arc<Pixels>,u64)>,
    reads:crate::disk::Reads,
    jobs:HashMap<u64,Job>,
    retry:HashMap<Key,Instant>,
    tx:mpsc::Sender<(u64,ResultData)>,
    rx:mpsc::Receiver<(u64,ResultData)>,
}

impl Default for Images {
    fn default()->Self {
        let (tx,rx)=mpsc::channel();
        Self {replacement:None,settings:Default::default(),base:None,service:String::new(),bakes:HashMap::new(),fallback:HashSet::new(),serial:1<<63,clock:0,materials:HashMap::new(),friends:HashSet::new(),quality:HashMap::new(),upgraded:HashMap::new(),high_size:0,translucent:HashSet::new(),details:HashMap::new(),slots:HashMap::new(),
              reads:Default::default(),jobs:HashMap::new(),retry:HashMap::new(),tx,rx}
    }
}

impl Images {
    pub fn clear(&mut self,net:&NetClient) {
        for key in self.jobs.keys() { net.fetcher.cancel(*key); }
        let serial=self.serial;
        let service=std::mem::take(&mut self.service);
        *self=Self::default();
        self.service=service;
        self.serial=serial;
    }

    pub fn register(&mut self,avatar:Uuid,te:&TextureEntry) {
        if self.service.is_empty() || avatar.is_nil() { return; }
        for (slot,name,_) in BAKES {
            let Some(face)=te.faces.get(slot) else { continue };
            let id=face.texture;
            if id.is_nil() || [BLANK_TEXTURE,DEFAULT_TEXTURE,IMG_DEFAULT_AVATAR,IMG_INVISIBLE].contains(&id) { continue; }
            if self.bakes.len()<8192 && !self.bakes.contains_key(&id) {
                self.bakes.insert(id,(avatar,name));
                self.retry.remove(&Key::Texture(id));
            }
        }
    }

    fn bake_url(&self,key:Key)->Option<String> {
        let (Key::Texture(id)|Key::High(id,_))=key else { return None };
        if self.fallback.contains(&id) { return None; }
        let (avatar,name)=self.bakes.get(&id)?;
        Some(format!("{}/texture/{avatar}/{name}/{id}",self.service.trim_end_matches('/')))
    }

    fn failed(&mut self,key:Key,bake:bool) {
        if let Key::Texture(id)|Key::High(id,_)=key {
            if bake { self.fallback.insert(id); return; }
        }
        self.retry.insert(key,Instant::now());
    }

    fn request(&mut self,net:&NetClient,key:Key,prefix:Vec<u8>) {
        self.load(net,key,prefix,true);
    }
    fn load(&mut self,net:&NetClient,key:Key,prefix:Vec<u8>,lookup:bool) {
        let Some(base)=&self.base else { return };
        if self.jobs.len()>=MAX_JOBS.min(self.settings.fetch as usize) || self.jobs.values().any(|j| j.key==key)
            || self.retry.get(&key).is_some_and(|t| t.elapsed()<Duration::from_secs(60)) { return; }
        let start=prefix.len() as u64;
        let join=if base.contains('?') {"&"} else if base.ends_with('/') {"?"} else {"/?"};
        let (kind,id,accept,len,priority)=match key {
            Key::Material(id)=>("material_id",id,"*/*",512*1024,2.5),
            Key::High(id,_)=>("texture_id",id,"image/x-j2c",MAX_IMAGE,1.0),
            Key::Detail(id)=>("texture_id",id,"image/x-j2c",if start!=0 {MAX_IMAGE} else {PREVIEW},0.5),
            Key::Texture(id)=>("texture_id",id,"image/x-j2c",if start!=0 {MAX_IMAGE} else {PREVIEW},1.5),
        };
        let source=self.bake_url(key);
        let bake=source.is_some();
        let url=source.unwrap_or_else(||format!("{base}{join}{kind}={id}"));
        self.serial+=1;
        if lookup && self.settings.disk!=0 && start==0 && !matches!(key,Key::Texture(id)|Key::High(id,_) if self.bakes.contains_key(&id))
            && self.reads.start(key.disk(),self.serial) {
            self.jobs.insert(self.serial,Job{key,prefix,bake});
            return;
        }
        net.fetcher.request(FetchRequest {
            key:self.serial, url,
            range:Some(ByteRange {start,end:Some(len-1)}),lane:if bake {Lane::Urgent}else{Lane::Bulk},accept,priority,
        });
        self.jobs.insert(self.serial,Job{key,prefix,bake});
    }

    pub fn accept(&mut self,net:&NetClient,r:FetchResult) {
        let Some(job)=self.jobs.get_mut(&r.key) else { return };
        let (key,serial,partial)=(job.key,r.key,job.prefix.is_empty() && !r.complete && r.status==206);
        let prefix=std::mem::take(&mut job.prefix);
        let bytes=match r.data {
            Ok(data) if matches!(r.status,200|206) && r.offset==0 && data.len()<=MAX_IMAGE as usize => data,
            Ok(data) if r.status==206 && r.offset==prefix.len() as u64 && prefix.len()+data.len()<=MAX_IMAGE as usize => {
                let mut all=prefix;
                all.extend_from_slice(&data);
                all
            },
            _=>{ let bake=job.bake; self.jobs.remove(&serial); self.failed(key,bake); return; }
        };
        let persist=self.settings.disk!=0 && r.complete && !partial && !job.bake &&
            !matches!(key,Key::Texture(id)|Key::High(id,_) if self.bakes.contains_key(&id));
        self.decode_job(serial,key,bytes,partial,persist,net);
    }

    fn decode_job(&self,serial:u64,key:Key,bytes:Vec<u8>,partial:bool,persist:bool,net:&NetClient){
        let sender=self.tx.clone();
        net.runtime().spawn_blocking(move || {
            let mut bytes=bytes;
            let result=match key {
                Key::Material(_)=>ResultData::Material(aurora_assets::parse_material_asset(&bytes).ok()),
                Key::High(_,size)=>ResultData::Image(if partial{None}else{decode_to(&bytes,size,size)},Vec::new()),
                Key::Texture(_)|Key::Detail(_)=>ResultData::Image(decode(&bytes,partial),if partial {std::mem::take(&mut bytes)} else {Vec::new()}),
            };
            if persist && matches!(&result,ResultData::Material(Some(_))|ResultData::Image(Some(_),_)){
                crate::disk::put(key.disk(),bytes);
            }
            let _=sender.send((serial,result));
        });
    }

    pub fn drain(&mut self,net:&NetClient) -> bool {
        let mut changed=false;
        while let Some((serial,data))=self.reads.poll(){
            let Some(job)=self.jobs.get(&serial) else{continue};
            let key=job.key;
            if let Some(bytes)=data.filter(|b|b.len()<=MAX_IMAGE as usize){
                self.decode_job(serial,key,bytes,false,false,net);
            }else{
                self.jobs.remove(&serial);
                self.load(net,key,Vec::new(),false);
            }
        }
        while let Ok((serial,result))=self.rx.try_recv() {
            let Some(job)=self.jobs.remove(&serial) else { continue };
            changed=true;
            match (job.key,result) {
                (Key::Material(id),ResultData::Material(Some(m)))=>{
                    if self.materials.len()>=4096 { self.materials.clear(); }
                    self.materials.insert(id,m);
                }
                (Key::High(id,size),ResultData::Image(image,_))=>{
                    if size!=self.high_size{continue}
                    if let Some(p)=image{
                        if let Some(slot)=(0..self.capacity()).find(|n|!self.upgraded.values().any(|v|v.0==*n)){
                            self.upgraded.insert(id,(slot,Arc::new(p)));
                        }
                    }else{ self.failed(job.key,false); }
                }
                (Key::Texture(id)|Key::Detail(id),ResultData::Image(image,prefix))=>{
                    if let Some(mut p)=image {
                        if matches!(job.key,Key::Detail(_)){
                            if self.details.len()<DETAILS || self.details.contains_key(&id) {
                                p.0[0]=Vec::new();
                                self.details.insert(id,Arc::new(p));
                            }
                        }else{self.insert(id,p);}
                    }
                    else if prefix.is_empty() { self.failed(job.key,job.bake); }
                    if !prefix.is_empty() {
                        let same_source=self.bake_url(job.key).is_some()==job.bake;
                        self.request(net,job.key,if same_source {prefix} else {Vec::new()});
                    }
                }
                _=>{ self.retry.insert(job.key,Instant::now()); }
            }
        }
        changed
    }

    fn insert(&mut self,id:Uuid,mut p:Pixels) {
        self.clock+=1;
        let slot=if let Some((n,_,_))=self.slots.remove(&id) { n }
            else if self.slots.len()<LAYERS-1 { (self.slots.len()+1) as u32 }
            else {
                let Some((&old,&(n,_,_)))=self.slots.iter().min_by_key(|(_,v)|v.2) else { return };
                self.translucent.remove(&old);
                self.slots.remove(&old);
                n
            };
        self.translucent.remove(&id);
        if p.0.first().is_some_and(|data|data.chunks_exact(4).any(|px|(3..=252).contains(&px[3]))){
            self.translucent.insert(id);
        }
        // Bank two starts at mip one. Keep the indices aligned for portraits.
        if slot as usize>=BANK && p.0.len()>1 {p.0[0]=Vec::new();}
        self.slots.insert(id,(slot,Arc::new(p),self.clock));
    }

    // Reuse the decoded 64px mip without reserving a world texture layer.
    pub fn overlay(&mut self,net:&NetClient,id:Uuid)->Option<Vec<u8>>{
        if let Some((_,pixels,_))=self.slots.get(&id){
            let base=pixels.0.first()?;
            if !base.is_empty(){return Some(base.clone())}
            // Overlay consumers always require SIDE × SIDE RGBA.
            let mut full=Vec::with_capacity((SIDE*SIDE*4) as usize);
            for row in pixels.0.get(1)?.chunks_exact(SIDE as usize*2){
                for _ in 0..2{for px in row.chunks_exact(4){full.extend_from_slice(px);full.extend_from_slice(px);}}
            }
            return Some(full)
        }
        self.request(net,Key::Texture(id),Vec::new());
        None
    }

    pub fn portrait(&mut self,net:&NetClient,id:Uuid)->Option<Vec<u8>>{
        if let Some((_,pixels,_))=self.slots.get(&id){return pixels.0.get(2).cloned()}
        if self.jobs.len()<3 {self.request(net,Key::Texture(id),Vec::new());}
        None
    }

    fn capacity(&self)->u32{
        let edge=512u32<<self.settings.hd_size;
        (self.settings.hd_mb as u32*1024*1024/(edge*edge*4*4/3)).min(128)
    }

    pub fn begin_high(&mut self,used:&mut Used){
        let size=512u32<<self.settings.hd_size;
        if self.high_size!=size{self.upgraded.clear();self.high_size=size;}
        used.count=self.capacity();
        used.size=size;
        self.upgraded.retain(|_,(slot,_)|*slot<used.count);
    }

    fn priority(&self,avatar:Uuid,own:bool)->Option<u8>{
        if !own && let Some(&on)=self.quality.get(&avatar){return on.then_some(0)}
        match self.settings.hd_scope{
            1..=3 if own=>Some(1),
            2 if self.friends.contains(&avatar)=>Some(2),
            3=>Some(3),
            _=>None,
        }
    }

    pub fn avatar_map(&self,paint:&mut Paint,avatar:Uuid,own:bool,used:&mut Used){
        let Some(priority)=self.priority(avatar,own) else{return};
        let id=paint.id;
        if paint.layer==0 || self.retry.get(&Key::High(id,used.size)).is_some_and(|t|t.elapsed().as_secs()<300){return}
        let order=used.candidates.len();
        let rank=(priority*2+if self.bakes.contains_key(&id){0}else{1},order);
        used.candidates.entry(id).and_modify(|p|*p=(*p).min(rank)).or_insert(rank);
        if let Some((slot,p))=self.upgraded.get(&id){
            used.high.insert(*slot,p.clone());
            paint.layer=LAYERS as u32+slot;
        }
    }

    pub fn finish_high(&mut self,net:&NetClient,used:&Used){
        let mut list:Vec<_>=used.candidates.iter().collect();
        list.sort_unstable_by_key(|(_,rank)|**rank);
        list.truncate(used.count as usize);
        let wanted:HashSet<_>=list.iter().map(|(id,_)|**id).collect();
        self.upgraded.retain(|id,_|wanted.contains(id));
        for (&id,_) in list{
            if self.jobs.len()+1>=MAX_JOBS.min(self.settings.fetch as usize) ||
                self.jobs.values().filter(|j|matches!(j.key,Key::High(..))).count()>=2{break}
            if !self.upgraded.contains_key(&id){self.request(net,Key::High(id,used.size),Vec::new());}
        }
    }

    // Negative cutoff encodes straight-alpha opacity for the sorted colour pass.
    pub fn alpha(&self,paint:&mut Paint,tf:TextureFace){
        if self.settings.alpha==0{return}
        if let Some(m)=&paint.material{
            if matches!(m.alpha_mode,AlphaMode::Blend){
                let a=m.base_color_factor[3].clamp(0.,1.);
                paint.hidden=a<0.004 || paint.id==IMG_INVISIBLE;
                paint.cutoff=-a;
            }
        }else if tf.color[3]<0.999 || (self.settings.alpha==2 && self.translucent.contains(&paint.id)){
            let a=tf.color[3].clamp(0.,1.);
            paint.hidden=a<0.004 || paint.id==IMG_INVISIBLE;
            paint.cutoff=-a;
        }
    }

    fn detail(&self,id:Option<Uuid>,used:&mut Used)->u32 {
        let Some(id)=id.filter(|v|!v.is_nil() && ![BLANK_TEXTURE,DEFAULT_TEXTURE,IMG_INVISIBLE].contains(v)) else{return 0};
        if let Some(n)=used.requested.get(&id){return *n}
        if used.requested.len()>=DETAILS || self.retry.get(&Key::Detail(id)).is_some_and(|t|t.elapsed()<Duration::from_secs(60)){return 0}
        let layer=if let Some(p)=self.details.get(&id){
            used.detail.push(p.clone());
            used.detail.len() as u32
        }else{used.missing.push(id);0};
        used.requested.insert(id,layer);
        layer
    }

    // Only spend spare download slots after all visible base maps and bakes.
    pub fn finish_details(&mut self,net:&NetClient,used:&Used){
        self.details.retain(|id,_|used.requested.contains_key(id));
        for &id in &used.missing {
            if self.jobs.len()+1>=MAX_JOBS.min(self.settings.fetch as usize) ||
                self.jobs.values().filter(|j|matches!(j.key,Key::Detail(_))).count()>=2 {break}
            self.request(net,Key::Detail(id),Vec::new());
        }
    }

    pub fn lighting(&self,paint:&Paint,used:&mut Used)->Lighting{
        let mut data=[[0.;4];5];
        data[4][1]=0.82;
        let Some(m)=paint.material.as_ref() else{return data};
        let mut ids=[0;3];
        if self.settings.detail_maps!=0 && self.settings.pbr!=0 && self.settings.lighting!=0 {
            ids[0]=self.detail(m.normal_texture,used);
            ids[1]=self.detail(m.metallic_roughness_texture,used);
            if m.emissive_factor.iter().any(|&v|v>0.) {ids[2]=self.detail(m.emissive_texture,used);}
        }
        for (i,t) in m.transforms[1..].iter().enumerate(){
            data[i]=[t.offset[0],t.offset[1],t.scale[0],t.scale[1]];
            data[3][i]=t.rotation;
        }
        // Three 6-bit, one-based indices fit exactly in f32. Zero means absent.
        data[3][3]=(ids[0] | (ids[1]<<6) | (ids[2]<<12)) as f32;
        let [r,g,b]=if m.emissive_texture.is_some() && ids[2]==0 {[0.;3]}else{m.emissive_factor};
        let byte=|v:f32|(v.clamp(0.,1.)*255.).round();
        data[4]=[if m.metallic_roughness_texture.is_some() && ids[1]==0 {0.}else{m.metallic_factor},
            if m.metallic_roughness_texture.is_some() && ids[1]==0 {0.82}else{m.roughness_factor},
            byte(r)+256.*byte(g),b.clamp(0.,1.)];
        data
    }

    pub fn reserve_override(&mut self,net:&NetClient,used:&mut Used){
        if let Some(id)=self.replacement {self.layer(net,id,used);}
    }
    pub fn replace_object(&mut self,net:&NetClient,used:&mut Used,paint:&mut Paint){
        if let Some(id)=self.replacement {
            paint.material=None;
            paint.layer=self.layer(net,id,used);
            paint.colour=Vec3::splat(if paint.layer==0 && id!=BLANK_TEXTURE {0.5}else{1.});
            paint.cutoff=0.25;
        }
    }
    fn layer(&mut self,net:&NetClient,id:Uuid,used:&mut Used) -> u32 {
        if id.is_nil() || [BLANK_TEXTURE,DEFAULT_TEXTURE,IMG_DEFAULT_AVATAR,IMG_INVISIBLE].contains(&id) { return 0; }
        if used.wanted.len()>=(self.settings.maps as usize).min(LAYERS-1) && !used.wanted.contains(&id) { return 0; }
        // Backed-off failures should not consume scarce visible map slots.
        if self.retry.get(&Key::Texture(id)).is_some_and(|t|t.elapsed()<Duration::from_secs(60))
            && !self.slots.contains_key(&id){return 0}
        used.wanted.insert(id);
        self.clock+=1;
        if let Some((n,p,t))=self.slots.get_mut(&id) {
            *t=self.clock;
            used.layers.entry(*n).or_insert_with(||p.clone());
            *n
        } else { self.request(net,Key::Texture(id),Vec::new()); 0 }
    }

    // LLVOAvatar::updateMeshVisibility: the worn surface consumes this bake.
    pub fn body_mask(&self,te:Option<&TextureEntry>,materials:&[(u8,Uuid)],overrides:Option<&HashMap<u8,PbrOverride>>)->u8 {
        let mut mask=0;
        let mut mark=|id| {
            if let Some(i)=BAKES[..3].iter().position(|x|x.2==id){mask|=1<<i;}
        };
        if let Some(te)=te {for f in &te.faces {mark(f.texture);}}
        if self.settings.pbr!=0 {
            for (face,id) in materials {
                let mut m=self.materials.get(id).cloned().unwrap_or_default();
                if let Some(o)=overrides.and_then(|v|v.get(face)){m.apply_override(o);}
                if let Some(tex)=m.base_color_texture{mark(tex);}
            }
        }
        mask
    }

    pub fn surface(&mut self,net:&NetClient,used:&mut Used,tf:TextureFace,
        material:Option<Uuid>,override_:Option<&PbrOverride>,bakes:Option<&TextureEntry>) -> Paint {
        let mut paint=Paint::legacy(tf);
        if let Some(id)=material.filter(|id|self.settings.pbr!=0 && !id.is_nil()) {
            if let Some(base)=self.materials.get(&id) {
                let mut m=base.clone();
                if let Some(ov)=override_ { m.apply_override(ov); }
                paint=Paint::pbr(&m);
                used.pbr+=1;
            } else {
                self.request(net,Key::Material(id),Vec::new());
                // Keep the legacy alpha until a real base or explicit override arrives.
                if let Some(o)=override_ {paint.apply_pending(o);}
            }
        }
        else if self.settings.pbr!=0 && let Some(o)=override_ {
            paint.apply_pending(o);
        }
        let mut legacy=Paint::legacy(tf);
        self.alpha(&mut legacy,tf);
        self.alpha(&mut paint,tf);
        resolve_bake(&mut legacy,bakes);
        resolve_bake(&mut paint,bakes);
        if !paint.hidden {paint.layer=self.layer(net,paint.id,used);}
        // A valid untextured PBR factor is intentional. Substitute diffuse only
        // for a missing image, preserving the legacy UVs and alpha together.
        if paint.pbr && !paint.hidden && paint.layer==0 && !paint.id.is_nil()
            && paint.id!=BLANK_TEXTURE && !legacy.hidden && legacy.id!=paint.id {
            let failed=self.retry.contains_key(&Key::Texture(paint.id));
            if failed || self.slots.contains_key(&legacy.id){
                legacy.layer=self.layer(net,legacy.id,used);
                if legacy.layer!=0{return legacy}
            }
        }
        paint
    }
}

fn resolve_bake(paint:&mut Paint,bakes:Option<&TextureEntry>){
        if let Some((slot,_,_))=BAKES.iter().find(|v|v.2==paint.id) {
            paint.id=bakes.and_then(|te|te.faces.get(*slot)).map(|f|f.texture).unwrap_or_default();
            paint.hidden |= paint.id.is_nil() || paint.id==IMG_DEFAULT_AVATAR;
            if paint.cutoff>=0.{paint.cutoff=paint.cutoff.max(0.5);}
        }
        paint.hidden |= paint.id==IMG_INVISIBLE;
}

pub struct Paint {
    pub colour:Vec3,
    pub hidden:bool,
    pub fullbright:bool,
    pub layer:u32,
    pub cutoff:f32,
    id:Uuid,
    rotation:(f32,f32),
    transform:TextureTransform,
    pbr:bool,
    material:Option<PbrMaterial>,
}

impl Paint {
    pub fn is_pbr(&self)->bool{self.pbr}
    pub fn legacy(tf:TextureFace)->Self {
        let [r,g,b,a]=tf.color;
        Self {colour:Vec3::new(r,g,b),hidden:a<0.08 || tf.texture==IMG_INVISIBLE,fullbright:tf.bump_shiny_fullbright&32!=0,
            layer:0, cutoff:0.25,id:tf.texture,material:None,pbr:false,rotation:tf.rotation.sin_cos(),transform:TextureTransform {
                offset:[tf.offset_s,tf.offset_t],scale:[tf.scale_s,tf.scale_t],rotation:tf.rotation,
            }}
    }

    fn apply_pending(&mut self,o:&PbrOverride){
        if o.base_color_factor.is_none() && o.textures[0].is_nil(){return}
        let mut m=PbrMaterial::default();
        if self.id!=IMG_INVISIBLE && !self.id.is_nil(){m.base_color_texture=Some(self.id);}
        m.apply_override(o);
        *self=Self::pbr(&m);
    }

    fn pbr(m:&PbrMaterial)->Self {
        let [r,g,b,a]=m.base_color_factor;
        let cutoff=match m.alpha_mode { AlphaMode::Opaque=>0., AlphaMode::Mask=>m.alpha_cutoff, AlphaMode::Blend=>0.18 };
        Self {colour:Vec3::new(r,g,b),hidden:a<cutoff,fullbright:false,layer:0,cutoff:(cutoff/a.max(0.001)).min(1.),
            id:m.base_color_texture.unwrap_or_default(),material:Some(m.clone()),pbr:true,rotation:m.transforms[0].rotation.sin_cos(),transform:m.transforms[0]}
    }

    // Mirrors ll_uv and pbr_uv in the desktop object shader.
    pub fn uv(&self,[u,v]:[f32;2])->[f32;4] {
        let [sx,sy]=self.transform.scale;
        let [dx,dy]=self.transform.offset;
        let (s,c)=self.rotation;
        let (u,v)=if self.pbr {
            let (x,y)=(u*sx,(1.-v)*sy);
            (x*c+y*s+dx,-x*s+y*c+dy)
        } else {
            let (x,y)=(u-0.5,v-0.5);
            ((x*c+y*s)*sx+dx+0.5,0.5-(-x*s+y*c)*sy-dy)
        };
        [u,v,self.layer as f32,self.cutoff]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jpeg2000_colour_alpha_and_mip_chain() {
        let pixels=[31,104,211,172].repeat(64*64);
        let bytes=aurora_assets::j2k::encode_texture_j2k(64,64,4,&pixels,true).unwrap();
        let result=decode(&bytes,false).unwrap();
        assert_eq!(result.0.len(),LEVELS as usize);
        for (level,bytes) in result.0.iter().enumerate() {
            assert_eq!(bytes.len(),4*(SIDE as usize >> level).pow(2));
            assert_eq!(bytes[..4],pixels[..4]);
        }
    }

    #[test]
    fn legacy_and_gltf_use_different_rotation_origins() {
        let mut tf=TextureFace::default();
        tf.scale_s=2.;
        let legacy=Paint::legacy(tf);
        let mut m=PbrMaterial::default();
        m.transforms[0].scale=[2.,1.];
        assert_eq!(legacy.uv([0.25,0.25])[..2],[0.,0.75]);
        assert_eq!(Paint::pbr(&m).uv([0.25,0.25])[..2],[0.5,0.75]);
    }

    #[test]
    fn pbr_base_replaces_invisible_legacy_and_reuses_image() {
        let net=NetClient::new_mobile().unwrap();
        let mut store=Images::default();
        let mid=Uuid::from_u128(100);
        let tex=Uuid::from_u128(101);
        let m=PbrMaterial {
            base_color_texture:Some(tex), base_color_factor:[0.25,0.5,1.,1.],
            metallic_roughness_texture:Some(Uuid::from_u128(102)),
            ..Default::default()
        };
        let bytes=m.encode_asset().unwrap();
        store.materials.insert(mid,aurora_assets::parse_material_asset(&bytes).unwrap());
        store.insert(tex,Pixels(vec![]));
        let mut used=Used::default();
        for _ in 0..2 {
            let p=store.surface(&net,&mut used,TextureFace { texture:IMG_INVISIBLE,..Default::default() },Some(mid),None,None);
            assert_eq!(p.layer,1);
            assert!(!p.hidden);
            assert!((p.colour.x-0.25).abs()<0.001);
        }
        assert_eq!(used.layers.len(),1);
        assert_eq!(used.wanted.len(),1);
    }

    #[test]
    fn replacement_reserves_one_layer_and_releases_cleanly(){
        let net=NetClient::new_mobile().unwrap();
        let mut images=Images::default();
        let id=Uuid::from_u128(456);
        images.insert(id,Pixels(vec![]));
        images.replacement=Some(id);
        let mut used=Used::default();
        images.reserve_override(&net,&mut used);
        for mut paint in [Paint::legacy(Default::default()),Paint::pbr(&PbrMaterial::default())]{
            images.replace_object(&net,&mut used,&mut paint);
            assert_eq!(paint.layer,1);
            assert_eq!(paint.colour,Vec3::ONE);
        }
        assert_eq!(used.layers.len(),1);
        images.replacement=None;
        let mut paint=Paint::legacy(Default::default());
        images.replace_object(&net,&mut used,&mut paint);
        assert_eq!(paint.layer,0);
    }

    #[test]
    fn worn_bakes_mask_only_matching_body_sections_and_respect_alpha(){
        let net=NetClient::new_mobile().unwrap();
        let mut images=Images::default();
        let te=TextureEntry{faces:vec![TextureFace{texture:BAKES[1].2,..Default::default()}]};
        assert_eq!(images.body_mask(Some(&te),&[],None),2);
        let mut bakes=TextureEntry{faces:vec![TextureFace::default();11]};
        bakes.faces[9].texture=IMG_INVISIBLE;
        let mut used=Used::default();
        let p=images.surface(&net,&mut used,te.faces[0],None,None,Some(&bakes));
        assert!(p.hidden);
        let ov=PbrOverride{base_color_factor:Some([0.01,0.01,0.01,1.]),..Default::default()};
        let p=images.surface(&net,&mut used,TextureFace::default(),Some(Uuid::from_u128(19)),Some(&ov),None);
        assert_eq!(p.colour,Vec3::splat(0.01));
        let tf=TextureFace{texture:IMG_INVISIBLE,..Default::default()};
        assert!(images.surface(&net,&mut used,tf,Some(Uuid::from_u128(20)),None,None).hidden);
    }

    #[test]
    fn missing_base_uses_diffuse_then_recovers_without_overwriting_solid_pbr(){
        let net=NetClient::new_mobile().unwrap();
        let mut images=Images::default();
        let mid=Uuid::from_u128(100);
        let base=Uuid::from_u128(101);
        let diffuse=Uuid::from_u128(102);
        let tf=TextureFace{texture:diffuse,color:[0.5,0.3,0.2,1.],..Default::default()};
        images.insert(diffuse,Pixels(vec![]));
        images.materials.insert(mid,PbrMaterial{base_color_texture:Some(base),..Default::default()});
        images.failed(Key::Texture(base),false);
        let mut used=Used::default();
        let p=images.surface(&net,&mut used,tf,Some(mid),None,None);
        assert_eq!((p.layer,p.pbr,used.wanted.len()),(1,false,1));
        images.insert(base,Pixels(vec![]));
        let p=images.surface(&net,&mut used,tf,Some(mid),None,None);
        assert_eq!((p.layer,p.pbr),(2,true));
        images.materials.insert(mid,PbrMaterial::default());
        let p=images.surface(&net,&mut used,tf,Some(mid),None,None);
        assert!(p.pbr && p.layer==0);
    }

    #[test]
    fn secondary_bank_keeps_correct_overlay_and_portrait_dimensions(){
        let net=NetClient::new_mobile().unwrap();
        let mut store=Images::default();
        for i in 1..BANK {store.insert(Uuid::from_u128(i as u128),Pixels(vec![]));}
        let id=Uuid::from_u128(900);
        store.insert(id,Pixels(vec![vec![0;262144],vec![42;65536],vec![8;16384]]));
        assert!(store.slots[&id].1.0[0].is_empty());
        assert_eq!(store.overlay(&net,id).unwrap(),vec![42;262144]);
        assert_eq!(store.portrait(&net,id).unwrap(),vec![8;16384]);
    }
    #[test]
    fn layer_zero_is_reserved_and_lru_is_bounded() {
        let mut store=Images::default();
        for i in 1..=LAYERS { store.insert(Uuid::from_u128(i as u128),Pixels(vec![])); }
        assert_eq!(store.slots.len(),LAYERS-1);
        assert!(!store.slots.contains_key(&Uuid::from_u128(1)));
        assert!(store.slots.values().all(|(i,_,_)|*i>0 && *i<LAYERS as u32));
    }
}


#[test]
fn appearance_texture_uses_named_slot_and_falls_back_without_affecting_materials() {
    let mut images=Images::default();
    images.service="https://example.invalid/bakes/".into();
    let id=Uuid::from_u128(5);
    let avatar=Uuid::from_u128(9);
    images.bakes.insert(id,(avatar,"lower"));
    assert_eq!(images.bake_url(Key::Texture(id)),Some(format!("https://example.invalid/bakes/texture/{avatar}/lower/{id}")));
    assert_eq!(images.bake_url(Key::Material(id)),None);
    images.failed(Key::Texture(id),true);
    assert_eq!(images.bake_url(Key::Texture(id)),None);
    assert!(!images.retry.contains_key(&Key::Texture(id)));
}

#[test]
fn material_layers_are_optional_deduplicated_and_separate(){
    let mut images=Images::default();
    let mut used=Used::default();
    let mut m=PbrMaterial::default();
    let id=Uuid::from_u128(123);
    m.normal_texture=Some(id);
    m.emissive_texture=Some(id);
    m.metallic_roughness_texture=Some(id);
    m.emissive_factor=[1.,0.,0.];
    m.transforms[1].offset=[0.2,0.5];
    let paint=Paint::pbr(&m);
    images.settings.lighting=1;
    assert_eq!(images.lighting(&paint,&mut used)[4],[0.,0.82,0.,0.]);
    assert!(used.requested.is_empty());
    images.settings.detail_maps=1;
    images.details.insert(id,Arc::new(Pixels(vec![])));
    let data=images.lighting(&paint,&mut used);
    assert_eq!(data[3][3],4161.);
    assert_eq!(data[0][0],0.2);
    assert_eq!(data[4][2],255.);
    assert_eq!(used.detail.len(),1);
    for i in 1..80 { images.detail(Some(Uuid::from_u128(i)),&mut used); }
    assert_eq!(used.requested.len(),DETAILS);
    assert!(used.layers.is_empty() && used.wanted.is_empty());
}

#[test]
fn upgrades_respect_scope_and_memory(){
    let mut images=Images::default();
    let id=Uuid::from_u128(44);
    images.friends.insert(id);
    assert_eq!(images.priority(id,true),None);
    images.settings.hd_scope=1;
    assert!(images.priority(id,true).is_some() && images.priority(id,false).is_none());
    images.settings.hd_scope=2;
    assert!(images.priority(id,false).is_some());
    images.quality.insert(id,false);
    assert!(images.priority(id,false).is_none());
    images.settings.hd_scope=4;
    images.quality.insert(id,true);
    assert_eq!(images.priority(id,false),Some(0));
    for size in 0..=2{
        images.settings.hd_size=size;
        let mut used=Used::default();
        images.begin_high(&mut used);
        assert!(used.count>0 && used.count*(used.size*used.size*4*4/3)<=64*1024*1024);
    }
}

#[test]
fn alpha_modes_preserve_masks_and_face_opacity(){
    let mut images=Images::default();
    let mut tf=TextureFace::default();
    tf.color[3]=0.45;
    let mut paint=Paint::legacy(tf);
    images.alpha(&mut paint,tf);
    assert_eq!(paint.cutoff,-0.45);
    let mut m=PbrMaterial{alpha_mode:AlphaMode::Mask,..Default::default()};
    let mut paint=Paint::pbr(&m);
    images.alpha(&mut paint,tf);
    assert_eq!(paint.cutoff,m.alpha_cutoff);
    m.alpha_mode=AlphaMode::Blend;
    m.base_color_factor[3]=0.1;
    let mut paint=Paint::pbr(&m);
    images.alpha(&mut paint,tf);
    assert!(!paint.hidden && paint.cutoff == -0.1);
    images.settings.alpha=0;
    let mut paint=Paint::legacy(tf);
    images.alpha(&mut paint,tf);
    assert_eq!(paint.cutoff,0.25);
}
