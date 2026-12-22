//! In-memory conversations. Keep destination kind and ID together on both sides of JNI.
use aurora_net::{NetCommand,NetEvent,SessionMethod};
use std::{collections::{HashMap,VecDeque},time::Instant};
use uuid::Uuid;
use crate::menu::clean;

#[derive(Clone,Copy,PartialEq,Debug)]
enum Status { Ready, Invite, Join, Pending, Failed, Closed }
struct Thread {
    id:Uuid, group:bool, name:String, picture:Uuid, lines:VecDeque<(Uuid,String,String)>,
    total:u64, status:Status, since:Instant, profile:bool,
}
impl Thread {
    fn key(&self)->String {format!("{}{}",if self.group {'g'}else{'d'},self.id)}
    fn add(&mut self,id:Uuid,name:&str,body:&str){
        if body.is_empty(){return;}
        if self.lines.len()>=80 {self.lines.pop_front();}
        self.lines.push_back((id,clean(name),clean(body)));
        self.total+=1;
    }
    fn state(&self)->u8{
        match self.status {
            Status::Ready=>0,Status::Pending if self.since.elapsed().as_secs()<20=>1,
            Status::Invite=>2,Status::Closed=>3,_=>4,
        }
    }
}
#[derive(Default)]
pub struct Inbox {
    pub names:crate::interaction::Names,
    pub me:Uuid,
    pub(crate) groups:HashMap<Uuid,(String,Uuid)>,
    threads:Vec<Thread>,
    pub icons:HashMap<Uuid,Vec<u8>>,
}

fn sender(name:&str)->String{
    let label=clean(name);
    if label.trim().is_empty(){"?".to_owned()}else{label}
}

impl Inbox {
    fn find(&mut self,id:Uuid,group:bool,name:&str)->Option<&mut Thread>{
        if id.is_nil() || id==self.me {return None;}
        if let Some(index)=self.threads.iter().position(|t|t.id==id && t.group==group){
            return self.threads.get_mut(index)
        }
        if self.threads.len()>=64 {return None}
        let (name,picture)=if group {self.groups.get(&id).cloned()} else {None}
            .unwrap_or_else(||(clean(name),Uuid::nil()));
        self.threads.push(Thread{id,group,name,picture,lines:VecDeque::new(),total:0,
            status:if group{Status::Join}else{Status::Ready},since:Instant::now(),profile:false});
        self.threads.last_mut()
    }

    #[cfg(test)]
    pub fn tabs(&self)->String {self.live_tabs(&crate::rlv::Rlva::default())}
    pub fn live_tabs(&self,r:&crate::rlv::Rlva)->String {
        self.threads.iter().map(|t|{
            let mut status=t.state();
            if !r.allows_im("sendim",t.id){status|=8;}
            if !r.allows_im("recvim",t.id){status|=16;}
            if !r.allows_im("startim",t.id) && !self.started(&t.key()){status|=32;}
            format!("{}\t{}\t{}\t{}\t{}",t.key(),if t.group {t.name.clone()}else{self.names.label(t.id,&t.name)},t.total,status,
            if self.icons.contains_key(&t.picture){t.picture}else{Uuid::nil()})})
            .collect::<Vec<_>>().join("\n")
    }
    pub fn available(&self)->String{
        let mut rows=self.groups.iter().filter(|(id,_)|!self.threads.iter().any(|t|t.group && t.id==**id))
            .map(|(id,(name,_))|format!("g{id}\t{name}")).collect::<Vec<_>>();
        rows.sort_by(|a,b|a[37..].cmp(&b[37..]));
        rows.join("\n")
    }
    pub fn history(&self,index:usize)->String{self.tail(index,80)}
    pub fn tail(&self,index:usize,n:usize)->String{
        self.threads.get(index).map(|t|t.lines.iter().skip(t.lines.len().saturating_sub(n))
            .map(|(id,name,body)|format!("{}\t{}",self.names.label(*id,name),body)).collect::<Vec<_>>().join("\n")).unwrap_or_default()
    }
    pub fn started(&self,key:&str)->bool{
        self.threads.iter().any(|t|t.key()==key && t.status==Status::Ready && t.total>0)
    }
    pub fn active(&self,key:&str)->bool{
        self.threads.iter().any(|t|t.key()==key && t.status==Status::Ready)
    }
    pub fn speakers(&self)->impl Iterator<Item=Uuid>+'_ {
        self.threads.iter().flat_map(|t|t.lines.iter().rev().take(12).map(|x|x.0))
    }
    pub fn next_profile(&mut self)->Option<NetCommand>{
        let t=self.threads.iter_mut().find(|t|!t.profile && t.picture.is_nil())?;
        t.profile=true;
        Some(if t.group{NetCommand::GroupProfileRequest(t.id)}else{NetCommand::RequestProfile(t.id)})
    }
    pub fn pictures(&self)->Vec<Uuid>{
        self.threads.iter().map(|t|t.picture).filter(|id|!id.is_nil() && !self.icons.contains_key(id)).collect()
    }

    pub fn command(&mut self,kind:i32,value:&str,people:&str,queue:&mut VecDeque<NetCommand>)->bool{
        if kind==13 {
            let Some((key,text))=value.split_once('\t') else{return false};
            if text.trim().is_empty() || text.len()>1023 || text.chars().any(char::is_control){return false}
            let Some(t)=self.threads.iter_mut().find(|t|t.key()==key && t.status==Status::Ready) else{return false};
            if t.group {
                // IM_SESSION_SEND, echoed by the server.
                queue.push_back(NetCommand::SendImDialog{to:t.id,dialog:17,id:t.id,message:text.into(),bucket:vec![0]});
            } else {
                queue.push_back(NetCommand::SendIm{to:t.id,message:text.into()});
                t.add(Uuid::nil(),"",text);
            }
            return true
        }
        let Some(prefix)=value.as_bytes().first() else{return false};
        if !matches!(*prefix,b'd'|b'g'){return false}
        let Ok(id)=Uuid::parse_str(&value[1..]) else{return false};
        let group=*prefix==b'g';
        let name=people.lines().find_map(|row|{
            let mut fields=row.split('\t');
            let name=fields.next()?;
            (fields.nth(1)?==&value[1..]).then_some(name)
        });
        let known=self.threads.iter().any(|t|t.id==id && t.group==group);
        if !known && !(if group {self.groups.contains_key(&id)}else{name.is_some()}) {return false}
        let member=self.groups.contains_key(&id);
        let Some(t)=self.find(id,group,name.unwrap_or_default()) else{return false};
        if !group || t.state()<=1 {return true}
        if t.status==Status::Invite {
            queue.push_back(NetCommand::ChatSession{method:SessionMethod::AcceptInvitation,session:id});
        }else if member {
            // IM_SESSION_GROUP_START. A chat session never joins a new SL group.
            queue.push_back(NetCommand::SendImDialog{to:id,dialog:15,id,message:String::new(),bucket:vec![0]});
        }else{return true}
        t.status=Status::Pending;t.since=Instant::now();
        true
    }

    pub fn event(&mut self,event:NetEvent){
        match event {
            NetEvent::Groups(groups)=>for g in groups {
                if g.id.is_nil() || self.groups.len()>=512 {continue}
                self.groups.insert(g.id,(clean(&g.name),g.insignia));
                for t in self.threads.iter_mut().filter(|t|t.group && t.id==g.id){
                    t.name=clean(&g.name);t.picture=g.insignia;
                }
            },
            NetEvent::GroupDropped(id)=>{
                self.groups.remove(&id);
                if let Some(t)=self.threads.iter_mut().find(|t|t.group && t.id==id){t.status=Status::Closed;}
            }
            NetEvent::AvatarProfile(p)=>for t in self.threads.iter_mut().filter(|t|!t.group && t.id==p.id){
                t.picture=p.sl_image;
            },
            NetEvent::GroupProfile(p)=>for t in self.threads.iter_mut().filter(|t|t.group && t.id==p.id){
                t.picture=p.insignia;t.name=clean(&p.name);
            },
            NetEvent::InstantMessage(im) if im.dialog==0 && !im.from_group && im.to_agent_id==self.me=>{
                if let Some(t)=self.find(im.from_agent_id,false,&im.from_name){t.add(im.from_agent_id,&sender(&im.from_name),&im.message);}
            }
            NetEvent::SessionInvite(inv)=>{
                if let Some(t)=self.find(inv.session,true,&inv.session_name){
                    if t.status!=Status::Ready {t.status=Status::Invite;}
                    t.add(inv.from,&sender(&inv.from_name),&inv.message);
                }
            }
            NetEvent::InstantMessage(im) if im.dialog==17=>{
                let mine=im.from_agent_id==self.me;
                if let Some(t)=self.find(im.session_id,true,""){
                    t.status=Status::Ready;
                    let by=if mine{String::new()}else{sender(&im.from_name)};
                    t.add(if mine{Uuid::nil()}else{im.from_agent_id},&by,&im.message);
                }
            }
            NetEvent::SessionStarted{temp_session,session,success,..}=>{
                if let Some(t)=self.threads.iter_mut().find(|t|t.group && (t.id==temp_session || t.id==session)){
                    t.status=if success && t.id==session{Status::Ready}else{Status::Failed};
                }
            }
            NetEvent::ChatSessionReply{method:SessionMethod::AcceptInvitation,session,result,..}=>{
                if let Some(t)=self.threads.iter_mut().find(|t|t.group && t.id==session){
                    t.status=if result.is_some(){Status::Ready}else{Status::Invite};
                }
            }
            NetEvent::SessionClosed{session,..}|NetEvent::SessionError{session,..}=>{
                if let Some(t)=self.threads.iter_mut().find(|t|t.group && t.id==session){t.status=Status::Failed;}
            }
            _=>{}
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn incoming_dialogs_are_isolated_and_preview_follows_latest(){
        let me=Uuid::from_u128(88);
        let peer=Uuid::from_u128(77);
        let mut inbox=Inbox{me,..Default::default()};
        let im=|dialog,text:String|NetEvent::InstantMessage(aurora_net::InstantMessage{
            from_agent_id:peer,from_name:"Peer".into(),to_agent_id:me,dialog,
            session_id:Uuid::from_u128(33),message:text,offline:false,from_group:false,
            binary_bucket:Vec::new(),timestamp:0});
        inbox.event(im(4,"offer".into()));
        assert!(inbox.tabs().is_empty());
        for n in 0..100{inbox.event(im(0,n.to_string()));}
        assert_eq!(inbox.history(0).lines().count(),80);
        assert_eq!(inbox.tail(0,3),"Peer\t97\nPeer\t98\nPeer\t99");
        assert!(matches!(inbox.next_profile(),Some(NetCommand::RequestProfile(id)) if id==peer));
        assert!(inbox.next_profile().is_none());
        inbox.event(im(17,"group".into()));
        assert_eq!(inbox.history(1),"Peer\tgroup");
        assert!(!inbox.history(0).contains("group"));
    }
    #[test]
    fn direct_ims_are_bound_to_a_known_peer(){
        let mut inbox=Inbox::default();
        let mut commands=VecDeque::new();
        let a=Uuid::from_u128(1);
        let key=format!("d{a}");
        assert!(!inbox.command(12,&key,"",&mut commands));
        assert!(inbox.command(12,&key,&format!("Person\t5\t{a}"),&mut commands));
        assert!(!inbox.command(13,"local\tprivate","",&mut commands));
        assert!(inbox.command(13,&format!("{key}\thello"),"",&mut commands));
        assert!(matches!(commands.pop_front(),Some(NetCommand::SendIm{to,..}) if to==a));
        assert_eq!(inbox.history(0),"\thello");
    }
    #[test]
    fn group_invitation_waits_for_join_and_never_becomes_direct(){
        let mut i=Inbox::default();
        let mut q=VecDeque::new();
        let session=Uuid::from_u128(42);
        i.event(NetEvent::SessionInvite(aurora_net::SessionInvite{session,from:Uuid::from_u128(3),
            from_name:"A".into(),message:"test\nrow".into(),session_name:"Team".into(),offline:false,timestamp:1}));
        let key=format!("g{session}");
        assert_eq!(i.history(0),"A\ttestrow");
        assert!(i.command(12,&key,"",&mut q));
        assert!(matches!(q.pop_front(),Some(NetCommand::ChatSession{session:s,..}) if s==session));
        assert!(!i.command(13,&format!("{key}\treply"),"",&mut q));
        i.event(NetEvent::SessionStarted{temp_session:session,session,success:true,error:String::new(),agents:vec![]});
        assert!(i.command(13,&format!("{key}\treply"),"",&mut q));
        assert!(matches!(q.pop_front(),Some(NetCommand::SendImDialog{dialog:17,id,..}) if id==session));
    }
}
