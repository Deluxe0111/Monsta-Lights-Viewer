//! Mobile inventory. Retain the login folder index, one open folder and COF links.
use aurora_net::{AttachRequest,NetCommand,NetEvent,inventory::{InvFolder,InvItem,FolderContents,operations::{Mutation,Operation}},outfits::OutfitLink};
use crate::{menu::clean,rlv::Rlva};
use std::{collections::{HashMap,VecDeque},time::Instant};
use uuid::Uuid;

const PAGE:usize=40;
#[derive(Default)]
pub struct Bag {
    owner:Uuid, root:Uuid, current:Uuid, cof:Uuid,
    folders:HashMap<Uuid,InvFolder>,
    items:HashMap<Uuid,InvItem>,
    links:HashMap<Uuid,Uuid>,
    version:Option<i32>,
    selected:Option<InvItem>,
    resolving:Option<Uuid>,
    loading:Option<Instant>,
    editing:Option<(Uuid,InvItem,bool,Instant)>,
    query:String, offset:usize, status:u8,
    pub panel:String,
}

impl Bag {
    pub fn init(&mut self,owner:Uuid,root:Uuid,folders:Vec<InvFolder>){
        self.owner=owner;
        self.root=root;
        self.current=root;
        self.cof=folders.iter().find(|f|f.type_default==46).map(|f|f.id).unwrap_or_default();
        self.folders=folders.into_iter().map(|f|(f.id,f)).collect();
    }
    pub fn destination(&self,asset:i32)->Uuid{
        let kind=match asset {5|6|7|10|13|20|21|0..=3|56|57=>asset, _=>return self.root};
        self.folders.values().find(|f|f.type_default==kind && f.parent==self.root)
            .map(|f|f.id).unwrap_or(self.root)
    }
    fn safe_parent(&self,mut id:Uuid)->bool{
        for _ in 0..128 {
            if id==self.root{return true}
            let Some(f)=self.folders.get(&id) else{return false};
            if matches!(f.type_default,14|16|46){return false}
            id=f.parent;
        }
        false
    }
    fn action(&self,i:&InvItem)->u8{
        if i.owner!=self.owner || i.group_owned || i.id.is_nil() || !self.safe_parent(i.parent){return 0}
        if i.asset_type==3 && !i.asset_id.is_nil(){return 57}
        if self.version.is_none() || self.editing.is_some() || self.loading.is_some(){return 0}
        if i.asset_type!=5 && !(i.asset_type==6 && i.flags&0x200000==0){return 0}
        if self.links.contains_key(&i.id){56}else{55}
    }
    fn paint(&mut self){
        let name=self.folders.get(&self.current).map(|f|clean(&f.name)).unwrap_or_default();
        let mut rows=Vec::new();
        let searching=!self.query.is_empty();
        if let Some(i)=&self.selected {
            rows.push((2,clean(&i.name),i.id,i.asset_type,self.action(i),clean(&i.desc)));
        }else{
            for f in self.folders.values(){
                if f.id!=self.root && if searching {f.name.to_lowercase().contains(&self.query)}else{f.parent==self.current}{
                    rows.push((0,clean(&f.name),f.id,0,0,String::new()));
                }
            }
            for i in self.items.values(){
                if !searching || i.name.to_lowercase().contains(&self.query){
                    let target=if i.asset_type==24{i.asset_id}else{i.id};
                    rows.push((1,clean(&i.name),i.id,i.asset_type,u8::from(self.links.contains_key(&target)),String::new()));
                }
            }
            rows.sort_unstable();
        }
        let start=if self.selected.is_some(){0}else{
            self.offset=self.offset.min(rows.len().saturating_sub(1)/PAGE*PAGE);
            self.offset
        };
        let state=if self.editing.is_some(){3}else if self.loading.is_some(){1}else{self.status};
        let mut panel=format!("{state}\t{name}\t{}\t{}\t{}\t{}",self.offset,rows.len(),self.query,u8::from(self.current!=self.root));
        for (k,n,id,ty,action,desc) in rows.into_iter().skip(start).take(PAGE){
            panel.push_str(&format!("\n{k}\t{id}\t{ty}\t{action}\t{n}\t{desc}"));
        }
        self.panel=panel;
    }
    fn open(&mut self,id:Uuid,q:&mut VecDeque<NetCommand>)->bool{
        if id.is_nil() || (id!=self.root && !self.folders.contains_key(&id)){return false}
        self.current=id;
        self.selected=None;
        self.resolving=None;
        self.query.clear();
        self.offset=0;
        self.items.clear();
        self.status=0;
        self.loading=Some(Instant::now());
        let mut folders=vec![id];
        if self.cof!=id && !self.cof.is_nil(){folders.push(self.cof)}
        if self.editing.is_none(){self.version=None;}
        q.push_back(NetCommand::FetchInventory{folders,owner:self.owner,library:false});
        self.paint();
        true
    }
    fn snapshot(&mut self,f:&FolderContents){
        if f.owner_id!=self.owner || f.version<0{return}
        if f.folder_id==self.cof {
            if self.version.is_some_and(|v|v>f.version){return}
            self.version=Some(f.version);
            self.links=f.items.iter().filter(|i|i.parent==self.cof && i.asset_type==24 && !i.asset_id.is_nil() && !i.id.is_nil())
                .map(|i|(i.asset_id,i.id)).collect();
        }
        if f.folder_id==self.current {
            if self.resolving.is_none(){self.loading=None;}
            self.status=0;
            for folder in &f.folders {
                if folder.parent==self.current {self.folders.insert(folder.id,folder.clone());}
            }
            self.items=f.items.iter().filter(|i|i.parent==self.current && !i.id.is_nil()).map(|i|(i.id,i.clone())).collect();
        }
        if f.folder_id==self.current || f.folder_id==self.cof{self.paint()}
    }
    pub fn expire(&mut self){
        if self.loading.is_some_and(|t|t.elapsed().as_secs()>30) || self.editing.as_ref().is_some_and(|e|e.3.elapsed().as_secs()>45){
            self.loading=None;
            self.resolving=None;
            if self.editing.take().is_some(){self.version=None;}
            self.status=2;
            self.paint();
        }
    }
    pub fn command(&mut self,k:i32,value:&str,r:&Rlva,q:&mut VecDeque<NetCommand>)->bool{
        if r.has("showinv") || self.owner.is_nil(){return false}
        let id=Uuid::parse_str(value).unwrap_or_default();
        match k {
            50=>return self.open(self.current,q),
            51=>return self.open(id,q),
            52=>{
                if self.selected.take().is_some() || self.resolving.take().is_some(){self.loading=None;}
                else if !self.query.is_empty(){self.query.clear();self.offset=0;}
                else if self.current!=self.root{
                    let parent=self.folders.get(&self.current).map(|f|f.parent).unwrap_or(self.root);
                    return self.open(parent,q)
                }else{return false}
            }
            53=>{
                let Some(i)=self.items.get(&id) else{return false};
                if i.asset_type==25{return self.open(i.asset_id,q)}
                if i.asset_type==24 && !i.asset_id.is_nil(){
                    self.resolving=Some(i.asset_id);
                    self.loading=Some(Instant::now());
                    q.push_back(NetCommand::FetchItems{owner:self.owner,items:vec![i.asset_id]});
                }else{self.selected=Some(i.clone());}
            }
            54=>{
                self.selected=None;
                if self.resolving.take().is_some(){self.loading=None;}
                self.query=clean(value.trim()).to_lowercase();
                self.offset=0;
            }
            55|56=>{
                let Some(i)=self.selected.as_ref() else{return false};
                let add=k==55;
                if id!=i.id || self.action(i)!=k as u8 || !allowed(r,i,add){return false}
                let operation=if add {
                    Operation::Links{parent:self.cof,links:vec![OutfitLink{
                        target:i.id,name:i.name.clone(),desc:String::new(),folder:false,inv_type:i.inv_type,
                    }]}
                }else{
                    // Remove the COF link only. Never issue a delete for the original.
                    let Some(&link)=self.links.get(&id) else{return false};
                    if link==id || link.is_nil(){return false}
                    Operation::Delete{id:link,folder:false}
                };
                let request=Uuid::new_v4();
                self.editing=Some((request,i.clone(),add,Instant::now()));
                q.push_back(NetCommand::EditInventory{request,change:Mutation{
                    operations:vec![operation],refresh:vec![self.cof],..Default::default()
                }});
            }
            57=>{
                let Some(i)=&self.selected else{return false};
                let cmd=NetCommand::TeleportLandmark(i.asset_id);
                if i.id!=id || self.action(i)!=57 || !r.permit(&cmd){return false}
                q.push_back(cmd);
            }
            58=>self.offset=if value=="+"{self.offset+PAGE}else{self.offset.saturating_sub(PAGE)},
            59=>return self.open(if value=="cof"{self.cof}else{self.root},q),
            _=>return false,
        }
        self.paint();
        true
    }
    pub fn event(&mut self,e:&NetEvent,r:&Rlva,q:&mut VecDeque<NetCommand>){
        match e {
            NetEvent::InventoryContents(list)=>for f in list{self.snapshot(f)},
            NetEvent::InventoryUpdated{folders,items}=>{
                for f in folders {self.folders.insert(f.id,f.clone());}
                for i in items {
                    if i.owner==self.owner && i.parent==self.current {self.items.insert(i.id,i.clone());}
                }
                self.paint();
            }
            NetEvent::InventoryItems(items)=>{
                if let Some(i)=items.iter().find(|i|Some(i.id)==self.resolving && i.owner==self.owner){
                    self.selected=Some(i.clone());
                    self.resolving=None;
                    self.loading=None;
                    self.status=0;
                    self.paint();
                }
            }
            NetEvent::InventoryFetchFailed{folders}=>{
                if folders.contains(&self.cof){self.version=None;}
                if folders.contains(&self.current) || folders.contains(&self.cof){
                    self.loading=None;self.status=2;self.paint();
                }
            }
            NetEvent::InventoryItemsFailed{items}|NetEvent::InventoryItemsMissing{items}
                if self.resolving.is_some_and(|id|items.contains(&id))=>{
                    self.resolving=None;self.loading=None;self.status=2;self.paint();
                }
            NetEvent::InventoryEdited{request,result} if self.editing.as_ref().is_some_and(|p|p.0==*request)=>{
                let Some((_,i,add,_))=self.editing.take() else{return};
                let read=result.as_ref().ok().and_then(|reply|reply.contents.iter().find(|f|
                    f.folder_id==self.cof && f.owner_id==self.owner && f.version>=0 && Some(f.version)>=self.version));
                self.version=None;
                if let Some(f)=read {self.snapshot(f);}
                if let Some(cof_version)=self.version && self.links.contains_key(&i.id)==add && allowed(r,&i,add){
                    if i.asset_type==6 {
                        if add {
                            q.push_back(NetCommand::RezAttachments(vec![AttachRequest{
                                item_id:i.id,owner_id:self.owner,point:0,add:true,flags:i.flags,group_mask:i.group_mask,
                                everyone_mask:i.everyone_mask,next_owner_mask:i.next_owner_mask,name:i.name,desc:i.desc,
                            }]));
                        }else{q.push_back(NetCommand::DetachAttachments(vec![i.id]));}
                    }
                    q.push_back(NetCommand::RequestServerAppearance{cof_version});
                    self.status=4;
                }else{self.status=2;}
                self.paint();
            }
            _=>{}
        }
    }
}

fn allowed(r:&Rlva,i:&InvItem,add:bool)->bool{
    let locked=|name|r.rules_for(name,Uuid::nil()).next().is_some();
    !r.has("showinv") && match (i.asset_type,add){
        (6,true)=>!locked("addattach"),
        (6,false)=>!locked("detach") && !locked("remattach"),
        (5,true)=>!locked("addoutfit"),
        (5,false)=>!locked("remoutfit"),
        _=>false,
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn id(n:u128)->Uuid{Uuid::from_u128(n)}
    fn setup()->Bag{
        let mut b=Bag::default();
        b.init(id(1),id(2),vec![InvFolder{id:id(3),parent:id(2),type_default:46,name:"Current Outfit".into(),..Default::default()}]);
        b.selected=Some(InvItem{id:id(4),parent:id(2),owner:id(1),asset_type:6,inv_type:6,..Default::default()});
        b.version=Some(9);
        b
    }
    #[test]
    fn only_delete_the_current_outfit_link(){
        let mut b=setup();
        let mut q=VecDeque::new();
        b.links.insert(id(4),id(5));
        assert!(b.command(56,&id(4).to_string(),&Rlva::default(),&mut q));
        assert!(!b.command(56,&id(4).to_string(),&Rlva::default(),&mut q));
        let Some(NetCommand::EditInventory{change,..})=q.pop_front() else{panic!()};
        assert!(matches!(change.operations.as_slice(),[Operation::Delete{id:link,folder:false}] if *link==id(5)));
        assert_eq!(change.refresh,vec![id(3)]);
        assert!(q.is_empty());
    }
    #[test]
    fn no_rez_without_confirmation(){
        let mut b=setup();
        let mut q=VecDeque::new();
        let r=Rlva::default();
        assert!(!b.command(55,&id(7).to_string(),&r,&mut q));
        assert!(b.command(55,&id(4).to_string(),&r,&mut q));
        let Some(NetCommand::EditInventory{request,..})=q.pop_front() else{panic!()};
        b.event(&NetEvent::InventoryEdited{request,result:Err(String::new())},&r,&mut q);
        assert!(q.is_empty() && b.version.is_none());
    }
    #[test]
    fn browsing_filters_foreign_replies_and_searches_folder_index(){
        let mut b=setup();
        let mut q=VecDeque::new();
        let r=Rlva::default();
        assert!(b.command(50,"",&r,&mut q));
        b.snapshot(&FolderContents{folder_id:id(2),owner_id:id(9),version:1,folders:vec![],items:vec![InvItem::default()]});
        assert!(b.loading.is_some());
        assert!(b.command(54,"OUTFIT",&r,&mut q));
        assert!(b.panel.contains("Current Outfit"));
        assert!(!b.command(51,&id(9).to_string(),&r,&mut q));
    }
}
