//! Android RLVa protocol subset. Command parsing, source-scoped exceptions,
//! status, attachment names and chat filtering follow the desktop viewer's
//! world/rlva.rs and world/rlva/{chat,inventory,events}.rs (GPL-3.0-or-later).
//! Only advertise behaviours that have a mobile enforcement path.
use aurora_net::{ChatMessage, ChatSourceType, ChatType, NetCommand, NetEvent, control};
use crate::world::{World,agent_position};
use std::{collections::{BTreeMap,BTreeSet,HashMap},time::Instant};
use glam::Vec3;
use uuid::Uuid;

const RESTRICTIONS:&[&str]=&[
    "sendchat","recvchat","recvchatfrom","recvemote","recvemotefrom","redirchat","rediremote",
    "chatnormal","chatshout","chatwhisper","sendchannel","sendchannel_except","emote",
    "sendim","sendimto","recvim","recvimfrom","startim","startimto","permissive","notify",
    "recvshare","showinv","addattach","addoutfit","remoutfit","fly","jump","tplure","tprequest","setgroup","detach","remattach","sit","unsit","sittp","tplm","tploc","tplocal","alwaysrun","buy","shownearby","showloc","shownametags",
    "touchall","touchworld","touchattach","touchattachself","touchattachother","touchthis","touchme",
    "fartouch","touchfar","setcam_avdistmin","setcam_avdistmax","camdistmin","camdistmax",
    "setoverlay","setoverlay_touch","setsphere","camtextures","setcam_textures","camunlock","setcam_unlock",
];
const QUERIES:&[&str]=&["version","versionnew","versionnum","getcommand","getstatus","getstatusall",
    "getsitid","getattach","getattachnames","getremattachnames","getcam_avdist"];
const MOVEMENT:&[&str]=&["sit","unsit","sitground","tpto","setrot"];
const OVERLAY:&[&str]=&["setoverlay_texture","setoverlay_alpha","setoverlay_tint"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Param {
    Add,
    Remove,
    Clear,
    Force,
    Reply(i32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub behaviour: String,
    pub option: String,
    pub strict: bool,
    pub param: Param,
}

impl Command {
    pub fn parse(text: &str) -> Option<Self> {
        if !text.contains('=') && !text.eq_ignore_ascii_case("clear") {
            return None;
        }
        let (left, value) = text.split_once('=').unwrap_or((text, ""));
        let (left,value)=(left.trim(),value.trim());
        let (name, option) = left.split_once(':').unwrap_or((left, ""));
        let (name,option)=(name.trim(),option.trim());
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphabetic() || b == b'_') {
            return None;
        }
        let name = name.to_ascii_lowercase();
        let name = name.as_str();
        let param = match (name, value) {
            (_, "n" | "add") => Param::Add,
            (_, "y" | "rem") => Param::Remove,
            ("clear", _) => Param::Clear,
            (_, "force") => Param::Force,
            (_, v) => Param::Reply(v.parse().ok()?),
        };
        let (behaviour, strict) = name.strip_suffix("_sec").map_or((name, false), |n| (n, true));
        Some(Self {
            behaviour: behaviour.to_owned(),
            option: if param == Param::Clear { value } else { option }.to_owned(),
            strict,
            param,
        })
    }

    fn restriction(&self) -> String {
        let suffix = if self.strict { "_sec" } else { "" };
        if self.option.is_empty() {
            format!("{}{suffix}", self.behaviour)
        } else {
            format!("{}{suffix}:{}", self.behaviour, self.option)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Rule {
    behaviour: String,
    option: String,
    strict: bool,
}

impl From<&Command> for Rule {
    fn from(c: &Command) -> Self {
        Self {
            behaviour: c.behaviour.clone(),
            option: c.option.clone(),
            strict: c.strict,
        }
    }
}

impl Rule {
    fn general(&self) -> bool {
        self.option.is_empty()
            || (matches!(self.behaviour.as_str(), "sendim" | "recvim" | "startim") && im_range(&self.option).is_some())
            || (self.behaviour == "shownametags" && self.option.parse::<f32>().is_ok())
            || matches!(
                canonical(&self.behaviour),
                "setcam_avdist"
                    | "setcam_textures"
                    | "setcam_avdistmin"
                    | "setcam_avdistmax"
                    | "setcam_origindistmin"
                    | "setcam_origindistmax"
                    | "setcam_eyeoffset"
                    | "setcam_eyeoffsetscale"
                    | "setcam_focusoffset"
                    | "setcam_fovmin"
                    | "setcam_fovmax"
                    | "fartouch"
                    | "sittp"
                    | "tplocal"
            )
    }
}

fn im_range(text: &str) -> Option<(f32, f32)> {
    let (min, max) = text.split_once(';').unwrap_or((text, ""));
    let min = min.parse::<f32>().ok()?;
    let max = if max.is_empty() { f32::MAX } else { max.parse::<f32>().ok()? };
    (min.is_finite() && max.is_finite() && min >= 0.0 && max >= 0.0).then_some((min, max))
}

fn supports_strict(name: &str) -> bool {
    matches!(
        name,
        "recvchat"
            | "recvchatfrom"
            | "recvemote"
            | "recvemotefrom"
            | "recvim"
            | "recvimfrom"
            | "sendim"
            | "sendimto"
            | "startim"
            | "startimto"
            | "sendchannel"
            | "sendchannel_except"
            | "share"
            | "accepttp"
            | "accepttprequest"
            | "tplure"
            | "tprequest"
            | "shownametags"
            | "shownames"
    )
}

fn canonical(name: &str) -> &str {
    match name {
        "camdistmin" => "setcam_avdistmin",
        "camavdist" => "setcam_avdist",
        "camtextures" => "setcam_textures",
        "camdistmax" => "setcam_avdistmax",
        "camzoommin" => "setcam_fovmin",
        "camzoommax" => "setcam_fovmax",
        "camunlock" => "setcam_unlock",
        "touchfar" => "fartouch",
        _ => name,
    }
}

pub const POINTS: &[&str] = &[
    "",
    "chest",
    "skull",
    "left shoulder",
    "right shoulder",
    "left hand",
    "right hand",
    "left foot",
    "right foot",
    "spine",
    "pelvis",
    "mouth",
    "chin",
    "left ear",
    "right ear",
    "left eyeball",
    "right eyeball",
    "nose",
    "r upper arm",
    "r forearm",
    "l upper arm",
    "l forearm",
    "right hip",
    "r upper leg",
    "r lower leg",
    "left hip",
    "l upper leg",
    "l lower leg",
    "stomach",
    "left pec",
    "right pec",
    "center 2",
    "top right",
    "top",
    "top left",
    "center",
    "bottom left",
    "bottom",
    "bottom right",
    "neck",
    "avatar center",
    "left ring finger",
    "right ring finger",
    "tail base",
    "tail tip",
    "left wing",
    "right wing",
    "jaw",
    "alt left ear",
    "alt right ear",
    "alt left eye",
    "alt right eye",
    "tongue",
    "groin",
    "hind left foot",
    "hind right foot",
];

pub fn point(name: &str) -> Option<u8> {
    if name.eq_ignore_ascii_case("root") {
        return Some(40);
    }
    POINTS
        .iter()
        .position(|p| !p.is_empty() && p.eq_ignore_ascii_case(name))
        .map(|p| p as u8)
}
pub(super) fn notification_option(option: &str) -> Option<(i32, &str)> {
    let (channel, filter) = option.split_once(';').unwrap_or((option, ""));
    let channel = channel.parse::<i32>().ok()?;
    (channel > 0 && channel != i32::MAX).then_some((channel, filter))
}

fn valid_option(c:&Command)->bool{
    match canonical(&c.behaviour) {
        "setcam_textures"=>c.option.is_empty() || Uuid::parse_str(&c.option).is_ok(),
        "notify"=>notification_option(&c.option).is_some(),
        "setcam_avdistmin"|"setcam_avdistmax"=>c.option.parse::<f32>().is_ok_and(|x|x.is_finite() && x>=0.),
        "fartouch"|"sittp"|"tplocal"=>c.option.is_empty() || c.option.parse::<f32>().is_ok_and(|x|x.is_finite() && x>=0.),
        "touchthis"|"recvchatfrom"|"recvemotefrom"|"recvimfrom"|"sendimto"|"startimto"=>Uuid::parse_str(&c.option).is_ok(),
        "addoutfit"|"remoutfit"=>true,
        "addattach"|"remattach"|"detach"=>c.option.is_empty() || point(&c.option).is_some(),
        "shownametags" if c.option.parse::<f32>().is_ok_and(|x|x.is_finite() && x>=0.)=>true,
        "recvim"|"sendim"|"startim" if im_range(&c.option).is_some()=>true,
        "tplure"|"tprequest"|"recvchat"|"recvemote"|"recvim"|"sendim"|"startim"|"shownametags"|"touchworld"|"touchattach"|"touchattachother"=>
            c.option.is_empty() || Uuid::parse_str(&c.option).is_ok(),
        "sendchannel"|"sendchannel_except"=>c.option.is_empty() || c.option.parse::<i32>().is_ok_and(|v|v>0),
        "redirchat"|"rediremote"=>c.option.parse::<i32>().is_ok_and(|v|v>0 && v!=i32::MAX),
        _=>c.option.is_empty()
    }
}

// Mirror desktop world/rlva/effects.rs. Each issuing object owns its tween state.
const SPHERE:&[&str]=&[
    "setsphere_mode",
    "setsphere_origin",
    "setsphere_color",
    "setsphere_distmin",
    "setsphere_distmax",
    "setsphere_distextend",
    "setsphere_param",
    "setsphere_tween",
    "setsphere_valuemin",
    "setsphere_valuemax",
];

#[derive(Clone)]
struct Tween<const N: usize> {
    from: [f32; N],
    to: [f32; N],
    start: Instant,
    duration: f32,
}

impl<const N: usize> Tween<N> {
    fn new(value: [f32; N]) -> Self {
        Self {
            from: value,
            to: value,
            start: Instant::now(),
            duration: 0.0,
        }
    }
    fn moving(&self,now:Instant)->bool{
        self.from!=self.to && now.saturating_duration_since(self.start).as_secs_f32()<self.duration
    }
    fn get(&self, now: Instant) -> [f32; N] {
        let t = if self.duration > 0.0 {
            (now.saturating_duration_since(self.start).as_secs_f32() / self.duration).min(1.0)
        } else {
            1.0
        };
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * t)
    }
    fn set(&mut self, value: [f32; N], duration: f32, now: Instant) {
        self.from = self.get(now);
        self.to = value;
        self.start = now;
        self.duration = duration.max(0.0);
    }
}
#[derive(Clone)]
pub struct Sphere {
    pub mode: u32,
    pub origin: u32,
    pub extend: u32,
    params: Tween<4>,
    distance: [Tween<1>; 2],
    value: [Tween<1>; 2],
    duration: f32,
}

impl Default for Sphere {
    fn default() -> Self {
        Self {
            mode: 0,
            origin: 0,
            extend: 1,
            params: Tween::new([0.0; 4]),
            distance: [Tween::new([0.0]), Tween::new([0.0])],
            value: [Tween::new([1.0]), Tween::new([1.0])],
            duration: 0.0,
        }
    }
}

impl Sphere {
    pub fn sample(&self, now: Instant) -> ([f32; 4], [f32; 4]) {
        let min = self.distance[0].get(now)[0];
        let max = self.distance[1].get(now)[0].max(min);
        (
            self.params.get(now),
            [self.value[0].get(now)[0], min, self.value[1].get(now)[0], max],
        )
    }
}


fn scalar(text: &str) -> Option<f32> {
    text.parse::<f32>().ok().filter(|v| v.is_finite())
}

fn vector<const N: usize>(text: &str) -> Option<[f32; N]> {
    let values = text.split('/').map(scalar).collect::<Option<Vec<_>>>()?;
    values.try_into().ok()
}

fn format_values(values: &[f32]) -> String {
    values.iter().map(|v| format!("{v:.6}")).collect::<Vec<_>>().join("/")
}


impl Sphere {
    fn modifier(&mut self,c:&Command,query:bool)->Option<String>{
        let now=Instant::now();
        let effect=self;
        let modifier = c.behaviour.strip_prefix("setsphere_")?;
        match modifier {
            "mode" | "origin" | "distextend" => {
                let (value, max) = match modifier {
                    "mode" => (&mut effect.mode, 4),
                    "origin" => (&mut effect.origin, 1),
                    _ => (&mut effect.extend, 3),
                };
                if query {
                    return Some(value.to_string());
                }
                *value=c.option.parse::<u32>().ok().filter(|v|*v<=max)?;
            }
            "color" | "param" => {
                if query {
                    return Some(format_values(&effect.params.to[..if modifier == "color" { 3 } else { 4 }]));
                }
                let value = if modifier == "color" {
                    vector::<3>(&c.option).map(|[r, g, b]| [r, g, b, 0.0])
                } else {
                    vector(&c.option)
                };
                effect.params.set(value?,effect.duration,now);
            }
            "distmin" | "distmax" | "valuemin" | "valuemax" => {
                let i = usize::from(modifier.ends_with("max"));
                let value = if modifier.starts_with("dist") {
                    &mut effect.distance[i]
                } else {
                    &mut effect.value[i]
                };
                if query {
                    return Some(format_values(&value.to));
                }
                value.set([scalar(&c.option)?],effect.duration,now);
            }
            "tween" => {
                if query {
                    return Some(format_values(&[effect.duration]));
                }
                effect.duration=scalar(&c.option)?.max(0.);
            }
            _ => return None
        }
        Some(String::new())
    }
}

#[derive(Default)]
pub struct Rlva {
    spheres:Vec<(Uuid,Sphere)>,
    issuers:HashMap<Uuid,String>,
    pub enabled:bool,
    movement:bool,
    rules:BTreeMap<Uuid,BTreeSet<Rule>>,
    lookups:HashMap<Uuid,(bool,u8)>,
    gc:Option<Instant>,
    pub origin:Option<Vec3>,
    pub seated:bool,
    pub distances:HashMap<Uuid,f32>,
    pending_tp:Option<(Uuid,Uuid,Vec3,Vec3,Instant)>,
    pub yaw:Option<f32>,
    pub camera:f32,
    pub overlays:Vec<Overlay>,
    pub image:Option<(Uuid,Vec<u8>)>,
    rejected:BTreeSet<String>,
    received:u64,
    replies:u64,
}
pub struct Overlay {pub source:Uuid,pub texture:Uuid,pub colour:[f32;4]}

impl Rlva {
    pub fn configure(&mut self,settings:crate::settings::Settings){
        if settings.rlv==0 {*self=Self::default();return}
        self.enabled=true;
        self.movement=settings.rlv_move!=0;
        if !self.movement {self.yaw=None;self.pending_tp=None;}
    }
    pub fn forget(&mut self,id:Uuid){
        self.rules.remove(&id);
        self.issuers.remove(&id);
        self.spheres.retain(|(s,_)|*s!=id);
        if self.pending_tp.is_some_and(|(_,source,..)|source==id){self.pending_tp=None;}
        self.lookups.remove(&id);
        self.overlays.retain(|o|o.source!=id);
        if self.overlays.is_empty(){self.image=None;}
    }
    pub fn texture(&self)->Option<Uuid>{
        self.rules_for("setcam_textures",Uuid::nil()).next().map(|(_,v)|v.parse().unwrap_or(aurora_prim::te::DEFAULT_TEXTURE))
    }
    pub fn locked(&self)->bool{
        self.has("setcam_unlock") || self.has("setcam_avdistmin") || self.has("setcam_avdistmax")
    }
    pub fn tweening(&self,now:Instant)->bool{
        self.spheres.iter().any(|(_,s)|s.params.moving(now) ||
            s.value.iter().chain(s.distance.iter()).any(|v|v.moving(now)))
    }
    pub fn frames(&self,inverse:glam::Mat4)->Vec<crate::sphere::SphereEffect>{
        let now=Instant::now();
        self.spheres.iter().map(|(_,s)|{
            let (params,range)=s.sample(now);
            // Inverse reverse-Z projection maps the homogeneous depth axis to the eye.
            let origin=if s.origin==1 {inverse.z_axis.truncate()/inverse.z_axis.w}else{Vec3::ZERO};
            crate::sphere::SphereEffect{mode:s.mode,extend:s.extend,params,range,origin}
        }).collect()
    }
    pub fn report(&self)->String{
        let mut lines=vec![format!("↓ {}   ↑ {}   ·   {}",self.received,self.replies,self.rules.len())];
        for exceptions in [false,true] {
            lines.push(if exceptions{"[E]"}else{"[R]"}.into());
            for (source,rules) in &self.rules {
                let entries=rules.iter().filter(|r|{
                    let exception=!r.general() && matches!(r.behaviour.as_str(),
                        "sendim"|"recvim"|"startim"|"recvchat"|"recvemote"|"tplure"|"tprequest"|
                        "shownametags"|"touchworld"|"touchattach"|"touchattachother"|"sendchannel");
                    exception==exceptions
                }).map(rule_text).collect::<Vec<_>>();
                if !entries.is_empty(){
                    let name=self.issuers.get(source).map(String::as_str).unwrap_or("");
                    lines.push(format!("{name} · {}\n  {}",&source.to_string()[..8],entries.join(", ")));
                }
            }
        }
        if !self.rejected.is_empty(){lines.push(format!("× {}",self.rejected.iter().cloned().collect::<Vec<_>>().join(", ")));}
        lines.join("\n").chars().take(65536).collect()
    }
    /// RlvHandler::onGC runs every 30 seconds. Unknown issuers get twenty
    /// lookup attempts; an object resolved once expires on its next absence.
    pub fn collect(&mut self, now: std::time::Instant, present: impl Fn(Uuid) -> bool) {
        if !self.enabled || self.gc.is_some_and(|last| now.saturating_duration_since(last).as_secs() < 30) {
            return;
        }
        self.gc = Some(now);
        let mut expired = Vec::new();
        for &id in self.rules.keys() {
            let entry = self.lookups.entry(id).or_default();
            if present(id) {
                *entry = (true, 0);
            } else {
                entry.1 = entry.1.saturating_add(1);
                if entry.0 || entry.1 > 20 {
                    expired.push(id);
                }
            }
        }
        for id in expired {
            self.forget(id);
        }
        self.lookups.retain(|id, _| self.rules.contains_key(id));
    }

    pub fn rules_for<'a>(&'a self, name: &str, actor: Uuid) -> impl Iterator<Item = (Uuid, &'a str)> {
        self.rules
            .iter()
            .filter(move |(id, _)| self.enabled && **id != actor)
            .flat_map(|(id, rs)| rs.iter().map(move |r| (*id, r)))
            .filter(move |(_, r)| canonical(&r.behaviour) == canonical(name))
            .map(|(id, r)| (id, r.option.as_str()))
    }

    pub fn distance_limit(&self, name: &str, default: f32, actor: Uuid) -> f32 {
        self.rules_for(name, actor)
            .map(|(_, option)| option.parse::<f32>().unwrap_or(default))
            .fold(f32::INFINITY, f32::min)
    }

    fn status(&self, source: Option<Uuid>, option: &str) -> String {
        let (filter, separator) = option.split_once(';').unwrap_or((option, "/"));
        let separator = if separator.is_empty() { "/" } else { separator };
        let rules: Vec<_> = self
            .rules
            .iter()
            .filter(|(id, _)| source.is_none_or(|s| s == **id))
            .flat_map(|(_, r)| r.iter().map(rule_text))
            .filter(|r| r.contains(filter))
            .collect();
        if rules.is_empty() {
            String::new()
        } else {
            format!("{separator}{}", rules.join(separator))
        }
    }

    pub fn has(&self, behaviour: &str) -> bool {
        self.enabled
            && self
                .rules
                .values()
                .any(|rules| rules.iter().any(|r| canonical(&r.behaviour) == canonical(behaviour) && r.general()))
    }

    pub fn has_except(&self, behaviour: &str, actor: Uuid) -> bool {
        self.enabled
            && self
                .rules
                .iter()
                .any(|(id, rules)| *id != actor && rules.iter().any(|r| canonical(&r.behaviour) == canonical(behaviour) && r.general()))
    }

    /// RlvHandler::isException: secure exceptions require the secure issuers;
    /// permissive=n expands that set to all issuers. Non-strict behaviours
    /// always share their exceptions, even under permissive=n.
    pub fn allows(&self, behaviour: &str, target: &str) -> bool {
        !self.enabled || !self.has(behaviour) || self.is_exception(behaviour, target)
    }

    fn is_exception(&self, behaviour: &str, target: &str) -> bool {
        if !self.enabled {
            return false;
        }
        let exception = |rs: &BTreeSet<Rule>| rs.iter().any(|r| r.behaviour == behaviour && r.option.eq_ignore_ascii_case(target));
        if !self.rules.values().any(exception) {
            return false;
        }
        let all_issuers = self.has("permissive");
        let strict = self.has(behaviour)
            && supports_strict(behaviour)
            && (all_issuers
                || self
                    .rules
                    .values()
                    .any(|rs| rs.iter().any(|r| r.behaviour == behaviour && r.general() && r.strict)));
        if strict {
            // Native object selection checks empty-option restrictions.
            // A range is reference-counted but supplies no required object
            // here; at least one actual matching exception is still needed.
            self.rules
                .values()
                .filter(|rs| {
                    rs.iter()
                        .any(|r| r.behaviour == behaviour && r.option.is_empty() && (all_issuers || r.strict))
                })
                .all(exception)
        } else {
            true
        }
    }

    pub fn targets(&self, behaviour: &str, target: &str) -> bool {
        self.enabled
            && self
                .rules
                .values()
                .any(|rs| rs.iter().any(|r| r.behaviour == behaviour && r.option.eq_ignore_ascii_case(target)))
    }

    pub fn allows_im(&self, name: &str, target: Uuid) -> bool {
        self.allows_im_at(name, target, self.distances.get(&target).copied())
    }

    pub fn allows_im_at(&self, name: &str, target: Uuid, distance: Option<f32>) -> bool {
        if !self.enabled {
            return true;
        }
        let id = target.to_string();
        let specific = match name {
            "sendim" => "sendimto",
            "startim" => "startimto",
            _ => "recvimfrom",
        };
        let mut ranges = self.rules_for(name, Uuid::nil()).filter_map(|(_, option)| im_range(option));
        let range = ranges
            .next()
            .map(|first| ranges.fold(first, |(min, max), r| (min.max(r.0), max.min(r.1))));
        // A second object's distance allowance cannot lift a blanket block.
        let blanket=self.rules_for(name,Uuid::nil()).any(|(_,option)|option.is_empty());
        let within = !blanket && range.is_some_and(|(min, max)| {
            let d = distance.unwrap_or(f32::MAX);
            min < max && min <= d && d <= max
        });
        (self.allows(name, &id) || within) && !self.targets(specific, &id)
    }

    pub fn nametag_visible(&self, target: Uuid, own: Uuid, distance: f32) -> bool {
        if !self.enabled {
            return true;
        }
        if target == own || self.allows("shownametags", &target.to_string()) {
            return true;
        }
        let radius = self
            .rules_for("shownametags", Uuid::nil())
            .filter_map(|(_, v)| v.parse::<f32>().ok())
            .reduce(f32::min)
            .unwrap_or(0.0);
        radius > 0.0 && distance < radius
    }

    pub fn allows_channel(&self, channel: i32) -> bool {
        self.allows("sendchannel", &channel.to_string())
            && (!self.has("sendchannel_except") || !self.is_exception("sendchannel_except", &channel.to_string()))
    }
}

fn rule_text(r: &Rule) -> String {
    Command {
        behaviour: r.behaviour.clone(),
        option: r.option.clone(),
        strict: r.strict,
        param: Param::Add,
    }
    .restriction()
}

pub fn is_emote(text: &str) -> bool {
    text.starts_with("/me ") || text.starts_with("/me'")
}
impl Rlva {
    /// RlvActions::canSendTypingStart: gates animation, agent state and chat.
    pub fn can_send_typing_start(&self) -> bool {
        !self.enabled || !self.has_options("redirchat")
    }
    pub fn receive_chat(&self, chat: &mut ChatMessage, own: Uuid) -> bool {
        if !self.enabled
            || chat.source_id == own
            || chat.source_type == ChatSourceType::System
            || (chat.source_type == ChatSourceType::Object && matches!(chat.chat_type, ChatType::OwnerSay | ChatType::Other(9)))
        {
            return true;
        }
        let emote = is_emote(&chat.message);
        let (all, specific) = if emote {
            ("recvemote", "recvemotefrom")
        } else {
            ("recvchat", "recvchatfrom")
        };
        let id = chat.source_id.to_string();
        if !self.allows(all, &id) || self.targets(specific, &id) {
            if emote {
                chat.message = "/me ...".into();
            } else {
                let (message, _) = filtered_chat(
                    &chat.message,
                    false,
                    false,
                    true,
                    true,
                );
                chat.message = message;
            }
        }
        true
    }

    /// Transform one chat line into zero or more sends. Redirection is checked
    /// before sendchat, and redirected text never returns to public chat.
    pub fn outgoing_chat(&self, message: &str, channel: i32, kind: ChatType) -> Vec<NetCommand> {
        let make = |message: String, channel, chat_type| NetCommand::Chat {
            message,
            channel,
            chat_type,
        };
        if !self.enabled {
            return vec![make(message.to_owned(), channel, kind)];
        }
        if channel == i32::MAX {
            // CHAT_CHANNEL_DEBUG shows as public chat on viewers
            // (send_chat_from_viewer, llfloaterimnearbychat.cpp).
            let redirect = if is_emote(message) { "rediremote" } else { "redirchat" };
            if self.has("sendchat") || self.has_options(redirect) {
                return Vec::new();
            }
        }
        if channel != 0 {
            return if self.allows_channel(channel) {
                vec![make(message.to_owned(), channel, kind)]
            } else {
                Vec::new()
            };
        }
        if matches!(kind, ChatType::StartTyping | ChatType::StopTyping) {
            return if kind == ChatType::StartTyping && !self.can_send_typing_start() {
                Vec::new()
            } else {
                vec![make(message.to_owned(), channel, kind)]
            };
        }
        let emote = is_emote(message);
        let redirect = if emote { "rediremote" } else { "redirchat" };
        if self.has_options(redirect)
            && (emote || filtered_chat(message, false, false, true, true).1)
        {
            let channels: BTreeSet<_> = self
                .rules
                .values()
                .flat_map(|rs| rs.iter())
                .filter(|r| r.behaviour == redirect)
                .filter_map(|r| r.option.parse::<i32>().ok())
                .filter(|c| self.allows_channel(*c))
                .collect();
            let parts = [message];
            return channels
                .into_iter()
                .flat_map(|channel| {
                    parts.iter().map(move |message| NetCommand::ChatReply {
                        channel,
                        message: (*message).into(),
                    })
                })
                .collect();
        }
        let text = if self.has("sendchat") {
            filtered_chat(
                message,
                true,
                self.has("emote"),
                true,
                true,
            )
            .0
        } else {
            message.to_owned()
        };
        if text.is_empty() {
            Vec::new()
        } else {
            vec![make(text, 0, self.chat_volume(kind))]
        }
    }

    /// `@chatnormal` turns shout and normal into a whisper, whatever else is
    /// set; otherwise `@chatshout` and `@chatwhisper` fall back to normal.
    fn chat_volume(&self, kind: ChatType) -> ChatType {
        match kind {
            ChatType::Shout | ChatType::Normal if self.has("chatnormal") => ChatType::Whisper,
            ChatType::Shout if self.has("chatshout") => ChatType::Normal,
            ChatType::Whisper if self.has("chatwhisper") => ChatType::Normal,
            kind => kind,
        }
    }

    fn has_options(&self, name: &str) -> bool {
        self.enabled && self.rules.values().any(|rs| rs.iter().any(|r| r.behaviour == name))
    }
}

fn filtered_chat(text: &str, filter_emote: bool, allow_long_emote: bool, allow_ooc: bool, show_ellipsis: bool) -> (String, bool) {
    if text.is_empty() {
        return (String::new(), false);
    }
    let filtered = || (if show_ellipsis { "..." } else { "" }.to_owned(), true);
    if is_emote(text) {
        if !filter_emote {
            return (text.to_owned(), false);
        }
        if text.contains(['"', '(', ')', '*', '=', '^', '_', '?', '~']) || text.contains(" -") || text.contains("- ") || text.contains("''")
        {
            return filtered();
        }
        if !allow_long_emote {
            return (
                text.chars()
                    .take(
                        text.chars()
                            .position(|c| c == '.')
                            .filter(|i| *i > 0 && *i < 20)
                            .map_or(20, |i| i + 1),
                    )
                    .collect(),
                false,
            );
        }
        return (text.to_owned(), false);
    }
    if (text.starts_with('/') && text.chars().count() <= 7)
        || (allow_ooc && text.len() >= 4 && text.starts_with("((") && text.ends_with("))"))
    {
        (text.to_owned(), false)
    } else {
        filtered()
    }
}

fn root_of(world:&World,id:Uuid)->Option<u32>{
    let mut key=*world.nodes.iter().find(|(_,node)|node.id==id)?.0;
    for _ in 0..13 {
        let node=world.nodes.get(&key)?;
        if node.parent==0 || world.nodes.get(&node.parent)?.avatar {return Some(key)}
        key=node.parent;
    }
    None
}
fn point_matches(option:&str,slot:u8)->bool{
    !option.is_empty() && point(option)==Some(slot)
}
fn seated_on(world:&World,local:Option<u32>)->Uuid{
    local.and_then(|k|world.nodes.get(&k)).and_then(|n|world.nodes.get(&n.parent))
        .map_or(Uuid::nil(),|n|n.id)
}
fn commands(option:&str,movement:bool)->String {
    let mut parts=option.splitn(3,';');
    let filter=parts.next().unwrap_or_default();
    let kind=parts.next().unwrap_or_default();
    let separator=parts.next().unwrap_or(";");
    let mut result=BTreeSet::new();
    for (category,list) in [("add",RESTRICTIONS),("reply",QUERIES),("force",OVERLAY),("force",SPHERE),("reply",SPHERE),
        ("force",if movement{MOVEMENT}else{&[][..]})] {
        if !matches!(kind,""|"any") && kind!=category {continue}
        for &name in list {
            if name.contains(filter){result.insert(name.to_string());}
            if category=="add" && supports_strict(name) {
                let secure=format!("{name}_sec");
                if secure.contains(filter){result.insert(secure);}
            }
        }
    }
    result.into_iter().collect::<Vec<_>>().join(separator)
}

impl Rlva {
    pub fn refresh(&mut self,world:&World,local:Option<u32>,origin:Vec3){
        if !self.enabled{return}
        self.origin=Some(origin);
        self.seated=local.and_then(|k|world.nodes.get(&k)).is_some_and(|n|n.parent!=0);
        self.distances.clear();
        for (&key,n) in &world.nodes {
            if n.avatar && let Some(p)=agent_position(&world.nodes,key){self.distances.insert(n.id,p.distance(origin));}
        }
        self.collect(Instant::now(),|id|world.nodes.values().any(|n|n.id==id));
    }
    pub fn camera_settings(&self,mut s:crate::settings::Settings)->crate::settings::Settings{
        if self.enabled {
            let min=self.rules_for("setcam_avdistmin",Uuid::nil()).filter_map(|(_,v)|v.parse::<f32>().ok()).fold(0.,f32::max);
            let max=self.distance_limit("setcam_avdistmax",10.,Uuid::nil());
            s.boom=(100.*s.boom_m().max(min).min(max).min(64.)).round() as i32;
            if self.has("alwaysrun"){s.run=0;}
        }
        s
    }
    pub fn allow_first(&self,requested:bool)->bool{
        if self.rules_for("setcam_avdistmax",Uuid::nil()).any(|(_,v)|v.parse::<f32>()==Ok(0.)){return true}
        requested && !self.rules_for("setcam_avdistmin",Uuid::nil()).any(|(_,v)|v.parse::<f32>().is_ok_and(|v|v>0.))
    }
    pub fn redirecting(&self)->bool{
        self.has_options("redirchat") || self.has_options("rediremote")
    }
    pub fn allow_im_event(&self,e:&NetEvent,me:Uuid)->bool{
        if !self.enabled{return true}
        match e {
            NetEvent::InstantMessage(im) if matches!(im.dialog,0|17) && im.from_agent_id!=me=>
                self.allows_im("recvim",im.from_agent_id) && (im.dialog!=17 || self.allows_im("recvim",im.session_id)),
            NetEvent::SessionInvite(i)=>self.allows_im("recvim",i.from) && self.allows_im("recvim",i.session),
            _=>true
        }
    }
    pub fn permit(&self,cmd:&NetCommand)->bool{
        if !self.enabled{return true}
        match cmd{
            NetCommand::SendIm{to,..}|NetCommand::SendImDialog{to,dialog:17,..}=>self.allows_im("sendim",*to),
            NetCommand::SendImDialog{to,dialog:15,..}=>self.allows_im("startim",*to),
            NetCommand::ChatSession{session,method:aurora_net::SessionMethod::AcceptInvitation}=>self.allows_im("startim",*session) && self.allows_im("recvim",*session),
            NetCommand::ChatReply{channel,..}=>self.allows_channel(*channel),
            NetCommand::ActivateGroup(_)=>!self.has("setgroup"),
            NetCommand::TeleportHome=>!self.has("tplm") && !self.has("tploc") && !(self.seated && self.has("unsit")),
            NetCommand::OfferTeleport{to,..}=>!self.has("showloc") && to.iter().all(|id|self.allows_im("sendim",*id)),
            NetCommand::SendImDialog{to,dialog:26|38,..}=>self.allows_im("sendim",*to) && self.allows_im("startim",*to),
            NetCommand::OneShotControl(control::STAND_UP)=>!self.has("unsit"),
            NetCommand::OneShotControl(control::SIT_ON_GROUND)=>!self.has("sit") && !(self.seated && self.has("unsit")),
            NetCommand::TeleportLandmark(_)=>!self.has("tplm") && !(self.seated && self.has("unsit")),
            NetCommand::Chat{channel,..} if *channel!=0=>self.allows_channel(*channel),
            _=>true
        }
    }
    pub fn can_sit(&self,distance:f32,actor:Uuid)->bool{
        !self.has_except("sit",actor) && !(self.seated && self.has_except("unsit",actor))
            && distance<=self.distance_limit("sittp",1.5,actor).min(self.distance_limit("fartouch",1.5,actor))
    }
    pub fn action(&self,world:&World,root:u32,wearer:Uuid,me:Uuid,distance:f32,op:i32)->bool {
        if !self.enabled{return true}
        let n=&world.nodes[&root];
        let id=n.id.to_string();
        match op {
            0=>{
                if self.overlays.first().is_some_and(|o|!o.texture.is_nil() &&
                    self.rules_for("setoverlay_touch",Uuid::nil()).any(|(s,_)|s==o.source)){return false}
                if self.rules_for("touchme",Uuid::nil()).any(|(source,_)|root_of(world,source)==Some(root)){return true}
                if self.has("touchall") || self.targets("touchthis",&id){return false}
                if wearer!=me && distance>self.distance_limit("fartouch",1.5,Uuid::nil()){return false}
                if wearer.is_nil(){self.allows("touchworld",&id)}
                else if wearer==me {self.allows("touchattach",&id) && (!self.has("touchattachself") || self.targets("touchattach",&id))}
                else {
                    let w=wearer.to_string();
                    !self.targets("touchattachother",&w) && ((!self.has("touchattachother") && self.allows("touchattach",&id))
                        || self.targets("touchattach",&w) || self.targets("touchattach",&id))
                }
            }
            1=>self.can_sit(distance,Uuid::nil()),
            2=>!self.has("unsit"),
            6..=9=>!self.has("buy"),
            10=>!self.rules_for("detach",Uuid::nil()).any(|(source,opt)|
                if opt.is_empty(){root_of(world,source)==Some(root)}else{point_matches(opt,n.point)})
                && !self.rules_for("remattach",Uuid::nil()).any(|(_,opt)|opt.is_empty() || point_matches(opt,n.point)),
            _=>true
        }
    }

    fn change(&mut self,source:Uuid,c:&Command)->bool{
        if c.param==Param::Clear {
            if let Some(rules)=self.rules.get_mut(&source){rules.retain(|r|!rule_text(r).contains(&c.option));}
        }else{
            if !RESTRICTIONS.contains(&c.behaviour.as_str()) || (c.strict && !supports_strict(&c.behaviour)) || !valid_option(c){return false}
            let rule=Rule::from(c);
            if c.param==Param::Add {
                if self.rules.len()>=128 && !self.rules.contains_key(&source){return false}
                if self.rules.get(&source).is_some_and(|r|r.len()>=128){return false}
                if c.behaviour=="setsphere" && !self.spheres.iter().any(|(id,_)|*id==source){
                    if self.spheres.len()>=6{return false}
                    self.spheres.push((source,Sphere::default()));
                }
                if c.behaviour=="setoverlay" && !self.overlays.iter().any(|o|o.source==source) {
                    if self.overlays.len()>=16{return false}
                    self.overlays.push(Overlay{source,texture:Uuid::nil(),colour:[1.;4]});
                }
                let rules=self.rules.entry(source).or_default();
                if rules.len()>=128{return false}
                rules.insert(rule);
            }else if let Some(rules)=self.rules.get_mut(&source){rules.remove(&rule);}
        }
        if self.rules.get(&source).is_none_or(BTreeSet::is_empty){self.forget(source);}
        else if !self.rules[&source].iter().any(|r|r.behaviour=="setoverlay"){self.overlays.retain(|o|o.source!=source);}
        if !self.rules.get(&source).is_some_and(|rs|rs.iter().any(|r|r.behaviour=="setsphere")){
            self.spheres.retain(|(id,_)|*id!=source);
        }
        true
    }

    fn query(&self,source:Uuid,c:&Command,world:&World,local:Option<u32>)->Option<String>{
        if SPHERE.contains(&c.behaviour.as_str()){
            return self.spheres.iter().find(|(id,_)|*id==source)?.1.clone().modifier(c,true)
        }
        let option=c.option.as_str();
        let worn=|p:u8|local.is_some_and(|a|world.nodes.values().any(|n|n.parent==a && n.point==p && !n.avatar));
        Some(match c.behaviour.as_str(){
            // Protocol target and RLVa implementation number, not the APK build.
            "version"=>"RestrainedLife viewer v3.4.3 (RLVa 2.4.2) Monsta mobile subset".into(),
            "versionnew"=>"RestrainedLove viewer v3.4.3 (RLVa 2.4.2) Monsta mobile subset".into(),
            "versionnum"=>match option{""=>"3040300","impl"=>"2040213",_=>""}.into(),
            "getcommand"=>commands(option,self.movement),
            "getstatus"=>self.status(Some(source),option),
            "getstatusall"=>self.status(None,option),
            "getsitid"=>seated_on(world,local).to_string(),
            "getcam_avdist"=>format!("{:.2}",self.camera),
            "getattach" if option.is_empty()=>(0..POINTS.len()).map(|p|if p!=0 && worn(p as u8){'1'}else{'0'}).collect(),
            "getattach"=>point(option).map_or_else(String::new,|p|u8::from(worn(p)).to_string()),
            "getattachnames"|"getremattachnames" if option.is_empty()=>POINTS.iter().enumerate().skip(1)
                .filter(|(i,_)|worn(*i as u8) && (c.behaviour=="getattachnames" || !self.rules_for("remattach",source)
                    .any(|(_,name)|name.is_empty() || point_matches(name,*i as u8))))
                .map(|(_,v)|*v).collect::<Vec<_>>().join(","),
            _=>return None
        })
    }

    fn force(&mut self,source:Uuid,c:&Command,world:&World,local:Option<u32>,handle:u64,out:&mut Vec<NetCommand>)->bool{
        let name=c.behaviour.as_str();
        if SPHERE.contains(&name){
            return self.spheres.iter_mut().find(|(id,_)|*id==source).is_some_and(|(_,s)|s.modifier(c,false).is_some())
        }
        if OVERLAY.contains(&name){
            let Some(o)=self.overlays.iter_mut().find(|o|o.source==source) else{return false};
            let scalar=|s:&str|s.parse::<f32>().ok().filter(|v|v.is_finite()).map(|v|v.clamp(0.,1.));
            match name {
                "setoverlay_texture"=>if let Ok(id)=Uuid::parse_str(&c.option){o.texture=id;}else{return false},
                "setoverlay_alpha"=>if let Some(a)=scalar(&c.option){o.colour[3]=a;}else{return false},
                _=>{
                    let Some(values)=c.option.split('/').map(scalar).collect::<Option<Vec<_>>>() else{return false};
                    if values.len()!=3{return false}
                    o.colour[..3].copy_from_slice(&values);
                }
            }
            return true
        }
        if !self.movement || handle==0 {return false}
        let can_stand=!self.has_except("unsit",source);
        let option=c.option.as_str();
        let cmd=match name{
            "setrot"=>{
                let Ok(a)=option.parse::<f32>() else{return false};
                if !a.is_finite(){return false}
                self.yaw=Some(a);
                return true
            }
            "unsit" if option.is_empty() && can_stand=>NetCommand::OneShotControl(control::STAND_UP),
            "sitground" if option.is_empty() && self.can_sit(0.,source)=>NetCommand::OneShotControl(control::SIT_ON_GROUND),
            "sit"=>{
                let Ok(target)=Uuid::parse_str(option) else{return false};
                if target.is_nil() && self.can_sit(0.,source){NetCommand::OneShotControl(control::SIT_ON_GROUND)}
                else{
                    let Some((&key,_))=world.nodes.iter().find(|(_,n)|n.id==target && !n.avatar) else{return false};
                    let Some(p)=agent_position(&world.nodes,key) else{return false};
                    let Some(at)=local.and_then(|id|agent_position(&world.nodes,id)).or(self.origin) else{return false};
                    if !self.can_sit(p.distance(at),source){return false}
                    NetCommand::RequestSit{handle,target,offset:Vec3::ZERO}
                }
            }
            "tpto" if !self.seated || can_stand=>{
                let Some(mut cmd)=teleport(option) else{return false};
                self.pending_tp=None;
                match &mut cmd{
                    NetCommand::TeleportToRegion{request,position,look_at,..}=>{
                        self.pending_tp=Some((*request,source,*position,*look_at,Instant::now()));
                    }
                    NetCommand::TeleportTo{handle:h,position,look_at}=>{
                        let Some(at)=local.and_then(|id|agent_position(&world.nodes,id)).or(self.origin) else{return false};
                        if !self.can_tp(source,*h,*position,handle,at){return false}
                        if *look_at==Vec3::ZERO{*look_at=*position+Vec3::X;}
                    }
                    _=>return false
                }
                cmd
            }
            _=>return false
        };
        out.push(cmd);
        true
    }
    fn can_tp(&self,source:Uuid,to:u64,p:Vec3,handle:u64,origin:Vec3)->bool{
        if self.seated && self.has_except("unsit",source){return false}
        let (x,y)=handle_to_origin(handle);
        let (tx,ty)=handle_to_origin(to);
        let delta=p-origin+Vec3::new((tx as f64-x as f64) as f32,(ty as f64-y as f64) as f32,0.);
        if !delta.is_finite(){return false}
        if delta.truncate().length_squared()<256.*256. {
            let d=delta.length();
            d<self.distance_limit("sittp",1.5,source)
                && (!self.has_except("tplocal",source) || d<self.distance_limit("tplocal",1.5,source).min(256.))
        }else{!self.has_except("tploc",source)}
    }
    pub fn resolved(&mut self,request:Uuid,target:u64,region:u64,origin:Vec3)->Option<NetCommand>{
        let (ticket,source,p,look,started)=self.pending_tp?;
        if request!=ticket{return None}
        self.pending_tp=None;
        if !self.enabled || !self.movement || started.elapsed().as_secs()>30{return None}
        let (handle,position,look_at)=destination(target,p,look,None)?;
        self.can_tp(source,handle,position,region,origin).then_some(NetCommand::TeleportTo{handle,position,look_at})
    }

    pub fn receive(&mut self,chat:&ChatMessage,me:Uuid,world:&World,local:Option<u32>,handle:u64)->Option<Vec<NetCommand>> {
        if !self.enabled || me.is_nil() || chat.owner_id!=me || chat.source_id.is_nil()
            || chat.chat_type!=ChatType::OwnerSay || chat.source_type!=ChatSourceType::Object
            || !chat.message.starts_with('@'){return None}
        let mut out=Vec::new();
        if chat.message.len()>4096{return Some(out)}
        let source=chat.source_id;
        for text in chat.message[1..].to_ascii_lowercase().split(',').take(256){
            if out.len()>=128{break}
            let token=text.trim().strip_prefix('@').unwrap_or(text.trim()).trim();
            let Some(c)=Command::parse(token) else{
                if self.rejected.len()<64 {self.rejected.insert("?".into());}
                continue
            };
            self.received=self.received.saturating_add(1);
            let accepted=match c.param {
                Param::Add|Param::Remove|Param::Clear=>{
                    let ok=if c.param==Param::Remove && SPHERE.contains(&c.behaviour.as_str()){
                        // MonstaCore also sends redundant modifier releases after setsphere=y.
                        !self.spheres.iter().any(|(id,_)|*id==source)
                    }else{self.change(source,&c)};
                    if ok && self.rules.contains_key(&source){
                        self.issuers.insert(source,crate::menu::clean(&chat.from_name).chars().take(64).collect());
                    }
                    let subject=text.split('=').next().unwrap_or_default();
                    for (channel,filter) in self.rules_for("notify",Uuid::nil()).filter_map(|(_,v)|notification_option(v)){
                        if subject.contains(filter) && out.len()<128{
                            out.push(NetCommand::ChatReply{channel,message:format!("/{text}")});
                        }
                    }
                    ok
                }
                // MonstaCore probes on a negative llListen channel. ChatReply
                // deliberately only supports positive channels. The grid's
                // Chat command uses ScriptDialogReply for negative ones.
                // Only fixed version strings may take this path.
                Param::Reply(channel) if !c.strict && channel<0 && c.option.is_empty()
                    && matches!(c.behaviour.as_str(),"versionnew"|"versionnum")=>{
                    if let Some(message)=self.query(source,&c,world,local) {
                        out.push(NetCommand::Chat{message,channel,chat_type:ChatType::Normal});
                        self.replies=self.replies.saturating_add(1);
                        true
                    }else{false}
                }
                Param::Reply(channel) if !c.strict && channel>0 && channel!=i32::MAX=>{
                    if let Some(message)=self.query(source,&c,world,local){
                        out.push(NetCommand::ChatReply{channel,message});
                        self.replies=self.replies.saturating_add(1);
                        true
                    }else{false}
                }
                Param::Force if !c.strict=>self.force(source,&c,world,local,handle,&mut out),
                _=>false
            };
            if !accepted && self.rejected.len()<64 {self.rejected.insert(c.behaviour.chars().take(50).collect());}
        }
        Some(out)
    }
}

use aurora_net::{RegionHandle,handle_to_origin,origin_to_handle};
use glam::DVec3;
fn teleport(option: &str) -> Option<NetCommand> {
    // RlvForceHandler<TPTO> retains double precision until the region origin
    // is removed and rotates the look vector by the optional radian angle.
    let mut options = option.split(';');
    let destination = options.next()?;
    let look_at = match options.next() {
        Some(angle) => {
            let angle = angle.parse::<f32>().ok()?;
            if !angle.is_finite() {
                return None;
            }
            let (sin, cos) = angle.sin_cos();
            Vec3::new(cos, sin, 0.0)
        }
        None => Vec3::ZERO,
    };
    let parts: Vec<_> = destination.split('/').collect();
    let (name, coordinates) = match parts.as_slice() {
        [x, y, z] => (None, [*x, *y, *z]),
        [region, x, y, z] if !region.is_empty() => (Some(*region), [*x, *y, *z]),
        _ => return None,
    };
    let p = glam::DVec3::new(
        coordinates[0].parse().ok()?,
        coordinates[1].parse().ok()?,
        coordinates[2].parse().ok()?,
    );
    if !p.is_finite() {
        return None;
    }
    if let Some(name) = name {
        Some(NetCommand::TeleportToRegion {
            request: Uuid::new_v4(),
            name: name.to_owned(),
            position: p.as_vec3().is_finite().then_some(p.as_vec3())?,
            look_at,
        })
    } else {
        if p.x < 0.0 || p.y < 0.0 || p.x >= u32::MAX as f64 || p.y >= u32::MAX as f64 || p.z.abs() > f32::MAX as f64 {
            return None;
        }
        let x = (p.x as u32 / 256) * 256;
        let y = (p.y as u32 / 256) * 256;
        Some(NetCommand::TeleportTo {
            handle: aurora_net::origin_to_handle(x, y),
            position: Vec3::new((p.x - x as f64) as f32, (p.y - y as f64) as f32, p.z as f32),
            look_at,
        })
    }
}
fn destination(
    handle: RegionHandle,
    position: Vec3,
    look_at: Vec3,
    current: Option<(RegionHandle, u32, u32)>,
) -> Option<(RegionHandle, Vec3, Vec3)> {
    let (x, y) = handle_to_origin(handle);
    let global = DVec3::new(f64::from(x), f64::from(y), 0.0) + position.as_dvec3();
    if !global.is_finite()
        || !look_at.is_finite()
        || global.x < 0.0
        || global.y < 0.0
        || global.x >= f64::from(u32::MAX)
        || global.y >= f64::from(u32::MAX)
    {
        return None;
    }
    let current = current
        .filter(|(handle, width, height)| {
            let (x, y) = handle_to_origin(*handle);
            global.x >= f64::from(x)
                && global.y >= f64::from(y)
                && global.x < f64::from(x) + f64::from(*width)
                && global.y < f64::from(y) + f64::from(*height)
        })
        .map(|(handle, _, _)| handle);
    let handle = current.unwrap_or_else(|| origin_to_handle((global.x as u32 / 256) * 256, (global.y as u32 / 256) * 256));
    let (x, y) = handle_to_origin(handle);
    let position = Vec3::new((global.x - f64::from(x)) as f32, (global.y - f64::from(y)) as f32, global.z as f32);
    // A zero vector is the parser's no-angle marker. Explicit angle zero
    // remains the unit X vector, as the native look-at overload requires.
    let look_at = if look_at == Vec3::ZERO { position + Vec3::X } else { look_at };
    Some((handle, position, look_at))
}

impl Rlva {
    pub fn crossing(&mut self){
        // A worn object can arrive after the new region's movement-complete.
        self.lookups.clear();self.distances.clear();self.pending_tp=None;self.gc=None;self.origin=None;self.seated=false;
    }
    pub fn overlay_data(&self)->String{
        let Some(frame)=self.overlays.first() else{return String::new()};
        if self.image.as_ref().is_none_or(|(id,_)|*id!=frame.texture){return String::new()}
        let [r,g,b,a]=frame.colour.map(|x|(x*255.).round() as u8);
        format!("{}\t{r}\t{g}\t{b}\t{a}",frame.texture)
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::settings::Settings;
    fn chat(source:u128,msg:&str)->ChatMessage{
        ChatMessage{source_id:Uuid::from_u128(source),owner_id:Uuid::from_u128(100),from_name:"test".into(),
            source_type:ChatSourceType::Object,chat_type:ChatType::OwnerSay,position:Vec3::ZERO,message:msg.into()}
    }
    fn send(r:&mut Rlva,id:u128,text:&str)->Vec<NetCommand>{
        r.receive(&chat(id,text),Uuid::from_u128(100),&World::default(),None,1).unwrap()
    }
    fn enabled()->Rlva{Rlva{enabled:true,..Default::default()}}
    #[test]
    fn mobile_actions_obey_live_restrictions(){
        let mut m=crate::menu::Menu::default();
        m.rlv=enabled();
        let peer=Uuid::from_u128(42);
        m.actions.friends.insert(peer,true);
        send(&mut m.rlv,1,"@unsit=n,sit=n,fly=n,jump=n,tplm=n,setgroup=n,showloc=n");
        for k in [35,36,37,38,41]{assert!(!m.command(k,""),"{k}");}
        assert!(!m.command(30,&peer.to_string()));
        assert!(!m.command(42,&Uuid::nil().to_string()));
        assert!(m.commands.is_empty());
        send(&mut m.rlv,1,"@clear");
        assert!(m.command(38,""));
        assert!(m.command(41,""));
    }
    #[test]
    fn owner_only_and_disabled_before_configuration(){
        let mut r=Rlva::default();
        let mut c=chat(1,"@unsit=n");
        let w=World::default();
        assert!(r.receive(&c,c.owner_id,&w,None,1).is_none());
        r.enabled=true;
        assert!(r.receive(&c,Uuid::from_u128(2),&w,None,1).is_none());
        c.chat_type=ChatType::Normal;
        assert!(r.receive(&c,c.owner_id,&w,None,1).is_none());
        c.chat_type=ChatType::OwnerSay;c.source_type=ChatSourceType::Agent;
        assert!(r.receive(&c,c.owner_id,&w,None,1).is_none());
        assert!(!r.has("unsit"));
    }
    #[test]
    fn version_probes_bypass_speech_and_never_reply_on_public(){
        let mut r=enabled();
        let out=send(&mut r,1,"@sendchat=n,sendchannel=n,version=12,versionnew=13,versionnum=14,versionnum:impl=15,version=0,version=-1,getcommand:attachall;force=16");
        assert_eq!(out.len(),5);
        assert!(matches!(&out[0],NetCommand::ChatReply{channel:12,message} if message.starts_with("RestrainedLife")));
        assert!(matches!(&out[1],NetCommand::ChatReply{channel:13,message} if message.starts_with("RestrainedLove")));
        assert!(matches!(&out[2],NetCommand::ChatReply{channel:14,message} if message=="3040300"));
        assert!(matches!(&out[4],NetCommand::ChatReply{channel:16,message} if message.is_empty()));
    }
    #[test]
    fn monstacore_dual_probe_uses_fixed_nonpublic_responses(){
        let mut r=enabled();
        let out=send(&mut r,1,"@sendchannel_sec=n,versionnew=-12457,versionnum=-12457,getstatus=-12457,versionnum=0");
        assert_eq!(out.len(),2);
        assert!(matches!(&out[0],NetCommand::Chat{channel:-12457,message,..}
            if message.starts_with("RestrainedLove viewer v3.4.3 (RLVa 2.4.2)")));
        assert!(matches!(&out[1],NetCommand::Chat{channel:-12457,message,..} if message=="3040300"));
    }
    #[test]
    fn rules_are_per_object_and_release_is_total(){
        let mut r=enabled();
        send(&mut r,1,"@UNSIT=n,unsit=add,sendchat=n");
        send(&mut r,2,"@unsit=n,sendchat=y");
        assert_eq!(r.status(None,"unsit"),"/unsit/unsit");
        send(&mut r,1,"@clear=unsit");
        assert!(r.has("unsit") && r.has("sendchat"));
        send(&mut r,1,"@clear");
        assert!(!r.has("sendchat") && r.has("unsit"));
        r.configure(Settings::default());
        assert!(r.has("unsit"));
        r.configure(Settings{rlv:0,..Default::default()});
        assert!(!r.has("unsit") && r.rules.is_empty());
    }
    #[test]
    fn channel_eleven_and_issuer_scoped_exceptions(){
        let mut r=enabled();
        send(&mut r,1,"@sendchannel_sec=n,sendchannel:11=add,sendchat=n,redirchat:11=n");
        assert!(r.allows_channel(11));
        assert!(matches!(r.outgoing_chat("hello",0,ChatType::Normal).as_slice(),[NetCommand::ChatReply{channel:11,..}]));
        send(&mut r,2,"@sendchannel_sec=n");
        assert!(r.outgoing_chat("hello",0,ChatType::Normal).is_empty());
        assert!(!r.allows_channel(11));
        send(&mut r,2,"@clear");
        assert!(r.allows_channel(11));
        assert!(r.outgoing_chat("hello",12,ChatType::Normal).is_empty());
    }
    #[test]
    fn gag_routes_once_and_preserves_distinct_messages(){
        let mut m=crate::menu::Menu::default();
        m.rlv=enabled();
        send(&mut m.rlv,1,"@redirchat:30001=add, @rediremote:30001=add");
        send(&mut m.rlv,2,"@redirchat:30001=n");
        assert!(m.command(2,"hello"));
        assert!(m.command(2,"hello"));
        assert_eq!(m.commands.len(),1);
        assert!(matches!(m.commands.pop_front(),Some(NetCommand::ChatReply{channel:30001,message}) if message=="hello"));
        let mut c=chat(1,"mmph");c.chat_type=ChatType::Normal;
        assert!(!m.duplicate_relay(&c,c.owner_id));
        assert!(m.duplicate_relay(&c,c.owner_id));
        assert!(m.command(2,"/me waves"));
        assert!(!m.duplicate_relay(&c,c.owner_id));
        assert!(matches!(m.commands.pop_front(),Some(NetCommand::ChatReply{channel:30001,..})));
        assert!(m.command(2,"/11 safeword"));
        assert!(matches!(m.commands.pop_front(),Some(NetCommand::Chat{channel:11,..})));
    }
    #[test]
    fn im_changes_affect_open_windows_invitations_and_distance_rules(){
        let mut m=crate::menu::Menu::default();
        m.rlv=enabled();
        let peer=Uuid::from_u128(8);
        let key=format!("d{peer}");
        m.people=format!("Resident\t1\t{peer}");
        assert!(m.command(12,&key));
        send(&mut m.rlv,1,"@startim = n, @sendim=n, @recvim=n");
        assert!(m.snapshot(8).contains("\t56\t"));
        assert!(!m.command(13,&format!("{key}\tprivate")));
        let event=NetEvent::InstantMessage(aurora_net::InstantMessage{
            from_agent_id:peer,from_name:"Peer".into(),to_agent_id:Uuid::from_u128(100),dialog:0,
            session_id:Uuid::from_u128(33),message:"private".into(),offline:false,from_group:false,
            binary_bucket:Vec::new(),timestamp:0});
        assert!(!m.rlv.allow_im_event(&event,Uuid::from_u128(100)));
        send(&mut m.rlv,2,"@sendim:0;20=n");
        m.rlv.distances.insert(peer,3.);
        assert!(!m.rlv.allows_im("sendim",peer));
        send(&mut m.rlv,1,&format!("@sendim:{peer}=add,startim:{peer}=add,recvim:{peer}=add"));
        assert!(m.rlv.allow_im_event(&event,Uuid::from_u128(100)));
        assert!(m.command(13,&format!("{key}\tallowed")));
        send(&mut m.rlv,1,"@clear");
        m.rlv.distances.insert(peer,23.);
        assert!(!m.command(13,&format!("{key}\tblocked")));
        send(&mut m.rlv,2,"@clear");
        assert!(m.command(13,&format!("{key}\tallowed again")));
    }
    #[test]
    fn filters_before_history_and_rejects_blocked_im_before_echo(){
        let mut m=crate::menu::Menu::default();
        m.rlv.enabled=true;
        let peer=Uuid::from_u128(8);
        m.people=format!("Resident\t1\t{peer}");
        assert!(m.command(12,&format!("d{peer}")));
        send(&mut m.rlv,1,"@recvchat=n,sendim=n,tplm=n");
        assert!(!m.command(13,&format!("d{peer}\tprivate")));
        assert!(m.inbox.history(0).is_empty());
        let mut c=chat(8,"hello");
        c.source_type=ChatSourceType::Agent;c.chat_type=ChatType::Normal;
        assert!(m.rlv.receive_chat(&mut c,Uuid::nil()));
        assert_eq!(c.message,"...");
        assert!(!m.rlv.permit(&NetCommand::TeleportLandmark(peer)));
    }
    #[test]
    fn unsit_force_respects_other_issuers_and_movement_switch(){
        let mut r=enabled();
        assert!(send(&mut r,1,"@unsit=force").is_empty());
        r.movement=true;
        send(&mut r,1,"@unsit=n");
        assert!(send(&mut r,2,"@unsit=force").is_empty());
        assert!(matches!(send(&mut r,1,"@unsit=force").as_slice(),[NetCommand::OneShotControl(control::STAND_UP)]));
        assert!(send(&mut r,1,"@tpto:257/258/25=force").is_empty());
        r.origin=Some(Vec3::new(5.,1.,2.));
        assert!(send(&mut r,1,"@tpto:nan/0/0=force").is_empty());
        assert!(matches!(send(&mut r,1,"@tpto:257/258/25=force").as_slice(),[NetCommand::TeleportTo{position,..}] if *position==Vec3::new(1.,2.,25.)));
    }
    #[test]
    fn local_teleports_measure_height_and_neighbouring_regions(){
        let mut r=enabled();
        send(&mut r,1,"@tplocal:5=n");
        let here=origin_to_handle(256,256);
        let next=origin_to_handle(512,256);
        let origin=Vec3::new(254.,100.,25.);
        assert!(r.can_tp(Uuid::nil(),next,Vec3::new(1.,100.,25.),here,origin));
        assert!(!r.can_tp(Uuid::nil(),next,Vec3::new(1.,100.,50.),here,origin));
        assert!(!r.can_tp(Uuid::nil(),here,origin+Vec3::Z*10.,here,origin));
    }
    #[test]
    fn menu_reports_source_exceptions_blocks_and_camera_lock(){
        let mut m=crate::menu::Menu::default();
        m.rlv.configure(Settings::default());
        assert!(m.command(60,"free"));
        let peer=Uuid::from_u128(17);
        send(&mut m.rlv,7,&format!("@startim=n,startim:{peer}=add,tplm=n,camdistmax:3=n"));
        assert_eq!(m.snapshot(22),"locked");
        assert!(!m.command(60,"free"));
        assert!(!m.command(41,""));
        assert_eq!(m.snapshot(23),"tp");
        assert!(!m.command(12,&format!("d{}",Uuid::from_u128(18))));
        assert_eq!(m.snapshot(23),"start");
        let report=m.snapshot(14);
        let (rules,exceptions)=report.split_once("[E]").unwrap();
        assert!(rules.contains("tplm") && !rules.contains(&peer.to_string()));
        assert!(exceptions.contains(&peer.to_string()));
        m.rlv.configure(Settings{rlv:0,..Default::default()});
        assert!(m.command(60,"free"));
        assert_eq!(m.snapshot(23),"");
    }
    #[test]
    fn vision_commands_and_independent_release(){
        let mut r=enabled();
        send(&mut r,1,"@setsphere=n,setsphere_mode:4=force,setsphere_param:25/25/0/0=force,setsphere_distmin:3=force,camtextures:11111111-1111-1111-1111-111111111111=n");
        send(&mut r,2,"@setsphere=n,setsphere_distmin:1=force,setsphere_distmax:2=force,setsphere_valuemin:0=force,setsphere_tween:5=force,camunlock=n");
        let f=r.frames(glam::Mat4::IDENTITY);
        assert_eq!(f[0].params,[25.,25.,0.,0.]);
        assert_eq!(f[0].mode,4);
        assert_eq!(f[1].range,[0.,1.,1.,2.]);
        send(&mut r,2,"@setsphere_distmin:8=force");
        assert!(r.tweening(Instant::now()));
        assert!(!r.tweening(Instant::now()+std::time::Duration::from_secs(6)));
        assert!(r.texture().is_some() && r.locked());
        send(&mut r,1,"@setsphere=y,camtextures:11111111-1111-1111-1111-111111111111=y");
        assert!(r.texture().is_none() && r.spheres.len()==1);
        send(&mut r,2,"@clear");
        assert!(!r.locked() && r.spheres.is_empty());
    }
    #[test]
    fn overlay_camera_and_garbage_collection(){
        let mut r=enabled();
        send(&mut r,1,"@setoverlay=n,setoverlay_alpha:0.4=force,camdistmax:1.5=n,sittp:3=n");
        assert_eq!(r.overlays[0].colour[3],0.4);
        assert_eq!(r.camera_settings(Settings::default()).boom,150);
        assert!(!r.can_sit(4.,Uuid::nil()));
        let now=Instant::now();
        r.collect(now,|_|true);
        r.collect(now+std::time::Duration::from_secs(31),|_|false);
        assert!(r.overlays.is_empty() && r.rules.is_empty());
    }
}
