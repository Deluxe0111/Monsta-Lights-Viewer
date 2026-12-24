mod interaction;
mod rlv;
mod sphere;
mod settings;
mod disk;
mod joint_overrides;
mod actions;
mod bag;
mod menu;
mod inbox;
mod shape;
mod motion;
mod outfit;
mod surface;
mod model;
mod stream;
mod world;
mod session;
mod bridge;
mod controls;
mod gpu;
mod scene;

use std::{sync::Arc, time::Instant};
use winit::{
    application::ApplicationHandler,
    event::{TouchPhase, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    window::{Window, WindowId},
};

#[derive(Default)]
struct Preview {
    gpu: Option<gpu::Gpu>,
    window: Option<Arc<Window>>,
    camera: controls::Camera,
    last: Option<Instant>,
    presented: Option<Instant>,
    active: Option<Instant>,
    deadline: Option<Instant>,
    revision: u64,
    display_ticket:u64,
}

impl ApplicationHandler for Preview {
    fn about_to_wait(&mut self,events:&ActiveEventLoop) {
        use winit::event_loop::ControlFlow;
        if let Some(t)=self.deadline {
            if t>Instant::now() {
                events.set_control_flow(ControlFlow::WaitUntil(t));
                return;
            }
            self.deadline=None;
            if let Some(w)=&self.window { w.request_redraw(); }
        }
        events.set_control_flow(ControlFlow::Wait);
    }

    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_none(){
            self.window=Some(match events.create_window(Window::default_attributes()) {
                Ok(window)=>Arc::new(window),
                Err(err)=>return fail(events,err),
            });
        }
        self.display_ticket=u64::MAX;
        self.deadline=None;
        self.window.as_ref().unwrap().request_redraw();
    }

    fn user_event(&mut self, _: &ActiveEventLoop, _: ()) {
        bridge::apply(&mut self.camera);
        if let Some(window) = &self.window { window.request_redraw(); }
    }

    fn suspended(&mut self, _: &ActiveEventLoop) {
        // Release the Vulkan surface before Android destroys its native window.
        // Surface loss can precede Activity.onStop. Java owns the logout decision.
        self.deadline=None;
        self.presented=None;
        self.active=None;
        self.gpu = None;
        self.window = None;
        self.camera.cancel();
        self.last = None;
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(window)=&self.window else {return};
        if window.id() != id { return; }
        let size = window.inner_size();
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Resized(_) => {
                self.camera.cancel();
                self.display_ticket=u64::MAX;
                window.request_redraw();
            }
            WindowEvent::Focused(false) => self.camera.cancel(),
            WindowEvent::Touch(t) => {
                let unit = size.width.min(size.height).max(1) as f32;
                let p = glam::Vec2::new(t.location.x as f32, t.location.y as f32) / unit;
                match t.phase {
                    TouchPhase::Started => self.camera.down(t.id, p, t.location.x < size.width as f64 * 0.5),
                    TouchPhase::Moved => self.camera.drag(t.id, p),
                    TouchPhase::Ended | TouchPhase::Cancelled => self.camera.up(t.id),
                }
                window.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                if session::state().background {self.deadline=None;self.last=None;return;}
                if size.width==0 || size.height==0 {
                    self.deadline=Some(Instant::now()+std::time::Duration::from_millis(120));
                    return;
                }
                let ticket=bridge::DISPLAY.ticket();
                if bridge::DISPLAY.take_retry(ticket) {self.gpu=None;}
                if self.gpu.is_none(){
                    match pollster::block_on(gpu::Gpu::new(window.clone())){
                        Ok(g)=>self.gpu=Some(g),
                        Err(err)=>{
                            log::error!("Surface creation failed: {err}");
                            // Keep the live session intact. The Android return check
                            // can retry once the native window has settled.
                            self.deadline=None;
                            return;
                        }
                    }
                    self.revision=u64::MAX;
                }
                let gpu=self.gpu.as_mut().unwrap();
                if self.display_ticket!=ticket || !gpu.ready(size.width,size.height){
                    self.display_ticket=ticket;
                    self.last=None;
                    self.presented=None;
                    gpu.resize(size.width,size.height);
                }
                let mut state=session::state();
                if state.background {self.deadline=None;self.last=None;return;}
                let now=Instant::now();
                let tweening=state.menu.rlv.tweening(now);
                if self.camera.interacting() || tweening || self.active.is_none() ||
                    state.steps.get(&uuid::Uuid::nil()).is_some_and(|&(p,_,v)|gpu.local_motion(p,v)) {
                    self.active=Some(now);
                }
                let idle=self.active.is_some_and(|t|now.duration_since(t).as_secs()>=2);
                let period=state.settings.frame_period(idle,state.covered);
                // Carry small scheduler delays forward without bursting after a stall.
                let slot=self.presented.zip(period).map_or(now,|(prev,step)|{
                    let due=prev+step;
                    if now.saturating_duration_since(due)>step/4 {now}else{due}
                });
                self.deadline=(slot>now).then_some(slot);
                if self.deadline.is_some(){ return; }
                self.presented=Some(slot);
                let origin=state.origin;
                let steps=std::mem::take(&mut state.steps);
                self.camera.settings=state.menu.rlv.camera_settings(state.settings);
                if state.generation != self.revision {
                    self.revision = state.generation;
                    let snapshot = state.scene.clone();
                    drop(state);
                    if self.camera.live != snapshot.is_some() {
                        self.camera.set_live(snapshot.is_some());
                    }
                    if let Some(items) = snapshot { gpu.world(items); }
                    else { gpu.replace(&scene::plaza()); }
                } else { drop(state); }
                let now = Instant::now();
                gpu.steps(steps,now);
                let dt = self.last.replace(now).map_or(0., |t| (now - t).as_secs_f32());
                let vp = self.camera.advance(dt, size.width as f32 / size.height as f32);
                let first=if self.camera.live {session::state().first}else{self.camera.first};
                match gpu.draw(vp, first,origin,self.camera.facing) {
                    Ok(())=>{
                        bridge::DISPLAY.presented(ticket);
                        if tweening || self.camera.moving() || gpu.motion.moving() || gpu.travelling(){
                            window.request_redraw();
                        }else{self.last=None;}
                    }
                    Err(wgpu::SurfaceError::Lost)=>{
                        self.gpu=None;
                        self.deadline=Some(Instant::now()+std::time::Duration::from_millis(250));
                    }
                    Err(wgpu::SurfaceError::Outdated)=>{
                        self.display_ticket=u64::MAX;
                        self.deadline=Some(Instant::now()+std::time::Duration::from_millis(80));
                    }
                    Err(wgpu::SurfaceError::Timeout)=>window.request_redraw(),
                    Err(err)=>fail(events,err),
                }
            }
            _ => {}
        }
    }
}

fn fail(events: &ActiveEventLoop, err: impl std::fmt::Display) {
    #[cfg(target_os = "android")]
    log::error!("Preview startup/render error: {err}");
    #[cfg(not(target_os = "android"))]
    eprintln!("{err}");
    events.exit();
}

pub fn run(events: EventLoop<()>) -> Result<(), winit::error::EventLoopError> {
    if let Ok(mut w) = bridge::WAKE.lock() { *w = Some(events.create_proxy()); }
    let result = events.run_app(&mut Preview::default());
    if let Ok(mut w) = bridge::WAKE.lock() { *w = None; }
    // The foreground service can outlive a reclaimed NativeActivity.
    let hidden=session::state().background;
    if !hidden {session::stop();}
    result
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    use winit::platform::android::EventLoopBuilderExtAndroid;
    android_logger::init_once(android_logger::Config::default()
        .with_tag("MonstaLights").with_max_level(log::LevelFilter::Error).with_filter(android_logger::FilterBuilder::new().filter_module("monsta", log::LevelFilter::Error).build()));
    if let Err(err) = EventLoop::builder().with_android_app(app).build().and_then(run) {
        log::error!("Event loop failed: {err}");
    }
}
