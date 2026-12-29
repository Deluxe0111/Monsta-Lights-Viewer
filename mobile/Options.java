package org.monstalights.preview;

import android.content.SharedPreferences;

/** Stored separately from installation identity. All native settings travel together. */
final class Options {
    enum Key {
        DRAW("draw",R.string.opt_draw,1,32,128,8,96," m",48,72),
        NEAR("near",R.string.opt_near,1,8,32,4,24," m",8,16),
        MAPS("maps",R.string.opt_maps,1,63,511,32,511,"",95,159),
        HD_SCOPE("hd_scope",R.string.opt_hd_scope,2,0,4,1,0,"",-1,-1),
        HD_SIZE("hd_size",R.string.opt_hd_size,2,0,2,1,1,"",-1,-1),
        HD_MB("hd_mb",R.string.opt_hd_mb,2,32,192,32,64," MiB",-1,-1),
        ALPHA("alpha",R.string.opt_alpha,1,0,2,1,1,"",-1,-1),
        REFLECTION("reflection",R.string.opt_reflection,9,0,100,5,0,"%",-1,-1),
        SUN_POWER("sun_power",R.string.opt_sun_power,9,0,200,5,100,"%",-1,-1),
        AMBIENT("ambient",R.string.opt_ambient,9,0,200,5,100,"%",-1,-1),
        SUN_ANGLE("sun_angle",R.string.opt_sun_angle,9,0,360,5,235,"°",-1,-1),
        LOCAL_LIGHTS("local_lights",R.string.opt_local_lights,9,0,8,1,0,"",-1,-1),
        EMISSION("emission",R.string.opt_emission,9,0,200,5,100,"%",-1,-1),
        LIGHTING("lighting",R.string.opt_lighting,9,0,1,1,0,"",-1,-1),
        DETAIL("detail_maps",R.string.opt_detail_maps,9,0,1,1,0,"",-1,-1),
        PBR("pbr",R.string.opt_pbr,1,0,1,1,1,"",1,1),
        FETCH("fetch",R.string.opt_fetch,1,4,16,2,14,"",6,10),
        AVATARS("avatars",R.string.opt_avatars,2,2,32,2,24,"",6,12),
        AVATAR_RANGE("avatar_range",R.string.opt_avatar_range,2,16,96,8,96," m",32,56),
        CPU_SKIN("cpu_skin",R.string.cpu_skin,2,0,1,1,1,"",-1,-1),
        JOINT_EDITS("joint_edits",R.string.joint_edits,2,0,1,1,0,"",-1,-1),
        BASIC("basic",R.string.basic_motion,2,0,1,1,0,"",-1,-1),
        FOV("fov",R.string.opt_fov,3,45,95,5,65,"°",-1,-1),
        BOOM("boom",R.string.opt_boom,3,150,600,5,335,"cm",-1,-1),
        ELEVATION("elevation",R.string.opt_elevation,3,0,120,2,38,"cm",-1,-1),
        PAD_SPEED("pad_speed",R.string.opt_pad_speed,4,25,200,5,100,"%",-1,-1),
        DEADZONE("deadzone",R.string.opt_deadzone,4,0,40,2,16,"%",-1,-1),
        INVERT_PAD("invert_pad",R.string.opt_invert_pad,4,0,1,1,0,"",-1,-1),
        TOUCH_SPEED("touch_speed",R.string.opt_touch_speed,4,25,200,5,100,"%",-1,-1),
        INVERT_TOUCH("invert_touch",R.string.opt_invert_touch,4,0,1,1,0,"",-1,-1),
        SWAP_TOUCH("swap_touch",R.string.opt_swap_touch,4,0,1,1,0,"",-1,-1),
        QUICK("quick",R.string.quick,5,0,1,1,1,"",-1,-1),
        STATS("stats",R.string.stats_toggle,5,0,1,1,1,"",-1,-1),
        AWAKE("awake",R.string.opt_awake,5,0,1,1,0,"",-1,-1),
        FONT("font",R.string.opt_font,6,12,24,1,15," sp",-1,-1),
        AUTOSCROLL("autoscroll",R.string.opt_autoscroll,6,0,1,1,1,"",-1,-1),
        OBJECTS("objects",R.string.opt_objects,6,0,1,1,1,"",-1,-1),
        PEOPLE_RANGE("people_range",R.string.opt_people_range,6,8,96,8,96," m",-1,-1),
        ADAPTIVE("adaptive",R.string.opt_adaptive,1,0,1,1,1,"",-1,-1),
        FPS("fps",R.string.opt_fps,1,0,6,1,4,"",2,3),
        SHOULDER("shoulder",R.string.opt_shoulder,3,-100,100,5,0,"cm",-1,-1),
        RUN("run",R.string.opt_run,4,0,1,1,0,"",-1,-1),
        BIND_X("bind_x",R.string.opt_bind_x,4,0,18,1,1,"",-1,-1),
        BIND_Y("bind_y",R.string.opt_bind_y,4,0,18,1,2,"",-1,-1),
        BIND_L1("bind_l1",R.string.opt_bind_l1,4,0,18,1,3,"",-1,-1),
        BIND_R1("bind_r1",R.string.opt_bind_r1,4,0,18,1,4,"",-1,-1),
        RLV("rlv",R.string.rlv_on,8,0,1,1,1,"",-1,-1),
        RLV_MOVE("rlv_move",R.string.rlv_move,8,0,1,1,0,"",-1,-1),
        NAMES("names",R.string.name_mode,6,0,2,1,0,"",-1,-1),
        TAGS("tags",R.string.avatar_tags,6,0,1,1,1,"",-1,-1),
        TITLES("titles",R.string.group_titles,6,0,1,1,1,"",-1,-1),
        BUBBLES("bubbles",R.string.bubbles,6,0,1,1,1,"",-1,-1),
        SPEECH("speech",R.string.opt_speech,6,0,2,1,1,"",-1,-1),
        HOME("home",R.string.opt_home,7,0,1,1,0,"",-1,-1),
        PRIVATE_BAR("private_bar",R.string.opt_private_bar,7,0,1,1,0,"",-1,-1),
        BACKGROUND("background",R.string.opt_background,7,0,1,1,0,"",-1,-1),
        DISK("disk",R.string.opt_disk,7,0,8,1,2,"",-1,-1);
        final String name,unit;
        final int title,section,min,max,step,initial,saver,balanced;
        Key(String name,int title,int section,int min,int max,int step,int initial,String unit,int saver,int balanced) {
            this.name=name;this.title=title;this.section=section;this.min=min;this.max=max;
            this.step=step;this.initial=initial;this.unit=unit;this.saver=saver;this.balanced=balanced;
        }
        int clamp(int value){return Math.min(max,Math.max(min,value));}
        int preset(int i){return i==0?saver:i==1?balanced:initial;}
    }
    private final SharedPreferences prefs;
    private final ViewerActivity host;
    private final int[] values=new int[Key.values().length];
    Options(ViewerActivity activity,SharedPreferences storage,SharedPreferences previous){
        host=activity;prefs=storage;
        for(Key k:Key.values()){
            int fallback=k.initial;
            if(k==Key.STATS || k==Key.BASIC)fallback=previous.getBoolean(k.name,k.initial==1)?1:0;
            values[k.ordinal()]=k.clamp(prefs.getInt(k.name,fallback));
        }
    }
    int get(Key k){return values[k.ordinal()];}
    boolean on(Key k){return get(k)!=0;}
    int profile(){
        for(int i=0;i<3;i++){
            boolean same=true;
            for(Key k:Key.values())if(k.saver>=0 && get(k)!=k.preset(i)){same=false;break;}
            if(same)return i;
        }
        return 3;
    }
    void preset(int i){
        for(Key k:Key.values())if(k.saver>=0)values[k.ordinal()]=k.preset(i);
        apply();
    }
    void set(Key k,int v){
        if(get(k)==k.clamp(v))return;
        values[k.ordinal()]=k.clamp(v);apply();
    }
    void releaseRlv(){
        values[Key.RLV.ordinal()]=0;
        values[Key.RLV_MOVE.ordinal()]=0;
        apply();
    }
    void reset(int section){
        for(Key k:Key.values())if(k!=Key.RLV && (section==0 || section==k.section))values[k.ordinal()]=k.initial;
        apply();
    }
    void apply(){
        StringBuilder data=new StringBuilder();
        SharedPreferences.Editor save=prefs.edit();
        for(Key k:Key.values()){
            if(k==Key.BACKGROUND || k==Key.QUICK){save.putInt(k.name,get(k));continue;}
            if(data.length()>0)data.append(',');
            data.append(k.name).append('=').append(get(k));
            save.putInt(k.name,get(k));
        }
        if(ViewerActivity.command(8,data.toString())){
            save.apply();
            host.applyOptions();
        }else android.widget.Toast.makeText(host,R.string.opt_error,android.widget.Toast.LENGTH_LONG).show();
    }
}
