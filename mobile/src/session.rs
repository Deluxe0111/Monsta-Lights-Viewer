//! Single foreground session. Only non-sensitive UI codes and display geometry
//! cross back to the activity. No login response, grid error text or chat is logged.
use aurora_net::{AgentControls, NetError, LoginRequest, NetClient, NetCommand, NetEvent, control};
use glam::{Quat, Vec2, Vec3};
use std::{collections::HashMap, sync::{LazyLock, Mutex, MutexGuard}, time::{Duration, Instant}};

#[derive(Default)]
pub struct State {
    pub phase: i32, // See status mapping in ViewerActivity.
    pub stop: bool,
    pub generation: u64,
    pub scene: Option<Vec<Marker>>,
    pub input: (Vec2, f32, f32),
    pub region: String,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(Default::default);
pub fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Copy)]
pub struct Marker {
    pub position: Vec3,
    pub size: Vec3,
    pub rotation: Quat,
    pub colour: Vec3,
}

pub fn start(req: LoginRequest) {
    let mut s = state();
    if (1..=4).contains(&s.phase) { return; }
    s.phase = 1;
    s.stop = false;
    s.input = Default::default();
    drop(s);
    let worker = std::thread::Builder::new().name("grid".into()).spawn(move || {
        let end = session(req);
        let mut s = state();
        s.phase = end;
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

fn controls(at: Vec3, (v, yaw, pitch): (Vec2, f32, f32)) -> AgentControls {
    let mut flags = 0;
    if v.y < -0.12 { flags |= control::AT_POS; }
    if v.y > 0.12 { flags |= control::AT_NEG; }
    if v.x < -0.12 { flags |= control::LEFT_POS; }
    if v.x > 0.12 { flags |= control::LEFT_NEG; }
    let body = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2 - yaw);
    let head = body * Quat::from_rotation_y(-pitch);
    AgentControls {
        camera_center: at + Vec3::Z * 0.65,
        camera_at: head * Vec3::X, camera_left: head * Vec3::Y, camera_up: head * Vec3::Z,
        body_rotation: body, head_rotation: head, control_flags: flags, far: 48.,
        ..Default::default()
    }
}

fn session(req: LoginRequest) -> i32 {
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
    let mut local = None;
    let mut position = None;
    let mut names: HashMap<u64,String> = HashMap::new();
    let mut objects: HashMap<u32, Marker> = HashMap::new();
    let mut tick = Instant::now();
    let mut frame = Instant::now();
    let mut dirty = true;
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
        if tick.elapsed() >= Duration::from_millis(33) && closing.is_none() {
            tick = Instant::now();
            if let Some(origin) = position {
                let input = state().input;
                net.set_controls(controls(origin, input));
                if dirty && frame.elapsed() >= Duration::from_millis(125) {
                    let mut markers = Vec::new();
                    for item in objects.values() {
                        let offset: Vec3 = item.position - origin;
                        if offset.length_squared() <= 48. * 48. {
                            markers.push(Marker { position: offset, ..*item });
                        }
                    }
                    markers.sort_unstable_by(|a,b| a.position.length_squared().total_cmp(&b.position.length_squared()));
                    markers.truncate(768);
                    let mut s = state();
                    s.scene = Some(markers);
                    s.generation += 1;
                crate::bridge::wake();
                    frame = Instant::now();
                    dirty = false;
                }
            }
        }
        let Ok((_, event)) = net.events.recv_timeout(Duration::from_millis(15)) else { continue };
        if closing.is_some() {
            if matches!(event, NetEvent::LoggedOut | NetEvent::Disconnected { .. } | NetEvent::LoginFailed { .. }) {
                return result;
            }
            continue;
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
                agent = Some(login.agent_id);
                region = Some(login.region_handle());
                let mut s = state();
                if !s.stop { s.phase = 2; }
            }
            NetEvent::RegionHandshake(r) => {
                if Some(r.handle) == region { state().region = r.name.clone(); }
                names.insert(r.handle, r.name.clone());
            }
            NetEvent::MainRegionChanged { handle } if Some(handle) != region => {
                objects.clear();
                local = None;
                position = None;
                started = Instant::now();
                region = Some(handle);
                let mut s = state();
                s.scene = Some(Vec::new());
                s.generation += 1;
                crate::bridge::wake();
                s.phase = 2;
            }
            NetEvent::AgentMovementComplete { handle, position: p, .. } if p.is_finite() => {
                if region != Some(handle) { objects.clear(); local = None; }
                region = Some(handle);
                position = Some(p);
                let mut s = state();
                if s.stop { continue; }
                s.phase = 3;
                s.region = names.get(&handle).cloned().unwrap_or_default();
                s.scene = Some(Vec::new());
                s.generation += 1;
                crate::bridge::wake();
                dirty = true;
            }
            NetEvent::ObjectUpdates { handle, objects: batch } if Some(handle) == region => {
                for o in batch {
                    objects.remove(&o.local_id);
                    dirty = true;
                    if o.parent_id != 0 || !o.position.is_finite() { continue; }
                    if Some(o.full_id) == agent {
                        local = Some(o.local_id);
                        if position.is_some() { position = Some(o.position); }
                        continue;
                    }
                    if objects.len() >= 8192 || !o.scale.is_finite() || !o.rotation.is_finite() { continue; }
                    let avatar = o.is_avatar();
                    let colour = if avatar { Vec3::new(0.08, 0.9, 0.7) }
                        else if let Some(te) = &o.texture_entry {
                            let [r,g,b,a] = te.face(0).color;
                            if a < 0.1 { continue; }
                            Vec3::new(r,g,b) * 0.72
                        } else { Vec3::splat(0.45) };
                    let size = if avatar { Vec3::new(0.48,0.48,1.8) } else { o.scale };
                    objects.insert(o.local_id, Marker { position: o.position, size, rotation: o.rotation, colour });
                }
            }
            NetEvent::TerseUpdates { handle, updates } if Some(handle) == region => {
                for u in updates {
                    if !u.position.is_finite() || !u.rotation.is_finite() { continue; }
                    if Some(u.local_id) == local && position.is_some() {
                        position = Some(u.position);
                        dirty = true;
                    } else if let Some(item) = objects.get_mut(&u.local_id) {
                        item.position = u.position;
                        item.rotation = u.rotation;
                        dirty = true;
                    }
                }
            }
            NetEvent::ObjectsKilled { handle, local_ids } if Some(handle) == region => {
                for id in local_ids { objects.remove(&id); }
                dirty = true;
            }
            NetEvent::LoggedOut => return 0,
            NetEvent::Disconnected { .. } => return 11,
            _ => {}
        }
    }
}

#[test]
fn forward_right_and_release() {
    let c = controls(Vec3::ZERO, (Vec2::new(1.,-1.), 0., 0.));
    assert_eq!(c.control_flags, control::AT_POS | control::LEFT_NEG);
    assert!((c.camera_at - Vec3::Y).length() < 0.001);
    assert_eq!(controls(Vec3::ZERO, Default::default()).control_flags, 0);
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
