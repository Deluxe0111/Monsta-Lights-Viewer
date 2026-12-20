//! Optional, once per login. Never change links or replace worn objects.
use aurora_net::{AttachRequest,NetClient,NetCommand,inventory::{InvItem,FolderContents}};
use std::{collections::{HashSet,HashMap},time::Instant};
use uuid::Uuid;

pub struct Restore {
    pub agent:Uuid,
    pub folder:Uuid,
    pub started:Option<Instant>,
    pub version:Option<i32>,
    pub seen_version:i32,
    pub expected:HashSet<Uuid>,
    targets:HashSet<Uuid>,
    objects:HashMap<Uuid,InvItem>,
}

impl Restore {
    pub fn new(agent:Uuid,folder:Uuid)->Self {
        Self { agent,folder,started:None,version:None,seen_version:-1,expected:Default::default(),
            targets:Default::default(),objects:Default::default() }
    }

    pub fn snapshot(&mut self,net:&NetClient,f:FolderContents) {
        if f.folder_id!=self.folder || f.owner_id!=self.agent || f.version<0 || self.version.is_some()
            || self.seen_version>f.version { return; }
        self.version=Some(f.version);
        net.send(NetCommand::RequestServerAppearance { cof_version:f.version });
        for link in f.items {
            if link.parent==self.folder && link.asset_type==24 && matches!(link.inv_type,6|17)
                && !link.asset_id.is_nil() { self.targets.insert(link.asset_id); }
        }
        if self.targets.len()>64 { self.targets.clear(); }
        if !self.targets.is_empty() {
            net.send(NetCommand::FetchItems {items:self.targets.iter().copied().collect(),owner:self.agent});
        }
    }

    pub fn receive(&mut self,item:InvItem) {
        if self.targets.contains(&item.id) && item.owner==self.agent && item.asset_type==6
            && item.flags & 0x200000==0 && !item.group_owned {
            self.objects.insert(item.id,item);
        }
    }

    pub fn missing(self,worn:&HashSet<Uuid>)->Vec<AttachRequest> {
        if self.version.is_none_or(|v|v<self.seen_version) { return vec![]; }
        self.objects.into_values().filter(|i|!worn.contains(&i.id)).map(|i|AttachRequest {
            item_id:i.id,owner_id:self.agent,point:0,add:true,flags:i.flags,group_mask:i.group_mask,
            everyone_mask:i.everyone_mask,next_owner_mask:i.next_owner_mask,name:i.name,desc:i.desc,
        }).collect()
    }
}

#[test]
fn restoration_is_additive_and_limited_to_missing_owned_links() {
    let agent=Uuid::from_u128(123);
    let mut r=Restore::new(agent,Uuid::from_u128(124));
    r.version=Some(8);
    for id in 1..=6 {
        let item=InvItem {id:Uuid::from_u128(id),asset_type:if id==3 {5} else {6},
            owner:if id==4 {Uuid::nil()} else {agent},flags:if id==5 {0x200000} else {0},..Default::default()};
        if id!=6 { r.targets.insert(item.id); }
        r.receive(item.clone());
        r.receive(item);
    }
    let requests=r.missing(&HashSet::from([Uuid::from_u128(1)]));
    assert_eq!(requests.len(),1);
    assert!(requests[0].add && requests[0].item_id==Uuid::from_u128(2));
}