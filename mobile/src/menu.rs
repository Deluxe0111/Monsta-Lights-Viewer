//! Session-only snapshots for the touch menu. Never persist chat or inventory.
use aurora_net::{ChatType,NetCommand,inventory::{FolderContents,InvFolder}};
use crate::world::{World,agent_position};
use glam::Vec3;
use std::collections::{HashMap,HashSet,VecDeque};
use uuid::Uuid;

pub(crate) fn clean(s:&str)->String {
    s.chars().filter(|c|!c.is_control()).take(1024).collect()
}

#[derive(Default)]
pub struct Menu {
    pub ground:bool,
    pub bag:crate::bag::Bag,
    pub actions:crate::actions::Actions,
    pub quality:HashMap<Uuid,bool>,
    pub people:String,
    pub inbox:crate::inbox::Inbox,
    pub location:String,
    pub ui:crate::interaction::Ui,
    pub rlv:crate::rlv::Rlva,
    pub detached:bool,
    pub eye:Option<glam::Vec3>,
    pub blocked:&'static str,
    redirected:Option<(std::time::Instant,String)>,
    echo:Option<(std::time::Instant,Uuid,String,String)>,
    chat:VecDeque<(bool,Uuid,String,String)>,
    pub hide_objects:bool,
    pub speech:i32,
    places:HashMap<Uuid,(String,Uuid)>,
    pub requested:bool,
    pub pending:bool,
    pub failed:bool,
    pub teleport:i32,
    pub commands:VecDeque<NetCommand>,
}
impl Menu {
    pub fn snapshot(&self,page:i32)->String {
        match page {
            10=>{
                let mut tail=self.chat.iter().rev().filter(|(object,..)|!self.hide_objects || !object)
                    .take(3).map(|(_,id,name,msg)|format!("{}\t{}",self.inbox.names.label(*id,name),msg)).collect::<Vec<_>>();
                tail.reverse();tail.join("\n")
            }
            200..=263=>self.inbox.tail((page-200) as usize,3),
            8=>self.inbox.live_tabs(&self.rlv),
            9=>self.inbox.available(),
            100..=163=>self.inbox.history((page-100) as usize),
            1 if !self.rlv.has("shownearby")=>self.people.clone(),
            2=>self.chat.iter().filter(|(object,..)|!self.hide_objects || !object).map(|(_,id,name,msg)|format!("{}\t{}",self.inbox.names.label(*id,name),msg)).collect::<Vec<_>>().join("\n"),
            3=>{
                let mut rows:Vec<_>=self.places.iter().map(|(id,(name,_))|format!("{name}\t{id}")).collect();
                rows.sort_unstable();
                format!("{}\t{}\n{}",if self.failed {2} else {i32::from(self.pending || self.requested)},self.teleport,rows.join("\n"))
            }
            5 if !self.rlv.has("showloc")=>self.location.clone(),
            14=>self.rlv.report(),
            22=>if self.rlv.locked(){"locked"}else if self.detached{"free"}else{"follow"}.into(),
            25 if !self.rlv.has("shownearby")=>self.quality.iter().map(|(id,on)|format!("{}{id}",if *on{"+"}else{"-"})).collect::<Vec<_>>().join(","),
            24=>u8::from(self.ground || self.rlv.seated).to_string(),
            23=>self.blocked.into(),
            21 if !self.rlv.has("showinv")=>self.bag.panel.clone(),
            16..=20=>self.action_panel(page),
            _=>String::new(),
        }
    }
    pub fn command(&mut self,kind:i32,value:&str)->bool {
        self.blocked="";
        if kind==90 && !self.rlv.has("shownearby"){
            let Some(id)=value.get(1..).and_then(|s|Uuid::parse_str(s).ok()) else{return false};
            if id.is_nil() || !self.people.lines().any(|l|l.rsplit('\t').next()==Some(&id.to_string())){return false}
            match value.as_bytes()[0]{
                b'0'=>{self.quality.remove(&id);}
                c @ (b'+'|b'-') if self.quality.len()<512 || self.quality.contains_key(&id)=>{self.quality.insert(id,c==b'+');}
                _=>return false,
            }
            return true
        }
        if kind==60{
            self.detached=value=="free" && !self.rlv.locked();
            self.eye=None;
            return value!="free" || self.detached
        }
        if self.commands.len()>=8 {return false;}
        match kind {
            50..=59|70..=89=>{
                if kind==57 && self.teleport==1{return false}
                if kind==57 && !self.rlv.permit(&NetCommand::TeleportLandmark(Uuid::nil())){
                    self.blocked="tp";return false
                }
                let ok=self.bag.command(kind,value,&self.rlv,&mut self.commands);
                if ok && kind==57{self.teleport=1;}
                return ok
            }
            30..=45=>return self.action_command(kind,value),
            12|13=>{
                if self.rlv.enabled{
                    let key=value.split('\t').next().unwrap_or_default();
                    let Some(id)=key.get(1..).and_then(|s|Uuid::parse_str(s).ok()) else{return false};
                    if kind==13 && !self.rlv.allows_im("sendim",id){self.blocked="send";return false}
                    if !self.inbox.started(key) && !self.rlv.allows_im("startim",id){self.blocked="start";return false}
                    if kind==12 && key.starts_with('g') && !self.inbox.active(key) && !self.rlv.allows_im("recvim",id){self.blocked="recv";return false}
                }
                if kind==12 && let Some(id)=value.strip_prefix('d').and_then(|s|Uuid::parse_str(s).ok())
                    && self.actions.friends.contains_key(&id){
                    let name=self.inbox.names.label(id,&id.to_string());
                    return self.inbox.command(kind,value,&format!("{name}\t0\t{id}"),&mut self.commands)
                }
                return self.inbox.command(kind,value,&self.people,&mut self.commands)
            }
            9=>{self.chat.clear();self.ui.bubbles.clear();}
            2 if !value.trim().is_empty() && value.len()<=1023 && !value.chars().any(char::is_control)=>{
                // Never accidentally speak a channel command in public.
                let (channel,message)=if value.starts_with('/') && !value.starts_with("/me ") {
                    let Some((prefix,body))=value[1..].split_once(' ') else {return false};
                    let Ok(channel)=prefix.parse::<i32>() else {return false};
                    if channel==0 || body.trim().is_empty() {return false;}
                    (channel,body)
                } else {(0,value)};
                let kind=match (channel,self.speech) {
                    (0,0)=>ChatType::Whisper,(0,2)=>ChatType::Shout,_=>ChatType::Normal
                };
                let sends=self.rlv.outgoing_chat(message,channel,kind);
                if sends.is_empty() || self.commands.len()+sends.len()>128{return false}
                if matches!(sends.first(),Some(NetCommand::ChatReply{..})){
                    // Ignore a second submit callback for the same redirected line.
                    if self.redirected.as_ref().is_some_and(|(at,last)|at.elapsed().as_millis()<250 && last==value){return true}
                    self.redirected=Some((std::time::Instant::now(),value.to_owned()));
                    self.echo=None;
                }
                self.commands.extend(sends);
            }
            3 if !self.pending=>{self.requested=true;self.failed=false;}
            4 if self.teleport!=1=>{
                let Some((_,asset))=Uuid::parse_str(value).ok().and_then(|id|self.places.get(&id)) else {return false};
                if !self.rlv.permit(&NetCommand::TeleportLandmark(*asset)){self.blocked="tp";return false}
                self.commands.push_back(NetCommand::TeleportLandmark(*asset));
                self.teleport=1;
            }
            _=>return false
        }
        true
    }
    #[cfg(test)]
    pub fn receive(&mut self,name:&str,message:&str,object:bool) {
        self.line(Uuid::nil(),name,message,object);
    }
    pub fn expire_relay(&mut self){
        if !self.rlv.redirecting() || self.redirected.as_ref().is_some_and(|(at,_)|at.elapsed().as_secs()>=4){
            self.redirected=None;self.echo=None;
        }
    }
    pub fn duplicate_relay(&mut self,c:&aurora_net::ChatMessage,me:Uuid)->bool{
        if !self.rlv.redirecting() || c.owner_id!=me || c.source_type!=aurora_net::ChatSourceType::Object
            || !self.redirected.as_ref().is_some_and(|(at,_)|at.elapsed().as_secs()<4){return false}
        if self.echo.as_ref().is_some_and(|(at,id,name,line)|at.elapsed().as_millis()<500
            && *id==c.source_id && name==&c.from_name && line==&c.message){return true}
        self.echo=Some((std::time::Instant::now(),c.source_id,c.from_name.clone(),c.message.clone()));
        false
    }
    pub fn line(&mut self,id:Uuid,name:&str,message:&str,object:bool) {
        if message.is_empty() {return;}
        if self.chat.len()>=80 {self.chat.pop_front();}
        self.chat.push_back((object,id,clean(name),clean(message)));
        if !id.is_nil() {
            self.ui.say(id,clean(message));
        }
    }
    pub fn begin(&mut self,pending:bool) {self.places.clear();self.pending=pending;}
    pub fn inventory(&mut self,f:&FolderContents) {
        for i in &f.items {
            if i.asset_type==3 && !i.asset_id.is_nil() && i.parent==f.folder_id && self.places.len()<1000 {
                self.places.insert(i.id,(clean(&i.name),i.asset_id));
            }
        }
    }
}

pub fn folders(all:&[InvFolder])->Vec<Uuid> {
    let mut selected:HashSet<_>=all.iter().filter(|f|f.type_default==3 && !f.id.is_nil()).map(|f|f.id).collect();
    for _ in 0..16 {
        let n=selected.len();
        for f in all {
            if selected.len()>=128 {break;}
            if selected.contains(&f.parent) && !f.id.is_nil() {selected.insert(f.id);}
        }
        if selected.len()==n {break;}
    }
    selected.into_iter().take(128).collect()
}

pub fn nearby(world:&World,local:Option<u32>,origin:Vec3)->String {
    let mut people=Vec::new();
    for (&id,n) in &world.nodes {
        if !n.avatar || Some(id)==local {continue;}
        if let Some(p)=agent_position(&world.nodes,id) {
            let distance=origin.distance(p);
            if distance.is_finite() && distance<=world.settings.people_m() {
                people.push((distance,clean(&n.name),n.id));
            }
        }
    }
    people.sort_by(|a,b|a.0.total_cmp(&b.0));
    people.into_iter().take(100).map(|(d,name,id)|format!("{name}\t{d:.0}\t{id}")).collect::<Vec<_>>().join("\n")
}

#[test]
fn only_known_landmarks_and_explicit_local_messages_are_queued() {
    let mut m=Menu::default();
    assert!(!m.command(4,"not a landmark"));
    assert!(!m.command(2,&"é".repeat(512)));
    assert!(m.command(2,"hello"));
    assert!(matches!(m.commands.pop_front(),Some(NetCommand::Chat{channel:0,..})));
    assert!(!m.command(2,"// unsafe"));
    assert!(!m.command(2,"/11"));
    assert!(m.command(2,"/11 example"));
    assert!(matches!(m.commands.pop_front(),Some(NetCommand::Chat{channel:11,message,..}) if message=="example"));
    let key=Uuid::from_u128(1);
    let asset=Uuid::from_u128(2);
    m.places.insert(key,("Example".into(),asset));
    assert!(m.command(4,&key.to_string()));
    assert!(!m.command(4,&key.to_string()));
    assert!(matches!(m.commands.pop_front(),Some(NetCommand::TeleportLandmark(a)) if a==asset));
}
#[test]
fn chat_is_bounded_and_cannot_inject_rows() {
    let mut m=Menu::default();
    for _ in 0..100 {m.receive("Name\t","text\nline",false);}
    let rows=m.snapshot(2);
    assert_eq!(rows.lines().count(),80);
    assert!(rows.lines().all(|l|l=="Name\ttextline"));
}

#[test]
fn object_filter_is_reversible_and_clear_empties_history() {
    let mut m=Menu::default();
    m.receive("Agent","Hi",false);
    m.receive("Object","Status",true);
    m.hide_objects=true;
    assert_eq!(m.snapshot(2),"Agent\tHi");
    m.hide_objects=false;
    assert_eq!(m.snapshot(2).lines().count(),2);
    assert!(m.command(9,""));
    assert!(m.snapshot(2).is_empty());
}

#[test]
fn volume_only_changes_public_speech(){
    let mut menu=Menu{speech:2,..Default::default()};
    assert!(menu.command(2,"hello"));
    assert!(matches!(menu.commands.pop_front(),Some(NetCommand::Chat{chat_type:ChatType::Shout,..})));
    assert!(menu.command(2,"/11 hello"));
    assert!(matches!(menu.commands.pop_front(),Some(NetCommand::Chat{channel:11,chat_type:ChatType::Normal,..})));
}
