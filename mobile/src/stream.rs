//! Session-local, bounded mesh streamer. No capability or asset IDs leave this module for display.
use crate::model::{Model, imported};
use aurora_assets::{decode_mesh_lod, decode_skin, parse_mesh_header};
use aurora_net::{FetchRequest, Lane, NetClient, fetch::ByteRange};
use std::{collections::HashMap, time::{Instant,Duration}};
use uuid::Uuid;

const LIMIT: usize = 48 * 1024 * 1024;
const MAX_BLOCK: usize = 4 * 1024 * 1024;
type Span = (usize,usize);

#[derive(Default)]
pub struct Stream {
    pub base: Option<String>,
    next: u64,
    waiting: HashMap<u64,(Uuid,Stage)>,
    retry: HashMap<Uuid,Instant>,
    cache: HashMap<Uuid,(Model,u64)>,
    bytes: usize,
    clock: u64,
}

enum Stage {
    Header(bool),
    Geometry(Span,Option<Span>),
    Skin(Span,Vec<u8>),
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

    fn request(&mut self, net:&NetClient, id:Uuid, stage:Stage, (start,len):Span) {
        let Some(base) = &self.base else { return };
        if len == 0 || len > MAX_BLOCK { return; }
        self.next += 1;
        let key = self.next;
        net.fetcher.request(FetchRequest {
            key, url:url(base,id), priority: if matches!(stage,Stage::Header(_)) { 1. } else { 2. },
            range: Some(ByteRange { start:start as u64, end:Some((start+len-1) as u64) }),
            lane: Lane::Bulk, accept: "application/vnd.ll.mesh",
        });
        self.waiting.insert(key,(id,stage));
    }

    pub fn get(&mut self, net:&NetClient, id:Uuid, far:bool) -> Option<&Model> {
        self.clock += 1;
        if self.cache.contains_key(&id) {
            let (model,used) = self.cache.get_mut(&id)?;
            *used = self.clock;
            return Some(model);
        }
        if !id.is_nil() && self.waiting.len() < 6 && !self.waiting.values().any(|v| v.0 == id)
            && !self.retry.get(&id).is_some_and(|t| t.elapsed()<Duration::from_secs(45)) {
            self.request(net,id,Stage::Header(far),(0,4096));
        }
        None
    }

    pub fn poll(&mut self, net:&NetClient, images:&mut crate::surface::Images) -> bool {
        let mut changed = images.drain(net);
        for _ in 0..8 {
            let Ok(r) = net.fetch_results.try_recv() else { break };
            if r.key >= 1<<63 { images.accept(net,r); changed = true; continue; }
            let Some((id,stage)) = self.waiting.remove(&r.key) else { continue };
            changed = true;
            let ok = match r.data {
                Ok(data) if matches!(r.status,200|206) => self.receive(net,id,stage,&data,r.offset as usize),
                _ => false
            };
            if !ok { self.retry.insert(id,Instant::now()); }
        }
        changed
    }

    fn receive(&mut self, net:&NetClient, id:Uuid, stage:Stage, data:&[u8], offset:usize) -> bool {
        let (geo,skin) = match stage {
            Stage::Header(far) => {
                if offset != 0 { return false; }
                let Ok(h) = parse_mesh_header(data) else { return false };
                let order = if far { [1,2,0,3] } else { [2,1,0,3] };
                let Some(span) = order.into_iter().filter_map(|i| h.lods[i]).find(|s| s.1<=MAX_BLOCK) else { return false };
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

    fn finish(&mut self,id:Uuid,geo:&[u8],skin:Option<&[u8]>) -> bool {
        let Ok(faces) = decode_mesh_lod(geo) else { return false };
        let model = imported(faces,skin.and_then(|s| decode_skin(s).ok()));
        let size = model.bytes();
        if size==0 || size > 8*1024*1024 { return false; }
        while self.bytes+size > LIMIT || self.cache.len() >= 1024 {
            let Some(old) = self.cache.iter().min_by_key(|(_,v)| v.1).map(|(k,_)| *k) else { break };
            if let Some((m,_)) = self.cache.remove(&old) { self.bytes -= m.bytes(); }
            self.retry.insert(old,Instant::now());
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
    assert!(stream.receive(&net,id,Stage::Header(false),data,0));
    let face = &stream.get(&net,id,false).unwrap().faces[0];
    assert_eq!(face.indices.len(),3);
    assert_eq!(face.points.len(),3);
    assert_eq!(face.points[1],[0.5,-0.5,-0.5]);
}
