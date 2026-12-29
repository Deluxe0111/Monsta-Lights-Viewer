//! Bounded, atomic snapshot of the Android preference controls.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Settings {
    pub draw:i32,
    pub near:i32,
    pub maps:i32,
    pub pbr:i32,
    pub fetch:i32,
    pub avatars:i32,
    pub avatar_range:i32,
    pub basic:i32,
    pub fov:i32,
    pub boom:i32,
    pub elevation:i32,
    pub pad_speed:i32,
    pub deadzone:i32,
    pub invert_pad:i32,
    pub touch_speed:i32,
    pub invert_touch:i32,
    pub swap_touch:i32,
    pub stats:i32,
    pub awake:i32,
    pub font:i32,
    pub autoscroll:i32,
    pub objects:i32,
    pub people_range:i32,
    pub fps:i32,
    pub adaptive:i32,
    pub hd_scope:i32,
    pub hd_size:i32,
    pub hd_mb:i32,
    pub alpha:i32,
    pub reflection:i32,
    pub sun_power:i32,
    pub ambient:i32,
    pub sun_angle:i32,
    pub local_lights:i32,
    pub emission:i32,
    pub lighting:i32,
    pub detail_maps:i32,
    pub shoulder:i32,
    pub run:i32,
    pub bind_x:i32,
    pub bind_y:i32,
    pub bind_l1:i32,
    pub bind_r1:i32,
    pub speech:i32,
    pub home:i32,
    pub private_bar:i32,
    pub disk:i32,
    pub cpu_skin:i32,
    pub joint_edits:i32,
    pub names:i32,
    pub tags:i32,
    pub titles:i32,
    pub bubbles:i32,
    pub rlv:i32,
    pub rlv_move:i32,
}
impl Default for Settings {
    fn default()->Self {
        Self {
            draw:96,
            near:24,
            maps:511,
            pbr:1,
            fetch:14,
            avatars:24,
            avatar_range:96,
            basic:0,
            fov:65,
            boom:335,
            elevation:38,
            pad_speed:100,
            deadzone:16,
            invert_pad:0,
            touch_speed:100,
            invert_touch:0,
            swap_touch:0,
            stats:1,
            awake:0,
            font:15,
            autoscroll:1,
            objects:1,
            people_range:96,
            fps:4,adaptive:1,
            hd_scope:0,hd_size:1,hd_mb:64,alpha:1,reflection:0,sun_power:100,ambient:100,sun_angle:235,local_lights:0,emission:100,
            lighting:0,detail_maps:0,
            shoulder:0,
            run:0,
            bind_x:1,
            bind_y:2,
            bind_l1:3,
            bind_r1:4,
            speech:1,
            home:0,
            private_bar:0,
            disk:2,
            cpu_skin:1,
            joint_edits:0,
            names:0,tags:1,titles:1,bubbles:1,rlv:1,rlv_move:0,
        }
    }
}
impl Settings {
    pub fn parse(data:&str)->Option<Self> {
        if data.len()>2048 {return None;}
        let mut out=Self::default();
        let mut seen=0u64;
        for pair in data.split(',') {
            let (key,value)=pair.split_once('=')?;
            let n=value.parse::<i32>().ok()?;
            let bit=match key {
                "draw" if (32..=128).contains(&n)=>{out.draw=n;1<<0}
                "near" if (8..=32).contains(&n)=>{out.near=n;1<<1}
                "maps" if (63..=511).contains(&n)=>{out.maps=n;1<<2}
                "pbr" if (0..=1).contains(&n)=>{out.pbr=n;1<<3}
                "fetch" if (4..=16).contains(&n)=>{out.fetch=n;1<<4}
                "avatars" if (2..=32).contains(&n)=>{out.avatars=n;1<<5}
                "avatar_range" if (16..=96).contains(&n)=>{out.avatar_range=n;1<<6}
                "basic" if (0..=1).contains(&n)=>{out.basic=n;1<<7}
                "fov" if (45..=95).contains(&n)=>{out.fov=n;1<<8}
                "boom" if (150..=600).contains(&n)=>{out.boom=n;1<<9}
                "elevation" if (0..=120).contains(&n)=>{out.elevation=n;1<<10}
                "pad_speed" if (25..=200).contains(&n)=>{out.pad_speed=n;1<<11}
                "deadzone" if (0..=40).contains(&n)=>{out.deadzone=n;1<<12}
                "invert_pad" if (0..=1).contains(&n)=>{out.invert_pad=n;1<<13}
                "touch_speed" if (25..=200).contains(&n)=>{out.touch_speed=n;1<<14}
                "invert_touch" if (0..=1).contains(&n)=>{out.invert_touch=n;1<<15}
                "swap_touch" if (0..=1).contains(&n)=>{out.swap_touch=n;1<<16}
                "stats" if (0..=1).contains(&n)=>{out.stats=n;1<<17}
                "awake" if (0..=1).contains(&n)=>{out.awake=n;1<<18}
                "font" if (12..=24).contains(&n)=>{out.font=n;1<<19}
                "autoscroll" if (0..=1).contains(&n)=>{out.autoscroll=n;1<<20}
                "objects" if (0..=1).contains(&n)=>{out.objects=n;1<<21}
                "people_range" if (8..=96).contains(&n)=>{out.people_range=n;1<<22}
                "hd_scope" if (0..=4).contains(&n)=>{out.hd_scope=n;1<<45}
                "hd_size" if (0..=2).contains(&n)=>{out.hd_size=n;1<<46}
                "hd_mb" if (32..=192).contains(&n)=>{out.hd_mb=n;1<<47}
                "alpha" if (0..=2).contains(&n)=>{out.alpha=n;1<<48}
                "reflection" if (0..=100).contains(&n)=>{out.reflection=n;1<<49}
                "sun_power" if (0..=200).contains(&n)=>{out.sun_power=n;1<<50}
                "ambient" if (0..=200).contains(&n)=>{out.ambient=n;1<<51}
                "sun_angle" if (0..=360).contains(&n)=>{out.sun_angle=n;1<<52}
                "local_lights" if (0..=8).contains(&n)=>{out.local_lights=n;1<<53}
                "emission" if (0..=200).contains(&n)=>{out.emission=n;1<<54}
                "lighting" if (0..=1).contains(&n)=>{out.lighting=n;1<<43}
                "detail_maps" if (0..=1).contains(&n)=>{out.detail_maps=n;1<<44}
                "adaptive" if (0..=1).contains(&n)=>{out.adaptive=n;1<<42}
                "fps" if (0..=6).contains(&n)=>{out.fps=n;1<<23}
                "shoulder" if (-100..=100).contains(&n)=>{out.shoulder=n;1<<24}
                "run" if (0..=1).contains(&n)=>{out.run=n;1<<25}
                "bind_x" if (0..=18).contains(&n)=>{out.bind_x=n;1<<26}
                "bind_y" if (0..=18).contains(&n)=>{out.bind_y=n;1<<27}
                "bind_l1" if (0..=18).contains(&n)=>{out.bind_l1=n;1<<28}
                "bind_r1" if (0..=18).contains(&n)=>{out.bind_r1=n;1<<29}
                "speech" if (0..=2).contains(&n)=>{out.speech=n;1<<30}
                "home" if (0..=1).contains(&n)=>{out.home=n;1<<31}
                "private_bar" if (0..=1).contains(&n)=>{out.private_bar=n;1<<32}
                "disk" if (0..=8).contains(&n)=>{out.disk=n;1<<33}
                "cpu_skin" if (0..=1).contains(&n)=>{out.cpu_skin=n;1<<34}
                "joint_edits" if (0..=1).contains(&n)=>{out.joint_edits=n;1<<35}
                "names" if (0..=2).contains(&n)=>{out.names=n;1<<36}
                "tags" if (0..=1).contains(&n)=>{out.tags=n;1<<37}
                "titles" if (0..=1).contains(&n)=>{out.titles=n;1<<38}
                "rlv" if (0..=1).contains(&n)=>{out.rlv=n;1<<40}
                "rlv_move" if (0..=1).contains(&n)=>{out.rlv_move=n;1<<41}
                "bubbles" if (0..=1).contains(&n)=>{out.bubbles=n;1<<39}
                _=>return None
            };
            if seen&bit!=0 {return None;}
            seen|=bit;
        }
        (seen==(1<<55)-1).then_some(out)
    }
    pub fn frame_period(self,idle:bool,covered:bool)->Option<std::time::Duration>{
        let mut hz=[0u64,15,30,45,60,90,120][self.fps as usize];
        if self.adaptive!=0 {
            if covered {hz=5;}
            else if idle && (hz==0 || hz>30) {hz=30;}
        }
        if hz==0 {None} else {Some(std::time::Duration::from_nanos(1_000_000_000/hz))}
    }
    pub fn boom_m(self)->f32 {self.boom as f32/100.}
    pub fn people_m(self)->f32 {self.draw.min(self.people_range) as f32}
}
#[test]
fn preferences_require_one_complete_valid_snapshot() {
    let defaults="draw=96,near=24,maps=511,pbr=1,fetch=14,avatars=24,avatar_range=96,basic=0,fov=65,boom=335,elevation=38,pad_speed=100,deadzone=16,invert_pad=0,touch_speed=100,invert_touch=0,swap_touch=0,stats=1,awake=0,font=15,autoscroll=1,objects=1,people_range=96,fps=4,adaptive=1,hd_scope=0,hd_size=1,hd_mb=64,alpha=1,reflection=0,sun_power=100,ambient=100,sun_angle=235,local_lights=0,emission=100,lighting=0,detail_maps=0,shoulder=0,run=0,bind_x=1,bind_y=2,bind_l1=3,bind_r1=4,speech=1,home=0,private_bar=0,disk=2,cpu_skin=1,joint_edits=0,names=0,tags=1,titles=1,bubbles=1,rlv=1,rlv_move=0";
    assert_eq!(Settings::parse(defaults),Some(Settings::default()));
    assert!(Settings::parse(&defaults.replace("lighting=0","lighting=2")).is_none());
    assert_eq!(Settings::parse(&defaults.replace("detail_maps=0","detail_maps=1")).unwrap().detail_maps,1);
    assert!(Settings::parse(&defaults.replace("disk=2","disk=9")).is_none());
    assert!(Settings::parse(&defaults.replace("bind_x=1","bind_x=19")).is_none());
    assert!(Settings::parse(&defaults.replace("fps=4","fps=-1")).is_none());
    assert_eq!(Settings::parse(&defaults.replace("shoulder=0","shoulder=-50")).unwrap().shoulder,-50);
    assert!(Settings::parse(&defaults.replace("draw=96","draw=999")).is_none());
    assert!(Settings::parse("near=8").is_none());
    assert!(Settings::parse(&defaults.replace("basic=0","pbr=0")).is_none());
    assert_eq!(Settings::parse(&defaults.replace("draw=96","draw=40")).unwrap().people_m(),40.);
}

#[test]
fn pacing_allows_idle_and_unlimited_frames(){
    let mut s=Settings::default();
    let hz=|s:Settings,idle,covered|s.frame_period(idle,covered).map(|d|1_000_000_000/d.as_nanos());
    assert_eq!(hz(s,false,false),Some(60));
    assert_eq!(hz(s,true,false),Some(30));
    assert_eq!(hz(s,false,true),Some(5));
    s.fps=1;
    assert_eq!(hz(s,true,false),Some(15));
    s.fps=0;
    assert_eq!(hz(s,false,false),None);
    s.adaptive=0;
    assert_eq!(hz(s,true,true),None);
}
