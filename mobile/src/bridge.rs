//! JNI calls run on Android's UI thread. The event loop owns the camera.
use crate::{controls::Camera, session};
use aurora_net::{login::{Platform, SL_MAIN_GRID, login_hash}, LoginRequest, StartLocation};
use glam::Vec2;
use jni::{JNIEnv, objects::{JClass,JString,JCharArray}, sys::jstring};
use std::sync::Mutex;
use winit::event_loop::EventLoopProxy;

// A late frame from before a switch cannot acknowledge a new surface.
#[derive(Default)]
pub struct Presentation {
    request:std::sync::atomic::AtomicU64,
    shown:std::sync::atomic::AtomicU64,
    rebuild:std::sync::atomic::AtomicU64,
}
use std::sync::atomic::Ordering::SeqCst;
impl Presentation {
    pub fn begin(&self){self.request.fetch_add(1,SeqCst);}
    pub fn ticket(&self)->u64 {self.request.load(SeqCst)}
    pub fn presented(&self,ticket:u64){self.shown.store(ticket,SeqCst);}
    fn pending(&self)->bool {self.ticket()!=self.shown.load(SeqCst)}
    fn retry(&self){self.rebuild.store(self.ticket(),SeqCst);}
    pub fn take_retry(&self,ticket:u64)->bool{
        ticket!=0 && self.shown.load(SeqCst)!=ticket &&
            self.rebuild.compare_exchange(ticket,0,SeqCst,SeqCst).is_ok()
    }
}
pub static DISPLAY:Presentation=Presentation{
    request:std::sync::atomic::AtomicU64::new(0),
    shown:std::sync::atomic::AtomicU64::new(0),
    rebuild:std::sync::atomic::AtomicU64::new(0),
};

#[test]
fn late_frames_and_retries_do_not_cross_resumes(){
    let d=Presentation::default();
    d.begin();
    let old=d.ticket();
    d.retry();
    d.begin();
    d.presented(old);
    assert!(d.pending());
    let current=d.ticket();
    assert!(!d.take_retry(current));
    d.retry();
    assert!(d.take_retry(current));
    assert!(!d.take_retry(current));
    d.retry();
    d.presented(current);
    assert!(!d.pending() && !d.take_retry(current));
}

pub static WAKE: Mutex<Option<EventLoopProxy<()>>> = Mutex::new(None);
static INPUT: Mutex<Vec<(i32,i32,[f32;4])>> = Mutex::new(Vec::new());

pub fn wake() {
    if let Ok(w) = WAKE.lock() {
        if let Some(proxy) = w.as_ref() { let _ = proxy.send_event(()); }
    }
}

pub fn apply(camera: &mut Camera) {
    camera.settings=session::state().settings;
    let Ok(mut input) = INPUT.lock() else { return };
    for (kind,id,[x,y,z,w]) in input.drain(..) {
        match kind {
            0 => camera.down(id as u64, Vec2::new(x,y), z > 0.),
            1 => camera.drag(id as u64, Vec2::new(x,y)),
            2 => camera.up(id as u64),
            3 => camera.sticks(Vec2::new(x,y), Vec2::new(z,w)),
            6 => {session::state().menu.detached=false;camera.recentre();},
            5 if camera.live => {session::state().menu.detached=false;camera.set_first(id != 0);},
            _ => camera.cancel(),
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_monstalights_preview_ViewerActivity_input(
    _: JNIEnv, _: JClass, kind:i32, id:i32, x:f32,y:f32,z:f32,w:f32,
) {
    if let Ok(mut q) = INPUT.lock() {
        if q.len() >= 256 || kind == 4 {
            q.clear();
            q.push((4,0,[0.;4]));
        }
        if kind != 4 { q.push((kind,id,[x,y,z,w])); }
    }
    wake();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_monstalights_preview_ViewerActivity_logout(_:JNIEnv,_:JClass) {
    session::stop();
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_monstalights_preview_ViewerActivity_status(env:JNIEnv,_:JClass) -> jstring {
    let s = session::state();
    let code = if s.phase == 3 {
        format!("3:{}\n{}/{}/{}  ·  {}/{}  ·  {}  ·  {}", if s.menu.rlv.has("showloc"){""}else{s.region.as_str()}, s.loaded, s.cached, s.total, s.textures,s.wanted,s.pbr,s.avatars)
            + &s.scene.as_ref().and_then(|scene|scene.motion.seated_clips())
                .map(|(ready,total)|format!("  ·  {ready}/{total}")).unwrap_or_default()
    } else { format!("{}:", s.phase) };
    drop(s);
    env.new_string(code).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_monstalights_preview_ViewerActivity_connect(
    mut env:JNIEnv, _:JClass, user:JString, secret:JCharArray, code:JString, install:JString, version:JString, restore:u8,
) {
    let Ok(len) = env.get_array_length(&secret) else { return };
    if !(1..=1024).contains(&len) { return; }
    let mut chars = vec![0u16;len as usize];
    if env.get_char_array_region(&secret, 0, &mut chars).is_err() { return; }
    let password = match String::from_utf16(&chars) {
        Ok(p) => login_hash(SL_MAIN_GRID, &p),
        Err(_) => return,
    };
    chars.fill(0);
    let Ok(user) = env.get_string(&user) else { return };
    let Ok(code) = env.get_string(&code) else { return };
    let Ok(install) = env.get_string(&install) else { return };
    let Ok(version) = env.get_string(&version) else { return };
    let seed = String::from(install);
    let home=session::state().settings.home!=0;
    session::start(LoginRequest {
        login_uri: SL_MAIN_GRID.to_owned(), username: user.into(), password,
        start: if home {StartLocation::Home} else {StartLocation::Last}, agree_to_tos: false, read_critical: false,
        mfa_token: code.into(), mfa_hash: String::new(),
        mac: format!("{:x}", md5::compute(format!("mac:{seed}"))),
        id0: format!("{:x}", md5::compute(format!("id0:{seed}"))),
        last_exec: Default::default(), platform: Platform { version: version.into(), name: "Android".into() },
        accepted_next_servers: Vec::new(),
    },restore!=0);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_monstalights_preview_ViewerActivity_panel(env:JNIEnv,_:JClass,page:i32)->jstring {
    let s=session::state();
    let data=if page==490 {
        // Numeric diagnostics only. Never expose raw simulator reasons.
        format!("phase={} eventAge={} lost={}",s.phase,
            s.last_event.map_or(-1,|t|t.elapsed().as_secs() as i64),u8::from(s.circuit_lost))
    } else if page==15 && s.phase==3 {s.menu.rlv.overlay_data()} else if page==7 {crate::disk::stats()} else if s.phase==3 && page>=300 {s.menu.ui.panel(page,&s)} else if s.phase==3 {s.menu.snapshot(page)} else {String::new()};
    drop(s);
    env.new_string(data).map(|v|v.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_monstalights_preview_ViewerActivity_command(mut env:JNIEnv,_:JClass,kind:i32,value:JString)->u8 {
    let Ok(v)=env.get_string(&value) else {return 0};
    if kind==64 {
        DISPLAY.begin();
        if String::from(v)=="retry"{DISPLAY.retry();}
        wake();return 1
    }
    if kind==65 {return u8::from(DISPLAY.pending())}
    if kind==66 {if DISPLAY.pending(){DISPLAY.retry();wake();}return 1}
    if kind==10 {return u8::from(crate::disk::init(String::from(v)) && crate::disk::limit(session::state().settings.disk))}
    if kind==11 {return u8::from(crate::disk::clear())}
    let mut s=session::state();
    if kind==62 {return u8::from(matches!(s.phase,2|3) && !s.stop)}
    if kind==63 {
        let hidden=String::from(v)=="1";
        let accepted=s.visibility(hidden);
        drop(s);
        if !hidden {wake();}
        return u8::from(accepted);
    }
    if kind==61 {
        s.covered=String::from(v)=="1";
        drop(s);wake();return 1;
    }
    if kind==8 {
        let Some(settings)=crate::settings::Settings::parse(&String::from(v)) else {return 0};
        if settings.disk!=s.settings.disk && !crate::disk::limit(settings.disk) {return 0}
        if s.settings.rlv!=settings.rlv || s.settings.rlv_move!=settings.rlv_move {
            s.menu.commands.retain(|c|!matches!(c,aurora_net::NetCommand::Chat{..}|aurora_net::NetCommand::ChatReply{..}));
        }
        s.menu.rlv.configure(settings);
        s.settings=settings;
        s.menu.inbox.names.mode=settings.names;
        s.menu.speech=settings.speech;
        s.menu.hide_objects=settings.objects==0;
        drop(s);
        wake();
        return 1;
    }
    if s.phase!=3{return 0}
    let m=&mut s.menu;
    if (20..=23).contains(&kind){
        let ok=m.ui.command(kind,&String::from(v),&mut m.commands).is_some();
        drop(s);wake();
        return u8::from(ok)
    }
    let ok=m.command(kind,&String::from(v));
    if kind==60 {s.input.0=Vec2::ZERO;drop(s);wake();}
    u8::from(ok)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_org_monstalights_preview_ViewerActivity_portrait(mut env:JNIEnv,_:JClass,key:JString)->jni::sys::jbyteArray {
    let Ok(raw)=env.get_string(&key) else{return std::ptr::null_mut()};
    let raw=String::from(raw);
    if let Some(item)=raw.strip_prefix("bag:").and_then(|s|uuid::Uuid::parse_str(s).ok()){
        let s=session::state();
        if s.menu.rlv.has("showinv"){return std::ptr::null_mut()}
        return s.menu.bag.previews.get(&item).and_then(|d|env.byte_array_from_slice(d).ok())
            .map(|a|a.into_raw()).unwrap_or(std::ptr::null_mut())
    }
    if let Some(id)=raw.strip_prefix("overlay:") {
        let pixels=session::state().menu.rlv.image.as_ref().filter(|(k,_)|k.to_string()==id).map(|(_,bytes)|bytes.clone());
        return pixels.and_then(|d|env.byte_array_from_slice(&d).ok()).map(|a|a.into_raw()).unwrap_or(std::ptr::null_mut())
    }
    let Ok(id)=uuid::Uuid::parse_str(&raw) else{return std::ptr::null_mut()};
    let data=session::state().menu.inbox.icons.get(&id).cloned();
    data.and_then(|d|env.byte_array_from_slice(&d).ok()).map(|x|x.into_raw()).unwrap_or(std::ptr::null_mut())
}
