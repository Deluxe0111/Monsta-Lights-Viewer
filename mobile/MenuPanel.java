package org.monstalights.preview;

import android.content.Context;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.text.InputType;
import android.view.*;
import android.view.inputmethod.*;
import android.widget.*;
import java.util.Locale;

/** Same view tree for the phone overlay and the lower display. */
final class MenuPanel extends LinearLayout {
    private static final int INK=0xfff5f5ff, MUTED=0xffb1b8d3, TILE=0xff20253d, ACCENT=0xff81e4ce;
    private static final int[] TITLES={R.string.grid_title,R.string.people,R.string.near_chat,
        R.string.landmarks,R.string.camera,R.string.region,R.string.settings,R.string.ims,R.string.ims,R.string.act_requests,R.string.outfits,R.string.bag_title,R.string.rlv_title,R.string.report_issue};
    private static final int[] TINT={0,0xff86e2d1,0xff9abfff,0xffffb991,0xffc5afff,0xff9edaf4,0xffef9fc9,0xff89f0d6,0,0xffffbc89,0xff95bbff,0xffffd176,0xffeba5cd,0xffffbe93};
    private final ViewerActivity host;
    private final boolean second;
    private final Context c;
    private final TextView title,back,sessionStatus,home;
    private final LinearLayout liveBar;
    private final ScrollView scroll;
    private final LinearLayout content;
    private EditText compose;
    private LinearLayout footer;
    private String rendered=null;
    private boolean online;
    private int page,columns;
    private String selected,selectedName;
    private TextView badge;
    private int directory;

    MenuPanel(Context context,ViewerActivity activity,boolean secondary) {
        super(context);
        c=context;host=activity;second=secondary;
        setOrientation(VERTICAL);
        setBackground(new GradientDrawable(GradientDrawable.Orientation.TL_BR,new int[]{0xff171a31,0xff0c1021}));
        setClickable(true);
        setPadding(dp(12),dp(6),dp(12),dp(8));
        LinearLayout header=row();
        back=button(R.string.back_menu,v->back());
        header.addView(back);
        title=label("",20,INK);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setSingleLine();
        title.setEllipsize(android.text.TextUtils.TruncateAt.END);
        header.addView(title,new LayoutParams(0,-2,1));
        home=button(R.string.act_home,v->{
            if(homeArmed){resetHome();submit(41,"");return;}
            homeArmed=true;
            ((TextView)v).setTextSize(13);((TextView)v).setText(R.string.act_home);
            v.postDelayed(this::resetHome,4000);
        });
        home.setText("⌂");home.setTextSize(23);home.setContentDescription(str(R.string.act_home));
        header.addView(home);
        if(!second && !host.screens().isEmpty())
            header.addView(button(R.string.lower_menu,v->host.lowerMenu()));
        header.addView(button(R.string.close_menu,v->host.hideMenu()));
        addView(header,new LayoutParams(-1,dp(50)));
        scroll=new ScrollView(c);
        scroll.setFillViewport(true);
        content=new LinearLayout(c);
        content.setOrientation(VERTICAL);
        scroll.addView(content,new ScrollView.LayoutParams(-1,-2));
        addView(scroll,new LayoutParams(-1,0,1));
        liveBar=row();
        sessionStatus=label("",12,MUTED);
        sessionStatus.setMaxLines(2);
        liveBar.addView(sessionStatus,new LayoutParams(0,-2,1));
        liveBar.addView(button(R.string.logout,v->host.leave()));
        addView(liveBar);
        if(second)setOnApplyWindowInsetsListener((v,in)->{
            int bottom=in.getSystemWindowInsetBottom();
            if(android.os.Build.VERSION.SDK_INT>=30)bottom=Math.max(bottom,in.getInsets(WindowInsets.Type.ime()).bottom);
            v.setPadding(dp(12)+in.getSystemWindowInsetLeft(),dp(6)+in.getSystemWindowInsetTop(),
                dp(12)+in.getSystemWindowInsetRight(),dp(8)+bottom);
            return in;
        });
        open(0);
    }

    void displaysChanged(){if(page==6 && section==5 && !confirming){rendered=null;tick();}}
    private boolean homeArmed;
    private void resetHome(){homeArmed=false;home.setText("⌂");home.setTextSize(23);}
    private void live(){
        home.setVisibility(page==0 && host.online()?VISIBLE:GONE);
        liveBar.setVisibility(second && host.online() && page==0?VISIBLE:GONE);
        if(liveBar.getVisibility()==VISIBLE && !host.summary().contentEquals(sessionStatus.getText()))
            sessionStatus.setText(host.summary());
    }
    private int dp(int n) {return Math.round(n*c.getResources().getDisplayMetrics().density);}
    private String str(int id) {return c.getString(id);}
    private GradientDrawable box(int color) {
        GradientDrawable d=new GradientDrawable();
        d.setColor(color);d.setCornerRadius(dp(14));d.setStroke(dp(1),0x24ffffff);
        return d;
    }
    private LinearLayout row() {
        LinearLayout l=new LinearLayout(c);l.setGravity(Gravity.CENTER_VERTICAL);return l;
    }
    private TextView label(String s,int size,int color) {
        TextView t=new TextView(c);
        t.setText(s);t.setTextColor(color);t.setTextSize(size);t.setGravity(Gravity.CENTER_VERTICAL);
        t.setPadding(dp(9),dp(6),dp(9),dp(6));
        return t;
    }
    private void interactive(View v,OnClickListener click) {
        v.setBackground(new android.graphics.drawable.RippleDrawable(
            android.content.res.ColorStateList.valueOf(0x449aaaff),box(TILE),null));
        v.setFocusable(true);v.setOnClickListener(click);
        v.setOnFocusChangeListener((item,focused)->item.setAlpha(focused?0.76f:1f));
    }
    private TextView button(int id,OnClickListener click) {
        TextView t=label(str(id),15,ACCENT);
        t.setGravity(Gravity.CENTER);t.setMinimumHeight(dp(46));t.setMinimumWidth(dp(58));
        interactive(t,click);return t;
    }
    private void screenOption(int id,String name){
        TextView b=button(R.string.menu_display,v->host.route(id));
        boolean selected=host.routeChoice()==id;
        b.setText((selected?"✓  ":"")+name);
        if(selected)b.setBackground(box(0xff245057));
        line(b);
    }
    private void line(View v) {
        LayoutParams lp=new LayoutParams(-1,-2);lp.setMargins(dp(3),dp(3),dp(3),dp(3));
        content.addView(v,lp);
    }
    private void notice(int id) {line(label(str(id),15,MUTED));}
    private void tile(int n,LinearLayout parent) {
        LinearLayout card=new LinearLayout(c);card.setOrientation(VERTICAL);card.setGravity(Gravity.CENTER);
        card.setMinimumHeight(dp(68));card.setPadding(0,dp(3),0,dp(2));
        card.addView(new Glyph(c,n),new LayoutParams(dp(29),dp(29)));
        TextView name=label(str(TITLES[n]),14,INK);name.setGravity(Gravity.CENTER);
        if(n==9)badge=name;
        name.setTypeface(Typeface.DEFAULT_BOLD);card.addView(name);
        card.setContentDescription(str(TITLES[n]));
        interactive(card,v->{if(n==13)Report.show(host);else open(n);});
        LayoutParams lp=new LayoutParams(0,-1,1);lp.setMargins(dp(4),dp(4),dp(4),dp(4));
        parent.addView(card,lp);
    }
    private int gridColumns(int width){
        return width>=dp(560)?4:width>=dp(405)?3:2;
    }
    private void grid() {
        content.removeAllViews();
        columns=gridColumns(getWidth());
        int[] pages={1,2,11,10,3,4,5,6,7,9,12,13};
        for(int k=0;k<pages.length;k+=columns) {
            LinearLayout r=row();
            for(int j=0;j<columns;j++){
                if(k+j<pages.length)tile(pages[k+j],r);
                else {
                    LayoutParams lp=new LayoutParams(0,0,1);
                    lp.setMargins(dp(4),0,dp(4),0);r.addView(new Space(c),lp);
                }
            }
            content.addView(r,new LayoutParams(-1,-2,1));
        }
    }
    @Override protected void onSizeChanged(int w,int h,int oldw,int oldh) {
        super.onSizeChanged(w,h,oldw,oldh);
        if (page==0 && columns!=gridColumns(w)) post(()->{if(page==0)grid();});
    }
    boolean back() {
        if(page==6 && (section!=0 || confirming)){settingsPage(confirming?section:0);return true;}
        if(selected!=null) {selected=null;rendered=null;tick();return true;}
        if((page==11 || page==10) && ViewerActivity.command(52,"")){rendered=null;scroll.scrollTo(0,0);tick();return true;}
        if(page==8){open(7);return true;}
        if(page!=0){open(0);return true;}
        host.hideMenu();return true;
    }
    private String destination=ChatDock.LOCAL;
    void saveDraft(){
        if(compose!=null && host.online()){
            if(compose.length()==0)host.dock.drafts.remove(destination);
            else host.dock.drafts.put(destination,compose.getText().toString());
        }
    }
    private int rejection(int fallback){
        switch(ViewerActivity.panel(23)){
            case "tp":return R.string.rlv_tp_block;
            case "start":return R.string.rlv_start_block;
            case "recv":return R.string.rlv_recv_block;
            case "send":return R.string.rlv_send_block;
            default:return fallback;
        }
    }
    void thread(String key){
        if(ChatDock.LOCAL.equals(key)){open(2);return;}
        if(!ViewerActivity.command(12,key)){Toast.makeText(c,rejection(R.string.rejected),Toast.LENGTH_SHORT).show();return;}
        host.dock.select(key);
        if(host.dock.tabs.containsKey(key))open(8);
    }
    void open(int next) {
        saveDraft();
        if(page==11 || page==10){ViewerActivity.command(83,"");thumbs.clear();}
        if(footer!=null) {
            if(page==11 || page==10)c.getSystemService(InputMethodManager.class).hideSoftInputFromWindow(footer.getWindowToken(),0);
            if(compose!=null) {
                c.getSystemService(InputMethodManager.class).hideSoftInputFromWindow(compose.getWindowToken(),0);
                compose.setText("");
            }
            removeView(footer);footer=null;compose=null;
        }
        resetHome();
        section=0;confirming=false;back.setText(R.string.back_menu);
        badge=null;directory=0;page=next;rendered=null;online=host.online();selected=null;selectedName=null;
        live();
        title.setText(TITLES[page]);
        back.setVisibility(page==0?GONE:VISIBLE);
        content.removeAllViews();scroll.scrollTo(0,0);
        if(page==0){grid();return;}
        if(!online && page!=6){notice(R.string.sign_hint);return;}
        if(page==2 || page==8){
            if(page==2)host.dock.select(ChatDock.LOCAL);
            destination=host.dock.selected;
            if(page==8){
                ChatDock.Tab tab=host.dock.tabs.get(destination);
                if(tab==null || ChatDock.LOCAL.equals(destination)){open(7);return;}
                title.setText(tab.name);
                back.setText(R.string.ims);
            }
            composer();
        }
        if(page==11 || page==10){ViewerActivity.command(59,page==10?"outfits":"root");inventorySearch();}
        if(page==3) ViewerActivity.command(3,"");
        tick();
    }
    boolean editing(){return (compose!=null && compose.length()>0) || findFocus() instanceof EditText;}
    private String speechLabel(int n){
        return str(new int[]{R.string.whisper_mode,R.string.normal_mode,R.string.shout_mode}[n]);
    }
    private void composer() {
        footer=row();compose=new EditText(c);
        compose.setTextSize(host.options.get(Options.Key.FONT));
        compose.setTextColor(INK);compose.setHintTextColor(MUTED);
        compose.setHint(str(R.string.say)+" · "+speechLabel(host.options.get(Options.Key.SPEECH)));compose.setSingleLine(true);
        if(page==8)compose.setHint(R.string.im_hint);
        compose.setText(host.dock.drafts.getOrDefault(destination,""));
        compose.setSelection(compose.length());
        compose.setSaveEnabled(false);
        compose.setImportantForAutofill(IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);
        compose.setInputType(InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_FLAG_CAP_SENTENCES);
        compose.setImeOptions(EditorInfo.IME_ACTION_SEND|EditorInfo.IME_FLAG_NO_EXTRACT_UI|EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        compose.setOnEditorActionListener((v,action,event)->{
            if(action!=EditorInfo.IME_ACTION_SEND)return false;
            send();return true;
        });
        footer.addView(compose,new LayoutParams(0,-2,1));
        footer.addView(button(R.string.send,v->send()));
        addView(footer);
    }
    private void send() {
        String text=compose.getText().toString().trim();
        if(text.isEmpty())return;
        boolean ok=page==8?ViewerActivity.command(13,destination+"\t"+text):ViewerActivity.command(2,text);
        if(ok){compose.setText("");host.dock.drafts.remove(destination);host.dock.refresh();tick();}
        else compose.setError(str(page==8?rejection(R.string.rejected):R.string.rejected));
    }
    private TextView rlvStats;
    private void refreshRlv(){
        if(rlvStats==null)return;
        String data=ViewerActivity.panel(14);
        if(!data.equals(rlvStats.getTag())){
            rlvStats.setText(str(R.string.rlv_stats)+"\n"+data.replace("[R]","\n"+str(R.string.rlv_rules)).replace("[E]","\n"+str(R.string.rlv_exceptions)));
            rlvStats.setTag(data);
        }
    }
    private TextView diskStats;
    private void refreshDisk(){
        String report=ViewerActivity.panel(7);
        if(report!=null)diskStats.setText(str(R.string.disk_stats)+"\n"+report);
    }
    void tick() {
        if(page==12 || (page==6 && section==8 && !confirming))refreshRlv();
        if(page==6 && section==7 && diskStats!=null && !confirming)refreshDisk();
        live();
        if(online!=host.online()){open(0);return;}
        if(page==0 && badge!=null){
            String n=online?ViewerActivity.panel(18):"0";
            badge.setText(str(R.string.act_requests)+(n.equals("0")?"":" · "+n));
        }
        if(page==0 || (!online && page!=6))return;
        String data=(page==11 || page==10)?ViewerActivity.panel(21):page==9?ViewerActivity.panel(17):
            page==1?ViewerActivity.panel(new int[]{1,16,20}[directory]):page==6?"settings":page==4?String.valueOf(host.first)+ViewerActivity.panel(22):page==12?"rlv":
            page==5?host.statusText()+"\n"+ViewerActivity.panel(5):ViewerActivity.panel(page);
        ChatDock.Tab tab=host.dock.tabs.get(destination);
        if(page==7)data=ViewerActivity.panel(8)+"\n--\n"+ViewerActivity.panel(9);
        if(page==8){
            if(tab==null){open(7);return;}
            title.setText(tab.name);
            data=tab.status+"\n"+host.dock.contents(destination);
        }
        if(page==10 || page==11)loadThumbs();
        if(data==null || data.equals(rendered))return;
        boolean bottom=rendered==null || !scroll.canScrollVertically(1);
        rendered=data;content.removeAllViews();
        switch(page) {
            case 1:directory(data);break;
            case 9:requests(data);break;
            case 10:case 11:inventory(data);break;
            case 7:inbox();break;
            case 8:
            case 2:
                if(page==8){
                    data=data.substring(data.indexOf('\n')+1);
                    int state=tab.status&7;
                    boolean ready=state==0 && (tab.status&(8|32))==0;
                    if((tab.status&32)!=0)notice(R.string.rlv_start_block);
                    if((tab.status&8)!=0)notice(R.string.rlv_send_block);
                    if((tab.status&16)!=0)notice(R.string.rlv_recv_block);
                    compose.setEnabled(ready);footer.getChildAt(1).setEnabled(ready);
                    if(state==1)notice(R.string.im_joining);
                    if(state==3)notice(R.string.im_closed);
                    if((state==4 || state==2) && (tab.status&(16|32))==0)line(button(R.string.im_retry,v->thread(destination)));
                }
                if(data.isEmpty())notice(page==8?R.string.im_empty:R.string.chat_empty);
                else for(String entry:data.split("\n")) {
                    String[] pair=entry.split("\t",2);if(pair.length!=2)continue;
                    if(pair[0].isEmpty())pair[0]=str(page==8?R.string.chat_you:R.string.resident);
                    TextView message=label("",host.options.get(Options.Key.FONT),INK);
                    message.setText(pair[0]+"  ",TextView.BufferType.SPANNABLE);
                    ((android.text.Spannable)message.getText()).setSpan(new android.text.style.ForegroundColorSpan(ACCENT),
                        0,pair[0].length()+1,android.text.Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                    message.append(pair[1]);line(message);
                }
                if(bottom && host.options.on(Options.Key.AUTOSCROLL))scroll.post(()->{if(page==2 || page==8)scroll.scrollTo(0,content.getHeight());});
                break;
            case 3: landmarks(data);break;
            case 12:
                line(button(R.string.rlv_release,v->{host.options.releaseRlv();open(12);}));
                setting(Options.Key.RLV);setting(Options.Key.RLV_MOVE);
                rlvStats=label("",15,ACCENT);refreshRlv();line(rlvStats);
                notice(R.string.rlv_warning);
                break;
            case 4:
                String mode=ViewerActivity.panel(22);
                boolean free="free".equals(mode);
                if("locked".equals(mode))notice(R.string.cam_locked);
                else line(button(free?R.string.cam_return:R.string.cam_free,v->{
                    if(ViewerActivity.command(60,free?"follow":"free")){
                        if(free)host.setCamera(false);
                        tick();
                    }else Toast.makeText(c,R.string.cam_locked,Toast.LENGTH_SHORT).show();
                }));
                if(free)notice(R.string.cam_help);
                LinearLayout viewpoints=row();
                for(int i=0;i<2;i++){
                    boolean target=i==0;
                    TextView b=button(target?R.string.first_person:R.string.third_person,v->{host.setCamera(target);tick();});
                    if(!free && host.first==target)b.setBackground(box(0xff245057));
                    cell(viewpoints,b);
                }
                line(viewpoints);
                line(button(R.string.restore_view,v->host.retryView()));
                for(Options.Key k:Options.Key.values())if(k.section==3)setting(k);
                break;
            case 5:
                line(label(host.statusText(),16,INK));notice(R.string.position);
                line(label(ViewerActivity.panel(5),22,ACCENT));break;
            case 6: settings();break;
        }
    }
    private static final int[] SECTIONS={R.string.settings,R.string.graphics,R.string.avatars,
        R.string.camera,R.string.controls,R.string.interface_title,R.string.chat_people,R.string.general_tab,R.string.rlv_title,R.string.experimental};
    private static final int[] HELP={0,R.string.graphics_note,R.string.avatar_note,R.string.camera_note,
        R.string.control_note,R.string.display_note,R.string.chat_note,R.string.general_tip,R.string.rlv_tip,R.string.light_help};
    private static final int[] PROFILES={R.string.saver,R.string.balanced,R.string.high,R.string.custom};
    private int section;
    private boolean confirming;
    void backgroundChanged(){if(page==6 && section==7)settingsPage(7);}
    private void settingsPage(int which){
        section=which;confirming=false;
        rendered=null;scroll.scrollTo(0,0);tick();
    }
    private void setting(Options.Key key){
        Options options=host.options;
        if(key.max==1){
            Switch toggle=new Switch(c);
            toggle.setText(key.title);toggle.setTextSize(15);toggle.setTextColor(INK);
            toggle.setMinHeight(dp(54));toggle.setPadding(dp(14),dp(8),dp(14),dp(8));
            toggle.setBackground(box(TILE));
            toggle.setChecked(options.on(key));
            toggle.setOnCheckedChangeListener((b,on)->{
                if(key==Options.Key.BACKGROUND && on && !host.allowSessionNotification()){
                    b.setChecked(false);return;
                }
                options.set(key,on?1:0);
            });
            line(toggle);
            if(key==Options.Key.BACKGROUND)notice(R.string.background_hint);
            return;
        }
        LinearLayout card=new LinearLayout(c);card.setOrientation(VERTICAL);card.setBackground(box(TILE));
        card.setPadding(dp(4),dp(4),dp(4),dp(3));
        LinearLayout heading=row();
        heading.addView(label(str(key.title),15,INK),new LayoutParams(0,-2,1));
        TextView value=label(formatValue(key,options.get(key)),15,ACCENT);
        value.setTypeface(Typeface.DEFAULT_BOLD);heading.addView(value);card.addView(heading);
        SeekBar slider=new SeekBar(c);
        slider.setContentDescription(str(key.title));
        slider.setMax((key.max-key.min)/key.step);
        slider.setProgress((options.get(key)-key.min)/key.step);
        slider.setThumbTintList(android.content.res.ColorStateList.valueOf(ACCENT));
        slider.setProgressTintList(android.content.res.ColorStateList.valueOf(ACCENT));
        slider.setOnSeekBarChangeListener(new SeekBar.OnSeekBarChangeListener(){
            private boolean dragging;
            public void onProgressChanged(SeekBar s,int progress,boolean user){
                int v=key.min+key.step*progress;
                value.setText(formatValue(key,v));
                if(user && !dragging)options.set(key,v);
            }
            public void onStartTrackingTouch(SeekBar s){dragging=true;}
            public void onStopTrackingTouch(SeekBar s){
                dragging=false;options.set(key,key.min+key.step*s.getProgress());
            }
        });
        card.addView(slider,new LayoutParams(-1,dp(44)));
        line(card);
    }
    private String formatValue(Options.Key key,int value){
        switch(key){
            case HD_SCOPE:return c.getResources().getStringArray(R.array.hd_modes)[value];
            case HD_SIZE:return (512<<value)+" px";
            case ALPHA:return c.getResources().getStringArray(R.array.alpha_modes)[value];
            case FPS:return value==0?str(R.string.auto_fps):new int[]{0,15,30,45,60,90,120}[value]+" FPS";
            case DISK:return (value*256)+" MiB";
            case NAMES:return c.getResources().getStringArray(R.array.name_modes)[value];
            case SPEECH:return speechLabel(value);
            case BIND_X:case BIND_Y:case BIND_L1:case BIND_R1:
                return str(new int[]{R.string.unbound,R.string.switch_view,R.string.near_chat,
                    R.string.people,R.string.centre_view,R.string.landmarks,R.string.settings,R.string.region,
                    R.string.act_requests,R.string.outfits,R.string.act_jump,R.string.act_stand,
                    R.string.act_fly,R.string.act_up,R.string.act_down,R.string.act_sit,R.string.act_home,
                    R.string.bag_title,R.string.outfits}[value]);
            default:break;
        }
        if(key.unit.equals("cm"))return String.format(Locale.getDefault(),"%.2f m",value/100.);
        return value+key.unit;
    }
    private void category(int i){
        LinearLayout card=row();card.setMinimumHeight(dp(64));card.setPadding(dp(12),dp(3),dp(8),dp(3));
        int[] icons={0,5,1,4,6,3,2,6,6,5};
        card.addView(new Glyph(c,icons[i]),new LayoutParams(dp(28),dp(28)));
        LinearLayout words=new LinearLayout(c);words.setOrientation(VERTICAL);
        TextView name=label(str(SECTIONS[i]),16,INK);name.setTypeface(Typeface.DEFAULT_BOLD);
        words.addView(name);
        TextView note=label(str(HELP[i]),13,MUTED);note.setPadding(dp(9),0,dp(9),dp(6));words.addView(note);
        card.addView(words,new LayoutParams(0,-2,1));card.addView(label("›",24,TINT[icons[i]]));
        interactive(card,v->settingsPage(i));line(card);
    }
    private void settings(){
        title.setText(SECTIONS[section]);
        back.setText(section==0?R.string.back_menu:R.string.back_settings);
        if(confirming){
            notice(R.string.reset_note);
            line(button(R.string.reset_confirm,v->{
                host.options.reset(section);
                settingsPage(section);
            }));
            line(button(android.R.string.cancel,v->settingsPage(section)));return;
        }
        if(section==0){
            int current=host.options.profile();
            TextView profile=label(str(R.string.profile)+"  ·  "+str(PROFILES[current]),14,ACCENT);
            line(profile);
            LinearLayout presets=row();
            for(int i=0;i<3;i++){
                int index=i;
                TextView pick=button(PROFILES[i],v->{host.options.preset(index);settingsPage(0);});
                pick.setTextSize(14);pick.setPadding(dp(3),dp(5),dp(3),dp(5));
                if(current==i)pick.setBackground(box(0xff245057));
                LayoutParams lp=new LayoutParams(0,-2,1);lp.setMargins(dp(2),0,dp(2),0);
                presets.addView(pick,lp);
            }
            line(presets);notice(R.string.preset_note);
            EditText search=new EditText(c);
            search.setSingleLine(true);search.setHint(R.string.search_pref);
            search.setTextColor(INK);search.setHintTextColor(MUTED);search.setSaveEnabled(false);
            line(search);
            int start=content.getChildCount();
            for(int i=1;i<SECTIONS.length;i++)category(i);
            search.addTextChangedListener(new android.text.TextWatcher(){
                public void beforeTextChanged(CharSequence s,int a,int b,int d){}
                public void onTextChanged(CharSequence s,int a,int b,int d){}
                public void afterTextChanged(android.text.Editable value){
                    String q=value.toString().trim().toLowerCase(Locale.ROOT);
                    for(int i=1;i<SECTIONS.length;i++){
                        boolean match=(str(SECTIONS[i])+" "+str(HELP[i])).toLowerCase(Locale.ROOT).contains(q);
                        for(Options.Key k:Options.Key.values())if(k.section==i &&
                            str(k.title).toLowerCase(Locale.ROOT).contains(q))match=true;
                        content.getChildAt(start+i-1).setVisibility(match?VISIBLE:GONE);
                    }
                }
            });
        }else{
            if(section==5){
                notice(R.string.menu_display);
                screenOption(-1,str(R.string.main_display));screenOption(-2,str(R.string.automatic));
                for(Display d:host.screens())screenOption(d.getDisplayId(),d.getName());
                notice(R.string.screen_hint);
            }
            if(section==9)notice(R.string.light_help);
            if(section==2)notice(R.string.hd_help);
            if(section==4 && online)line(actionButton(R.string.act_release,44,"",true));
            if(section==1)notice(R.string.quality_note);
            if(section==2 || section==6)notice(R.string.distance_note);
            if(section==8){
                line(button(R.string.rlv_release,v->{
                    host.options.releaseRlv();
                    settingsPage(8);
                }));
                notice(R.string.rlv_warning);
            }
            for(Options.Key k:Options.Key.values())if(k.section==section)setting(k);
            if(section==8 && online){
                rlvStats=label("",14,ACCENT);
                refreshRlv();line(rlvStats);
            }
            if(section==7){
                line(button(R.string.battery_settings,v->Report.battery(host)));
                notice(R.string.battery_help);
                diskStats=label("",15,ACCENT);
                refreshDisk();line(diskStats);
                notice(R.string.disk_note);
                line(button(R.string.wipe_assets,v->{
                    if(ViewerActivity.command(11,""))((TextView)v).setText(R.string.wipe_wait);
                }));
            }
            if(section==6 && online){
                line(button(R.string.clear_chat,v->{
                    if(v.getTag()==null){v.setTag(true);((TextView)v).setText(R.string.clear_ask);return;}
                    if(ViewerActivity.command(9,"")){v.setEnabled(false);((TextView)v).setText(R.string.cleared);}
                }));
            }
        }
        TextView restore=button(section==0?R.string.reset_all:R.string.reset_section,v->{
            confirming=true;rendered=null;tick();scroll.scrollTo(0,0);
        });
        restore.setTextColor(0xffffb991);line(restore);
    }

    private void submit(int kind,String value){
        boolean ok=ViewerActivity.command(kind,value);
        if(!ok || (kind>=30 && kind<=34) || kind==41 || kind==42)
            Toast.makeText(c,ok?R.string.act_sent:rejection(R.string.act_blocked),Toast.LENGTH_SHORT).show();
        if(ok && ((kind>=50 && kind<=59) || kind==72 || kind==77)){scroll.scrollTo(0,0);}
        selected=null;rendered=null;tick();
    }
    private TextView actionButton(int caption,int kind,String value,boolean confirm){
        TextView b=button(caption,null);
        b.setOnClickListener(v->{
            if(confirm && b.getTag()==null){
                b.setTag(Boolean.TRUE);
                b.setText(str(R.string.act_confirm)+" · "+str(caption));
                b.setBackground(box(0xff604337));
                b.postDelayed(()->{b.setTag(null);b.setText(caption);b.setBackground(box(TILE));},5000);
                return;
            }
            submit(kind,value);
        });
        return b;
    }
    private void directory(String data){
        LinearLayout tabs=row();
        int[] ids={R.string.act_near,R.string.act_friends,R.string.act_groups};
        for(int i=0;i<ids.length;i++){
            final int which=i;
            TextView t=button(ids[i],v->{directory=which;selected=null;rendered=null;scroll.scrollTo(0,0);tick();});
            if(directory==i)t.setBackground(box(0xff245057));
            tabs.addView(t,new LayoutParams(0,-2,1));
        }
        line(tabs);
        if(directory==0)line(label(c.getString(R.string.range_hint,Math.min(host.options.get(Options.Key.DRAW),host.options.get(Options.Key.PEOPLE_RANGE))),15,MUTED));
        if(directory==2)line(actionButton(R.string.act_none,42,"00000000-0000-0000-0000-000000000000",true));
        if(data.isEmpty())notice(directory==0?R.string.nobody:R.string.act_empty);
        for(String entry:data.split("\n")){
            String[] f=entry.split("\t",3);if(f.length!=3)continue;
            String id=f[2];
            boolean on="1".equals(f[1]);
            String detail=directory==0?f[1]+" m":directory==1?str(on?R.string.act_online:R.string.act_offline):on?str(R.string.act_active):"";
            LinearLayout r=row();r.setBackground(box(TILE));r.setMinimumHeight(dp(48));
            r.addView(label((f[0].isEmpty()?str(R.string.resident):f[0])+"\n"+detail,15,INK),new LayoutParams(0,-2,1));
            r.addView(button(R.string.im_action,v->thread((directory==2?"g":"d")+id)));
            r.addView(button(R.string.act_more,v->{selected=id.equals(selected)?null:id;rendered=null;tick();}));
            line(r);
            if(!id.equals(selected))continue;
            if(directory==2){
                if(!on)line(actionButton(R.string.act_activate,42,id,true));
            }else{
                if(directory==0){
                    String state=","+ViewerActivity.panel(25)+",";
                    int label=state.contains(",+"+id+",")?R.string.hd_force:state.contains(",-"+id+",")?R.string.hd_low:R.string.hd_auto;
                    line(button(label,v->{
                        PopupMenu p=new PopupMenu(c,v);
                        p.getMenu().add(0,0,0,R.string.hd_auto);
                        p.getMenu().add(0,1,0,R.string.hd_force);
                        p.getMenu().add(0,2,0,R.string.hd_low);
                        p.setOnMenuItemClickListener(item->{
                            if(!ViewerActivity.command(90,"0+-".charAt(item.getItemId())+id))
                                Toast.makeText(c,R.string.act_blocked,Toast.LENGTH_SHORT).show();
                            rendered=null;tick();return true;
                        });p.show();
                    }));
                }
                line(actionButton(R.string.act_offer,30,id,true));
                line(actionButton(R.string.act_ask,31,id,true));
                if(directory==0)line(actionButton(R.string.act_add,32,id,true));
            }
        }
    }
    private void cell(LinearLayout r,View item){
        LayoutParams lp=new LayoutParams(0,-2,1);
        lp.setMargins(dp(3),0,dp(3),0);r.addView(item,lp);
    }
    private void pair(View a,View b){
        LinearLayout r=row();cell(r,a);cell(r,b);line(r);
    }
    private final java.util.HashMap<ImageView,String> thumbs=new java.util.HashMap<>();
    private void loadThumbs(){
        java.util.Iterator<java.util.Map.Entry<ImageView,String>> it=thumbs.entrySet().iterator();
        while(it.hasNext()){
            java.util.Map.Entry<ImageView,String> entry=it.next();
            Bitmap pic=host.dock.image("bag:"+entry.getValue());
            if(pic!=null){entry.getKey().setImageBitmap(pic);it.remove();}
        }
    }
    private void preview(LinearLayout parent,String id,int side){
        ImageView image=new ImageView(c);
        image.setBackground(box(0xff13192a));
        image.setScaleType(ImageView.ScaleType.CENTER_CROP);
        thumbs.put(image,id);
        parent.addView(image,new LayoutParams(dp(side),dp(side)));
    }
    private void prompt(int caption,int kind,String initial){
        EditText field=new EditText(c);
        field.setSingleLine(true);field.setText(initial);field.selectAll();field.setSaveEnabled(false);
        field.setFilters(new android.text.InputFilter[]{new android.text.InputFilter.LengthFilter(63)});
        field.setImportantForAutofill(IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);
        field.setHint(caption);field.setTextColor(INK);field.setHintTextColor(MUTED);
        field.setImeOptions(EditorInfo.IME_ACTION_DONE|EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        LinearLayout edit=row();edit.setBackground(box(TILE));
        edit.addView(field,new LayoutParams(0,-2,1));
        TextView ok=button(android.R.string.ok,v->{
            String s=field.getText().toString().trim();
            if(s.isEmpty())return;
            c.getSystemService(InputMethodManager.class).hideSoftInputFromWindow(field.getWindowToken(),0);
            submit(kind,s);
        });
        edit.addView(ok);
        edit.addView(button(android.R.string.cancel,v->{
            c.getSystemService(InputMethodManager.class).hideSoftInputFromWindow(field.getWindowToken(),0);
            content.removeView(edit);
        }));
        field.setOnEditorActionListener((v,a,event)->{if(a!=EditorInfo.IME_ACTION_DONE)return false;ok.performClick();return true;});
        content.addView(edit,0);scroll.scrollTo(0,0);field.requestFocus();
        field.post(()->c.getSystemService(InputMethodManager.class).showSoftInput(field,0));
    }
    private TextView choice(int title,int[] labels,int[] values,int current,int cmd,String prefix){
        TextView t=button(title,v->{
            PopupMenu pop=new PopupMenu(c,v);
            for(int i=0;i<labels.length;i++)pop.getMenu().add(0,i,0,labels[i]).setCheckable(true).setChecked(values[i]==current);
            pop.setOnMenuItemClickListener(item->{submit(cmd,prefix+values[item.getItemId()]);return true;});
            pop.show();
        });
        for(int i=0;i<labels.length;i++)if(values[i]==current)t.setText(str(labels[i])+" ▾");
        t.setTextSize(13);return t;
    }
    private void strip(LinearLayout r){
        HorizontalScrollView sc=new HorizontalScrollView(c);sc.setHorizontalScrollBarEnabled(false);
        sc.addView(r);line(sc);
    }
    private void inventorySearch(){
        footer=row();
        EditText box=new EditText(c);
        box.setHint(page==10?R.string.outfits:R.string.bag_hint);box.setTextSize(14);box.setSingleLine(true);
        box.setTextColor(INK);box.setHintTextColor(MUTED);box.setSaveEnabled(false);
        box.setImportantForAutofill(IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);
        box.setImeOptions(EditorInfo.IME_ACTION_SEARCH|EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        TextView search=button(R.string.bag_search,v->{
            c.getSystemService(InputMethodManager.class).hideSoftInputFromWindow(box.getWindowToken(),0);
            submit(54,box.getText().toString());box.clearFocus();
        });
        box.setOnEditorActionListener((v,a,e)->{if(a!=EditorInfo.IME_ACTION_SEARCH)return false;search.performClick();return true;});
        footer.addView(box,new LayoutParams(0,-2,1));footer.addView(search);addView(footer);
    }
    private int itemType(int n){
        switch(n){
            case 0:return R.string.bag_texture;
            case 1:return R.string.bag_sound;
            case 3:return R.string.bag_landmark;
            case 5:return R.string.bag_clothes;
            case 6:return R.string.bag_object;
            case 7:return R.string.bag_note;
            case 10:return R.string.bag_script;
            case 13:return R.string.bag_body;
            case 20:return R.string.bag_animation;
            case 21:return R.string.bag_gesture;
            case 24:case 25:return R.string.bag_link;
            default:return R.string.bag_item;
        }
    }
    private void inventory(String data){
        thumbs.clear();
        if(data.isEmpty()){notice(R.string.act_blocked);return;}
        String[] rows=data.split("\n"),h=rows[0].split("\t",-1);
        int status=Integer.parseInt(h[0]),start=Integer.parseInt(h[2]),total=Integer.parseInt(h[3]);
        int mode=Integer.parseInt(h[6]),filter=Integer.parseInt(h[8]),sort=Integer.parseInt(h[9]);
        String folder=h[7],path=h[1];
        boolean details=rows.length>1 && rows[1].startsWith("2\t"),gallery=mode==1;
        boolean outfits=h[14].equals("1");
        title.setText(outfits?R.string.outfits:R.string.bag_title);
        back.setText(details || !h[4].isEmpty() || h[5].equals("1")?"‹  "+str(outfits?R.string.outfits:R.string.bag_title):str(R.string.back_menu));
        if(!details){
            LinearLayout bar=row();
            bar.addView(button(R.string.bag_root,v->open(11)));
            bar.addView(button(R.string.bag_cof,v->submit(59,"cof")));
            bar.addView(button(R.string.outfits,v->open(10)));
            bar.getChildAt(mode==3?1:outfits?2:0).setBackground(box(0xff245057));
            bar.addView(button(R.string.refresh,v->submit(50,"")));
            strip(bar);
            LinearLayout tools=row();
            if(!gallery)tools.addView(choice(R.string.all_types,new int[]{R.string.all_types,R.string.bag_worn,R.string.favourites,
                R.string.bag_object,R.string.bag_clothes,R.string.bag_body,R.string.bag_link,R.string.bag_texture,
                R.string.bag_landmark,R.string.bag_note,R.string.bag_sound,R.string.bag_gesture,R.string.bag_animation,R.string.bag_script},
                new int[]{-1,-2,-3,6,5,13,24,0,3,7,1,21,20,10},filter,70,""));
            if(!gallery)tools.addView(choice(R.string.sort_name,new int[]{R.string.sort_name,R.string.newest,R.string.by_type,R.string.worn_first},
                new int[]{0,1,2,3},sort,71,""));
            if(gallery || mode==3)tools.addView(button(R.string.save_as,v->prompt(R.string.save_as,75,"")));
            if(mode==2)tools.addView(button(R.string.rename_outfit,v->prompt(R.string.rename_outfit,79,path.substring(path.lastIndexOf('›')+1).trim())));
            if(mode==0 && !outfits)tools.addView(button(R.string.new_folder,v->prompt(R.string.new_folder,84,"")));
            strip(tools);
        }
        if(status>0)notice(new int[]{0,R.string.bag_load,R.string.bag_error,R.string.bag_edit,R.string.bag_done,R.string.search_limit}[status]);
        if(!details){
            LinearLayout heading=row();
            if(h[10].equals("1"))preview(heading,folder,84);
            heading.addView(label((h[4].isEmpty()?path:"“"+h[4]+"”")+"   ·   "+total,14,ACCENT),new LayoutParams(0,-2,1));
            line(heading);
            if(!h[4].isEmpty() && !outfits){
                if(h[13].equals("0"))line(button(R.string.find_all,v->submit(82,"")));
                else if(!h[12].equals("0"))line(label(str(R.string.scanning)+" "+h[12],13,MUTED));
            }
            if(mode==2 && (status==0 || status==4) && h[4].isEmpty() && filter==-1){
                if(!h[11].isEmpty()){
                    line(label(h[11],15,INK));line(actionButton(R.string.add_here,78,folder,true));
                }
                pair(actionButton(R.string.wear_all,80,folder,true),actionButton(R.string.append_all,81,folder,true));
            }
            if(gallery && !h[11].isEmpty())line(label(str(R.string.choose_outfit)+" · "+h[11],14,INK));
            if(total==0 && status==0)notice(R.string.act_empty);
        }
        LinearLayout galleryRow=null;
        int across=Math.max(2,getWidth()/dp(185));
        for(int j=1;j<rows.length;j++){
            String[] f=rows[j].split("\t",-1);
            String id=f[1],name=f[4];
            int type=Integer.parseInt(f[2]),action=Integer.parseInt(f[3]);
            boolean pic=f[5].equals("1");
            if(f[0].equals("2")){
                LinearLayout head=row();
                if(pic)preview(head,id,84);
                head.addView(label(name+"\n"+str(itemType(type)),17,INK),new LayoutParams(0,-2,1));
                line(head);
                if(action!=0){
                    int verb=action==55?R.string.bag_add:action==56?(type==6?R.string.detach_item:R.string.bag_remove):
                        action==85?R.string.wear_part:R.string.teleport;
                    if(action==55 && type==6){
                        pair(actionButton(verb,action,id,true),choice(R.string.attach_to,
                            new int[]{R.string.chest,R.string.head,R.string.left_hand,R.string.right_hand,R.string.back_point,
                            R.string.pelvis,R.string.left_foot,R.string.right_foot,R.string.neck,R.string.left_shoulder,R.string.right_shoulder},
                            new int[]{1,2,5,6,9,10,7,8,39,3,4},-1,73,id+":"));
                    }else line(actionButton(verb,action,id,true));
                }
                if(f[11].equals("1")){
                    pair(button(R.string.locate,v->submit(72,id)),button(f[9].equals("1")?R.string.unstar:R.string.star,v->submit(74,id)));
                    if(type==5 || type==6 || type==13)line(button(R.string.choose_outfit,v->submit(77,id)));
                    if(f[10].equals("1"))line(actionButton(R.string.unlink_item,76,id,true));
                }
                if(!f[6].isEmpty())line(label(f[6],14,INK));
                line(label(f[7],13,MUTED));
                long seconds=Long.parseLong(f[8]);
                if(seconds>0)line(label(java.text.DateFormat.getDateTimeInstance().format(new java.util.Date(seconds*1000)),13,MUTED));
                TextView uuid=label(id,12,MUTED);uuid.setTextIsSelectable(true);line(uuid);
            }else if(gallery){
                if((j-1)%across==0){galleryRow=row();line(galleryRow);}
                LinearLayout card=new LinearLayout(c);card.setOrientation(VERTICAL);card.setGravity(Gravity.CENTER);
                card.setPadding(dp(4),dp(8),dp(4),dp(4));
                if(pic)preview(card,id,84);
                else card.addView(new Glyph(c,10),new LayoutParams(dp(64),dp(84)));
                TextView caption=label(name,14,INK);caption.setMaxLines(2);caption.setMinLines(2);
                caption.setGravity(Gravity.CENTER);card.addView(caption);
                interactive(card,v->submit(51,id));cell(galleryRow,card);
                if(j==rows.length-1)while(galleryRow.getChildCount()<across)cell(galleryRow,new Space(c));
            }else{
                boolean dir=f[0].equals("0");
                LinearLayout card=row();card.setMinimumHeight(dp(44));
                if(!outfits && h[4].isEmpty() && mode==0){
                    int depth=Integer.parseInt(f[7]);
                    card.setPadding(dp(Math.min(6,depth)*13),0,0,0);
                    if(dir){
                        TextView arrow=label(action==4?"▾":"▸",19,ACCENT);
                        arrow.setGravity(Gravity.CENTER);
                        arrow.setContentDescription((action==4?str(R.string.collapse):str(R.string.expand))+" "+name);
                        arrow.setOnClickListener(v->submit(86,id));
                        card.addView(arrow,new LayoutParams(dp(44),dp(44)));
                    }
                }
                if(pic)preview(card,id,40);
                else if(dir)card.addView(new Glyph(c,11),new LayoutParams(dp(25),dp(25)));
                String prefix=(action&2)!=0?"★  ":"";
                card.addView(label(prefix+name+(f[6].isEmpty()?"":"\n"+f[6]),15,dir?0xffffd176:INK),new LayoutParams(0,-2,1));
                card.addView(label(dir?"›":(action&1)!=0?str(R.string.bag_worn):str(itemType(type)),12,ACCENT));
                interactive(card,v->submit(dir?51:53,id));line(card);
            }
        }
        loadThumbs();
        if(!details && total>40){
            LinearLayout pager=row();
            if(start>0)pager.addView(button(R.string.bag_prev,v->submit(58,"-")));
            pager.addView(label((start+1)+"–"+(start+rows.length-1)+" / "+total,14,MUTED),new LayoutParams(0,-2,1));
            if(start+rows.length-1<total)pager.addView(button(R.string.bag_next,v->submit(58,"+")));
            line(pager);
        }
    }
    private void requests(String data){
        int[] titles={R.string.act_balance,R.string.act_lure,R.string.act_request,R.string.act_friend,
            R.string.act_script,R.string.act_paid,R.string.act_failed,R.string.act_alert,R.string.act_tpfailed,
            R.string.act_added,R.string.act_refused,R.string.act_declined,R.string.bag_offer};
        boolean history=false,any=false;
        for(String entry:data.split("\n")){
            String[] f=entry.split("\t",-1);if(f.length<2)continue;
            int code=Integer.parseInt(f[0]);
            if(code!=0)any=true;
            if(f.length==2){
                if(code>0)history=true;
                line(label(str(titles[code])+"  "+f[1],15,code==0?ACCENT:MUTED));
                continue;
            }
            line(label(str(titles[code])+"  ·  "+f[4],17,INK));
            if(!f[5].isEmpty())line(label((code==4?str(R.string.act_owner)+"  ":"")+f[5],15,MUTED));
            if(code==4){
                int bits=Integer.parseInt(f[3]);
                int[] masks={2,4,16,32,1024,2048,4096,16384};
                int[] names={R.string.act_debit,R.string.act_controls,R.string.act_anim,R.string.act_attach,
                    R.string.act_track,R.string.act_camera,R.string.act_tp,R.string.act_ao};
                for(int i=0;i<masks.length;i++)if((bits&masks[i])!=0)line(label("• "+str(names[i]),16,ACCENT));
            }
            LinearLayout r=row();
            if("1".equals(f[2]))r.addView(actionButton(R.string.act_accept,33,f[1],true),new LayoutParams(0,-2,1));
            else notice((code==1 || code==2) && "2".equals(f[2])?R.string.rlv_tp_block:R.string.act_blocked);
            r.addView(actionButton(R.string.act_decline,34,f[1],false),new LayoutParams(0,-2,1));
            line(r);
        }
        if(!any)notice(R.string.act_empty);
        if(history)line(actionButton(R.string.act_clear,43,"",false));
    }
    private void inbox(){
        line(button(R.string.new_im,v->open(1)));
        for(ChatDock.Tab t:host.dock.tabs.values()){
            if(ChatDock.LOCAL.equals(t.key))continue;
            LinearLayout r=row();r.setMinimumHeight(dp(54));
            Bitmap image=host.dock.image(t.image);
            if(image!=null){
                ImageView icon=new ImageView(c);icon.setImageBitmap(image);
                r.addView(icon,new LayoutParams(dp(40),dp(40)));
            }
            r.addView(label(t.name,16,INK),new LayoutParams(0,-2,1));
            r.addView(label(str(t.group()?R.string.group_chat:R.string.im_action),13,ACCENT));
            interactive(r,v->thread(t.key));line(r);
        }
        String groups=ViewerActivity.panel(9);
        if(groups!=null && !groups.isEmpty()){
            notice(R.string.im_groups);
            for(String entry:groups.split("\n")){
                String[] pair=entry.split("\t",2);if(pair.length!=2)continue;
                TextView item=label(pair[1],16,INK);item.setMinHeight(dp(48));
                interactive(item,v->thread(pair[0]));line(item);
            }
        }
    }

    private void landmarks(String data) {
        String[] rows=data.split("\n");
        if(rows.length==0)return;
        String[] state=rows[0].split("\t");
        if(state.length!=2)return;
        if(state[1].equals("1")){notice(R.string.travelling);return;}
        if(state[1].equals("2"))notice(R.string.tp_failed);
        if(selected!=null) {
            line(label(c.getString(R.string.go_to,selectedName),18,INK));
            line(button(R.string.teleport,v->{
                boolean ok=ViewerActivity.command(4,selected);
                selected=null;rendered=null;tick();
                if(!ok)Toast.makeText(c,rejection(R.string.rejected),Toast.LENGTH_SHORT).show();
            }));
            line(button(android.R.string.cancel,v->back()));return;
        }
        if(state[0].equals("1"))notice(R.string.loading);
        else {
            if(state[0].equals("2"))notice(R.string.partial);
            else if(rows.length==1)notice(R.string.no_places);
            line(button(R.string.refresh,v->{ViewerActivity.command(3,"");rendered=null;tick();}));
        }
        for(int i=1;i<rows.length;i++) {
            String[] pair=rows[i].split("\t",2);if(pair.length!=2)continue;
            TextView t=label(pair[0],16,INK);t.setMinHeight(dp(48));
            interactive(t,v->{selected=pair[1];selectedName=pair[0];rendered=null;tick();scroll.scrollTo(0,0);});line(t);
        }
    }

    private static final class Glyph extends View {
        private final int kind;
        private final Paint pen=new Paint(Paint.ANTI_ALIAS_FLAG);
        Glyph(Context c,int n) {
            super(c);kind=n;pen.setStyle(Paint.Style.STROKE);pen.setStrokeWidth(2);
            pen.setStrokeCap(Paint.Cap.ROUND);pen.setStrokeJoin(Paint.Join.ROUND);pen.setColor(TINT[n]);
        }
        @Override protected void onDraw(Canvas c) {
            c.scale(getWidth()/36f,getHeight()/36f);
            Path p=new Path();
            switch(kind){
                case 13:
                    c.drawCircle(18,18,14,pen);c.drawLine(18,9,18,20,pen);c.drawCircle(18,26,1,pen);break;
                case 12:
                    c.drawRoundRect(6,15,30,32,4,4,pen);c.drawArc(11,4,25,26,180,180,false,pen);
                    c.drawLine(18,21,18,26,pen);break;
                case 11:
                    p.moveTo(3,9);p.lineTo(14,9);p.lineTo(17,13);p.lineTo(33,13);
                    p.lineTo(33,29);p.lineTo(3,29);p.close();c.drawPath(p,pen);break;
                case 9:
                    c.drawRoundRect(5,4,31,32,5,5,pen);c.drawLine(11,18,16,23,pen);c.drawLine(16,23,25,12,pen);break;
                case 10:
                    c.drawArc(14,4,22,12,180,265,false,pen);p.moveTo(18,12);p.lineTo(18,16);
                    p.lineTo(3,26);p.lineTo(33,26);p.lineTo(18,16);c.drawPath(p,pen);break;
                case 1:
                    c.drawCircle(13,11,6,pen);c.drawArc(3,21,23,38,180,180,false,pen);
                    c.drawArc(18,6,29,17,-80,165,false,pen);c.drawArc(15,21,33,37,-80,80,false,pen);break;
                case 2:
                    p.moveTo(10,26);p.lineTo(5,32);p.lineTo(5,12);p.quadTo(5,5,12,5);
                    p.lineTo(25,5);p.quadTo(32,5,32,12);p.lineTo(32,19);p.quadTo(32,26,25,26);p.close();
                    c.drawPath(p,pen);c.drawLine(12,13,25,13,pen);c.drawLine(12,19,20,19,pen);break;
                case 3:
                    p.moveTo(18,33);p.cubicTo(-20,-6,56,-6,18,33);c.drawPath(p,pen);c.drawCircle(18,14,4,pen);break;
                case 4:
                    c.drawRoundRect(3,9,33,30,5,5,pen);c.drawCircle(18,19,6,pen);c.drawLine(13,5,23,5,pen);break;
                case 5:
                    c.drawCircle(18,18,14,pen);c.drawOval(11,4,25,32,pen);c.drawLine(4,18,32,18,pen);break;
                case 7:
                    c.drawRoundRect(3,6,33,30,5,5,pen);
                    c.drawLine(4,9,18,20,pen);c.drawLine(18,20,32,9,pen);break;
                case 6:
                    for(int y=8;y<=28;y+=10){int x=y==18?23:12;
                        c.drawLine(4,y,x-3,y,pen);c.drawCircle(x,y,3,pen);c.drawLine(x+3,y,32,y,pen);}
            }
        }
    }
}
