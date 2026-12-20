//! App-private, disposable asset cache. Only opaque asset keys and decoded-validated
//! source blocks reach this worker. No filesystem I/O on the grid or render thread.
use std::{collections::BTreeMap,fs,path::PathBuf,sync::{OnceLock,mpsc::{self,Sender,SyncSender}},time::SystemTime};
use std::sync::atomic::{AtomicUsize,Ordering::Relaxed};
static QUEUED:AtomicUsize=AtomicUsize::new(0);
static SIZE:AtomicUsize=AtomicUsize::new(0);
static HITS:AtomicUsize=AtomicUsize::new(0);
static LOOKUPS:AtomicUsize=AtomicUsize::new(0);
pub fn stats()->String{
    format!("{} MiB · {}/{}",SIZE.load(Relaxed)/1048576,HITS.load(Relaxed),LOOKUPS.load(Relaxed))
}
const MAX:usize=16*1024*1024+4;
type Reply=(u64,Option<Vec<u8>>);
enum Work {
    Setup(PathBuf),
    Limit(u64),
    Read(String,u64,Sender<Reply>),
    Write(String,Vec<u8>),
    Clear,
}
static QUEUE:OnceLock<SyncSender<Work>>=OnceLock::new();
pub fn init(path:String)->bool {
    let path=PathBuf::from(path);
    if !path.is_absolute(){return false}
    let tx=QUEUE.get_or_init(||{
        let (tx,rx)=mpsc::sync_channel(48);
        let _=std::thread::Builder::new().name("assets".into()).spawn(move||{
            let mut store=Store::default();
            for msg in rx {
                match msg {
                    Work::Setup(dir)=>store.open(dir),
                    Work::Limit(limit)=>{store.limit=limit;if limit>0 {store.trim(0);}},
                    Work::Read(key,id,reply)=>{let data=store.read(&key);
                        LOOKUPS.fetch_add(1,Relaxed);
                        if data.is_some(){HITS.fetch_add(1,Relaxed);}
                        let _=reply.send((id,data));},
                    Work::Write(key,data)=>{
                        store.write(key,&data);
                        QUEUED.fetch_sub(data.len(),Relaxed);
                    }
                    Work::Clear=>store.trim(u64::MAX),
                }
                SIZE.store(store.used as usize,Relaxed);
            }
        });
        tx
    });
    tx.try_send(Work::Setup(path.join("assets-v1"))).is_ok()
}
fn send(msg:Work)->bool { QUEUE.get().is_some_and(|q|q.try_send(msg).is_ok()) }
pub fn limit(n:i32)->bool {send(Work::Limit(n as u64*256*1024*1024))}
pub fn clear()->bool {send(Work::Clear)}
pub fn put(key:String,data:Vec<u8>){
    let n=data.len();
    // Skip speculative writes under memory pressure. Never block downloads.
    if n>MAX || QUEUED.fetch_update(Relaxed,Relaxed,|v|{
        (v+n<=24*1024*1024).then_some(v+n)
    }).is_err(){return}
    if !send(Work::Write(key,data)){QUEUED.fetch_sub(n,Relaxed);}
}
pub struct Reads(Sender<Reply>,mpsc::Receiver<Reply>);
impl Default for Reads {
    fn default()->Self{let (tx,rx)=mpsc::channel();Self(tx,rx)}
}
impl Reads {
    pub fn start(&self,key:String,id:u64)->bool {send(Work::Read(key,id,self.0.clone()))}
    pub fn poll(&self)->Option<Reply>{ self.1.try_recv().ok() }
}

#[derive(Default)]
struct Store {
    dir:PathBuf,
    limit:u64,
    used:u64,
    files:BTreeMap<(SystemTime,String),u64>,
}
impl Store {
    fn open(&mut self,dir:PathBuf){
        self.dir=dir;
        self.files.clear();
        self.used=0;
        let _=fs::create_dir_all(&self.dir);
        let _=fs::remove_file(self.dir.join("pending"));
        let Ok(entries)=fs::read_dir(&self.dir) else{return};
        for entry in entries.flatten(){
            let Ok(info)=entry.metadata() else{continue};
            if !info.is_file(){continue}
            let key=entry.file_name().to_string_lossy().into_owned();
            self.files.insert((info.modified().unwrap_or(SystemTime::UNIX_EPOCH),key),info.len());
            self.used+=info.len();
        }
        if self.limit>0 {self.trim(0);}
    }
    fn trim(&mut self,extra:u64){
        while self.used.saturating_add(extra)>self.limit || self.files.len()>=16384 {
            let Some(((_,key),size))=self.files.pop_first() else{break};
            self.used-=size;
            let _=fs::remove_file(self.dir.join(key));
        }
    }
    fn read(&self,key:&str)->Option<Vec<u8>>{
        if self.limit==0 || self.dir.as_os_str().is_empty(){return None}
        let path=self.dir.join(key);
        let size=fs::metadata(&path).ok()?.len();
        if !(17..=MAX as u64+16).contains(&size){return None}
        let mut bytes=fs::read(&path).ok()?;
        let n=bytes.len().checked_sub(16)?;
        if md5::compute(&bytes[..n]).0[..]!=bytes[n..]{return None}
        bytes.truncate(n);
        Some(bytes)
    }
    fn write(&mut self,key:String,data:&[u8]){
        let size=data.len() as u64+16;
        if self.dir.as_os_str().is_empty() || data.is_empty() || size>self.limit {return}
        let path=self.dir.join(&key);
        if path.exists() && self.read(&key).is_some(){return}
        self.files.retain(|(_,k),len|{
            if k==&key {self.used-=*len;false} else {true}
        });
        self.trim(size);
        let tmp=self.dir.join("pending");
        use std::io::Write;
        let Ok(mut f)=fs::File::create(&tmp) else{return};
        if f.write_all(data).and_then(|_|f.write_all(&md5::compute(data).0)).is_err(){return}
        drop(f);
        if fs::rename(tmp,path).is_ok(){
            self.files.insert((SystemTime::now(),key),size);
            self.used+=size;
        }
    }
}

#[test]
fn survives_restart_evicts_and_rejects_corruption(){
    let dir=std::env::temp_dir().join(format!("monsta-{:?}-{}",SystemTime::now(),std::process::id()));
    let mut s=Store{limit:21,..Default::default()};
    s.open(dir.clone());
    s.write("mesh".into(),b"abc");
    s.open(dir.clone());
    assert_eq!(s.read("mesh").unwrap(),b"abc");
    s.write("other".into(),b"abcd");
    assert!(s.read("mesh").is_none());
    fs::write(dir.join("other"),[0;20]).unwrap();
    assert!(s.read("other").is_none());
    s.write("other".into(),b"fixed");
    assert_eq!(s.read("other").unwrap(),b"fixed");
    s.trim(u64::MAX);
    assert!(s.read("other").is_none());
    fs::remove_dir_all(dir).unwrap();
}
