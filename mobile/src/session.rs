//! Single session independent of Vulkan surface lifetime. Menu snapshots stay in memory. No login response, grid error text or chat is logged.
use aurora_net::{AgentControls, NetError, LoginRequest, NetClient, NetCommand, NetEvent, control};
use glam::{Quat, Vec2, Vec3};
use std::{collections::HashMap, sync::{LazyLock, Mutex, MutexGuard}, time::{Duration, Instant}};

#[derive(Default)]
pub struct State {
    pub menu:crate::menu::Menu,
    pub settings:crate::settings::Settings,
    pub covered:bool,
    pub background:bool,
    pub last_event:Option<Instant>,
    pub circuit_lost:bool,
    pub phase: i32, // See status mapping in ViewerActivity.
    pub stop: bool,
    pub generation: u64,
    pub scene: Option<std::sync::Arc<crate::world::Batch>>,
    pub origin:Option<Vec3>,
    pub steps:HashMap<uuid::Uuid,(Vec3,Quat,Vec3)>,
    pub first: bool,
    pub loaded: usize,
    pub cached: usize,
    pub textures: usize,
    pub wanted: usize,
    pub pbr: usize,
    pub total: usize,
    pub avatars: usize,
    pub input: (Vec2, f32, f32, f32),
    pub region: String,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
pub fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}


impl State {
    pub fn visibility(&mut self,hidden:bool)->bool {
        if hidden && !matches!(self.phase,2|3) {return false}
        self.background=hidden;
        if hidden {self.input.0=Vec2::ZERO;self.steps.clear();}
        true
    }
}

#[test]
fn hidden_session_keeps_presence_but_releases_movement(){
    let mut s=State::default();
    assert!(!s.visibility(true));
    s.phase=3;
    s.input.0=Vec2::X;
    s.input.1=1.2;
    assert!(s.visibility(true) && s.background && !s.stop);
    assert_eq!(s.input.0,Vec2::ZERO);
    assert_eq!(s.input.1,1.2);
    assert!(s.visibility(false) && !s.background);
    s.phase=4;
    assert!(!s.visibility(true));
}

pub fn start(req: LoginRequest, restore:bool) {
    let mut s = state();
    if (1..=4).contains(&s.phase) { return; }
    s.menu=Default::default();
    s.menu.hide_objects=s.settings.objects==0;
    let prefs=s.settings;
    s.menu.rlv.configure(prefs);
    s.menu.speech=s.settings.speech;
    s.menu.inbox.names.mode=s.settings.names;
    s.background=false;
    s.last_event=None;
    s.circuit_lost=false;
    s.phase = 1;
    s.first = false;
    s.origin=None; s.steps.clear();
    s.loaded = 0;
    s.cached=0;
    s.textures=0;
    s.wanted=0;
    s.pbr=0;
    s.total = 0;
    s.avatars = 0;
    s.stop = false;
    s.input = Default::default();
    drop(s);
    let worker = std::thread::Builder::new().name("grid".into()).spawn(move || {
        let end = session(req,restore);
        let mut s = state();
        s.menu=Default::default();
        s.phase = end;
        s.background=false;
        s.scene = None;
        s.region.clear();
        s.generation += 1;
                crate::bridge::wake();
    });
    if worker.is_err() { state().phase = 12; }
}

pub fn stop() {
    let mut s = state();
    if (1..=3).contains(&s.phase) {
        s.phase = 4;
        s.stop = true;
        s.input = Default::default();
    }
}

fn controls(at: Vec3, (v, yaw, pitch, facing): (Vec2, f32, f32, f32)) -> AgentControls {
    let mut flags = 0;
    if v.y < -0.12 { flags |= control::AT_POS; }
    if v.y > 0.12 { flags |= control::AT_NEG; }
    if v.x < -0.12 { flags |= control::LEFT_POS; }
    if v.x > 0.12 { flags |= control::LEFT_NEG; }
    let body = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2 - facing);
    let view = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2-yaw)*Quat::from_rotation_y(-pitch);
    let head = body * Quat::from_rotation_y(-pitch);
    AgentControls {
        camera_center: at + Vec3::Z * 0.65,
        camera_at: view * Vec3::X, camera_left: view * Vec3::Y, camera_up: view * Vec3::Z,
        body_rotation: body, head_rotation: head, control_flags: flags, far: crate::settings::Settings::default().draw as f32,
        ..Default::default()
    }
}

fn session(req: LoginRequest, restore:bool) -> i32 {
    let net = match NetClient::new_mobile() {
        Ok(net) => net,
        Err(NetError::Io(_)) => return 12,
        Err(NetError::Http(_)) => return 13,
    };
    if state().stop { return 0; }
    net.send(NetCommand::Login(Box::new(req)));
    let mut started = Instant::now();
    let mut closing = None;
    let mut result = 0;
    let mut region = None;
    let mut agent = None;
    let mut local:Option<u32> = None;
    let mut position = None;
    let mut folders=Vec::new();
    let mut waiting=std::collections::HashSet::new();
    let mut fetched=Instant::now();
    let mut teleport=Instant::now();
    let mut names: HashMap<u64,String> = HashMap::new();
    let mut outfit:Option<crate::outfit::Restore>=None;
    let mut world = crate::world::World::default();
    let mut last_profile=Instant::now();
    let mut requested_groups=false;
    let mut running=None;
    let mut last_yaw = f32::NAN;
    let mut last_origin=Vec3::ZERO;
    let mut speed=Vec3::ZERO;
    let mut steps=HashMap::new();
    let mut moved=false;
    let mut last_walk=None::<Instant>;
    let mut bases = HashMap::new();
    let mut image_bases = HashMap::new();
    let mut tick = Instant::now();
    let mut frame = Instant::now();
    let mut dirty = true;
    let mut hidden=false;
    let mut last_event=None;
    loop {
        if let Some(deadline) = closing {
            if Instant::now() >= deadline { return result; }
        } else if state().stop || (position.is_none() && started.elapsed().as_secs() > 55) {
            if !state().stop { result = 10; }
            state().phase = 4;
            net.set_controls(AgentControls::default());
            net.send(NetCommand::Logout);
            closing = Some(Instant::now() + Duration::from_secs(5));
        }
        let background=state().background;
        if hidden!=background {
            hidden=background;
            dirty=true;
            tick=Instant::now()-Duration::from_millis(200);
        }
        if tick.elapsed() >= Duration::from_millis(if hidden {150}else{33}) && closing.is_none() {
            tick = Instant::now();
            if let (Some(id),Some(_)) = (local,position) {
                if let Some(at) = crate::world::agent_position(&world.nodes,id) { position=Some(at); }
            }
            if let Some(origin) = position {
                let (commands,fetch)={
                    let mut s=state();
                    s.last_event=last_event;
                    let m=&mut s.menu;
                    m.bag.expire();
                    if last_profile.elapsed().as_millis()>=400 {m.expire_relay();}
                    if let (Some(handle),Some(me))=(region,agent) {
                        m.rlv.seated=local.and_then(|k|world.nodes.get(&k)).is_some_and(|n|n.parent!=0);
                        m.ui.dispatch(&world,handle,me,&net,&m.rlv,origin);
                        if !hidden && m.ui.focus.is_some(){crate::bridge::wake();}
                    }
                    if m.teleport==1 && teleport.elapsed().as_secs()>60 && m.commands.is_empty() {m.teleport=2;}
                    if m.pending && fetched.elapsed().as_secs()>30 {
                        m.failed=true;m.pending=false;waiting.clear();
                    }
                    (std::mem::take(&mut m.commands),std::mem::take(&mut m.requested))
                };
                if last_profile.elapsed()>=Duration::from_millis(400){
                    let texture={
                        let mut s=state();
                        let r=&mut s.menu.rlv;
                        r.refresh(&world,local,origin);
                        r.overlays.first().map(|o|o.texture).filter(|id|!id.is_nil() && r.image.as_ref().is_none_or(|(k,_)|k!=id))
                    };
                    if let Some(id)=texture && let Some(bytes)=world.images.overlay(&net,id){
                        let mut s=state();
                        if s.menu.rlv.overlays.first().is_some_and(|o|o.texture==id){s.menu.rlv.image=Some((id,bytes));}
                    }
                    last_profile=Instant::now();
                    let (request,pictures)={
                        let mut s=state();
                        let mut ids:Vec<_>=s.menu.inbox.speakers().collect();
                        ids.extend(s.menu.ui.bubbles.keys().copied());
                        ids.extend(s.menu.actions.friends.keys().copied().take(1500));
                        if let Some(scene)=&s.scene {ids.extend(scene.tags.iter().map(|t|t.0));}
                        if let Some(cmd)=s.menu.inbox.names.request(ids.into_iter()){net.send(cmd);}
                        (s.menu.inbox.next_profile(),s.menu.inbox.pictures())
                    };
                    if let Some(request)=request {net.send(request);}
                    if !hidden {
                        let previews={
                            let s=state();
                            let bag=&s.menu.bag;
                            bag.visible.iter().filter(|(id,_)|!s.menu.rlv.has("showinv") && !bag.previews.contains_key(*id))
                                .map(|(&id,&tex)|(id,tex)).collect::<Vec<_>>()
                        };
                        for (item,tex) in previews {
                            if let Some(rgba)=world.images.portrait(&net,tex){
                                let mut s=state();
                                if s.menu.bag.visible.get(&item)==Some(&tex){s.menu.bag.previews.insert(item,rgba);}
                            }
                        }
                    }
                    for id in pictures {
                        if let Some(bytes)=world.images.portrait(&net,id){
                            let mut s=state();
                            if s.menu.inbox.icons.len()<128 {s.menu.inbox.icons.insert(id,bytes);}
                        }
                    }
                }
                for cmd in commands {
                    if matches!(cmd,NetCommand::EditInventory{..}|NetCommand::UpdateOutfit{..}){outfit=None;}
                    if !state().menu.rlv.permit(&cmd){continue}
                    // Menu::command already applied the speech policy. Check public
                    // packets against newer rules without ever redirecting them twice.
                    if let NetCommand::Chat{message,channel:0,chat_type}=&cmd {
                        let check=state().menu.rlv.outgoing_chat(message,0,*chat_type);
                        if !matches!(check.as_slice(),[NetCommand::Chat{message:m,channel:0,..}] if m==message){continue}
                    }
                    if matches!(cmd,NetCommand::TeleportLandmark(_)|NetCommand::TeleportHome|NetCommand::AcceptLure{..}) {teleport=Instant::now();}
                    net.send(cmd);
                }
                if fetch && let Some(owner)=agent {
                    fetched=Instant::now();
                    waiting=folders.iter().copied().collect();
                    let mut s=state();
                    s.menu.begin(!waiting.is_empty());
                    drop(s);
                    for group in folders.chunks(8) {
                        net.send(NetCommand::FetchInventory{folders:group.to_vec(),owner,library:false});
                    }
                }
                if let (Some(id),Some(r))=(local,outfit.as_mut()) {
                    if r.started.is_none() && world.stream.base.is_some() {
                        r.started=Some(Instant::now());
                        net.send(NetCommand::FetchInventory {folders:vec![r.folder],owner:r.agent,library:false});
                    }
                    if r.started.is_some_and(|t|t.elapsed().as_secs()>=12) {
                        let worn:std::collections::HashSet<_>=world.nodes.values()
                            .filter(|n|n.parent==id).filter_map(|n|n.item).collect();
                        // A simulator-reported attachment may still be in transit.
                        let settled=r.expected.iter().all(|obj|world.nodes.values().any(|n|n.parent==id && n.id==*obj));
                        if settled || r.started.is_some_and(|t|t.elapsed().as_secs()>30) {
                            let plan=outfit.take().unwrap();
                            if settled {
                                let list=plan.missing(&worn);
                                if !list.is_empty() { net.send(NetCommand::RezAttachments(list)); }
                            }
                        }
                    }
                }
                let (input,first,settings,changed,eye) = {
                    let mut s=state();
                    let changed=s.origin!=Some(origin) || !steps.is_empty() || moved;
                    if moved || s.origin!=Some(origin){
                        s.steps.insert(uuid::Uuid::nil(),(origin,Quat::IDENTITY,speed));
                    }
                    if s.steps.len()+steps.len()>1024 {s.steps.clear();}
                    s.steps.extend(steps.drain());
                    moved=false;
                    s.origin=Some(origin);
                    if s.background {s.input.0=Vec2::ZERO;s.steps.clear();}
                    (s.input,s.menu.rlv.allow_first(s.first),s.menu.rlv.camera_settings(s.settings),changed,s.menu.eye.filter(|_|s.menu.detached && !s.menu.rlv.locked()))
                };
                if changed && !hidden {crate::bridge::wake();}
                let replacement=state().menu.rlv.texture();
                dirty |= world.images.replacement!=replacement;
                world.images.replacement=replacement;
                dirty |= world.settings!=settings;
                world.settings=settings;
                world.motions.basic=settings.basic!=0;
                world.images.settings=settings;
                world.stream.settings=settings;
                let mut c = controls(origin,input);
                {
                    let mut s=state();
                    let blocked=s.menu.rlv.has("fly") || s.menu.rlv.seated;
                    c.control_flags|=s.menu.actions.flags(blocked);
                }
                if running!=Some(settings.run) {
                    net.send(NetCommand::SetAlwaysRun(settings.run!=0));
                    running=Some(settings.run);
                }
                c.far=settings.draw as f32;
                c.camera_center=origin+eye.unwrap_or_else(||crate::controls::eye_offset(c.camera_at,first,settings));
                net.set_controls(c);
                dirty |= world.stream.poll(&net,&mut world.images,&mut world.motions) || frame.elapsed() >= Duration::from_secs(2);
                // A change in view does not change geometry on every frame.
                dirty |= !last_yaw.is_finite() || (input.1-last_yaw).abs()>0.55
                    || last_origin.distance_squared(origin)>1.44;
                if last_walk.is_some_and(|t|t.elapsed()>=Duration::from_millis(370)){
                    last_walk=None;
                    dirty=true;
                }
                if !hidden && dirty && frame.elapsed() >= Duration::from_millis(125) {
                    let people=crate::menu::nearby(&world,local,origin);
                    {
                        let s=state();
                        world.images.quality.clone_from(&s.menu.quality);
                        world.images.friends.clear();
                        if settings.hd_scope==2{world.images.friends.extend(s.menu.actions.friends.keys().copied());}
                    }
                    let batch = world.build(&net,origin,local,input.1);
                    last_yaw = input.1;
                    last_origin=origin;
                    let mut s = state();
                    s.menu.people=people;
                    s.menu.location=format!("{:.0} / {:.0} / {:.0}",origin.x,origin.y,origin.z);
                    s.loaded = batch.loaded;
                    s.cached = batch.cached;
                    s.textures = batch.used.layers.len();
                    s.wanted = batch.used.wanted.len();
                    s.pbr = batch.used.pbr;
                    s.total = batch.total;
                    s.avatars = batch.avatars;
                    s.scene = Some(std::sync::Arc::new(batch));
                    s.generation += 1;
                crate::bridge::wake();
                    frame = Instant::now();
                    dirty = false;
                }
            }
        }
        let Ok((_, event)) = net.events.recv_timeout(Duration::from_millis(if hidden {80}else{8})) else { continue };
        if !matches!(&event,NetEvent::Disconnected{..} | NetEvent::LoggedOut) {
            last_event=Some(Instant::now());
        }
        if closing.is_some() {
            if matches!(event, NetEvent::LoggedOut | NetEvent::Disconnected { .. } | NetEvent::LoginFailed { .. }) {
                return result;
            }
            continue;
        }
        match &event {
            NetEvent::InventoryContents(_)|NetEvent::InventoryUpdated{..}|NetEvent::InventoryItems(_)
            |NetEvent::InventoryFetchFailed{..}|NetEvent::InventoryItemsFailed{..}
            |NetEvent::InventoryItemsMissing{..}|NetEvent::InventoryEdited{..}|NetEvent::InventoryTreeFetched{..}
            |NetEvent::OutfitUpdated{..}|NetEvent::InventoryFavoriteUpdated{..}=>{
                let mut s=state();
                let m=&mut s.menu;
                m.bag.event(&event,&m.rlv,&mut m.commands);
            }
            NetEvent::InstantMessage(_)|NetEvent::FriendsOnline{..}|NetEvent::FriendshipTerminated(_)
            |NetEvent::ScriptQuestion{..}|NetEvent::Balance(_)|NetEvent::MoneyTransaction{..}
            |NetEvent::Alert{..}|NetEvent::TeleportFailed{..}|NetEvent::TeleportFinished{..}
            |NetEvent::TeleportProgress{..}|NetEvent::TeleportLocal{..}=>state().menu.actions.event(&event),
            NetEvent::TeleportStarted{..}=>{
                teleport=Instant::now();
                let mut s=state();
                s.menu.teleport=1;
                s.menu.actions.event(&event);
            }
            _=>{}
        }
        match event {
            NetEvent::LoginFailed { mfa_required, tos_required, critical_required, bad_credentials,
                                    previous_session, next_server, error } => {
                if agent.is_some() { return 14; }
                return if mfa_required { 5 } else if bad_credentials { 6 }
                    else if tos_required || critical_required { 7 }
                    else if next_server.is_some() { 24 }
                    else if previous_session { 8 } else { failure_code(&error) };
            }
            NetEvent::LoggedIn(login) => {
                world.images.service=login.agent_appearance_service.clone();
                folders=crate::menu::folders(&aurora_net::inventory::parse_skeleton(&login.raw["inventory-skeleton"]));
                if restore {
                    outfit=aurora_net::inventory::parse_skeleton(&login.raw["inventory-skeleton"])
                        .into_iter().find(|f|f.type_default==46 && !f.id.is_nil())
                        .map(|f|crate::outfit::Restore::new(login.agent_id,f.id));
                }
                agent = Some(login.agent_id);
                state().menu.inbox.me=login.agent_id;
                let skeleton=aurora_net::inventory::parse_skeleton(&login.raw["inventory-skeleton"]);
                {
                    let mut s=state();
                    let a=&mut s.menu.actions;
                    a.agent_name=format!("{} {}",login.first_name,login.last_name);
                    a.cards=skeleton.iter().find(|f|f.type_default==2).map(|f|f.id).unwrap_or_default();
                    for b in login.raw["buddy-list"].as_array() {
                        let id=b["buddy_id"].as_uuid();
                        if !id.is_nil(){a.friends.insert(id,false);}
                    }
                }
                state().menu.ui.folder=skeleton.iter().find(|f|f.type_default==6).map(|f|f.id).unwrap_or_default();
                state().menu.ui.trash=skeleton.iter().find(|f|f.type_default==14).map(|f|f.id).unwrap_or_default();
                state().menu.bag.init(login.agent_id,login.inventory_root,skeleton);
                running=None;
                region = Some(login.region_handle());
                let mut s = state();
                if !s.stop { s.phase = 2; }
            }
            NetEvent::Capabilities {handle, caps} => {
                if let Some(asset) = caps.get("ViewerAsset") {
                    image_bases.insert(handle,asset.clone());
                    if region==Some(handle) { world.images.base=Some(asset.clone()); }
                }
                if let Some(base) = caps.get("ViewerAsset").or_else(|| caps.get("GetMesh2")).or_else(|| caps.get("GetMesh")) {
                    bases.insert(handle,base.clone());
                    if region == Some(handle) {
                        world.stream.base = Some(base.clone());
                        dirty = true;
                    }
                }
            }
            NetEvent::RegionHandshake(r) => {
                if Some(r.handle) == region { state().region = r.name.clone(); }
                names.insert(r.handle, r.name.clone());
            }
            NetEvent::MainRegionChanged { handle } if Some(handle) != region => {
                outfit=None; world.clear(&net);
                local = None;
                state().menu.ground=false;
                position = None;
                started = Instant::now();
                running=None;
                region = Some(handle);
                world.stream.base = bases.get(&handle).cloned();
                world.images.base = image_bases.get(&handle).cloned();
                let mut s = state();
                s.origin=None; s.steps.clear();
                s.scene = Some(Default::default());
                s.generation += 1;
                crate::bridge::wake();
                s.phase = 2;
            }
            NetEvent::AgentMovementComplete { handle, position: p, .. } if p.is_finite() => {
                if region != Some(handle) { outfit=None; world.clear(&net); local = None; }
                running=None;
                region = Some(handle);
                world.stream.base = bases.get(&handle).cloned();
                world.images.base = image_bases.get(&handle).cloned();
                if !requested_groups {net.send(NetCommand::RequestGroups);net.send(NetCommand::RequestBalance);requested_groups=true;}
                position = Some(p);
                speed=Vec3::ZERO; steps.clear(); moved=false;
                let mut s = state();
                if s.stop { continue; }
                s.menu.ui.reset_region();
                s.menu.actions.crossing();
                s.menu.detached=false;s.menu.eye=None;
                s.menu.rlv.crossing();
                s.menu.teleport=0;
                s.phase = 3;
                s.region = names.get(&handle).cloned().unwrap_or_default();
                s.origin=None; s.steps.clear();
                s.scene = Some(Default::default());
                s.generation += 1;
                crate::bridge::wake();
                dirty = true;
            }
            NetEvent::GltfOverrides {handle,local_id,sides} if Some(handle)==region => {
                if sides.is_empty() { world.overrides.remove(&local_id); }
                else if world.overrides.len()<32768 {
                    let values=sides.into_iter().map(|(i,v)|(i,aurora_assets::material::PbrOverride::from_llsd(&v))).collect();
                    world.overrides.insert(local_id,values);
                }
                dirty=true;
            }
            NetEvent::DisplayNames{names,..}=>{
                let mut s=state();
                for n in names {s.menu.inbox.names.put(n);}
            }
            NetEvent::DisplayNameUpdate{name,..}=>state().menu.inbox.names.put(name),
            e @ (NetEvent::ScriptDialog{..}|NetEvent::ObjectProperties(_)|NetEvent::TaskInventory{..}
                |NetEvent::PayPrice{..}|NetEvent::ActiveGroup{..})=>state().menu.ui.event(&e),
            e @ (NetEvent::InstantMessage(_) | NetEvent::SessionInvite(_) | NetEvent::SessionStarted{..}
                | NetEvent::SessionError{..} | NetEvent::SessionClosed{..} | NetEvent::ChatSessionReply{..}
                | NetEvent::Groups(_) | NetEvent::GroupDropped(_) | NetEvent::AvatarProfile(_) | NetEvent::GroupProfile(_))
                =>{
                    let mut s=state();
                    if s.menu.rlv.allow_im_event(&e,s.menu.inbox.me){s.menu.ui.event(&e);s.menu.inbox.event(e);}
                }
            NetEvent::TeleportRegionResolved{request,result:Ok(handle)}=>{
                if let (Some(region),Some(origin))=(region,position) {
                    let command=state().menu.rlv.resolved(request,handle,region,origin);
                    if let Some(cmd)=command{net.send(cmd);}
                }
            }
            NetEvent::Chat(mut c) => {
                let me=agent.unwrap_or_default();
                let result={
                    let mut s=state();
                    let r=&mut s.menu.rlv;
                    r.origin=position;
                    r.seated=local.and_then(|k|world.nodes.get(&k)).is_some_and(|n|n.parent!=0);
                    r.receive(&c,me,&world,local,region.unwrap_or_default())
                };
                if let Some(commands)=result{
                    for cmd in commands {net.send(cmd);}
                    crate::bridge::wake();
                    continue
                }
                if c.chat_type==aurora_net::ChatType::OwnerSay {
                    if !c.message.starts_with('@'){state().menu.line(uuid::Uuid::nil(),&c.from_name,&c.message,true);}
                    continue
                }
                if !(c.source_type==aurora_net::ChatSourceType::Object && c.owner_id==me)
                    && !state().menu.rlv.receive_chat(&mut c,me){continue}
                if matches!(c.chat_type,aurora_net::ChatType::Normal|aurora_net::ChatType::Shout|aurora_net::ChatType::Whisper|aurora_net::ChatType::Region) {
                    let id=if matches!(c.source_type,aurora_net::ChatSourceType::Agent){c.source_id}else{uuid::Uuid::nil()};
                    let mut s=state();
                    if s.menu.duplicate_relay(&c,me){continue}
                    s.menu.line(id,&c.from_name,&c.message,matches!(c.source_type,aurora_net::ChatSourceType::Object));
                }
            }
            NetEvent::TeleportFailed{..}=>state().menu.teleport=2,
            NetEvent::TeleportLocal{..}=>{let mut s=state();s.menu.teleport=0;s.menu.detached=false;s.menu.eye=None;},
            NetEvent::InventoryContents(contents) => {
                for f in contents {
                    if Some(f.owner_id)==agent && waiting.remove(&f.folder_id) {
                        let mut s=state();
                        s.menu.inventory(&f);
                        s.menu.pending=!waiting.is_empty();
                    }
                    if let Some(r)=&mut outfit {r.snapshot(&net,f);}
                }
            }
            NetEvent::InventoryItems(items) => {
                if let Some(r)=&mut outfit { for i in items { r.receive(i); } }
            }
            NetEvent::AvatarAnimations {avatar,anims,sources} => {
                if Some(avatar)==agent {
                    state().menu.ground=anims.iter().any(|(id,_)|matches!(id.as_u128(),
                        0x1c7600d6661fb87befe2d7421eb93c86|0x1a2bd58e87ff0df80b4c53e047b0bb6e));
                }
                world.motions.update(avatar,anims,&sources);
                dirty=true;
            }
            NetEvent::Appearance(a) => {
                world.motions.appearance(a.avatar_id,&a.visual_params);
                dirty=true;
                if let Some(r)=outfit.as_mut().filter(|r|r.agent==a.avatar_id) {
                    r.seen_version=r.seen_version.max(a.cof_version);
                    r.expected=a.attachments.iter().map(|x|x.0).collect();
                }
                if let Some(te)=a.texture_entry {
                    if world.appearances.len()<512 { world.appearances.insert(a.avatar_id,te); }
                    dirty=true;
                }
            }
            NetEvent::ObjectUpdates { handle, objects: batch } if Some(handle) == region => {
                for o in batch {
                    let id = o.local_id;
                    if Some(o.full_id) == agent {
                        if let Some(previous)=local{
                            let anims=world.leave_seat(previous,o.parent_id);
                            if !anims.is_empty(){net.send(NetCommand::AgentAnimations{anims,start:false});}
                        }
                        local = Some(id);
                        speed=if o.parent_id==0 {o.velocity} else {Vec3::ZERO};
                        moved=true;
                    }
                    if let Some(prev)=world.nodes.remove(&id) && prev.id!=o.full_id {
                        state().menu.rlv.forget(prev.id);
                        world.overrides.remove(&id);
                    }
                    if world.nodes.len() >= 32768 && !o.is_avatar() { continue; }
                    if let Some(node) = crate::world::Node::from(o) { world.nodes.insert(id,node); }
                }
                dirty = true;
            }
            NetEvent::TerseUpdates { handle, updates } if Some(handle) == region => {
                for u in updates {
                    if !u.position.is_finite() || !u.rotation.is_finite() { continue; }
                    if let Some(item) = world.nodes.get_mut(&u.local_id) {
                        if item.avatar && item.parent==0 {
                            if Some(u.local_id)==local {
                                speed=u.velocity;
                                moved=true;
                            }else if steps.len()<512 {
                                steps.insert(item.id,(u.position,u.rotation,u.velocity));
                            }
                            if item.position.distance_squared(u.position)>0.000225 {
                                if last_walk.is_none() || frame.elapsed()>=Duration::from_millis(300){dirty=true;}
                                last_walk=Some(Instant::now());
                            }
                        }else{dirty=true;}
                        item.position = u.position;
                        item.rotation = u.rotation;
                        if !item.avatar && u.state!=0 {item.point=u.state.rotate_left(4);}
                        if let Some(te) = u.texture_entry { item.te = Some(te); dirty=true; }
                    }
                }
            }
            NetEvent::ObjectsKilled { handle, local_ids } if Some(handle) == region => {
                if let Some(id)=local{
                    let anims=world.remove_seat(id,&local_ids);
                    if !anims.is_empty(){net.send(NetCommand::AgentAnimations{anims,start:false});}
                }
                for id in local_ids {
                    if world.nodes.get(&id).is_some_and(|n|Some(n.parent)==local && n.item.is_some()) { outfit=None; }
                    if let Some(n)=world.nodes.remove(&id){state().menu.rlv.forget(n.id);}
                    world.overrides.remove(&id);
                    if local==Some(id) { local=None; }
                }
                dirty = true;
            }
            NetEvent::LoggedOut => return 0,
            NetEvent::Disconnected { lost,.. } => {state().circuit_lost=lost;return 11},
            _ => {}
        }
    }
}

#[test]
fn forward_right_and_release() {
    let c = controls(Vec3::ZERO, (Vec2::new(1.,-1.), 0., 0., 0.));
    assert_eq!(c.control_flags, control::AT_POS | control::LEFT_NEG);
    assert!((c.camera_at - Vec3::Y).length() < 0.001);
    assert_eq!(controls(Vec3::ZERO, Default::default()).control_flags, 0);
    let orbit=controls(Vec3::ZERO,(Vec2::ZERO,std::f32::consts::PI,0.,0.));
    assert_eq!(orbit.body_rotation,c.body_rotation);
    assert_eq!(orbit.head_rotation,c.head_rotation);
    assert!((orbit.camera_at+Vec3::Y).length()<0.001);
}

// Pass only a fixed, localised status to Java. Never display raw server text.
fn failure_code(error: &str) -> i32 {
    match error {
        "network error: dns" => 15,
        "network error: tls" => 16,
        "network error: timeout" => 17,
        "network error: connect" => 18,
        "network error: response" => 19,
        "network error: HTTP 429 Too Many Requests" => 20,
        s if s.starts_with("network error: HTTP 5") => 21,
        s if s.starts_with("network error: HTTP ") => 22,
        "invalid-reply" => 23,
        "redirect" => 24,
        "viewer-update" => 25,
        "account" => 26,
        "maintenance" => 21,
        "location" => 27,
        "presence" => 8,
        "refused" => 28,
        _ => 9,
    }
}

#[test]
fn mobile_clients_construct_without_a_grid() {
    let _client = NetClient::new_mobile().expect("mobile HTTP and simulator setup");
}

#[test]
fn only_known_failure_categories_reach_the_ui() {
    assert_eq!(failure_code("network error: tls"), 16);
    assert_eq!(failure_code("network error: dns"), 15);
    assert_eq!(failure_code("network error: HTTP 503 Service Unavailable"), 21);
    assert_eq!(failure_code("network error: HTTP 429 Too Many Requests"), 20);
    assert_eq!(failure_code("refused"), 28);
    assert_eq!(failure_code("unrecognised server text"), 9);
}
