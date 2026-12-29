//! Session-only inventory and saved outfits. Original items and folder links have distinct IDs.
use aurora_net::outfits::OutfitMutation;
use aurora_llsd::llsd_map;
use std::collections::HashSet;

#[derive(Default)]
struct Wear {
    target:Vec<OutfitLink>,
    before:Vec<OutfitLink>,
    originals:HashMap<Uuid,InvItem>,
    pending:HashSet<Uuid>,
    replace:bool,
    request:Uuid,
    version:i32,
}
fn link(i:&InvItem)->OutfitLink{
    OutfitLink{target:i.asset_id,name:i.name.clone(),desc:i.desc.clone(),folder:i.asset_type==25,inv_type:i.inv_type}
}
fn attachment(i:&InvItem,point:u8)->AttachRequest {
    AttachRequest{item_id:i.id,owner_id:i.owner,point,add:true,flags:i.flags,group_mask:i.group_mask,
        everyone_mask:i.everyone_mask,next_owner_mask:i.next_owner_mask,name:i.name.clone(),desc:i.desc.clone()}
}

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
    outfits:Uuid, wardrobe:bool, filter:i32, sort:u8,
    source:Uuid, point:u8, picked:Option<InvItem>,
    current_links:Vec<OutfitLink>,
    saving:Option<(Uuid,Instant)>, wear:Option<Wear>,
    expanded:HashSet<Uuid>, children:HashMap<Uuid,InvItem>,
    metadata:HashMap<Uuid,(Uuid,bool)>,
    tree:u64, scan:Vec<Uuid>, waiting:HashSet<Uuid>, hits:HashMap<Uuid,InvItem>,
    scanning:Option<Instant>, searched:bool,
    pub previews:HashMap<Uuid,Vec<u8>>,
    pub visible:HashMap<Uuid,Uuid>,
    active:bool,
    pub panel:String,
}

impl Bag {
    pub fn init(&mut self,owner:Uuid,root:Uuid,folders:Vec<InvFolder>){
        self.owner=owner;
        self.root=root;
        self.current=root;self.filter=-1;
        self.cof=folders.iter().find(|f|f.type_default==46).map(|f|f.id).unwrap_or_default();
        self.outfits=folders.iter().find(|f|f.type_default==48).map(|f|f.id).unwrap_or_default();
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
        if self.version.is_none() || self.status==2 || self.saving.is_some() || self.editing.is_some() || self.loading.is_some(){return 0}
        if i.asset_type==13 && !self.links.contains_key(&i.id){return 85}
        if i.asset_type!=5 && !(i.asset_type==6 && i.flags&0x200000==0){return 0}
        if self.links.contains_key(&i.id){56}else{55}
    }
    fn outfit(&self,id:Uuid)->bool{
        !self.outfits.is_nil() && self.folders.get(&id).is_some_and(|f|f.type_default==47 && self.safe_parent(id))
    }
    fn path(&self,mut id:Uuid)->String{
        let mut parts=Vec::new();
        for _ in 0..32 {
            let Some(f)=self.folders.get(&id) else{break};
            parts.push(clean(&f.name));
            if id==self.root {break}
            id=f.parent;
        }
        parts.reverse();
        parts.join("  ›  ")
    }
    fn accepts(&self,i:&InvItem)->bool{
        let target=if i.asset_type==24{i.asset_id}else{i.id};
        let ty=if i.asset_type==24{match i.inv_type {17=>6,18=>5,19=>20,20=>21,t=>t}}else{i.asset_type};
        match self.filter{
            -1=>true,-2=>self.links.contains_key(&target),-3=>i.favorite,
            24=>matches!(i.asset_type,24|25),
            n=>n==ty,
        }
    }
    fn paint(&mut self){
        let gallery=self.wardrobe && self.current==self.outfits;
        let saved=self.outfit(self.current);
        let mut rows=Vec::new();
        let searching=!self.query.is_empty();
        let tree=!self.wardrobe && !searching && self.current!=self.cof && !saved;
        let mut levels=HashMap::new();
        if let Some(i)=&self.selected {
            let info=format!("{}\t{}\t{}\t{}\t{}\t{}",clean(&i.desc),self.path(i.parent),i.created_at,
                u8::from(i.favorite),u8::from(self.source!=i.id && saved),u8::from(i.owner==self.owner && !i.group_owned && self.safe_parent(i.parent)));
            rows.push((2,clean(&i.name),i.id,i.asset_type,self.action(i),info,i.created_at,i.thumbnail));
        }else{
            for f in self.folders.values(){
                if f.id==self.root || (searching && !f.name.to_lowercase().contains(&self.query)){continue}
                if if gallery {self.outfit(f.id) || (f.parent==self.outfits && f.type_default!=47)}
                    else if searching {!self.wardrobe && self.filter == -1}
                    else {f.parent==self.current || (tree && self.expanded.contains(&f.parent))}{
                    rows.push((0,clean(&f.name),f.id,f.type_default,0,String::new(),0,f.thumbnail));
                }
            }
            if !gallery {
                for i in self.items.values().chain(self.hits.values()).chain(self.children.values().filter(|_|tree)){
                    if self.accepts(i) && (!searching || i.name.to_lowercase().contains(&self.query) || i.desc.to_lowercase().contains(&self.query)){
                        let target=if i.asset_type==24{i.asset_id}else{i.id};
                        let flags=u8::from(self.links.contains_key(&target)) | (u8::from(i.favorite)<<1);
                        rows.push((1,clean(&i.name),i.id,i.asset_type,flags,if searching{self.path(i.parent)}else{String::new()},i.created_at,i.thumbnail));
                    }
                }
            }
            // Group siblings before expansion and paging. Saved outfits and
            // merchant stock are user-created despite their special types.
            rows.sort_by_cached_key(|(k,n,id,ty,flags,_,date,_)|(*k,
                tree && *k==0 && (*ty<0 || matches!(*ty,47|53)),
                match self.sort{
                1=>date.saturating_neg(),2=>i64::from(*ty),3=>-i64::from(flags&1),_=>0
            },n.to_lowercase(),*id));
            if tree {
                // Sort siblings first, then walk only the branches opened on screen.
                let mut branches=HashMap::<Uuid,Vec<_>>::new();
                for row in rows.drain(..){
                    let parent=if row.0==0 {self.folders[&row.2].parent}
                        else {self.children.get(&row.2).map_or(self.current,|i|i.parent)};
                    branches.entry(parent).or_default().push(row);
                }
                let mut stack:Vec<_>=branches.remove(&self.current).unwrap_or_default().into_iter().rev().map(|r|(r,0usize)).collect();
                while let Some((mut row,level))=stack.pop(){
                    levels.insert(row.2,level);
                    if row.0==0 && self.expanded.contains(&row.2){
                        row.4=4;
                        stack.extend(branches.remove(&row.2).unwrap_or_default().into_iter().rev().map(|r|(r,level+1)));
                    }
                    rows.push(row);
                }
            }
        }
        let start=if self.selected.is_some(){0}else{
            self.offset=self.offset.min(rows.len().saturating_sub(1)/PAGE*PAGE);
            self.offset
        };
        let state=if self.editing.is_some() || self.saving.is_some(){3}else if self.loading.is_some(){1}else{self.status};
        let mode=if gallery{1}else if saved{2}else if self.current==self.cof{3}else{0};
        let parent=if self.wardrobe{self.outfits}else{self.root};
        let pic=self.folders.get(&self.current).map(|f|f.thumbnail).unwrap_or_default();
        let old_visible=std::mem::take(&mut self.visible);
        if !pic.is_nil(){self.visible.insert(self.current,pic);}
        let mut panel=format!("{state}\t{}\t{}\t{}\t{}\t{}\t{mode}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.path(self.current),self.offset,rows.len(),self.query,u8::from(self.current!=parent),self.current,
            self.filter,self.sort,u8::from(!pic.is_nil()),self.picked.as_ref().map(|i|clean(&i.name)).unwrap_or_default(),
            self.scan.len()+self.waiting.len(),u8::from(self.searched),u8::from(self.wardrobe));
        for (k,n,id,ty,action,desc,_,thumb) in rows.into_iter().skip(start).take(PAGE){
            if !thumb.is_nil(){self.visible.insert(id,thumb);}
            let depth=levels.get(&id).copied().unwrap_or_default();
            panel.push_str(&format!("\n{k}\t{id}\t{ty}\t{action}\t{n}\t{}\t{desc}\t{depth}",u8::from(!thumb.is_nil())));
        }
        if !self.active{self.visible.clear();}
        self.previews.retain(|id,_|self.visible.contains_key(id) && self.visible.get(id)==old_visible.get(id));
        self.panel=panel;
    }
    fn stop_scan(&mut self){
        self.scan.clear();self.waiting.clear();self.hits.clear();self.scanning=None;self.searched=false;
    }
    fn next_scan(&mut self,q:&mut VecDeque<NetCommand>){
        if !self.waiting.is_empty(){return}
        if self.scan.is_empty(){self.scanning=None;return}
        let folders:Vec<_>=self.scan.drain(self.scan.len().saturating_sub(12)..).collect();
        self.waiting.extend(folders.iter().copied());
        self.scanning=Some(Instant::now());
        q.push_back(NetCommand::FetchInventory{folders,owner:self.owner,library:false});
    }
    fn open(&mut self,id:Uuid,q:&mut VecDeque<NetCommand>)->bool{
        if id.is_nil() || (id!=self.root && !self.folders.contains_key(&id)){return false}
        self.active=true;
        self.stop_scan();
        self.expanded.clear();self.children.clear();self.metadata.clear();
        self.current=id;
        self.filter=-1;
        self.tree=self.tree.wrapping_add(1);
        q.push_back(NetCommand::FetchInventoryTree{request:self.tree,parent:id,children:vec![],depth:0,owner:self.owner,library:false});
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
        if self.waiting.remove(&f.folder_id){
            for item in &f.items {
                if item.parent==f.folder_id && item.owner==self.owner && !item.id.is_nil()
                    && (item.name.to_lowercase().contains(&self.query)||item.desc.to_lowercase().contains(&self.query)){
                    if self.hits.len()>=2500 {self.scan.clear();self.status=5;break}
                    self.hits.insert(item.id,item.clone());
                }
            }
        }
        if self.expanded.contains(&f.folder_id) {
            self.children.retain(|_,i|i.parent!=f.folder_id);
            for child in &f.folders {
                if child.parent==f.folder_id{self.folders.insert(child.id,child.clone());}
            }
            for i in f.items.iter().filter(|i|i.parent==f.folder_id && !i.id.is_nil()){
                self.children.insert(i.id,i.clone());
            }
            self.paint();
        }
        if f.folder_id==self.cof {
            if self.version.is_some_and(|v|v>f.version){return}
            self.version=Some(f.version);
            self.current_links=f.items.iter().filter(|i|i.parent==self.cof && matches!(i.asset_type,24|25)).map(link).collect();
            self.links=f.items.iter().filter(|i|i.parent==self.cof && i.asset_type==24 && !i.asset_id.is_nil() && !i.id.is_nil())
                .map(|i|(i.asset_id,i.id)).collect();
        }
        if f.folder_id==self.current {
            if self.resolving.is_none(){self.loading=None;}
            self.status=0;
            for folder in &f.folders {
                if folder.parent==self.current {
                    let mut fresh=folder.clone();
                    if let Some(old)=self.folders.get(&folder.id){
                        if !fresh.thumbnail_known {fresh.thumbnail=old.thumbnail;}
                        if fresh.type_default<0 && old.type_default>=0 {fresh.type_default=old.type_default;}
                    }
                    self.folders.insert(folder.id,fresh);
                }
            }
            self.items=f.items.iter().filter(|i|i.parent==self.current && !i.id.is_nil()).map(|i|(i.id,i.clone())).collect();
            for (id,i) in &mut self.items{
                if let Some(&(pic,fav))=self.metadata.get(id){i.thumbnail=pic;i.favorite=fav;}
            }
        }
        if f.folder_id==self.current || f.folder_id==self.cof{self.paint()}
    }
    pub fn expire(&mut self){
        if self.scanning.is_some_and(|t|t.elapsed().as_secs()>30){
            self.scan.clear();self.waiting.clear();self.scanning=None;self.status=2;self.paint();
        }
        if self.saving.is_some_and(|(_,t)|t.elapsed().as_secs()>60){
            self.saving=None;self.wear=None;self.version=None;self.status=2;self.paint();
        }
        if self.loading.is_some_and(|t|t.elapsed().as_secs()>30) || self.editing.as_ref().is_some_and(|e|e.3.elapsed().as_secs()>45){
            self.loading=None;
            self.resolving=None;
            if self.editing.take().is_some(){self.version=None;}
            self.status=2;
            self.paint();
        }
    }
    pub fn command(&mut self,k:i32,value:&str,r:&Rlva,q:&mut VecDeque<NetCommand>)->bool{
        if k==83 {self.active=false;self.tree=self.tree.wrapping_add(1);self.stop_scan();self.visible.clear();self.previews.clear();self.picked=None;return true}
        if r.has("showinv") || self.owner.is_nil(){return false}
        if self.saving.is_some() || self.editing.is_some(){return false}
        let id=Uuid::parse_str(value).unwrap_or_default();
        match k {
            50=>return self.open(self.current,q),
            51=>return self.open(id,q),
            52=>{
                if self.selected.take().is_some() || self.resolving.take().is_some(){self.loading=None;}
                else if !self.query.is_empty(){self.stop_scan();self.query.clear();self.offset=0;}
                else if self.wardrobe && self.current==self.outfits{return false}
                else if self.wardrobe && self.outfit(self.current){return self.open(self.outfits,q)}
                else if self.current!=self.root{
                    let parent=self.folders.get(&self.current).map(|f|f.parent).unwrap_or(self.root);
                    return self.open(parent,q)
                }else{return false}
            }
            53=>{
                let Some(i)=self.items.get(&id).or_else(||self.hits.get(&id)).or_else(||self.children.get(&id)) else{return false};
                self.resolving=None;self.loading=None;
                self.source=id;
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
                self.stop_scan();
                self.query=clean(value.trim()).to_lowercase();
                self.offset=0;
            }
            55|56|73=>{
                let (id,point)=if k==73{
                    let Some((item,n))=value.split_once(':') else{return false};
                    let Ok(point @ 1..=55)=n.parse::<u8>() else{return false};
                    (Uuid::parse_str(item).unwrap_or_default(),point)
                }else{(id,0)};
                let Some(i)=self.selected.as_ref() else{return false};
                let add=k!=56;
                if point!=0 && i.asset_type!=6{return false}
                if id!=i.id || self.action(i)!=(if add{55}else{56}) || !allowed(r,i,add){return false}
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
                self.point=point;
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
            59=>{
                self.wardrobe=value=="outfits";
                if value!="outfits"{self.picked=None;}
                let dest=match value{"outfits"=>self.outfits,"cof"=>self.cof,_=>self.root};
                if dest.is_nil(){self.panel.clear();return false}
                return self.open(dest,q)
            }
            70=>{
                let Ok(n @ (-3..=25))=value.parse::<i32>() else{return false};
                self.filter=n;self.offset=0;
            }
            71=>{
                let Ok(n @ 0..=3)=value.parse::<u8>() else{return false};
                self.sort=n;self.offset=0;
            }
            72=>{
                let Some(i)=self.selected.as_ref().filter(|i|i.id==id) else{return false};
                self.wardrobe=false;
                return self.open(i.parent,q)
            }
            86=>{
                if self.wardrobe || !self.query.is_empty() || self.current==id || !self.folders.contains_key(&id){return false}
                if !self.expanded.remove(&id){
                    if self.expanded.len()>=32{return false}
                    self.expanded.insert(id);
                    q.push_back(NetCommand::FetchInventory{folders:vec![id],owner:self.owner,library:false});
                }else{
                    let mut stack=vec![id];
                    while let Some(parent)=stack.pop(){
                        self.children.retain(|_,i|i.parent!=parent);
                        let nested:Vec<_>=self.expanded.iter().copied().filter(|i|self.folders.get(i).is_some_and(|f|f.parent==parent)).collect();
                        for child in nested{self.expanded.remove(&child);stack.push(child);}
                    }
                }
            }
            85=>{
                let Some(i)=self.selected.as_ref().filter(|i|i.id==id && self.action(i)==85) else{return false};
                return self.begin_wear(vec![OutfitLink{target:id,name:i.name.clone(),desc:String::new(),folder:false,inv_type:i.inv_type}],false,q)
            }
            82=>{
                if self.query.is_empty() || self.wardrobe || self.searched{return false}
                self.searched=true;
                self.scan=self.folders.keys().copied().filter(|&f|f!=self.current && self.safe_parent(f)).collect();
                self.next_scan(q);
            }
            74..=81|84=>return self.manage(k,id,value,r,q),
            _=>return false,
        }
        self.paint();
        true
    }
    fn manage(&mut self,k:i32,id:Uuid,value:&str,_r:&Rlva,q:&mut VecDeque<NetCommand>)->bool{
        if self.status==2 || self.loading.is_some() || self.saving.is_some() || self.editing.is_some(){return false}
        let request=Uuid::new_v4();
        let mut change=Mutation::default();
        let selected=self.selected.as_ref().filter(|i|i.owner==self.owner && !i.group_owned && self.safe_parent(i.parent) && i.id==id);
        let saved=self.outfit(self.current);
        let name=aurora_net::inventory::operations::folder_name(value);
        match k{
            74=>{
                let Some(i)=selected else{return false};
                q.push_back(NetCommand::SetInventoryFavorite{item:id,favorite:!i.favorite});
                self.saving=Some((id,Instant::now()));self.paint();return true
            }
            75 if !name.is_empty() && !self.outfits.is_nil() && self.version.is_some()=>{
                let links:Vec<_>=self.current_links.iter().filter(|l|!l.folder && !l.target.is_nil()).cloned().collect();
                if links.is_empty(){return false}
                let folder=Uuid::new_v4();
                q.push_back(NetCommand::UpdateOutfit{request,change:OutfitMutation{
                    folder,create:Some(InvFolder{id:folder,parent:self.outfits,name,type_default:47,..Default::default()}),
                    links,cof:None,
                }});
                self.saving=Some((request,Instant::now()));self.paint();return true
            }
            76 if saved=>{
                let Some(i)=self.items.get(&self.source) else{return false};
                if i.parent!=self.current || i.asset_type!=24 || i.id==id || i.asset_id!=id || selected.is_none(){return false}
                change.operations.push(Operation::Delete{id:i.id,folder:false});
                change.refresh.push(self.current);
            }
            77 if !self.outfits.is_nil()=>{
                let Some(i)=selected.filter(|i|matches!(i.asset_type,5|6|13)) else{return false};
                self.picked=Some(i.clone());self.wardrobe=true;
                return self.open(self.outfits,q)
            }
            78 if saved && id==self.current=>{
                let Some(i)=&self.picked else{return false};
                if self.items.values().any(|v|v.asset_type==24 && v.asset_id==i.id){return false}
                change.operations.push(Operation::Links{parent:id,links:vec![OutfitLink{
                    target:i.id,name:i.name.clone(),desc:String::new(),folder:false,inv_type:i.inv_type,
                }]});
                change.refresh.push(id);
            }
            79 if saved && !name.is_empty()=>{
                let f=&self.folders[&self.current];
                change.known.folders.insert(f.id,f.clone());
                change.operations.push(Operation::Patch{id:f.id,folder:true,body:llsd_map!{"name"=>name}});
                change.refresh.push(f.parent);
            }
            80|81 if saved && id==self.current && self.version.is_some()=>{
                let mut target:Vec<_>=self.items.values().filter(|i|i.parent==id && i.asset_type==24).map(link).collect();
                if target.is_empty() || self.current_links.is_empty(){return false}
                target.sort_by_key(|l|(l.desc.clone(),l.target));
                if k==80 {
                    target.push(OutfitLink{target:id,name:self.folders[&id].name.clone(),desc:String::new(),folder:true,inv_type:8});
                }
                return self.begin_wear(target,k==80,q)
            }
            84 if !name.is_empty() && self.safe_parent(self.current) && !saved && self.current!=self.outfits=>{
                change.operations.push(Operation::Folder{id:request,parent:self.current,name,type_default:-1});
                change.refresh.push(self.current);
            }
            _=>return false,
        }
        self.saving=Some((request,Instant::now()));
        q.push_back(NetCommand::EditInventory{request,change});
        self.paint();
        true
    }

    fn begin_wear(&mut self,target:Vec<OutfitLink>,replace:bool,q:&mut VecDeque<NetCommand>)->bool{
        let Some(version)=self.version else{return false};
        let pending:HashSet<_>=target.iter().chain(&self.current_links).filter(|l|!l.folder).map(|l|l.target).collect();
        if pending.is_empty() || pending.contains(&Uuid::nil()) || pending.len()>256{return false}
        let request=Uuid::new_v4();
        self.saving=Some((request,Instant::now()));
        let ids:Vec<_>=pending.iter().copied().collect();
        for chunk in ids.chunks(40){
            q.push_back(NetCommand::FetchItems{owner:self.owner,items:chunk.to_vec()});
        }
        self.wear=Some(Wear{target,replace,before:self.current_links.clone(),pending,version,request,..Default::default()});
        self.paint();true
    }

    fn resolve_wear(&mut self,items:&[InvItem],r:&Rlva,q:&mut VecDeque<NetCommand>){
        let Some(mut w)=self.wear.take() else{return};
        if w.pending.is_empty(){self.wear=Some(w);return}
        for i in items {
            if w.pending.contains(&i.id) && i.owner==self.owner && !i.group_owned && self.safe_parent(i.parent)
                && (matches!(i.asset_type,5|13|21) || (i.asset_type==6 && i.flags & 0x200000==0)){
                w.pending.remove(&i.id);w.originals.insert(i.id,i.clone());
            }
        }
        if !w.pending.is_empty(){self.wear=Some(w);return}
        if self.version!=Some(w.version) || !w.prepare(r){
            self.saving=None;self.status=2;self.paint();return
        }
        q.push_back(NetCommand::UpdateOutfit{request:w.request,change:OutfitMutation{
            folder:self.cof,create:None,links:w.target.clone(),cof:None,
        }});
        self.wear=Some(w);
    }

    fn finish_wear(&mut self,w:Wear,r:&Rlva,q:&mut VecDeque<NetCommand>)->bool{
        let Some(cof_version)=self.version else{return false};
        let ids=|links:&[OutfitLink]|links.iter().map(|l|(l.folder,l.target)).collect::<HashSet<_>>();
        if cof_version<w.version || ids(&self.current_links)!=ids(&w.target) || !w.permitted(r){return false}
        let mut detach=vec![];
        let mut attach=vec![];
        for i in w.originals.values().filter(|i|i.asset_type==6){
            match w.delta(i.id){
                Some(true)=>attach.push(attachment(i,0)),
                Some(false)=>detach.push(i.id),
                None=>{}
            }
        }
        if !detach.is_empty(){q.push_back(NetCommand::DetachAttachments(detach));}
        for chunk in attach.chunks(4){q.push_back(NetCommand::RezAttachments(chunk.to_vec()));}
        q.push_back(NetCommand::RequestServerAppearance{cof_version});
        true
    }

    pub fn event(&mut self,e:&NetEvent,r:&Rlva,q:&mut VecDeque<NetCommand>){
        match e {
            NetEvent::InventoryContents(list)=>{
                let scan=self.scanning.is_some();
                for f in list{self.snapshot(f)}
                if scan {
                    if r.has("showinv"){self.stop_scan()}else{self.next_scan(q)}
                    self.paint();
                }
            }
            NetEvent::InventoryTreeFetched{request,result:Ok(list)} if *request==self.tree=>{
                // Overlay AIS metadata without replacing a newer folder listing.
                for f in list.iter().filter(|f|f.owner_id==self.owner && f.folder_id==self.current){
                    for folder in &f.folders {
                        if folder.parent==self.current && let Some(old)=self.folders.get_mut(&folder.id){
                            old.thumbnail=folder.thumbnail;
                        }
                    }
                    for item in &f.items{
                        self.metadata.insert(item.id,(item.thumbnail,item.favorite));
                        if let Some(old)=self.items.get_mut(&item.id){
                            old.thumbnail=item.thumbnail;old.favorite=item.favorite;
                        }
                    }
                }
                self.paint();
            }
            NetEvent::InventoryUpdated{folders,items}=>{
                for f in folders {self.folders.insert(f.id,f.clone());}
                for i in items {
                    if i.owner==self.owner && i.parent==self.current {self.items.insert(i.id,i.clone());}
                }
                self.paint();
            }
            NetEvent::InventoryItems(items)=>{
                if self.wear.is_some() {self.resolve_wear(items,r,q);}
                if let Some(i)=items.iter().find(|i|Some(i.id)==self.resolving && i.owner==self.owner){
                    self.selected=Some(i.clone());
                    self.resolving=None;
                    self.loading=None;
                    self.status=0;
                    self.paint();
                }
            }
            NetEvent::InventoryFetchFailed{folders}=>{
                for id in folders {if self.expanded.remove(id){self.status=2;self.paint();}}
                if folders.iter().any(|id|self.waiting.contains(id)){
                    self.stop_scan();self.status=2;self.paint();
                }
                if folders.contains(&self.cof){self.version=None;}
                if folders.contains(&self.current) || folders.contains(&self.cof){
                    self.loading=None;self.status=2;self.paint();
                }
            }
            NetEvent::InventoryItemsFailed{items}|NetEvent::InventoryItemsMissing{items}
                if self.resolving.is_some_and(|id|items.contains(&id))=>{
                    self.resolving=None;self.loading=None;self.status=2;self.paint();
                }
            NetEvent::InventoryItemsFailed{items}|NetEvent::InventoryItemsMissing{items}
                if self.wear.as_ref().is_some_and(|w|items.iter().any(|id|w.pending.contains(id)))=>{
                    self.wear=None;self.saving=None;self.status=2;self.paint();
                }
            NetEvent::InventoryFavoriteUpdated{item,result} if self.saving.is_some_and(|v|v.0==*item)=>{
                self.saving=None;
                self.status=2;
                if let Ok(i)=result && i.id==*item && i.owner==self.owner{
                    if self.selected.as_ref().is_some_and(|a|a.id==i.id){self.selected=Some(i.clone());}
                    if let Some(row)=self.items.get_mut(item){row.favorite=i.favorite;}
                    self.metadata.insert(*item,(i.thumbnail,i.favorite));
                    if let Some(row)=self.children.get_mut(item){row.favorite=i.favorite;}
                    if let Some(row)=self.hits.get_mut(item){row.favorite=i.favorite;}
                    self.status=4;
                }
                self.paint();
            }
            NetEvent::InventoryEdited{request,result} if self.saving.is_some_and(|v|v.0==*request)=>{
                self.saving=None;self.status=2;
                if let Ok(reply)=result {
                    for f in &reply.contents{
                        if f.owner_id!=self.owner{continue}
                        for category in &f.folders {self.folders.insert(category.id,category.clone());}
                        self.snapshot(f);
                    }
                    self.picked=None;self.selected=None;self.status=4;
                }
                self.paint();
            }
            NetEvent::OutfitUpdated{request,result} if self.saving.is_some_and(|v|v.0==*request)=>{
                self.saving=None;
                let wear=self.wear.take();
                if wear.is_some(){self.version=None;}
                let mut ok=false;
                if let Ok(list)=result {
                    for f in list {
                        if f.owner_id!=self.owner{continue}
                        for cat in &f.folders { self.folders.insert(cat.id,cat.clone()); }
                        self.snapshot(f);
                    }
                    ok=if let Some(w)=wear {self.finish_wear(w,r,q)}
                        else {list.iter().any(|f|f.folder_id==self.outfits && f.owner_id==self.owner)};
                }
                self.status=if ok{4}else{2};self.paint();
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
                            q.push_back(NetCommand::RezAttachments(vec![attachment(&i,self.point)]));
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

impl Wear {
    fn delta(&self,id:Uuid)->Option<bool>{
        let has=|v:&[OutfitLink]|v.iter().any(|l|!l.folder && l.target==id);
        (has(&self.target)!=has(&self.before)).then(||has(&self.target))
    }
    fn permitted(&self,r:&Rlva)->bool{
        !r.has("showinv") && self.originals.values().all(|i|self.delta(i.id).is_none_or(|add|allowed(r,i,add)))
    }
    fn prepare(&mut self,r:&Rlva)->bool{
        // Preserve essential body slots missing from partial outfits. Never stack
        // two shapes, skins, hair bases or pairs of eyes in the same slot.
        let mut body=HashSet::new();
        let mut seen=HashSet::new();
        for l in self.target.iter().filter(|l|!l.folder){
            let i=&self.originals[&l.target];
            if !seen.insert(l.target) || (i.asset_type==13 && !body.insert(i.flags & 255)){return false}
        }
        if self.replace && self.target.iter().filter(|l|!l.folder).all(|l|self.originals[&l.target].asset_type==21){return false}
        for l in &self.before {
            if l.folder {if !self.replace{self.target.push(l.clone());}continue}
            if !seen.insert(l.target){continue}
            let i=&self.originals[&l.target];
            if i.asset_type==13 {
                if !body.insert(i.flags & 255){continue}
            }else if self.replace && i.asset_type!=21 {continue}
            self.target.push(l.clone());
        }
        self.permitted(r)
    }
}

fn allowed(r:&Rlva,i:&InvItem,add:bool)->bool{
    let locked=|name|r.rules_for(name,Uuid::nil()).next().is_some();
    !r.has("showinv") && match (i.asset_type,add){
        (6,true)=>!locked("addattach"),
        (6,false)=>!locked("detach") && !locked("remattach"),
        (21,_)=>true,
        (5|13,true)=>!locked("addoutfit"),
        (5|13,false)=>!locked("remoutfit"),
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
    fn inventory_groups_system_folders_before_custom_folders(){
        let mut b=setup();
        b.selected=None;
        for (i,name,kind) in [(6,"!Custom",-1),(7,"Textures",0),(8,"Objects",-1),(9,"!Outfit",47)]{
            b.folders.insert(id(i),InvFolder{id:id(i),parent:b.root,name:name.into(),type_default:kind,..Default::default()});
        }
        b.items.insert(id(10),InvItem{id:id(10),parent:b.root,name:"!Item".into(),asset_type:6,..Default::default()});
        let names=|b:&Bag|b.panel.lines().skip(1).map(|line|line.split('\t').nth(4).unwrap()).collect::<Vec<_>>().join(",");
        for sort in 0..=3{
            b.sort=sort;
            b.paint();
            let order=names(&b);
            if sort==2{
                assert_eq!(order,"Textures,Current Outfit,!Custom,Objects,!Outfit,!Item");
            }else{
                assert_eq!(order,"Current Outfit,Textures,!Custom,!Outfit,Objects,!Item");
            }
        }
        b.sort=0;
        b.query="t".into();
        b.paint();
        assert_eq!(names(&b),"!Custom,!Outfit,Current Outfit,Objects,Textures,!Item");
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

    #[test]
    fn branches_stay_in_order_and_collapse_releases_items(){
        let mut b=setup();
        b.selected=None;
        let mut q=VecDeque::new();
        let r=Rlva::default();
        b.folders.insert(id(6),InvFolder{id:id(6),parent:id(2),name:"Accessories".into(),..Default::default()});
        assert!(b.command(86,&id(6).to_string(),&r,&mut q));
        b.snapshot(&FolderContents{owner_id:id(1),folder_id:id(6),version:2,folders:vec![],
            items:vec![InvItem{id:id(8),owner:id(1),parent:id(6),asset_type:6,name:"Wraps".into(),..Default::default()}]});
        assert!(b.panel.contains("Wraps\t0\t\t1"));
        assert!(b.command(70,"5",&r,&mut q));
        assert!(!b.panel.contains("Wraps"));
        assert!(b.command(86,&id(6).to_string(),&r,&mut q));
        assert!(b.children.is_empty());
    }

    #[test]
    fn outfit_unlink_only_removes_the_saved_link(){
        let mut b=setup();let mut q=VecDeque::new();
        b.outfits=id(7);
        b.current=id(8);
        b.folders.insert(id(7),InvFolder{id:id(7),parent:id(2),type_default:48,..Default::default()});
        b.folders.insert(id(8),InvFolder{id:id(8),parent:id(7),type_default:47,..Default::default()});
        b.items.insert(id(9),InvItem{id:id(9),asset_type:24,parent:id(8),asset_id:id(4),..Default::default()});
        b.source=id(9);
        assert!(b.command(76,&id(4).to_string(),&Rlva::default(),&mut q));
        let Some(NetCommand::EditInventory{change,..})=q.pop_front() else{panic!()};
        assert_eq!(change.refresh,vec![id(8)]);
        assert!(matches!(change.operations.as_slice(),[Operation::Delete{id:link,folder:false}] if *link==id(9)));
    }

    #[test]
    fn attachment_point_survives_cof_confirmation(){
        let mut b=setup();let mut q=VecDeque::new();let r=Rlva::default();
        assert!(!b.command(73,&format!("{}:99",id(4)),&r,&mut q));
        assert!(b.command(73,&format!("{}:6",id(4)),&r,&mut q));
        let Some(NetCommand::EditInventory{request,..})=q.pop_front() else{panic!()};
        let f=FolderContents{owner_id:id(1),folder_id:id(3),version:10,folders:vec![],
            items:vec![InvItem{id:id(5),parent:id(3),asset_id:id(4),asset_type:24,..Default::default()}]};
        b.event(&NetEvent::InventoryEdited{request,result:Ok(aurora_net::inventory::operations::Reply{
            contents:vec![f],folders:vec![],moves_queued:false,refresh:vec![],copies:vec![],removed:vec![],created:HashMap::new()})},&r,&mut q);
        assert!(matches!(q.pop_front(),Some(NetCommand::RezAttachments(v)) if v[0].point==6 && v[0].add));
    }

    #[test]
    fn replace_keeps_essential_slots_and_add_keeps_other_objects(){
        let mut w=Wear::default();
        for (n,ty) in [(4,6),(5,13),(6,6)]{
            w.originals.insert(id(n),InvItem{id:id(n),asset_type:ty,..Default::default()});
            let l=link(&InvItem{asset_id:id(n),asset_type:24,..Default::default()});
            if n==6{w.target.push(l)}else{w.before.push(l)}
        }
        let first=w.target.clone();
        assert!(w.prepare(&Rlva::default()));
        assert_eq!(w.delta(id(4)),None);
        w.target=first;w.replace=true;
        assert!(w.prepare(&Rlva::default()));
        assert_eq!(w.delta(id(4)),Some(false));
        assert_eq!(w.delta(id(5)),None);
        assert_eq!(w.delta(id(6)),Some(true));
    }
}
