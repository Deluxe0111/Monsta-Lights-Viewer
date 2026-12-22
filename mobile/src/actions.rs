//! Session-only requests. UI answers reference opaque IDs, never row indices.
use crate::{menu::{Menu,clean},rlv::Rlva};
use aurora_net::{NetEvent,NetCommand,control};
use std::{collections::{HashMap,VecDeque},time::{Duration,Instant}};
use uuid::Uuid;

#[derive(PartialEq)]
enum Kind {
    Social(u8,Uuid,Uuid,bool),
    Inventory(u8,Uuid,Uuid,u8),
    Script(Uuid,Uuid,i32,u64,bool),
}
struct Request {
    token:Uuid,
    kind:Kind,
    name:String,
    detail:String,
    at:Instant,
}
impl Request {
    fn live(&self)->bool{
        self.at.elapsed().as_secs()<match self.kind {
            Kind::Social(38,..)|Kind::Inventory(..)=>3600,
            Kind::Social(..)=>120,
            Kind::Script(..)=>60,
        }
    }
}
#[derive(Default)]
pub struct Actions {
    pub friends:HashMap<Uuid,bool>,
    pub cards:Uuid,
    pub agent_name:String,
    pending:VecDeque<Request>,
    history:VecDeque<(Uuid,u8,String)>,
    balance:Option<i32>,
    cancellable:bool,
    flying:bool,
    vertical:Option<(Instant,u32)>,
}

fn offer(to:Uuid)->NetCommand {
    NetCommand::OfferTeleport{to:vec![to],message:String::new()}
}
fn dialog(to:Uuid,dialog:u8,id:Uuid)->NetCommand {
    NetCommand::SendImDialog{to,dialog,id,message:String::new(),bucket:vec![0]}
}
// Only controls, animations, attach, camera tracking/control, teleport and AO.
// Experiences need a separate UI for their persistent grants.
fn grantable(bits:i32,experience:bool,r:&Rlva)->bool{
    bits>0 && bits & !(4|16|32|1024|2048|4096|16384)==0 && !experience
        && (bits&4096==0 || !(r.has("tploc")||r.has("tplocal")||r.has("unsit")))
        && (bits&32==0 || !(r.has("detach")||r.has("remattach")||r.has("addattach")))
}
impl Actions {
    pub fn crossing(&mut self){
        self.pending.retain(|p|matches!(p.kind,Kind::Social(..)|Kind::Inventory(..)) && p.live());
        self.vertical=None;
        self.cancellable=false;
    }
    pub fn flags(&mut self,blocked:bool)->u32 {
        if blocked {self.flying=false;self.vertical=None;}
        if !self.flying{return 0}
        control::FLY | self.vertical.filter(|(t,_)|t.elapsed()<Duration::from_millis(600))
            .map_or(0,|(_,flag)|flag|control::FAST_UP)
    }
    fn record(&mut self,id:Uuid,code:u8,msg:&str){
        if !id.is_nil() && self.history.iter().any(|h|h.0==id){return}
        self.history.push_front((id,code,clean(msg)));
        self.history.truncate(40);
    }
    fn push(&mut self,kind:Kind,name:&str,detail:&str){
        self.pending.retain(|p|p.live());
        if let Kind::Script(task,item,..)=kind {
            self.pending.retain(|p|!matches!(p.kind,Kind::Script(a,b,..) if a==task && b==item));
        }
        if self.pending.len()>=32 || self.pending.iter().any(|p|p.kind==kind){return}
        self.pending.push_back(Request{token:Uuid::new_v4(),kind,name:clean(name),detail:clean(detail),at:Instant::now()});
    }
    pub fn event(&mut self,e:&NetEvent){
        let nil=Uuid::nil();
        match e {
            NetEvent::FriendsOnline{ids,online}=>for id in ids {
                if !id.is_nil() && (self.friends.len()<5000 || self.friends.contains_key(id)){
                    self.friends.insert(*id,*online);
                }
            },
            NetEvent::FriendshipTerminated(id)=>{self.friends.remove(id);}
            NetEvent::Balance(n)=>self.balance=Some(*n),
            NetEvent::MoneyTransaction{id,success,amount,description,..}=>
                self.record(*id,if *success{5}else{6},&format!("L$ {amount}  {description}")),
            NetEvent::Alert{message}=>self.record(nil,7,message),
            NetEvent::TeleportStarted{flags}|NetEvent::TeleportProgress{flags,..}=>self.cancellable=flags&(1<<11)==0,
            NetEvent::TeleportLocal{flying}|NetEvent::TeleportFinished{flying,..}=>{
                self.cancellable=false;
                self.flying=*flying;
            }
            NetEvent::TeleportFailed{reason}=>{self.cancellable=false;self.record(nil,8,reason);}
            NetEvent::ScriptQuestion{task_id,item_id,object_name,owner_name,questions,region,experience}
                if !task_id.is_nil() && !item_id.is_nil() && *questions!=0=>
                self.push(Kind::Script(*task_id,*item_id,*questions,*region,!experience.is_nil()),object_name,owner_name),
            NetEvent::InstantMessage(i) if !i.from_group && !i.from_agent_id.is_nil()=>{
                let id=i.from_agent_id;
                match i.dialog {
                    4|9 if !i.session_id.is_nil() && i.binary_bucket.len()==if i.dialog==4{17}else{1}=>
                        self.push(Kind::Inventory(i.dialog,id,i.session_id,i.binary_bucket[0]),&i.from_name,&i.message),
                    22|26|38 if (i.dialog==26 || !i.session_id.is_nil()) && (!i.offline || i.dialog==38)=>
                        self.push(Kind::Social(i.dialog,id,i.session_id,i.offline),&i.from_name,&i.message),
                    39=>{self.friends.entry(id).or_insert(false);self.record(nil,9,&i.from_name);}
                    40=>self.record(nil,10,&i.from_name),
                    23=>self.record(nil,11,&i.from_name),
                    _=>{}
                }
            }
            _=>{}
        }
    }
}

impl Menu {
    pub fn action_panel(&self,page:i32)->String {
        let a=&self.actions;
        let r=&self.rlv;
        let mut rows=Vec::new();
        match page {
            16=>{
                for (&id,&online) in &a.friends {
                    let name=self.inbox.names.label(id,&id.to_string());
                    rows.push(format!("{name}\t{}\t{id}",u8::from(online)));
                }
                rows.sort_by_key(|s|(!s.contains("\t1\t"),s.to_lowercase()));
            }
            17=>{
                if let Some(n)=a.balance{rows.push(format!("0\tL$ {n}"))}
                for p in a.pending.iter().filter(|p|p.live()){
                    let (code,bits,ok,detail)=match p.kind {
                        Kind::Social(d,id,_,_)=>(
                            match d{22=>1,26=>2,_=>3},0,self.social_allowed(d,id),
                            if r.has("showloc") || !r.allows_im("recvim",id){""}else{p.detail.as_str()}),
                        Kind::Inventory(_,from,_,ty)=>(12,0,!self.bag.destination(ty as i32).is_nil() && !r.has("showinv") && !r.has("recvshare"),
                            if r.has("showinv") || r.has("showloc") || !r.allows_im("recvim",from){""}else{p.detail.as_str()}),
                        Kind::Script(_,_,bits,_,exp)=>(4,bits,grantable(bits,exp,r),p.detail.as_str()),
                    };
                    rows.push(format!("{code}\t{}\t{}\t{bits}\t{}\t{detail}",p.token,if !ok && (code==1 || code==2) && self.teleport!=1 {2}else{u8::from(ok)},p.name));
                }
                if !r.has("showloc"){
                    for (_,code,msg) in &a.history {rows.push(format!("{code}\t{msg}"))}
                }
            }
            18=>return a.pending.iter().filter(|p|p.live()).count().to_string(),
            19=>return format!("{}{}",u8::from(a.flying),if self.teleport==1 && a.cancellable{"+"}else{""}),
            20=>{
                for (id,(name,_)) in &self.inbox.groups {
                    rows.push(format!("{name}\t{}\t{id}",u8::from(self.ui.group==*id)));
                }
                rows.sort();
            }
            _=>{}
        }
        rows.join("\n")
    }
    fn social_allowed(&self,d:u8,id:Uuid)->bool{
        let r=&self.rlv;
        match d {
            22=>self.teleport!=1 && r.allows("tplure",&id.to_string()) && !(r.seated && r.has("unsit")),
            26=>r.allows("tprequest",&id.to_string()) && r.permit(&offer(id)),
            38=>!self.actions.cards.is_nil(),
            _=>false
        }
    }
    pub fn action_command(&mut self,k:i32,value:&str)->bool{
        let r=&self.rlv;
        let a=&self.actions;
        let mut remove=None;
        let cmd=match k {
            30..=32=>{
                let Ok(id)=Uuid::parse_str(value) else{return false};
                let friend=a.friends.contains_key(&id);
                if id.is_nil() || id==self.inbox.me || (!friend && (r.has("shownearby") ||
                    !self.people.lines().any(|s|s.split('\t').nth(2)==Some(value)))){return false}
                match k {
                    30=>offer(id),
                    31=>dialog(id,26,Uuid::nil()),
                    32 if !friend && !a.cards.is_nil()=>dialog(id,38,a.cards),
                    _=>return false
                }
            }
            33|34=>{
                let Ok(token)=Uuid::parse_str(value) else{return false};
                let Some(index)=a.pending.iter().position(|p|p.token==token && p.live()) else{return false};
                remove=Some(index);
                let accept=k==33;
                match a.pending[index].kind {
                    Kind::Inventory(d,to,id,ty)=>{
                        let dest=self.bag.destination(ty as i32);
                        if accept && (dest.is_nil() || r.has("showinv") || r.has("recvshare")){return false}
                        NetCommand::SendImDialog{to,id,dialog:d+if accept{1}else{2},message:String::new(),
                            bucket:if accept{dest.as_bytes().to_vec()}else{vec![0]}}
                    }
                    Kind::Script(task_id,item_id,bits,region,exp)=>{
                        if accept && !grantable(bits,exp,r){return false}
                        NetCommand::ScriptAnswer{task_id,item_id,region,questions:if accept{bits}else{0}}
                    }
                    Kind::Social(d,from,transaction,offline)=>{
                        if accept && !self.social_allowed(d,from){
                            if matches!(d,22|26) && self.teleport!=1 {self.blocked="tp";}
                            return false
                        }
                        let folder=a.cards;
                        match (d,accept) {
                            (22,true)=>NetCommand::AcceptLure{lure_id:transaction,godlike:false},
                            (26,true)=>offer(from),
                            (22|26,false)=>dialog(from,23,transaction),
                            (38,_) if offline=>NetCommand::AnswerOfflineFriendship{from,transaction,folder,accept,agent_name:a.agent_name.clone()},
                            (38,true)=>NetCommand::AcceptFriendship{transaction,folder},
                            (38,false)=>NetCommand::DeclineFriendship{transaction},
                            _=>return false
                        }
                    }
                }
            }
            35=>NetCommand::OneShotControl(control::STAND_UP),
            36=>NetCommand::OneShotControl(control::SIT_ON_GROUND),
            37 if !a.flying && !r.has("jump") && !r.seated=>NetCommand::OneShotControl(control::UP_POS|control::FAST_UP),
            38 if a.flying || !(r.has("fly") || r.seated)=>{
                self.actions.flying=!a.flying;
                self.actions.vertical=None;
                return true
            }
            39|40 if a.flying && !r.has("fly")=>{
                self.actions.vertical=Some((Instant::now(),if k==39{control::UP_POS}else{control::UP_NEG}));
                return true
            }
            41 if self.teleport!=1=>NetCommand::TeleportHome,
            42=>{
                let Ok(id)=Uuid::parse_str(value) else{return false};
                if !id.is_nil() && !self.inbox.groups.contains_key(&id){return false}
                NetCommand::ActivateGroup(id)
            }
            43=>{self.actions.history.clear();return true}
            44=>NetCommand::ForceScriptControlRelease,
            45 if self.teleport==1 && a.cancellable=>{
                self.actions.cancellable=false;
                NetCommand::TeleportCancel
            }
            _=>return false
        };
        if !r.permit(&cmd){if matches!(k,30|31|41){self.blocked="tp";}return false}
        if matches!(cmd,NetCommand::AcceptLure{..}|NetCommand::TeleportHome){self.teleport=1}
        if let Some(index)=remove{self.actions.pending.remove(index);}
        self.commands.push_back(cmd);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inventory_offers_require_one_explicit_answer(){
        let mut m=Menu::default();
        let root=Uuid::from_u128(1);
        let sender=Uuid::from_u128(2);
        let txn=Uuid::from_u128(3);
        m.bag.init(Uuid::from_u128(4),root,vec![]);
        for (d,k,answer) in [(4,33,5),(9,34,11)]{
            m.actions.push(Kind::Inventory(d,sender,txn,6),"Giver","Box");
            let key=m.actions.pending[0].token.to_string();
            assert!(m.commands.is_empty());
            assert!(m.command(k,&key));
            assert!(!m.command(k,&key));
            let Some(NetCommand::SendImDialog{dialog,bucket,id,to,..})=m.commands.pop_front() else{panic!()};
            assert_eq!((dialog,id,to),(answer,txn,sender));
            if k==33{assert_eq!(bucket,root.as_bytes().to_vec());}
        }
    }
    #[test]
    fn permissions_are_scoped_and_single_use(){
        let mut m=Menu::default();
        let task=Uuid::from_u128(1);
        let item=Uuid::from_u128(2);
        let ask=|bits|Kind::Script(task,item,bits,42,false);
        m.actions.push(ask(16),"Chair\t1","A\nB");
        let old=m.actions.pending[0].token.to_string();
        m.actions.push(ask(2),"Vendor","Owner");
        let token=m.actions.pending[0].token.to_string();
        assert!(!m.command(33,&old));
        assert!(!m.command(33,&token));
        assert!(m.command(34,&token));
        assert!(!m.command(34,&token));
        assert!(matches!(m.commands.pop_front(),Some(NetCommand::ScriptAnswer{questions:0,region:42,..})));
        m.actions.push(ask(16),"Chair\t1","A\nB");
        assert_eq!(m.snapshot(17).split('\t').count(),6);
        assert!(m.command(33,&m.actions.pending[0].token.to_string()));
        assert!(matches!(m.commands.pop_front(),Some(NetCommand::ScriptAnswer{questions:16,region:42,..})));
        m.actions.push(ask(16),"Chair","Owner");
        m.actions.crossing();
        assert_eq!(m.snapshot(18),"0");
    }
    #[test]
    fn teleport_request_can_have_null_session_and_cancellation_is_gated(){
        let mut m=Menu::default();
        let id=Uuid::from_u128(3);
        m.actions.event(&NetEvent::InstantMessage(aurora_net::InstantMessage{
            from_agent_id:id,from_name:"Resident".into(),to_agent_id:Uuid::from_u128(4),
            dialog:26,session_id:Uuid::nil(),message:String::new(),offline:false,from_group:false,
            binary_bucket:vec![],timestamp:0,
        }));
        assert!(m.command(33,&m.actions.pending[0].token.to_string()));
        assert!(matches!(m.commands.pop_front(),Some(NetCommand::OfferTeleport{to,..}) if to==[id]));
        m.teleport=1;
        m.actions.event(&NetEvent::TeleportStarted{flags:1<<11});
        assert!(!m.command(45,""));
        m.actions.event(&NetEvent::TeleportStarted{flags:0});
        assert!(m.command(45,""));
        assert!(!m.command(45,""));
    }
    #[test]
    fn friends_and_travel_are_validated(){
        let mut m=Menu::default();
        let id=Uuid::from_u128(1);
        assert!(!m.command(30,&id.to_string()));
        m.actions.event(&NetEvent::FriendsOnline{ids:vec![id],online:true});
        assert!(m.command(30,&id.to_string()));
        assert!(m.command(12,&format!("d{id}")));
        m.actions.push(Kind::Social(22,id,id,false),"Resident","Offer");
        assert!(m.command(33,&m.actions.pending[0].token.to_string()));
        assert!(!m.command(41,""));
        assert!(m.command(38,""));
        assert!(m.command(39,""));
        assert_ne!(m.actions.flags(false)&control::UP_POS,0);
        assert_eq!(m.actions.flags(true),0);
    }
}
