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
        R.string.landmarks,R.string.camera,R.string.region,R.string.settings};
    private static final int[] TINT={0,0xff86e2d1,0xff9abfff,0xffffb991,0xffc5afff,0xff9edaf4,0xffef9fc9};
    private final ViewerActivity host;
    private final boolean second;
    private final Context c;
    private final TextView title,back,sessionStatus;
    private final LinearLayout liveBar;
    private final ScrollView scroll;
    private final LinearLayout content;
    private EditText compose;
    private LinearLayout footer;
    private String rendered=null;
    private boolean online;
    private int page,columns;
    private String selected,selectedName;

    MenuPanel(Context context,ViewerActivity activity,boolean secondary) {
        super(context);
        c=context;host=activity;second=secondary;
        setOrientation(VERTICAL);
        setBackground(new GradientDrawable(GradientDrawable.Orientation.TL_BR,new int[]{0xff171a31,0xff0c1021}));
        setClickable(true);
        setPadding(dp(12),dp(6),dp(12),dp(8));
        LinearLayout header=row();
        back=button(R.string.back_menu,v->open(0));
        header.addView(back);
        title=label("",20,INK);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        title.setSingleLine();
        title.setEllipsize(android.text.TextUtils.TruncateAt.END);
        header.addView(title,new LayoutParams(0,-2,1));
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

    void displaysChanged(){if(page==6){rendered=null;tick();}}
    private void live(){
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
        card.setMinimumHeight(dp(90));card.setPadding(0,dp(8),0,dp(4));
        card.addView(new Glyph(c,n),new LayoutParams(dp(35),dp(35)));
        TextView name=label(str(TITLES[n]),16,INK);name.setGravity(Gravity.CENTER);
        name.setTypeface(Typeface.DEFAULT_BOLD);card.addView(name);
        card.setContentDescription(str(TITLES[n]));
        interactive(card,v->open(n));
        LayoutParams lp=new LayoutParams(0,-1,1);lp.setMargins(dp(4),dp(4),dp(4),dp(4));
        parent.addView(card,lp);
    }
    private void grid() {
        content.removeAllViews();
        columns=getWidth()>=dp(405)?3:2;
        for(int k=1;k<=6;k+=columns) {
            LinearLayout r=row();
            for(int j=0;j<columns;j++)tile(k+j,r);
            content.addView(r,new LayoutParams(-1,-2,1));
        }
    }
    @Override protected void onSizeChanged(int w,int h,int oldw,int oldh) {
        super.onSizeChanged(w,h,oldw,oldh);
        if (page==0 && columns!=(w>=dp(405)?3:2)) post(()->{if(page==0)grid();});
    }
    boolean back() {
        if(selected!=null) {selected=null;rendered=null;tick();return true;}
        if(page!=0){open(0);return true;}
        host.hideMenu();return true;
    }
    void open(int next) {
        if(footer!=null) {
            if(compose!=null) {
                c.getSystemService(InputMethodManager.class).hideSoftInputFromWindow(compose.getWindowToken(),0);
                compose.setText("");
            }
            removeView(footer);footer=null;compose=null;
        }
        page=next;rendered=null;online=host.online();selected=null;selectedName=null;
        live();
        title.setText(TITLES[page]);
        back.setVisibility(page==0?GONE:VISIBLE);
        content.removeAllViews();scroll.scrollTo(0,0);
        if(page==0){grid();return;}
        if(!online && page!=6){notice(R.string.sign_hint);return;}
        if(page==2) composer();
        if(page==3) ViewerActivity.command(3,"");
        tick();
    }
    private void composer() {
        footer=row();compose=new EditText(c);
        compose.setTextColor(INK);compose.setHintTextColor(MUTED);
        compose.setHint(R.string.say);compose.setSingleLine(true);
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
        if(ViewerActivity.command(2,text))compose.setText("");
        else compose.setError(str(R.string.rejected));
    }
    void tick() {
        live();
        if(online!=host.online()){open(0);return;}
        if(page==0 || (!online && page!=6))return;
        String data=page==6?"settings":page==4?String.valueOf(host.first):
            page==5?host.statusText()+"\n"+ViewerActivity.panel(5):ViewerActivity.panel(page);
        if(data==null || data.equals(rendered))return;
        boolean bottom=rendered==null || !scroll.canScrollVertically(1);
        rendered=data;content.removeAllViews();
        switch(page) {
            case 1:
                notice(R.string.range_hint);
                if(data.isEmpty())notice(R.string.nobody);
                else for(String entry:data.split("\n")) {
                    String[] pair=entry.split("\t",2);if(pair.length!=2)continue;
                    LinearLayout r=row();r.setBackground(box(TILE));r.setMinimumHeight(dp(48));
                    r.addView(label(pair[0].isEmpty()?str(R.string.resident):pair[0],16,INK),new LayoutParams(0,-2,1));
                    r.addView(label(pair[1]+" m",14,ACCENT));line(r);
                }
                break;
            case 2:
                if(data.isEmpty())notice(R.string.chat_empty);
                else for(String entry:data.split("\n")) {
                    String[] pair=entry.split("\t",2);if(pair.length!=2)continue;
                    TextView message=label("",15,INK);
                    message.setText(pair[0]+"  ",TextView.BufferType.SPANNABLE);
                    ((android.text.Spannable)message.getText()).setSpan(new android.text.style.ForegroundColorSpan(ACCENT),
                        0,pair[0].length()+1,android.text.Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
                    message.append(pair[1]);line(message);
                }
                if(bottom)scroll.post(()->{if(page==2)scroll.scrollTo(0,content.getHeight());});
                break;
            case 3: landmarks(data);break;
            case 4:
                for(int i=0;i<2;i++){
                    boolean target=i==0;
                    TextView b=button(target?R.string.first_person:R.string.third_person,v->{host.setCamera(target);tick();});
                    if(host.first==target)b.setBackground(box(0xff245057));
                    line(b);
                }
                break;
            case 5:
                line(label(host.statusText(),16,INK));notice(R.string.position);
                line(label(ViewerActivity.panel(5),22,ACCENT));break;
            case 6:
                Switch stats=new Switch(c);
                stats.setText(R.string.stats_toggle);stats.setTextColor(INK);stats.setMinHeight(dp(48));
                stats.setChecked(host.stats);
                stats.setOnCheckedChangeListener((b,on)->host.stats(on));line(stats);
                Switch basic=new Switch(c);
                basic.setText(R.string.basic_motion);basic.setTextColor(INK);basic.setMinHeight(dp(48));
                basic.setChecked(host.basic);
                basic.setOnCheckedChangeListener((b,on)->host.basic(on));line(basic);
                notice(R.string.menu_display);
                screenOption(-1,str(R.string.main_display));
                screenOption(-2,str(R.string.automatic));
                for(Display d:host.screens())screenOption(d.getDisplayId(),d.getName());
                notice(R.string.screen_hint);break;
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
                if(!ok)notice(R.string.rejected);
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
                case 6:
                    for(int y=8;y<=28;y+=10){int x=y==18?23:12;
                        c.drawLine(4,y,x-3,y,pen);c.drawCircle(x,y,3,pen);c.drawLine(x+3,y,32,y,pen);}
            }
        }
    }
}
