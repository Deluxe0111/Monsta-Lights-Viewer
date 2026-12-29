package org.monstalights.preview;

import android.app.*;
import android.content.*;
import android.graphics.*;
import android.graphics.drawable.ColorDrawable;
import android.hardware.input.InputManager;
import android.hardware.display.DisplayManager;
import android.os.*;
import android.text.*;
import android.view.*;
import android.widget.*;
import java.util.Arrays;
import java.util.UUID;

public final class ViewerActivity extends NativeActivity implements InputManager.InputDeviceListener, DisplayManager.DisplayListener {
    static { System.loadLibrary("monsta"); }
    private static native void input(int kind, int id, float x, float y, float z, float w);
    private static native void connect(String user, char[] secret, String code, String install, String version, boolean restore);
    private static native String status();
    static native void logout();

    private final Handler main = new Handler(Looper.getMainLooper());
    private Dialog overlay;
    private AlertDialog form;
    private Accounts accounts;
    private Button action, view;
    boolean first,stats=true;
    Options options;
    void applyOptions(){
        last="";
        stats=options.on(Options.Key.STATS);
        updateLabel();
        root.setKeepScreenOn(options.on(Options.Key.AWAKE));
        syncSession();
    }
    static native String panel(int page);
    static native boolean command(int kind,String value);
    static native byte[] portrait(String id);
    WorldOverlay hud;
    View world;
    ChatDock dock;
    boolean hasLower(){return lower!=null && lower.isShowing();}
    void openChat(String key){
        if(!online())return;
        if(menu==null){hidden=false;attachScreen(true);}
        if(menu!=null)menu.thread(key);
    }
    private FrameLayout root;
    private LinearLayout bar;
    private MenuPanel menu;
    private Presentation lower;
    private DisplayManager displays;
    private Button menuButton;
    private int preference=-2;
    private boolean active;
    private String statusLabel="";
    private boolean isThor(){
        String id=(Build.MODEL+" "+Build.PRODUCT+" "+Build.DEVICE).toLowerCase(java.util.Locale.ROOT);
        return id.contains("thor");
    }
    private boolean hidden;
    private boolean bottomCandidate(Display d){
        Display.Mode mode=d.getMode();
        int w=mode.getPhysicalWidth(),h=mode.getPhysicalHeight();
        // Avoid routing chat to widescreen monitors attached to the handheld.
        boolean compact=Math.max(w,h)*4<=Math.min(w,h)*5;
        return d.getDisplayId()!=Display.DEFAULT_DISPLAY && compact &&
            (isThor() || Build.MANUFACTURER.equalsIgnoreCase("ayn") || Build.BRAND.equalsIgnoreCase("ayn"));
    }
    boolean online(){return phase==3;}
    String statusText(){return statusLabel;}
    String summary(){return stats?statusLabel:statusLabel.split("\\n",2)[0];}
    void leave(){Report.event(this,"logout button");reset();logout();}
    private void chrome(){
        boolean split=lower!=null && online();
        label.setVisibility(split?View.GONE:View.VISIBLE);
        view.setVisibility(!split && online()?View.VISIBLE:View.GONE);
        action.setVisibility(split?View.GONE:View.VISIBLE);
        bar.setBackgroundColor(split?Color.TRANSPARENT:0x7510162A);
        bar.setGravity(Gravity.END|Gravity.CENTER_VERTICAL);
    }
    private void updateLabel(){
        String next=summary();
        if(!next.contentEquals(label.getText()))label.setText(next);
    }
    void setCamera(boolean target){
        if(!online())return;
        first=target;
        input(5,first?1:0,0,0,0,0);
        view.setText(first?R.string.third:R.string.first);
    }

    java.util.List<Display> screens(){
        int primary=getWindowManager().getDefaultDisplay().getDisplayId();
        java.util.List<Display> result=new java.util.ArrayList<>();
        for(Display d:displays.getDisplays()){
            if(d.getDisplayId()==primary || !d.isValid() || d.getState()==Display.STATE_OFF)continue;
            result.add(d);
        }
        return result;
    }
    void hideMenu(){
        hidden=true;
        detach();
    }
    void lowerMenu(){
        java.util.List<Display> available=screens();
        if(available.isEmpty()){
            Toast.makeText(this,R.string.no_display,Toast.LENGTH_SHORT).show();
            return;
        }
        for(Display d:available)if(bottomCandidate(d)){route(d.getDisplayId());return;}
        if(available.size()==1){route(available.get(0).getDisplayId());return;}
        menu.open(6);
    }
    private void showMenu(){
        reset();
        if(menu!=null){menu.open(0);return;}
        menu=new MenuPanel(this,this,false);
        root.addView(menu,new FrameLayout.LayoutParams(-1,-1));
        command(61,"1");
    }
    private void toggleMenu(){
        if(lower!=null && lower.isShowing()){menu.open(0);return;}
        if(menu!=null){hideMenu();return;}
        hidden=false;
        attachScreen(true);
    }
    int routeChoice(){return preference;}
    void route(int target){
        hidden=false;
        preference=target;
        // Display IDs are temporary. Only remember main-screen or automatic routing.
        getPreferences(MODE_PRIVATE).edit().putInt("screen",target<0?target:-2).apply();
        attachScreen(true);
    }
    private void detach(){
        if(menu!=null){menu.saveDraft();command(83,"");}
        reset();
        if(lower!=null){
            Presentation old=lower;
            lower=null;menu=null;
            old.dismiss();
        }else if(menu!=null){
            menu.open(0);root.removeView(menu);menu=null;command(61,"0");
        }
        chrome();
    }
    private void attachScreen(boolean explicit){
        if(!active || hidden)return;
        Display chosen=null;
        for(Display d:screens()){
            if(preference==d.getDisplayId()){chosen=d;break;}
            if(preference==-2 && bottomCandidate(d)
                && (chosen==null || d.getDisplayId()<chosen.getDisplayId()))chosen=d;
        }
        if(menu!=null && !explicit)menu.displaysChanged();
        if(chosen==null){
            if(lower!=null || explicit){detach();showMenu();}
            return;
        }
        if(lower!=null && lower.getDisplay().getDisplayId()==chosen.getDisplayId() && lower.isShowing()){
            if(explicit)menu.open(0);
            return;
        }
        detach();
        try{
            Presentation p=new Presentation(this,chosen,android.R.style.Theme_Material_NoActionBar_Fullscreen){
                @Override public void onBackPressed(){if(menu!=null)menu.back();}
                @Override public boolean dispatchGenericMotionEvent(MotionEvent e){
                    if(e.isFromSource(InputDevice.SOURCE_JOYSTICK))return overlay.dispatchGenericMotionEvent(e);
                    return super.dispatchGenericMotionEvent(e);
                }
                @Override public boolean dispatchKeyEvent(KeyEvent e){
                    if(menuKey(e))return true;
                    return super.dispatchKeyEvent(e);
                }
            };
            if((chosen.getFlags()&Display.FLAG_SECURE)!=0)p.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
            p.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
            MenuPanel panel=new MenuPanel(p.getContext(),this,true);
            p.setContentView(panel);
            p.setOnDismissListener(d->{
                if(lower==p){lower=null;menu=null;chrome();if(active)showMenu();}
            });
            p.show();
            lower=p;menu=panel;
            chrome();
        }catch(WindowManager.InvalidDisplayException | WindowManager.BadTokenException | SecurityException ex){
            Toast.makeText(this,R.string.screen_error,Toast.LENGTH_SHORT).show();
            showMenu();
        }
    }
    private LinearLayout quick;
    private TextView stand,travelCancel;
    private final TextView[] keys=new TextView[3];
    private void motion(int cmd){
        if(!command(cmd,""))Toast.makeText(this,R.string.act_blocked,Toast.LENGTH_SHORT).show();
    }
    private TextView chip(int title){
        TextView t=new TextView(this);
        t.setGravity(Gravity.CENTER);t.setTextColor(0xff9df8de);t.setTextSize(13);
        t.setText(title);t.setContentDescription(getString(title));
        android.graphics.drawable.GradientDrawable bg=new android.graphics.drawable.GradientDrawable();
        bg.setCornerRadius(50*getResources().getDisplayMetrics().density);
        bg.setColor(0xc9141c30);bg.setStroke(1,0x5581e4ce);
        t.setBackground(new android.graphics.drawable.RippleDrawable(
            android.content.res.ColorStateList.valueOf(0x6697eed9),bg,null));
        return t;
    }
    private void setupQuick(FrameLayout layout,int pad){
        quick=new LinearLayout(this);
        for(int i=0;i<3;i++){
            TextView t=keys[i]=chip(R.string.act_jump);
            LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(5*pad,4*pad);
            lp.leftMargin=pad/3;quick.addView(t,lp);
            t.setOnClickListener(v->motion((int)v.getTag()));
        }
        FrameLayout.LayoutParams lp=new FrameLayout.LayoutParams(-2,-2,Gravity.BOTTOM|Gravity.END);
        lp.setMargins(0,0,pad,pad/2);
        layout.addView(quick,lp);
        stand=chip(R.string.act_stand);
        stand.setOnClickListener(v->motion(35));
        travelCancel=chip(android.R.string.cancel);
        travelCancel.setOnClickListener(v->motion(45));
        LinearLayout top=new LinearLayout(this);
        for(TextView t:new TextView[]{stand,travelCancel}){
            top.addView(t,new LinearLayout.LayoutParams(8*pad,4*pad));
            t.setVisibility(View.GONE);
        }
        FrameLayout.LayoutParams floating=new FrameLayout.LayoutParams(-2,-2,Gravity.TOP|Gravity.CENTER_HORIZONTAL);
        floating.topMargin=5*pad;layout.addView(top,floating);
        quick.setVisibility(View.GONE);
    }
    private void quickTick(){
        boolean seated=online() && "1".equals(panel(24));
        String flags=online()?panel(19):"";
        stand.setVisibility(seated?View.VISIBLE:View.GONE);
        travelCancel.setVisibility(flags.endsWith("+")?View.VISIBLE:View.GONE);
        boolean show=online() && !seated && options.on(Options.Key.QUICK);
        quick.setVisibility(show?View.VISIBLE:View.GONE);
        if(dock.reserve!=show){dock.reserve=show;dock.requestLayout();}
        boolean fly=flags.startsWith("1");
        if(!show || Boolean.valueOf(fly).equals(quick.getTag()))return;
        quick.setTag(fly);
        int[] ids=fly?new int[]{R.string.act_down,R.string.act_land,R.string.act_up}:
            new int[]{R.string.ground_short,R.string.act_fly,R.string.act_jump};
        int[] cmd=fly?new int[]{40,38,39}:new int[]{36,38,37};
        for(int i=0;i<3;i++){
            keys[i].setText(ids[i]);keys[i].setTag(cmd[i]);
            keys[i].setContentDescription(getString(cmd[i]==36?R.string.act_sit:ids[i]));
        }
    }
    private boolean menuKey(KeyEvent e){
        if(e.getKeyCode()==KeyEvent.KEYCODE_BUTTON_START){
            if(e.getAction()==KeyEvent.ACTION_UP){
                if(lower!=null)menu.open(0);else toggleMenu();
            }
            return true;
        }
        if(e.getKeyCode()==KeyEvent.KEYCODE_BUTTON_B && menu!=null){
            if(e.getAction()==KeyEvent.ACTION_UP)menu.back();
            return true;
        }
        if(!online() || (menu!=null && (lower==null || menu.editing())))return false;
        Options.Key binding;
        switch(e.getKeyCode()){
            case KeyEvent.KEYCODE_BUTTON_X:binding=Options.Key.BIND_X;break;
            case KeyEvent.KEYCODE_BUTTON_Y:binding=Options.Key.BIND_Y;break;
            case KeyEvent.KEYCODE_BUTTON_L1:binding=Options.Key.BIND_L1;break;
            case KeyEvent.KEYCODE_BUTTON_R1:binding=Options.Key.BIND_R1;break;
            default:return false;
        }
        int shortcut=options.get(binding);
        if(shortcut==0)return false;
        if(e.getAction()==KeyEvent.ACTION_UP && !e.isCanceled()){
            if(shortcut==1)setCamera(!first);
            else if(shortcut==4)input(6,0,0,0,0,0);
            else if(shortcut==16){
                new AlertDialog.Builder(this).setMessage(R.string.act_home)
                    .setNegativeButton(android.R.string.cancel,null)
                    .setPositiveButton(R.string.act_confirm,(d,w)->motion(41)).show();
            }else if(shortcut==17 || shortcut==18){
                if(menu==null)toggleMenu();
                if(menu!=null)menu.open(shortcut==17?11:10);
            }else if(shortcut>=10){
                if(!command(new int[]{37,35,38,39,40,36}[shortcut-10],""))
                    android.widget.Toast.makeText(this,R.string.act_blocked,android.widget.Toast.LENGTH_SHORT).show();
            }
            else{
                if(menu==null)toggleMenu();
                if(menu!=null)menu.open(new int[]{0,0,2,1,0,3,6,5,9,10}[shortcut]);
            }
        }
        return true;
    }
    public void onDisplayAdded(int id){attachScreen(false);}
    public void onDisplayChanged(int id){attachScreen(false);}
    public void onDisplayRemoved(int id){
        if(preference==id)preference=-2;
        attachScreen(false);
    }
    private TextView label;
    private int phase;
    private int controller = -1;
    private String last = "";
    private final Runnable refresh = new Runnable() {
        public void run() {
            String current = status();
            if (current != null && !current.equals(last)) {
                last = current;
                int sep = current.indexOf(':');
                int previousPhase=phase;
                phase = Integer.parseInt(current.substring(0,sep));
                if(previousPhase!=phase)Report.event(ViewerActivity.this,"state change");
                syncSession();
                if(!accounts.finish(phase))Toast.makeText(ViewerActivity.this,R.string.save_failed,Toast.LENGTH_LONG).show();
                String[] states = getResources().getStringArray(R.array.states);
                String detail = "";
                if (phase == 3) {
                    String live = current.substring(sep+1);
                    int end = live.lastIndexOf('\n');
                    if (end >= 0) {
                        String[] counts = live.substring(end+1).split("  ·  ");
                        detail = options.on(Options.Key.PRIVATE_BAR)?"":"  " + live.substring(0,end);
                        if (counts.length >= 4) detail += "\n" + getString(R.string.stats,counts[0],counts[1],counts[2],counts[3]);
                        if (counts.length == 5) detail += " · " + getString(R.string.seat_stats,counts[4]);
                    }
                }
                statusLabel=states[phase]+detail;
                updateLabel();
                action.setText(phase == 3 ? R.string.logout : busy() ? android.R.string.cancel : R.string.login);
                action.setEnabled(phase != 4);
                chrome();
                if (phase != 3) { first = false; view.setText(R.string.first); }
            }
            String pending=online()?panel(18):"0";
            String title=getString(R.string.menu)+(pending.equals("0")?"":" · "+pending);
            if(!title.contentEquals(menuButton.getText()))menuButton.setText(title);
            quickTick();dock.tick();
            if(menu!=null)menu.tick();
            main.postDelayed(this, 350);
        }
    };

    private boolean busy() { return phase >= 1 && phase <= 4; }
    static void reset() { input(4,0,0,0,0,0); }

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        Report.event(this,"activity created");
        displays=getSystemService(DisplayManager.class);
        accounts=new Accounts(this);
        preference=getPreferences(MODE_PRIVATE).getInt("screen",-2);
        options=new Options(this,getSharedPreferences("viewer_settings",MODE_PRIVATE),getPreferences(MODE_PRIVATE));
        // A separate window keeps Android controls above NativeActivity's Vulkan surface.
        overlay = new Dialog(this, android.R.style.Theme_Material_NoActionBar_Fullscreen) {
            @Override public void onBackPressed(){
                if(hud!=null && hud.closeWheel())return;
                if(menu!=null && lower==null){menu.back();return;}
                if(lower!=null && menu.back())return;
                super.onBackPressed();
            }
            @Override public boolean dispatchKeyEvent(KeyEvent e){
                if(menuKey(e))return true;
                return super.dispatchKeyEvent(e);
            }
            @Override public boolean dispatchGenericMotionEvent(MotionEvent e) {
                if (e.isFromSource(InputDevice.SOURCE_JOYSTICK) && e.getActionMasked() == MotionEvent.ACTION_MOVE) {
                    if(menu!=null && lower==null)return true;
                    controller = e.getDeviceId();
                    float rx = e.getAxisValue(MotionEvent.AXIS_Z);
                    float ry = e.getAxisValue(MotionEvent.AXIS_RZ);
                    float altX = e.getAxisValue(MotionEvent.AXIS_RX);
                    float altY = e.getAxisValue(MotionEvent.AXIS_RY);
                    if (altX*altX + altY*altY > rx*rx + ry*ry) { rx = altX; ry = altY; }
                    input(3,controller,e.getAxisValue(MotionEvent.AXIS_X),
                        e.getAxisValue(MotionEvent.AXIS_Y),rx,ry);
                    return true;
                }
                return super.dispatchGenericMotionEvent(e);
            }
            @Override public void onWindowFocusChanged(boolean focus) {
                super.onWindowFocusChanged(focus);
                if (!focus) {reset();if(hud!=null)hud.cancelHold();}
            }
        };
        overlay.setOnCancelListener(d -> { logout(); finish(); });
        Window w = overlay.getWindow();
        w.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        w.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
        w.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
        FrameLayout layout = new FrameLayout(this);
        root=layout;
        hud=new WorldOverlay(this);
        world = new View(this);
        world.setOnTouchListener((v,e) -> {
            int a = e.getActionMasked();
            if(hud.gesture(e))return true;
            if (a == MotionEvent.ACTION_CANCEL) { reset(); return true; }
            int kind = a == MotionEvent.ACTION_MOVE ? 1 :
                (a == MotionEvent.ACTION_DOWN || a == MotionEvent.ACTION_POINTER_DOWN ? 0 : 2);
            float unit = Math.max(1,Math.min(v.getWidth(),v.getHeight()));
            for (int i=0;i<e.getPointerCount();i++) {
                if (kind != 1 && i != e.getActionIndex()) continue;
                input(kind,e.getPointerId(i),e.getX(i)/unit,e.getY(i)/unit,
                    e.getX(i)<v.getWidth()*0.5f ? 1 : 0,0);
            }
            return true;
        });
        layout.addView(world);
        layout.addView(hud,new FrameLayout.LayoutParams(-1,-1));
        dock=new ChatDock(this);
        layout.addView(dock,new FrameLayout.LayoutParams(-2,-2,Gravity.BOTTOM|Gravity.START));
        bar = new LinearLayout(this);
        bar.setGravity(Gravity.CENTER_VERTICAL);
        bar.setBackgroundColor(0xCE10162A);
        int pad = (int)(getResources().getDisplayMetrics().density*12);
        bar.setPadding(pad,0,pad,0);
        label = new TextView(this);
        label.setTextColor(Color.WHITE);
        label.setMaxLines(3);
        action = new Button(this);
        action.setOnClickListener(v -> { reset(); if (busy()) leave(); else showForm(); });
        bar.addView(label,new LinearLayout.LayoutParams(0,-2,1));
        view = new Button(this);
        view.setText(R.string.first);
        view.setOnClickListener(v->setCamera(!first));
        menuButton=new Button(this);
        menuButton.setText(R.string.menu);
        menuButton.setOnClickListener(v->toggleMenu());
        menuButton.setOnLongClickListener(v->{route(-1);return true;});
        for(Button b:new Button[]{view,menuButton,action}){
            android.graphics.drawable.GradientDrawable chip=new android.graphics.drawable.GradientDrawable();
            chip.setColor(0xda172237);chip.setCornerRadius(pad);
            b.setBackground(new android.graphics.drawable.RippleDrawable(
                android.content.res.ColorStateList.valueOf(0x5597eed9),chip,null));
            b.setTextColor(Color.WHITE);b.setAllCaps(false);b.setMinHeight(4*pad);
            b.setMinWidth(0);b.setMinimumWidth(0);b.setPadding(pad,0,pad,0);b.setTextSize(12);
        }
        label.setTextSize(12);
        label.setShadowLayer(3,0,1,Color.BLACK);
        label.setOnClickListener(v->options.set(Options.Key.STATS,stats?0:1));
        for(Button b:new Button[]{menuButton,view,action}){
            LinearLayout.LayoutParams lp=new LinearLayout.LayoutParams(-2,-2);
            lp.setMargins(pad/3,pad/4,0,pad/4);bar.addView(b,lp);
        }
        layout.addView(bar,new FrameLayout.LayoutParams(-1,-2,Gravity.TOP));
        setupQuick(layout,pad);
        layout.setOnApplyWindowInsetsListener((v,in) -> {
            int bottom=in.getSystemWindowInsetBottom();
            if(Build.VERSION.SDK_INT>=30)bottom=Math.max(bottom,in.getInsets(WindowInsets.Type.ime()).bottom);
            v.setPadding(in.getSystemWindowInsetLeft(),in.getSystemWindowInsetTop(),
                in.getSystemWindowInsetRight(),bottom);
            return in;
        });
        recover=new Button(this);
        recover.setVisibility(View.GONE);
        recover.setText(R.string.restore_view);
        recover.setOnClickListener(v->retryView());
        layout.addView(recover,new FrameLayout.LayoutParams(-2,-2,Gravity.CENTER));
        overlay.setContentView(layout);
        overlay.show();
        w.setLayout(-1,-1);
    }

    private EditText field(int hint, int type, LinearLayout layout) {
        EditText f = new EditText(this);
        f.setSingleLine(true);
        f.setInputType(type);
        f.setHint(hint);
        f.setSaveEnabled(false);
        f.setImportantForAutofill(View.IMPORTANT_FOR_AUTOFILL_NO_EXCLUDE_DESCENDANTS);
        f.setImeOptions(android.view.inputmethod.EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING);
        layout.addView(f);
        return f;
    }

    private void confirmForget(Accounts.Row row,Button chooser,EditText name){
        new AlertDialog.Builder(this).setMessage(R.string.confirm_forget)
            .setNegativeButton(android.R.string.cancel,null)
            .setPositiveButton(R.string.forget_avatar,(d,i)->{
                accounts.forget(row);
                name.setText("");
                if(accounts.list().isEmpty())chooser.setVisibility(View.GONE);
            }).show();
    }

    private void showForm() {
        if (form != null && form.isShowing()) return;
        LinearLayout body = new LinearLayout(this);
        body.setOrientation(LinearLayout.VERTICAL);
        int p = (int)(20*getResources().getDisplayMetrics().density);
        body.setPadding(p,0,p,0);
        TextView warning = new TextView(this);
        warning.setText(R.string.warning);
        body.addView(warning);
        android.widget.CheckBox restore = new android.widget.CheckBox(this);
        restore.setText(R.string.restore);
        restore.setSaveEnabled(false);
        body.addView(restore);
        Button chooser=new Button(this);
        chooser.setText(R.string.saved_avatars);
        chooser.setVisibility(accounts.list().isEmpty()?View.GONE:View.VISIBLE);
        body.addView(chooser);
        EditText name = field(R.string.username,InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS,body);
        EditText pass = field(R.string.password,InputType.TYPE_CLASS_TEXT|InputType.TYPE_TEXT_VARIATION_PASSWORD,body);
        EditText code = field(R.string.mfa,InputType.TYPE_CLASS_NUMBER|InputType.TYPE_NUMBER_VARIATION_PASSWORD,body);
        CheckBox remember=new CheckBox(this);
        remember.setText(R.string.save_login);
        remember.setSaveEnabled(false);
        body.addView(remember);
        Button forget=new Button(this);
        forget.setText(R.string.forget_avatar);
        forget.setVisibility(View.GONE);
        body.addView(forget);
        Accounts.Row[] selected={null};
        name.addTextChangedListener(new TextWatcher(){
            public void beforeTextChanged(CharSequence s,int start,int count,int after){}
            public void onTextChanged(CharSequence s,int start,int before,int count){}
            public void afterTextChanged(Editable s){
                selected[0]=null;
                forget.setVisibility(View.GONE);
                pass.setHint(R.string.password);
                pass.setError(null);
                pass.getText().clear();
                code.getText().clear();
                remember.setChecked(false);
            }
        });
        chooser.setOnClickListener(v->{
            java.util.ArrayList<Accounts.Row> rows=accounts.list();
            String[] labels=new String[rows.size()];
            for(int i=0;i<rows.size();i++)labels[i]=rows.get(i).name==null?
                getString(R.string.unavailable_login):rows.get(i).name;
            AlertDialog picker=new AlertDialog.Builder(this).setTitle(R.string.saved_avatars)
                .setItems(labels,(dialog,index)->{
                    Accounts.Row row=rows.get(index);
                    if(row.name==null){confirmForget(row,chooser,name);return;}
                    name.setText(row.name);
                    selected[0]=row;
                    pass.setHint(R.string.saved_password);
                    forget.setVisibility(View.VISIBLE);
                    code.requestFocus();
                }).setNegativeButton(android.R.string.cancel,null).create();
            picker.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
            picker.show();
        });
        forget.setOnClickListener(v->{if(selected[0]!=null)confirmForget(selected[0],chooser,name);});
        ScrollView scroll = new ScrollView(this);
        scroll.addView(body);
        form = new AlertDialog.Builder(this).setTitle(R.string.title).setView(scroll)
            .setNegativeButton(android.R.string.cancel,null).setPositiveButton(R.string.login,null).create();
        form.getWindow().addFlags(WindowManager.LayoutParams.FLAG_SECURE);
        form.getWindow().setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        form.setOnDismissListener(d -> { name.getText().clear(); pass.getText().clear(); code.getText().clear(); });
        form.show();
        form.getButton(DialogInterface.BUTTON_POSITIVE).setOnClickListener(v -> {
            String user = name.getText().toString().trim();
            if (user.isEmpty() || (pass.length()==0 && selected[0]==null)) { (user.isEmpty()?name:pass).requestFocus(); return; }
            SharedPreferences prefs = getPreferences(MODE_PRIVATE);
            String install = prefs.getString("installation",null);
            if (install == null) {
                install = UUID.randomUUID().toString();
                prefs.edit().putString("installation",install).apply();
            }
            accounts.discard();
            char[] secret;
            if(pass.length()==0){
                try {secret=accounts.password(selected[0]);}
                catch(Exception unavailable){pass.setError(getString(R.string.load_failed));pass.requestFocus();return;}
            }else{
                secret=new char[pass.length()];
                pass.getText().getChars(0,secret.length,secret,0);
                if(remember.isChecked() && !accounts.stage(user,secret)){
                    Arrays.fill(secret,'\0');
                    pass.setError(getString(R.string.save_failed));
                    return;
                }
            }
            try { connect(user,secret,code.getText().toString(),install,Build.VERSION.RELEASE,restore.isChecked()); }
            finally { Arrays.fill(secret,'\0'); form.dismiss(); }
            last = "";
            main.removeCallbacks(refresh);
            refresh.run();
        });
    }

    String exportLog;
    @Override protected void onActivityResult(int request,int result,Intent data){
        super.onActivityResult(request,result,data);
        if(request==Report.SAVE){
            if(result==RESULT_OK && data!=null)Report.save(this,data.getData(),exportLog);
            exportLog=null;
        }
    }
    private boolean requested;
    boolean allowSessionNotification(){
        if(Build.VERSION.SDK_INT>=33 && checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS)!=android.content.pm.PackageManager.PERMISSION_GRANTED){
            requestPermissions(new String[]{android.Manifest.permission.POST_NOTIFICATIONS},620);
            return false;
        }
        return true;
    }
    @Override public void onRequestPermissionsResult(int code,String[] permissions,int[] results){
        super.onRequestPermissionsResult(code,permissions,results);
        if(code==620){
            boolean granted=results.length>0 && results[0]==android.content.pm.PackageManager.PERMISSION_GRANTED;
            options.set(Options.Key.BACKGROUND,granted?1:0);
            if(!granted)Toast.makeText(this,R.string.session_failed,Toast.LENGTH_LONG).show();
            if(menu!=null)menu.backgroundChanged();
        }
    }
    private void syncSession(){
        if(!active)return;
        boolean want=options.on(Options.Key.BACKGROUND) && (online() || (requested && command(62,"")));
        if(requested==want)return;
        requested=want;
        Intent service=new Intent(this,SessionService.class);
        if(!want){stopService(service);return;}
        try{startForegroundService(service);}
        catch(RuntimeException denied){Toast.makeText(this,R.string.session_failed,Toast.LENGTH_LONG).show();}
    }
    private Button recover;
    private int checks;
    private final Runnable checkFrame=new Runnable(){
        @Override public void run(){
            if(!active)return;
            if(!command(65,"")){
                recover.setVisibility(View.GONE);
                return;
            }
            if(++checks==6)command(66,"");
            if(checks>=14)recover.setVisibility(View.VISIBLE);
            main.postDelayed(this,checks>=14?1500:500);
        }
    };
    void retryView(){
        if(!active)return;
        restoreView(true);
        if(menu!=null && lower==null)hideMenu();
    }
    private void restoreView(){restoreView(false);}
    private void restoreView(boolean force){
        if(!active || recover==null)return;
        checks=0;
        main.removeCallbacks(checkFrame);
        recover.setVisibility(View.GONE);
        command(64,force?"retry":"");
        main.postDelayed(checkFrame,500);
    }
    @Override public void surfaceChanged(SurfaceHolder holder,int format,int width,int height){
        super.surfaceChanged(holder,format,width,height);
        if(width>0 && height>0)restoreView();
    }
    @Override protected void onResume() {
        super.onResume();
        active=true;
        if(SessionService.ready())requested=true;
        SessionService.background(false);
        overlay.show();
        root.requestLayout();
        root.invalidate();
        restoreView();
        if(!SessionService.ready())requested=false;
        hud.start();
        command(10,getCacheDir().getAbsolutePath());
        options.apply();
        displays.registerDisplayListener(this,main);
        attachScreen(false);
        getSystemService(InputManager.class).registerInputDeviceListener(this,main);
        main.removeCallbacks(refresh);
        refresh.run();
    }
    @Override protected void onPause() {
        active=false;
        main.removeCallbacks(checkFrame);
        hud.stop();
        displays.unregisterDisplayListener(this);
        detach();
        main.removeCallbacks(refresh);
        getSystemService(InputManager.class).unregisterInputDeviceListener(this);
        super.onPause();
    }
    @Override protected void onStop() {
        overlay.hide();
        accounts.discard();
        if(isFinishing() || !requested || !options.on(Options.Key.BACKGROUND) || !SessionService.background(true)){
            Report.event(this,isFinishing()?"finish":!options.on(Options.Key.BACKGROUND)?"background disabled":"no active service");
            dock.clear();
            logout();
            requested=false;
            stopService(new Intent(this,SessionService.class));
        }
        super.onStop();
    }
    @Override protected void onDestroy() {
        Report.event(this,"activity destroyed");
        if(isFinishing() || !SessionService.ownsSession()){
            logout();
            stopService(new Intent(this,SessionService.class));
        }
        if (form != null) form.dismiss();
        if (overlay != null) overlay.dismiss();
        super.onDestroy();
    }
    public void onInputDeviceRemoved(int id) { if (id == controller) reset(); }
    public void onInputDeviceChanged(int id) { if (id == controller) reset(); }
    public void onInputDeviceAdded(int id) {}
}
