//! Scene interaction, session-only name resolution and projected avatar labels.
use crate::{world::{World,Batch,Instance},menu::clean,scene::Vertex,session::state};
use aurora_net::{AvatarNameData,TouchSurface,NetCommand,NetEvent,NetClient,control};
use glam::{Vec2,Vec3,Quat,Mat4};
use uuid::Uuid;
use std::{collections::{HashMap,VecDeque},time::Instant};

#[derive(Default)]
pub struct Names {
    pub mode:i32,
    entries:HashMap<Uuid,(String,String)>,
    asked:HashMap<Uuid,Instant>,
}

impl Names {
    pub fn put(&mut self,n:AvatarNameData){
        if self.entries.len()>=2048 {self.entries.clear();self.asked.clear();}
        self.entries.insert(n.id,(clean(&n.display_name),clean(&n.username)));
    }
    fn pair(&self,id:Uuid,legacy:&str)->(String,String) {
        let (mut display,mut account)=self.entries.get(&id).cloned().unwrap_or_default();
        if account.is_empty(){account=legacy.trim_end_matches(" Resident").replace(' ',".").to_lowercase();}
        if display.is_empty(){display=legacy.trim_end_matches(" Resident").to_owned();}
        if display.is_empty(){display=account.clone();}
        (display,account)
    }
    pub fn label(&self,id:Uuid,legacy:&str)->String {
        if id.is_nil(){return legacy.to_owned()}
        let (d,u)=self.pair(id,legacy);
        match self.mode {
            2=>u,
            1 if !u.is_empty() && d!=u=>format!("{d} ({u})"),
            _=>d,
        }
    }
    pub fn request(&mut self,ids:impl Iterator<Item=Uuid>)->Option<NetCommand>{
        if self.asked.len()>4096 {self.asked.clear();}
        let now=Instant::now();
        let mut batch=Vec::new();
        for id in ids {
            if id.is_nil() || self.entries.contains_key(&id) || self.asked.get(&id).is_some_and(|t|t.elapsed().as_secs()<90){continue}
            self.asked.insert(id,now);
            batch.push(id);
            if batch.len()==40 {break}
        }
        (!batch.is_empty()).then_some(NetCommand::RequestDisplayNames(batch))
    }
}

#[derive(Clone,Copy,Default)]
struct Hit {
    object:Uuid, actor:Uuid, offset:Vec3, surface:TouchSurface,
}
struct Dialog {
    sender:std::net::SocketAddr, object:Uuid, channel:i32, buttons:Vec<String>, text:String, serial:u64,
}
#[derive(Default)]
pub struct Ui {
    pub bubbles:HashMap<Uuid,(Instant,String)>,
    tags:Vec<(usize,f32,f32)>,
    pointer:Option<(u64,Vec2,bool)>,
    selection:Option<(u64,Hit,Instant)>,
    action:Option<(u64,i32,i32)>,
    wheel:String,
    reply:String,
    pending:Option<(u64,Uuid,i32)>,
    dialogs:VecDeque<Dialog>,
    serial:u64,
    pub focus:Option<Vec3>,
    epoch:u64,
    pub folder:Uuid,
    pub trash:Uuid,
    derez:Option<(u64,Uuid,i32)>,
    pub group:Uuid,
    pub title:String,
    quote:Option<(u64,Uuid,u8,i32)>,
    prices:Vec<i32>,
}
impl Ui {
    pub fn reset_region(&mut self){
        self.epoch=self.epoch.wrapping_add(1);
        self.pointer=None;self.selection=None;self.action=None;self.pending=None;
        self.tags.clear();self.bubbles.clear();self.dialogs.clear();self.wheel.clear();
        self.reply.clear();self.focus=None;self.quote=None;self.derez=None;self.prices.clear();
    }
    pub fn say(&mut self,id:Uuid,text:String){
        self.bubbles.retain(|_,(t,_)|t.elapsed().as_secs()<10);
        if self.bubbles.len()<128 {self.bubbles.insert(id,(Instant::now(),text.chars().take(240).collect()));}
    }
    pub fn panel(&self,page:i32,s:&crate::session::State)->String {
        match page {
            300=>{
                let Some(scene)=&s.scene else{return String::new()};
                let mut rows=Vec::new();
                for &(i,x,y) in &self.tags {
                    let Some((id,legacy,title,_))=scene.tags.get(i) else{continue};
                    if id.is_nil() || !s.menu.rlv.nametag_visible(*id,s.menu.inbox.me,
                        s.menu.rlv.distances.get(id).copied().unwrap_or(f32::MAX)){continue}
                    let (mut d,mut u)=s.menu.inbox.names.pair(*id,legacy);
                    let mut title=if i==0 && title.is_empty(){&self.title}else{title}.as_str();
                    if s.settings.titles==0 {title=""}
                    if s.settings.tags==0 {d.clear();u.clear();title=""}
                    if d==u {u.clear()}
                    let text=self.bubbles.get(id).filter(|(t,_)|s.settings.bubbles!=0 && t.elapsed().as_secs()<10)
                        .map_or("",|(_,b)|b.as_str());
                    if !d.is_empty() || !text.is_empty(){rows.push(format!("{x}\t{y}\t{title}\t{d}\t{u}\t{text}"));}
                }
                rows.join("\n")
            }
            301=>self.wheel.clone(),
            302=>self.reply.clone(),
            303=>self.dialogs.front().map_or_else(String::new,|d|d.text.clone()),
            _=>String::new()
        }
    }

    pub fn command(&mut self,kind:i32,value:&str,commands:&mut VecDeque<NetCommand>)->Option<()> {
        let mut fields=value.splitn(3,'\t');
        let serial=fields.next()?.parse::<u64>().ok()?;
        match kind {
            20|21=>{
                let p=Vec2::new(fields.next()?.parse().ok()?,fields.next()?.parse().ok()?);
                if !p.is_finite() || p.min_element()<0. || p.max_element()>1. || self.action.is_some(){return None}
                self.selection=None;self.wheel.clear();self.reply.clear();self.pending=None;
                self.quote=None;self.prices.clear();
                self.pointer=Some((serial,p,kind==21));
            }
            22=>{
                let (token,_,t)=self.selection?;
                if serial!=token || t.elapsed().as_secs()>90 || self.action.is_some(){return None}
                self.action=Some((serial,fields.next()?.parse().ok()?,fields.next().unwrap_or("0").parse().ok()?));
                self.reply.clear();
            }
            23=>{
                let d=self.dialogs.front()?;
                if serial!=d.serial || commands.len()>=8 {return None}
                let index=fields.next()?.parse::<i32>().ok()?;
                if index>=0 {
                    let label=if d.buttons.len()==1 && d.buttons[0]=="!!llTextBox!!" {
                        let text=fields.next()?;
                        if text.len()>1023 || text.chars().any(char::is_control){return None}
                        text.to_owned()
                    }else{d.buttons.get(index as usize)?.clone()};
                    commands.push_back(NetCommand::ScriptDialogReply{sender:Some(d.sender),object_id:d.object,
                        channel:d.channel,index,label});
                }
                self.dialogs.pop_front();
            }
            _=>return None,
        }
        Some(())
    }

    pub fn event(&mut self,event:&NetEvent) {
        match event {
            NetEvent::ScriptDialog{sender,object_id,object_name,message,channel,buttons,..} if self.dialogs.len()<8 && buttons.len()<=12=>{
                self.serial+=1;
                let mut buttons=buttons.clone();
                if buttons.is_empty(){buttons.push("OK".into())}
                let text=format!("{}\t{}\t{}\t{}",self.serial,clean(object_name),clean(&message.replace('\n'," ")),
                    buttons.iter().map(|b|clean(b)).collect::<Vec<_>>().join("\t"));
                self.dialogs.push_back(Dialog{sender:*sender,object:*object_id,channel:*channel,buttons,text,serial:self.serial});
            }
            NetEvent::ActiveGroup{id,title,..}=>{self.group=*id;self.title=clean(title);}
            _=>{}
        }
        let Some((serial,id,action))=self.pending else{return};
        let body=match event {
            NetEvent::AvatarProfile(p) if action==5 && p.id==id=>clean(&p.sl_about),
            NetEvent::ObjectProperties(list) if action==3 || action==8 || (15..=17).contains(&action)=>{
                let Some(p)=list.iter().find(|p|p.object_id==id) else{return};
                if (15..=17).contains(&action) {
                    self.derez=Some((serial,id,action));
                    format!("{}\n{}",clean(&p.name),id)
                }else if action==8 {
                    if (1..=3).contains(&p.sale_type) && p.sale_price>=0 && !self.folder.is_nil(){
                        self.quote=Some((serial,id,p.sale_type,p.sale_price));
                        format!("{}\t{}\t{}",p.sale_price,clean(&p.name),id)
                    }else{"-1".into()}
                }else{format!("{}\n{}\n{}\n{}",clean(&p.name),clean(&p.description),p.owner_id,id)}
            }
            NetEvent::TaskInventory{object,result,..} if action==4 && *object==id=>result.as_ref().ok().map(|v|
                v.iter().filter(|x|!x.is_folder).take(100).map(|x|clean(&x.name)).collect::<Vec<_>>().join("\n")).unwrap_or_default(),
            NetEvent::PayPrice{object,buttons,default} if action==6 && *object==id=>{
                self.prices=buttons.iter().copied().filter(|v|*v>0).take(4).collect();
                if *default>0 && !self.prices.contains(default){self.prices.push(*default);}
                if *default != -1 {self.prices.push(0);}
                self.prices.iter().map(i32::to_string).collect::<Vec<_>>().join("\t")
            }
            _=>return
        };
        self.reply=format!("{serial}\t{action}\t{body}");
        self.pending=None;
    }

    pub fn dispatch(&mut self,world:&World,handle:u64,me:Uuid,net:&NetClient,rlv:&crate::rlv::Rlva,origin:Vec3){
        let Some((token,action,amount))=self.action.take() else{return};
        let Some((serial,h,when))=self.selection else{return};
        if token!=serial || when.elapsed().as_secs()>90{return}
        let object=h.object;
        let Some((&local_id,n))=world.nodes.iter().find(|(_,n)|n.id==object) else{return};
        let mut root=local_id;
        for _ in 0..12 {
            let Some(parent)=world.nodes.get(&world.nodes[&root].parent) else{break};
            if parent.avatar {break}
            root=world.nodes[&root].parent;
        }
        let root_id=world.nodes[&root].id;
        let surface=h.surface;
        if !rlv.action(world,root,h.actor,me,origin.distance(surface.position),action){return}
        let target=if action==5 {h.actor} else if matches!(action,4|8|9|15..=17|25..=27){root_id}else{object};
        let cmd=match action {
            0 if !n.avatar=>{
                net.send(NetCommand::ObjectGrab{handle,local_id,offset:Vec3::ZERO,surface});
                NetCommand::ObjectRelease{handle,local_id,surface}
            }
            1 if h.actor.is_nil()=>NetCommand::RequestSit{handle,target:object,offset:h.offset},
            2=>NetCommand::OneShotControl(control::STAND_UP),
            15..=17 if h.actor.is_nil()=>NetCommand::RequestObjectProperties{handle,object:target},
            25..=27 if h.actor.is_nil()=>{
                if self.derez.take()!=Some((token,root_id,action-10)){return}
                use aurora_net::build::{BuildCmd,derez};
                let (destination,destination_id)=match action {
                    25=>(derez::TAKE_INTO_AGENT_INVENTORY,self.folder),
                    26=>(derez::ACQUIRE_TO_AGENT_INVENTORY,self.folder),
                    _=>(derez::TRASH,self.trash)
                };
                if destination_id.is_nil(){return}
                NetCommand::Build(BuildCmd::DeRez{handle,local_ids:vec![root],destination,destination_id,group_id:self.group})
            }
            3|8=>NetCommand::RequestObjectProperties{handle,object:target},
            4=>NetCommand::RequestTaskInventory{handle,local_id:root,object:root_id},
            5 if !h.actor.is_nil()=>NetCommand::RequestProfile(h.actor),
            6 if h.actor.is_nil()=>NetCommand::RequestPayPrice{handle,object},
            7 if amount>0 && h.actor.is_nil() && (self.prices.contains(&amount)||self.prices.contains(&0))=>{
                self.prices.clear();
                NetCommand::PayObject{handle,object,amount,description:"Payment".into()}
            }
            9=>{
                let Some((k,id,sale_type,price))=self.quote.take() else{return};
                if k!=token || id!=root_id || price!=amount || !h.actor.is_nil(){return}
                NetCommand::BuyObject{handle,local_id:root,folder:self.folder,sale_type,price,group_id:self.group}
            }
            10 if h.actor==me && !n.avatar && world.nodes.get(&world.nodes[&root].parent).is_some_and(|p|p.id==me)=>{
                NetCommand::DetachObject{handle,local_id:root}
            }
            11=>{self.focus=Some(surface.position);return}
            _=>return,
        };
        if matches!(action,3..=6|8|15..=17){self.pending=Some((token,target,action));}
        net.send(cmd);
    }
}

// Projection and picking use the same interpolated roots and camera as Vulkan.
pub fn frame(scene:&Batch,matrix:Mat4,roots:&[(Vec3,Quat)],worn:&[Instance],bones:&[Mat4],first:bool){
    let mut s=state();
    if s.phase!=3 || !s.scene.as_ref().is_some_and(|b|std::ptr::eq(b.as_ref(),scene)){return}
    let ui=&mut s.menu.ui;
    ui.tags.clear();
    for (i,((p,_),(_,_,_,height))) in roots.iter().zip(&scene.tags).enumerate(){
        if i==0 && first {continue}
        let clip=matrix*(*p+Vec3::Z* *height).extend(1.);
        if clip.w<0.15 || clip.w>48. {continue}
        let x=0.5+0.5*clip.x/clip.w;
        let y=0.5-0.5*clip.y/clip.w;
        if (0.0..=1.).contains(&x) && (0.0..=1.).contains(&y){ui.tags.push((i,x,y));}
    }
    let Some((serial,p,hold))=ui.pointer.take() else{return};
    let epoch=ui.epoch;
    drop(s);
    let inv=matrix.inverse();
    let near=inv.project_point3(Vec3::new(2.*p.x-1.,1.-2.*p.y,1.));
    let far=inv.project_point3(Vec3::new(2.*p.x-1.,1.-2.*p.y,0.001));
    let mut ray=Ray{start:near,dir:(far-near).normalize_or_zero(),distance:256.,hit:None};
    for (key,range) in &scene.static_draws {
        let block=&scene.scenery[key];
        for i in range.clone(){
            ray.face(scene,i as usize,scene.instances[i as usize],&block.points,&block.indices,&[]);
        }
    }
    for (indices,instances,own) in &scene.draws {
        if first && *own {continue}
        for i in instances.clone(){
            if let Some(item)=worn.get(i as usize-1){
                ray.face(scene,i as usize,*item,&scene.points,&scene.indices[indices.start as usize..indices.end as usize],bones);
            }
        }
    }
    let mut s=state();
    // Streaming can publish a new batch during a ray test. Revalidate the UUID
    // against live nodes on dispatch and discard picks across region changes.
    if s.phase!=3 || s.menu.ui.epoch!=epoch{return}
    let me=s.menu.inbox.me;
    let ui=&mut s.menu.ui;
    if ui.pointer.is_some(){return}
    if let Some(hit)=ray.hit {
        ui.selection=Some((serial,hit,Instant::now()));
        if hold {
            ui.wheel=format!("{serial}\t{}\t{}\t{}",hit.object,hit.actor,u8::from(hit.actor==me));
        }else if hit.object!=hit.actor {ui.action=Some((serial,0,0));}
    }else if hold {ui.wheel=format!("{serial}\t-");}
}

struct Ray {start:Vec3,dir:Vec3,distance:f32,hit:Option<Hit>}
fn intersect(o:Vec3,d:Vec3,a:Vec3,b:Vec3,c:Vec3)->Option<(f32,f32,f32)> {
    let (e,f)=(b-a,c-a);
    let p=d.cross(f);
    let det=e.dot(p);
    if det.abs()<1e-9{return None}
    let t=o-a;
    let u=t.dot(p)/det;
    let q=t.cross(e);
    let v=d.dot(q)/det;
    let z=f.dot(q)/det;
    (z>0. && u>=0. && v>=0. && u+v<=1.).then_some((z,u,v))
}

fn planar(v:Vertex,scale:Vec3)->Vec2{
    let n=Vec3::from_array(v.colour).normalize_or_zero();
    let b=if n.x.abs()>=0.5{Vec3::Y*n.x.signum()}else if n.y>0.{-Vec3::X}else{Vec3::X};
    let p=Vec3::from_array(v.position)*scale.abs();
    Vec2::new(0.5+2.*b.dot(p),0.5-2.*b.cross(n).dot(p))
}

impl Ray {
    fn face(&mut self,scene:&Batch,index:usize,item:Instance,points:&[Vertex],indices:&[u32],bones:&[Mat4]){
        let (mut object,face,palette)=scene.sources[index-1];
        let actor=scene.wearers.get(index-1).and_then(|&i|scene.tags.get(i)).map_or(Uuid::nil(),|t|t.0);
        if object.is_nil(){object=actor;}
        if object.is_nil(){return}
        let pos=Vec3::from_slice(&item[0]);
        let q=Quat::from_array(item[1]);
        let scale=Vec3::from_slice(&item[2]);
        let base=palette.max(item[4][3].max(0.) as usize);
        let skin=if base>0{bones.get(base..base+item[5][3] as usize).unwrap_or_default()}else{&[]};
        let radius=if actor.is_nil(){scale.length()*0.51}else{scale.length()+3.};
        let along=(pos-self.start).dot(self.dir).clamp(0.,self.distance);
        if (self.start+self.dir*along).distance_squared(pos)>radius*radius{return}
        let o=(q.conjugate()*(self.start-pos))/scale;
        let d=(q.conjugate()*self.dir)/scale;
        let point=|v:Vertex|Vec3::from_array(if skin.is_empty(){v}else{crate::gpu::deform(v,skin)}.position);
        for tri in indices.chunks_exact(3) {
            let [a,b,c]=[tri[0],tri[1],tri[2]].map(|j|points[j as usize]);
            let (p,r,s)=(point(a),point(b),point(c));
            let Some((z,u,v))=intersect(o,d,p,r,s) else{continue};
            if z>=self.distance {continue}
            let [a,b,c]=[a,b,c].map(|x|if item[0][3]>=4.{planar(x,scale)}else{Vec2::from_array(x.uv)});
            let st=a+(b-a)*u+(c-a)*v;
            let uv=Vec2::new(Vec3::from_slice(&item[4]).dot(st.extend(1.)),Vec3::from_slice(&item[5]).dot(st.extend(1.)));
            let layer=item[2][3] as u32;
            let image=if layer>=512{scene.used.high.get(&(layer-512))}else{scene.used.layers.get(&layer)};
            if let Some(image)=image && let Some(data)=image.0.iter().find(|d|!d.is_empty()){
                let side=((data.len()/4) as f32).sqrt() as usize;
                let coord=|v:f32|((v.rem_euclid(1.)*side as f32) as usize)%side;
                if let Some(alpha)=data.get(4*(coord(uv.y)*side+coord(uv.x))+3)
                    && (*alpha as f32)<255.*(if item[3][3]<0.{0.01}else{item[3][3]}) {continue}
            }
            let e=q*((r-p)*scale);
            let f=q*((s-p)*scale);
            let normal=e.cross(f).normalize_or_zero();
            let binormal=(f*(b.x-a.x)-e*(c.x-a.x)).normalize_or_zero();
            let offset=self.start+self.dir*z-pos;
            self.distance=z;
            self.hit=Some(Hit{object,actor,offset,surface:TouchSurface{face,position:scene.roots[0].1+pos+offset,
                st:st.extend(0.),uv:Vec3::new(uv.x,1.-uv.y,0.),normal,binormal}});
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn names_follow_settings_without_changing_objects(){
        let id=Uuid::from_u128(4);
        let mut n=Names::default();
        assert!(n.request([id,id].into_iter()).is_some());
        assert!(n.request([id].into_iter()).is_none());
        n.put(AvatarNameData{id,username:"alex".into(),display_name:"River".into(),..Default::default()});
        assert_eq!(n.label(id,"Alex Resident"),"River");
        n.mode=1;assert_eq!(n.label(id,"Alex"),"River (alex)");
        n.mode=2;assert_eq!(n.label(id,"Alex"),"alex");
        assert_eq!(n.label(Uuid::nil(),"Panel"),"Panel");
    }
    #[test]
    fn hit_returns_barycentric_coordinates(){
        let hit=intersect(Vec3::new(0.2,0.3,2.),-Vec3::Z,Vec3::ZERO,Vec3::X,Vec3::Y).unwrap();
        assert_eq!(hit,(2.,0.2,0.3));
        assert!(intersect(Vec3::ONE,-Vec3::Z,Vec3::ZERO,Vec3::X,Vec3::Y).is_none());
    }
    #[test]
    fn pick_tracks_nearest_instance_and_face_coordinates(){
        let mut scene=Batch::default();
        scene.roots.push((Uuid::nil(),Vec3::new(8.,2.,1000.),Quat::IDENTITY));
        let id=Uuid::from_u128(41);
        scene.sources.push((id,7,0));
        scene.sources.push((Uuid::from_u128(42),9,0));
        let mut r=Ray{start:Vec3::new(0.25,0.25,3.),dir:-Vec3::Z,distance:32.,hit:None};
        let vertices=[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]].map(|position|Vertex{
            position,uv:[position[0],position[1]],colour:[1.;3],joints:[0;4],weights:[0;4]
        });
        let mut item=[[0.,0.,1.,1.],[0.,0.,0.,1.],[1.,1.,1.,0.],[1.;4],[1.,0.,0.,0.],[0.,-1.,1.,0.]];
        r.face(&scene,1,item,&vertices,&[0,1,2],&[]);
        item[0][2]=0.;
        r.face(&scene,2,item,&vertices,&[0,1,2],&[]);
        let h=r.hit.unwrap();
        assert_eq!(h.object,id);
        assert_eq!(h.surface.face,7);
        assert_eq!(h.surface.position,Vec3::new(8.25,2.25,1001.));
        assert_eq!(h.surface.uv,Vec3::new(0.25,0.25,0.));
    }
    #[test]
    fn stale_selections_and_dialog_replays_are_rejected(){
        let mut ui=Ui::default();
        let mut q=VecDeque::new();
        assert!(ui.command(22,"1\t0",&mut q).is_none());
        ui.event(&NetEvent::ScriptDialog{sender:"127.0.0.1:1".parse().unwrap(),object_id:Uuid::from_u128(2),
            owner_id:Uuid::nil(),owner_name:String::new(),object_name:"Chair".into(),message:"Select".into(),
            channel:-42,buttons:vec!["Sit".into(),"Pose".into()]});
        assert!(ui.command(23,"1\t2",&mut q).is_none());
        ui.command(23,"1\t1",&mut q).unwrap();
        assert!(matches!(q.pop_front(),Some(NetCommand::ScriptDialogReply{index:1,channel:-42,label,..}) if label=="Pose"));
        assert!(ui.command(23,"1\t1",&mut q).is_none());
    }
}

#[test]
fn planar_coordinates_scale_with_the_face(){
    let mut v=Vertex{position:[0.25,0.5,0.],colour:[0.,0.,1.],uv:[0.;2],joints:[0;4],weights:[0;4]};
    assert_eq!(planar(v,Vec3::new(4.,2.,1.)),Vec2::new(2.5,2.5));
    v.colour=[-1.,0.,0.];
    assert_eq!(planar(v,Vec3::new(4.,2.,1.)),Vec2::new(-1.5,0.5));
}
