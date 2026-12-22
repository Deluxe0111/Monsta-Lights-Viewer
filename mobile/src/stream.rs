//! Session-local, bounded mesh streamer. No capability or asset IDs leave this module for display.
use crate::model::{Model, imported};
use aurora_assets::{decode_mesh_lod, decode_skin, parse_mesh_header};
use aurora_net::{FetchRequest, Lane, NetClient, fetch::ByteRange};
use std::{collections::HashMap, time::{Instant,Duration}};
use uuid::Uuid;

const LIMIT: usize = 192 * 1024 * 1024;
const MAX_BLOCK: usize = 8 * 1024 * 1024;
// Cache by requested level so a distant copy cannot lock nearby detail.
type Key=(Uuid,u8);
type Span = (usize,usize);

#[derive(Default)]
pub struct Stream {
    pub settings:crate::settings::Settings,
    pub base: Option<String>,
    next: u64,
    reads:crate::disk::Reads,
    waiting: HashMap<u64,(Key,Stage)>,
    retry: HashMap<Key,Instant>,
    cache: HashMap<Key,(Model,u64)>,
    pub resident:std::collections::HashSet<Key>,
    near:std::collections::HashSet<Key>,
    bytes: usize,
    clock: u64,
}

enum Stage {
    Header,
    Geometry(Span,Option<Span>),
    Skin(Span,Vec<u8>),
}

fn disk_key((id,lod):Key)->String {format!("mesh-{id}-{lod}")}
fn unpack(bytes:&[u8])->Option<(&[u8],Option<&[u8]>)>{
    let n=u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    let (geo,skin)=bytes.get(4..)?.split_at_checked(n)?;
    if n==0 || n>MAX_BLOCK || skin.len()>MAX_BLOCK {return None}
    Some((geo,(!skin.is_empty()).then_some(skin)))
}

fn url(base:&str, id:Uuid) -> String {
    let join = if base.contains('?') { "&" } else if base.ends_with('/') { "?" } else { "/?" };
    format!("{base}{join}mesh_id={id}")
}

fn section(data:&[u8], offset:usize, (start,len):Span) -> Option<&[u8]> {
    let start = start.checked_sub(offset)?;
    data.get(start..start.checked_add(len)?)
}

impl Stream {
    pub fn clear(&mut self, net:&NetClient) {
        for key in self.waiting.keys() { net.fetcher.cancel(*key); }
        let next = self.next;
        *self = Self { next, ..Default::default() };
    }

    fn request(&mut self, net:&NetClient, id:Key, stage:Stage, (start,len):Span) {
        let Some(base) = &self.base else { return };
        if len == 0 || len > MAX_BLOCK { return; }
        self.next += 1;
        let key = self.next;
        net.fetcher.request(FetchRequest {
            key, url:url(base,id.0), priority: if matches!(stage,Stage::Header) { 1. } else { 2. },
            range: Some(ByteRange { start:start as u64, end:Some((start+len-1) as u64) }),
            lane: Lane::Bulk, accept: "application/vnd.ll.mesh",
        });
        self.waiting.insert(key,(id,stage));
    }

    pub fn begin_view(&mut self) {
        self.near.clear();
    }

    fn enqueue(&mut self,net:&NetClient,key:Key) {
        if !key.0.is_nil() && self.waiting.len()<(self.settings.fetch as usize) && !self.cache.contains_key(&key)
            && !self.waiting.values().any(|v|v.0==key)
            && !self.retry.get(&key).is_some_and(|t|t.elapsed()<Duration::from_secs(15)) {
            if self.settings.disk!=0 && self.base.is_some() && self.reads.start(disk_key(key),self.next+1){
                self.next+=1;
                self.waiting.insert(self.next,(key,Stage::Header));
            }else{self.request(net,key,Stage::Header,(0,4096));}
        }
    }

    pub fn get(&mut self,net:&NetClient,id:Uuid,lod:u8)->Option<(u8,&Model)> {
        self.fitting(net,id,lod,false,|_,_|true)
    }

    // A nearby object that cannot fit at full detail competes for the
    // same bounded slots as a first download. Distant requests must not
    // keep it waiting for half of the entire queue to drain.
    fn missing_detail(&self,id:Uuid,best:u8)->Option<Key>{
        if self.waiting.len()>=self.settings.fetch as usize {return None}
        (1..best).rev().map(|l|(id,l)).find(|key|!self.cache.contains_key(key)
            && !self.retry.get(key).is_some_and(|t|t.elapsed()<Duration::from_secs(15)))
    }

    pub fn fitting(&mut self,net:&NetClient,id:Uuid,lod:u8,allow_fetch:bool,fits:impl Fn(u8,&Model)->bool)->Option<(u8,&Model)> {
        self.clock+=1;
        self.enqueue(net,(id,lod));
        let order=match lod {3=>[3,2,1],2=>[2,1,3],_=>[1,2,3]};
        let best=order.into_iter().find(|&l|self.cache.contains_key(&(id,l)))?;
        let available=order.into_iter().find(|&l|self.cache.get(&(id,l)).is_some_and(|(m,_)|fits(l,m)));
        // Prefer a complete cheaper mesh over a few arbitrary faces. While
        // waiting, keep the existing per-face fallback for oversized objects.
        if allow_fetch && available.is_none() {
            if let Some(key)=self.missing_detail(id,best) {
                self.enqueue(net,key);
            }
        }
        let level=available.unwrap_or(best);
        if lod==3 && available.is_some(){self.near.insert((id,level));}
        let (model,used)=self.cache.get_mut(&(id,level))?;
        *used=self.clock;
        Some((level,model))
    }

    pub fn poll(&mut self, net:&NetClient, images:&mut crate::surface::Images,motions:&mut crate::motion::Motions) -> bool {
        let mut changed = images.drain(net);
        for _ in 0..16 {
            let Some((serial,data))=self.reads.poll() else{break};
            let Some((id,_))=self.waiting.remove(&serial) else{continue};
            if data.as_deref().and_then(unpack).is_some_and(|(g,s)|self.install(id,g,s)){
                changed=true;
            }else{self.request(net,id,Stage::Header,(0,4096));}
        }
        for _ in 0..16 {
            let Ok(r) = net.fetch_results.try_recv() else { break };
            if r.key >= 1<<63 { images.accept(net,r); changed = true; continue; }
            if r.key>=crate::motion::START {motions.accept(r); changed=true; continue;}
            let Some((id,stage)) = self.waiting.remove(&r.key) else { continue };
            changed = true;
            let ok = match r.data {
                Ok(data) if matches!(r.status,200|206) => self.receive(net,id,stage,&data,r.offset as usize),
                _ => false
            };
            if !ok {
                self.retry.insert(id,Instant::now());
                if id.1>1 { self.enqueue(net,(id.0,id.1-1)); }
            }
        }
        changed
    }

    fn receive(&mut self, net:&NetClient, id:Key, stage:Stage, data:&[u8], offset:usize) -> bool {
        let (geo,skin) = match stage {
            Stage::Header => {
                if offset != 0 { return false; }
                let Ok(h) = parse_mesh_header(data) else { return false };
                let order = match id.1 {3=>[3,2,1,0],2=>[2,1,3,0],_=>[1,2,0,3]};
                let Some(span) = order.into_iter().filter_map(|i| h.lods[i]).find(|s| s.1>0 && s.1<=MAX_BLOCK) else { return false };
                if h.skin.is_some_and(|s| s.1 > MAX_BLOCK) { return false; }
                if section(data,offset,span).is_none() {
                    self.request(net,id,Stage::Geometry(span,h.skin),span);
                    return true;
                }
                (span,h.skin)
            }
            Stage::Geometry(span,skin) => (span,skin),
            Stage::Skin(span,geo) => {
                let Some(sk) = section(data,offset,span) else { return false };
                return self.finish(id,&geo,Some(sk));
            }
        };
        let Some(block) = section(data,offset,geo) else { return false };
        if let Some(span) = skin {
            if let Some(sk) = section(data,offset,span) { return self.finish(id,block,Some(sk)); }
            self.request(net,id,Stage::Skin(span,block.to_vec()),span);
            return true;
        }
        self.finish(id,block,None)
    }

    fn finish(&mut self,id:Key,geo:&[u8],skin:Option<&[u8]>) -> bool {
        if !self.install(id,geo,skin){return false}
        if self.settings.disk!=0 {
            let mut data=(geo.len() as u32).to_le_bytes().to_vec();
            data.extend_from_slice(geo);
            data.extend_from_slice(skin.unwrap_or_default());
            crate::disk::put(disk_key(id),data);
        }
        true
    }
    fn install(&mut self,id:Key,geo:&[u8],skin:Option<&[u8]>)->bool{
        let Ok(faces) = decode_mesh_lod(geo) else { return false };
        let model = imported(faces,skin.and_then(|s| decode_skin(s).ok()));
        let size = model.bytes();
        if size==0 || size > 24*1024*1024 { return false; }
        while self.bytes+size > LIMIT || self.cache.len() >= 4096 {
            // A late distant response cannot displace a nearby high-detail mesh.
            let Some(old)=self.cache.iter().filter(|(key,_)|!self.near.contains(*key))
                .min_by_key(|(k,v)|(self.resident.contains(*k),v.1)).map(|(k,_)|*k) else { return false };
            if let Some((m,_)) = self.cache.remove(&old) { self.bytes -= m.bytes(); }
        }
        self.bytes += size;
        self.retry.remove(&id);
        self.cache.insert(id,(model,self.clock));
        true
    }
}

#[test]
fn partial_and_whole_responses_use_the_same_section() {
    assert_eq!(section(b"abcdef",0,(3,2)),section(b"de",3,(3,2)));
    assert!(section(b"def",3,(2,2)).is_none());
    assert!(section(b"def",3,(4,3)).is_none());
    assert!(url("https://example.invalid/cap",Uuid::nil()).contains("/cap/?mesh_id="));
    assert!(url("https://example.invalid/cap?a=b",Uuid::nil()).contains("&mesh_id="));
}

#[test]
fn offline_medium_lod_decodes_into_indexed_triangles() {
    // Binary LLSD header and zlib block containing a single unit right triangle.
    let data: &[u8] = &[
        123,0,0,0,2,107,0,0,0,7,118,101,114,115,105,111,110,105,0,0,
        0,1,107,0,0,0,10,109,101,100,105,117,109,95,108,111,100,123,0,0,
        0,2,107,0,0,0,6,111,102,102,115,101,116,105,0,0,0,0,107,0,
        0,0,4,115,105,122,101,105,0,0,0,107,125,125,120,156,139,102,96,96,
        96,172,6,18,204,217,64,130,47,32,191,56,179,36,51,63,207,37,63,55,
        49,51,15,36,206,4,18,103,246,205,204,139,6,209,69,251,31,48,128,1,
        38,35,22,162,48,177,2,162,208,30,38,143,193,136,173,5,169,228,128,89,
        149,4,228,8,65,100,254,255,71,208,32,53,60,33,69,153,137,121,233,57,
        169,62,153,197,37,32,117,108,64,199,50,48,49,212,198,2,0,161,120,38,
        67
    ];
    let net = NetClient::new_mobile().unwrap();
    let id = Uuid::from_u128(1);
    let mut stream = Stream::default();
    assert!(stream.receive(&net,(id,2),Stage::Header,data,0));
    stream.settings.fetch=4;
    for i in 1..=3 {
        stream.waiting.insert(i,((Uuid::from_u128(10+i as u128),3),Stage::Header));
    }
    assert_eq!(stream.missing_detail(id,3),Some((id,1)));
    stream.waiting.insert(4,((Uuid::from_u128(14),3),Stage::Header));
    assert_eq!(stream.missing_detail(id,3),None);
    stream.waiting.clear();
    stream.retry.insert((id,1),Instant::now());
    assert_eq!(stream.missing_detail(id,3),None);
    stream.retry.clear();
    // Retain medium while high is pending, then select by distance.
    assert_eq!(stream.get(&net,id,3).unwrap().0,2);
    assert!(stream.receive(&net,(id,3),Stage::Header,data,0));
    assert_eq!(stream.get(&net,id,3).unwrap().0,3);
    assert!(stream.near.contains(&(id,3)));
    assert_eq!(stream.fitting(&net,id,3,true,|l,_|l==2).unwrap().0,2);
    assert_eq!(stream.get(&net,id,3).unwrap().0,3);
    stream.begin_view();
    assert!(stream.near.is_empty());
    let face = &stream.get(&net,id,2).unwrap().1.faces[0];
    assert_eq!(face.indices.len(),3);
    assert_eq!(face.points.len(),3);
    assert_eq!(face.points[1],[0.5,-0.5,-0.5]);
}

#[test]
fn disk_mesh_preserves_skin_and_lod(){
    let id=Uuid::nil();
    assert_ne!(disk_key((id,2)),disk_key((id,3)));
    assert!(unpack(&[255,255,255,255]).is_none());
    assert_eq!(unpack(&[1,0,0,0,9,4]),Some((&[9][..],Some(&[4][..]))));
}
