use glam::{Mat4, Vec2, Vec3};

pub struct Camera {
    pub settings:crate::settings::Settings,
    was_free:bool,
    wait_neutral:bool,
    pub live: bool,
    pub first: bool,
    position: Vec2,
    pub yaw: f32,
    pub facing:f32,
    pitch: f32,
    stick: Option<(u64, Vec2)>,
    look: Option<(u64, Vec2)>,
    motion: Vec2,
    pad: Vec2,
    turn: Vec2,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            was_free:false,wait_neutral:false,settings:Default::default(),live: false, first: false, position: Vec2::new(-3.2, -8.6), yaw: 0.355, facing:0.355, pitch: 0.19,
            stick: None, look: None, motion: Vec2::ZERO, pad: Vec2::ZERO, turn: Vec2::ZERO,
        }
    }
}

impl Camera {
    pub fn set_live(&mut self, live: bool) {
        self.cancel();
        self.was_free=false;
        self.wait_neutral=false;
        self.live = live;
        self.facing=self.yaw;
        self.first = false;
        self.pitch = if live { -0.18 } else { 0.19 };
    }

    pub fn set_first(&mut self,first:bool){
        if self.first==first{return}
        self.first=first;
        self.recentre();
    }

    fn steering(&mut self,dt:f32)->Vec2{
        let axes=self.axes();
        if self.first {self.facing=self.yaw;return axes}
        if axes.length_squared()<=0.12*0.12 {return Vec2::ZERO}
        let target=self.yaw+axes.x.atan2(-axes.y);
        let delta=target-self.facing;
        let limit=dt.clamp(0.,0.05)*12.;
        self.facing+=delta.sin().atan2(delta.cos()).clamp(-limit,limit);
        // Keep movement camera-relative even while the body turns.
        let angle=target-self.facing;
        Vec2::new(angle.sin(),-angle.cos())*axes.length()
    }

    pub fn recentre(&mut self) {
        if self.live {self.yaw=self.facing;}
        self.pitch=if self.first {0.} else if self.live {-0.18} else {0.19}; }

    pub fn down(&mut self, id: u64, point: Vec2, left: bool) {
        let slot = if left != (self.settings.swap_touch!=0) { &mut self.stick } else { &mut self.look };
        if slot.is_none() {
            *slot = Some((id, point));
        }
    }

    // Both axes are measured in units of the short side of the display.
    pub fn drag(&mut self, id: u64, p: Vec2) {
        if let Some((finger, start)) = self.stick {
            if finger == id {
                self.motion = ((p - start) * 7.).clamp_length_max(1.);
            }
        }
        if let Some((finger, last)) = &mut self.look {
            if *finger == id {
                let delta = p - *last;
                let gain=self.settings.touch_speed as f32*0.03;
                self.yaw += delta.x * gain;
                self.pitch = (self.pitch - delta.y * gain * if self.settings.invert_touch!=0 {-1.} else {1.}).clamp(-1.45, 1.45);
                *last = p;
            }
        }
    }

    pub fn up(&mut self, id: u64) {
        if self.stick.is_some_and(|s| s.0 == id) {
            self.stick = None;
            self.motion = Vec2::ZERO;
        }
        if self.look.is_some_and(|s| s.0 == id) {
            self.look = None;
        }
    }

    pub fn cancel(&mut self) {
        if self.live { crate::session::state().input.0 = Vec2::ZERO; }
        self.pad = Vec2::ZERO;
        self.turn = Vec2::ZERO;
        self.stick = None;
        self.look = None;
        self.motion = Vec2::ZERO;
    }

    pub fn sticks(&mut self, left: Vec2, right: Vec2) {
        let dead=self.settings.deadzone as f32/100.;
        self.pad=filtered(left,dead);
        self.turn=filtered(right,dead);
    }

    pub fn axes(&self) -> Vec2 {
        (self.motion + self.pad).clamp_length_max(1.)
    }

    pub fn interacting(&self)->bool {self.look.is_some() || self.moving()}

    pub fn moving(&self) -> bool {
        self.axes().length_squared() > 0.0001 || self.turn.length_squared() > 0.0001
    }

    pub fn advance(&mut self, seconds: f32, aspect: f32) -> Mat4 {
        let mut free=false;
        let requested_first=self.first;
        if self.live {
            let mut s=crate::session::state();
            if let Some(yaw)=s.menu.rlv.yaw.take(){self.facing=yaw;self.yaw=yaw;}
            if s.menu.rlv.locked() {s.menu.detached=false;}
            free=s.menu.detached;
            if !free {s.menu.eye=None;}
            self.first=!free && s.menu.rlv.allow_first(requested_first);
            s.menu.rlv.camera=if self.first{0.}else{self.settings.boom_m()};
        }
        let gain=self.settings.pad_speed as f32/100.;
        self.yaw += gain*self.turn.x * 2.6 * seconds.min(0.1);
        self.pitch = (self.pitch - self.turn.y * gain * (if self.settings.invert_pad!=0 {-1.9} else {1.9}) * seconds.min(0.1)).clamp(-1.45, 1.45);
        let (s, c) = self.yaw.sin_cos();
        let forward = Vec2::new(s, c);
        let velocity = Vec2::new(c, -s) * self.axes().x - forward * self.axes().y;
        if self.live {
            // A camera lock arriving mid-flight must not turn the held stick into a walk.
            if self.was_free && !free {self.wait_neutral=true;}
            self.was_free=free;
            if self.axes().length_squared()<0.0001 {self.wait_neutral=false;}
            let axes=if free || self.wait_neutral{Vec2::ZERO}else{self.steering(seconds)};
            let mut s = crate::session::state();
            if let (Some(target),Some(origin))=(s.menu.ui.focus.take(),s.origin) {
                let delta=target-origin-Vec3::Z*0.65;
                self.yaw=delta.x.atan2(delta.y);
                self.pitch=delta.z.atan2(delta.truncate().length()).clamp(-1.4,1.4);
                crate::bridge::wake();
            }
            s.input = (axes, self.yaw, self.pitch,self.facing);
            s.first = self.first;
        } else {
            self.position = (self.position + velocity * seconds.min(0.1) * 4.).clamp_length_max(11.3);
        }
        let dir = (forward * self.pitch.cos()).extend(self.pitch.sin());
        let mut eye = if self.live { eye_offset(dir, self.first,self.settings) } else { self.position.extend(1.65) };
        if free {
            let mut state=crate::session::state();
            let delta=Vec3::new(c,-s,0.)*self.axes().x-dir*self.axes().y;
            eye=(state.menu.eye.unwrap_or(eye)+delta*seconds.min(0.1)*6.).clamp_length_max(self.settings.draw as f32);
            state.menu.eye=Some(eye);
            state.menu.rlv.camera=eye.length();
        }
        self.first=requested_first;
        let view = glam::camera::rh::view::look_at_mat4(eye, eye + dir, Vec3::Z);
        glam::camera::rh::proj::directx::perspective_infinite_reverse((self.settings.fov as f32).to_radians(), aspect, 0.07) * view
    }
}

#[test]
fn independent_fingers_and_pause() {
    let mut c = Camera::default();
    c.down(2, Vec2::ZERO, true);
    c.down(3, Vec2::X, false);
    c.drag(2, -Vec2::Y);
    c.drag(3, Vec2::ONE);
    assert!(c.moving() && c.pitch < 0.);
    c.up(3);
    assert!(c.moving());
    c.cancel();
    let before = c.position;
    assert!(c.advance(100., 0.5).is_finite());
    assert_eq!(before, c.position);
    assert!(!c.moving());
}

fn filtered(raw: Vec2,dead:f32) -> Vec2 {
    let radius = raw.length();
    if !radius.is_finite() || radius <= dead { return Vec2::ZERO; }
    raw / radius * ((radius.min(1.) - dead) / (1.-dead))
}

#[test]
fn sticks_reject_drift_and_release_on_cancel() {
    let mut c = Camera::default();
    c.sticks(Vec2::splat(0.09), Vec2::ZERO);
    assert!(!c.moving());
    c.sticks(Vec2::ONE, -Vec2::X);
    let yaw = c.yaw;
    c.advance(0.02, 1.);
    assert!(c.yaw < yaw && c.axes().length() <= 1.00001);
    c.cancel();
    assert!(!c.moving());
}

// Keep the simulator interest camera and the rendered eye at the same point.
pub fn eye_offset(dir: Vec3, first: bool,settings:crate::settings::Settings) -> Vec3 {
    if first { Vec3::Z * 0.65 } else { Vec3::Z * (settings.elevation as f32/100.) - dir * settings.boom_m()
        + dir.cross(Vec3::Z).normalize_or_zero() * (settings.shoulder as f32/100.) }
}

#[test]
fn chase_camera_follows_heading_and_keeps_feet_visible() {
    for dir in [Vec3::Y, Vec3::X, -Vec3::Y] {
        assert!(eye_offset(dir, false,Default::default()).dot(dir) < -3.);
        assert_eq!(eye_offset(dir, true,Default::default()), Vec3::Z * 0.65);
    }
}

#[test]
fn adjusted_controls_and_camera_are_live() {
    let mut c=Camera::default();
    c.settings.deadzone=30;
    c.settings.invert_pad=1;
    c.sticks(Vec2::X*0.25,Vec2::Y);
    let before=c.pitch;
    c.advance(0.05,1.);
    assert_eq!(c.axes(),Vec2::ZERO);
    assert!(c.pitch>before);
    c.settings.swap_touch=1;
    c.settings.invert_touch=1;
    c.down(0,Vec2::ZERO,true);
    let before=c.pitch;
    c.drag(0,Vec2::Y*0.05);
    assert!(c.pitch>before);
    c.settings.boom=525;
    assert_eq!(eye_offset(Vec3::Y,false,c.settings).y,-5.25);
}

#[test]
fn shoulder_only_moves_third_person(){
    let settings=crate::settings::Settings{shoulder:50,..Default::default()};
    assert_eq!(eye_offset(Vec3::Y,false,settings).x,0.5);
    assert_eq!(eye_offset(Vec3::Y,true,settings).x,0.);
}

#[test]
fn orbit_does_not_turn_the_wearer(){
    let mut c=Camera::default();
    c.live=true;
    let original=c.facing;
    c.down(4,Vec2::ZERO,false);
    c.drag(4,Vec2::X);
    c.up(4);
    assert_eq!(c.steering(0.02),Vec2::ZERO);
    assert_eq!(c.facing,original);
    assert!((c.yaw-original).abs()>2.);
    c.recentre();
    assert_eq!(c.yaw,c.facing);
    c.yaw+=std::f32::consts::FRAC_PI_2;
    c.sticks(-Vec2::Y,Vec2::ZERO);
    for _ in 0..20 { c.steering(0.016); }
    assert!((c.facing-c.yaw).abs()<0.001);
    c.set_first(true);
    c.yaw+=0.4;
    assert_eq!(c.steering(0.016),-Vec2::Y);
    assert_eq!(c.facing,c.yaw);
}
