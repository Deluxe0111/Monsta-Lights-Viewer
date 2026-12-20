use glam::{Mat4, Vec2, Vec3};

pub struct Camera {
    pub live: bool,
    pub first: bool,
    position: Vec2,
    yaw: f32,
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
            live: false, first: false, position: Vec2::new(-3.2, -8.6), yaw: 0.355, pitch: 0.19,
            stick: None, look: None, motion: Vec2::ZERO, pad: Vec2::ZERO, turn: Vec2::ZERO,
        }
    }
}

impl Camera {
    pub fn set_live(&mut self, live: bool) {
        self.cancel();
        self.live = live;
        self.first = false;
        self.pitch = if live { -0.18 } else { 0.19 };
    }

    pub fn down(&mut self, id: u64, point: Vec2, left: bool) {
        let slot = if left { &mut self.stick } else { &mut self.look };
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
                self.yaw += delta.x * 3.;
                self.pitch = (self.pitch - delta.y * 3.).clamp(-1.45, 1.45);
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
        self.pad = filtered(left);
        self.turn = filtered(right);
    }

    pub fn axes(&self) -> Vec2 {
        (self.motion + self.pad).clamp_length_max(1.)
    }

    pub fn moving(&self) -> bool {
        self.axes().length_squared() > 0.0001 || self.turn.length_squared() > 0.0001
    }

    pub fn advance(&mut self, seconds: f32, aspect: f32) -> Mat4 {
        self.yaw += self.turn.x * 2.6 * seconds.min(0.05);
        self.pitch = (self.pitch - self.turn.y * 1.9 * seconds.min(0.05)).clamp(-1.45, 1.45);
        let (s, c) = self.yaw.sin_cos();
        let forward = Vec2::new(s, c);
        let velocity = Vec2::new(c, -s) * self.axes().x - forward * self.axes().y;
        if self.live {
            let mut s = crate::session::state();
            s.input = (self.axes(), self.yaw, self.pitch);
            s.first = self.first;
        } else {
            self.position = (self.position + velocity * seconds.min(0.05) * 4.).clamp_length_max(11.3);
        }
        let dir = (forward * self.pitch.cos()).extend(self.pitch.sin());
        let eye = if self.live { eye_offset(dir, self.first) } else { self.position.extend(1.65) };
        let view = glam::camera::rh::view::look_at_mat4(eye, eye + dir, Vec3::Z);
        glam::camera::rh::proj::directx::perspective_infinite_reverse(1.13, aspect, 0.07) * view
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

fn filtered(raw: Vec2) -> Vec2 {
    let radius = raw.length();
    if !radius.is_finite() || radius <= 0.16 { return Vec2::ZERO; }
    raw / radius * ((radius.min(1.) - 0.16) / 0.84)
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
pub fn eye_offset(dir: Vec3, first: bool) -> Vec3 {
    if first { Vec3::Z * 0.65 } else { Vec3::Z * 0.38 - dir * 3.35 }
}

#[test]
fn chase_camera_follows_heading_and_keeps_feet_visible() {
    for dir in [Vec3::Y, Vec3::X, -Vec3::Y] {
        assert!(eye_offset(dir, false).dot(dir) < -3.);
        assert_eq!(eye_offset(dir, true), Vec3::Z * 0.65);
    }
}
