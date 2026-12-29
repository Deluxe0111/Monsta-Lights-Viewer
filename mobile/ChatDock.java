package org.monstalights.preview;

import android.content.Context;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.text.*;
import android.text.style.ForegroundColorSpan;
import android.view.*;
import android.widget.*;
import java.util.HashMap;
import java.util.LinkedHashMap;

/** The world overlay owns selection. The composer keeps its own immutable destination. */
final class ChatDock extends LinearLayout {
    static final String LOCAL="local";
    static final int MINT=0xff89f0d6;
    final ViewerActivity host;
    final TextView preview;
    final HorizontalScrollView strip;
    final LinearLayout row;
    final LinkedHashMap<String,Tab> tabs=new LinkedHashMap<>();
    final HashMap<String,String> drafts=new HashMap<>();
    final HashMap<String,Bitmap> pictures=new HashMap<>();
    private final HashMap<String,Integer> seen=new HashMap<>();
    String selected=LOCAL, last=null;
    int textWidth;
    private String cachedData, cachedTitle;
    private int cachedWidth,cachedFont;
    static final class Tab {
        final String key,name,image;
        final int page,total,status;
        Tab(String k,String n,int p,int count,int s,String pic){
            key=k;name=n;page=p;total=count;status=s;image=pic;
        }
        boolean group(){return key.startsWith("g");}
    }
    ChatDock(ViewerActivity h){
        super(h);host=h;setOrientation(VERTICAL);setVisibility(GONE);
        setPadding(dp(8),0,dp(8),dp(4));
        // Outline the glyphs without putting a panel over the world.
        preview=new TextView(h){
            final ColorFilter outline=new PorterDuffColorFilter(0xed08101b,PorterDuff.Mode.SRC_IN);
            @Override protected void onDraw(Canvas canvas){
                TextPaint paint=getPaint();
                Paint.Style style=paint.getStyle();
                float width=paint.getStrokeWidth();
                paint.setStyle(Paint.Style.STROKE);
                paint.setStrokeWidth(dp(2));
                ColorFilter normal=paint.getColorFilter();
                paint.setColorFilter(outline);
                super.onDraw(canvas);
                paint.setColorFilter(normal);
                paint.setStrokeWidth(width);
                paint.setStyle(style);
                super.onDraw(canvas);
            }
        };
        preview.setShadowLayer(dp(1),0,dp(1),Color.BLACK);
        preview.setTextColor(Color.WHITE);preview.setMaxLines(4);
        preview.setGravity(Gravity.BOTTOM);preview.setPadding(dp(4),dp(4),dp(4),dp(3));
        preview.setOnClickListener(v->host.openChat(selected));
        // A drag starting over text still drives the left touch stick.
        preview.setOnTouchListener(new OnTouchListener(){
            float x,y;boolean drag;
            public boolean onTouch(View v,MotionEvent e){
                int a=e.getActionMasked();
                if(a==MotionEvent.ACTION_DOWN){x=e.getX();y=e.getY();drag=false;}
                if(Math.hypot(e.getX()-x,e.getY()-y)>ViewConfiguration.get(h).getScaledTouchSlop())drag=true;
                if(a==MotionEvent.ACTION_POINTER_DOWN)drag=true;
                if(a==MotionEvent.ACTION_UP && !drag){v.performClick();return true;}
                if(drag){
                    MotionEvent copy=MotionEvent.obtain(e);
                    copy.offsetLocation(getLeft()+v.getLeft(),getTop()+v.getTop());
                    if(!tracking && a==MotionEvent.ACTION_MOVE){
                        MotionEvent down=MotionEvent.obtain(copy);
                        down.setAction(MotionEvent.ACTION_DOWN);
                        down.offsetLocation(x-e.getX(),y-e.getY());
                        host.world.dispatchTouchEvent(down);down.recycle();tracking=true;
                    }
                    host.world.dispatchTouchEvent(copy);copy.recycle();
                }
                if(a==MotionEvent.ACTION_CANCEL || a==MotionEvent.ACTION_UP)tracking=false;
                return true;
            }
            boolean tracking;
        });
        addView(preview,new LayoutParams(-2,-2));
        strip=new HorizontalScrollView(h);strip.setHorizontalScrollBarEnabled(false);
        row=new LinearLayout(h);row.setGravity(Gravity.CENTER_VERTICAL);
        strip.addView(row,new FrameLayout.LayoutParams(-2,-2));
        addView(strip,new LayoutParams(-2,dp(48)));
    }
    private int dp(int n){return Math.round(n*getResources().getDisplayMetrics().density);}
    boolean reserve;
    @Override protected void onMeasure(int w,int h){
        if(reserve)w=MeasureSpec.makeMeasureSpec(Math.max(dp(80),MeasureSpec.getSize(w)-dp(204)),MeasureSpec.AT_MOST);
        int width=MeasureSpec.getSize(w);
        textWidth=Math.max(dp(72),Math.min(dp(380),width<dp(500)?width-dp(18):width*55/100));
        preview.setMaxWidth(textWidth);
        super.onMeasure(w,h);
    }
    void clear(){
        setVisibility(GONE);tabs.clear();pictures.clear();drafts.clear();seen.clear();
        selected=LOCAL;cachedData=null;cachedTitle=null;last=null;preview.setText("");row.removeAllViews();
    }
    void refresh(){
        String raw=ViewerActivity.panel(8);
        if(raw==null || raw.equals(last))return;
        last=raw;tabs.clear();
        tabs.put(LOCAL,new Tab(LOCAL,host.getString(R.string.local_tab),2,0,0,""));
        int index=100;
        for(String line:raw.split("\n")){
            String[] f=line.split("\t",-1);
            if(f.length!=5)continue;
            String name=f[1].isEmpty()?host.getString(f[0].startsWith("g")?R.string.group_chat:R.string.resident):f[1];
            tabs.put(f[0],new Tab(f[0],name,index++,Integer.parseInt(f[2]),Integer.parseInt(f[3]),f[4]));
        }
        if(!tabs.containsKey(selected))selected=LOCAL;
        seen.put(selected,tabs.get(selected).total);
        rebuild(false);
    }
    void select(String key){
        refresh();
        Tab tab=tabs.get(key);if(tab==null)return;
        selected=key;seen.put(key,tab.total);
        rebuild(true);updateText();
    }
    void tick(){
        if(!host.online()){if(last!=null)clear();return;}
        setVisibility(VISIBLE);refresh();updateText();
    }
    String contents(String key){
        Tab t=tabs.get(key);
        if(t==null)return "";
        String data=ViewerActivity.panel(t.page);
        return data==null?"":data;
    }
    void updateText(){
        Tab t=tabs.get(selected);if(t==null)return;
        int font=Math.max(12,Math.min(18,host.options.get(Options.Key.FONT)-1));
        String data=ViewerActivity.panel(t.page==2?10:t.page+100);
        if(data==null)return;
        if(font==cachedFont && textWidth==cachedWidth && data.equals(cachedData) && t.name.equals(cachedTitle))return;
        cachedFont=font;cachedWidth=textWidth;cachedData=data;cachedTitle=t.name;
        preview.setTextSize(font);
        int available=Math.max(dp(60),textWidth-dp(12));
        String[] lines=data.split("\n");
        SpannableStringBuilder out=new SpannableStringBuilder();
        if(!LOCAL.equals(selected))caption(out,TextUtils.ellipsize(t.name,preview.getPaint(),available,TextUtils.TruncateAt.END)+"\n");
        for(int i=Math.max(0,lines.length-3);i<lines.length;i++){
            int split=lines[i].indexOf('\t');if(split<0)continue;
            String who=split==0?host.getString(R.string.chat_you):lines[i].substring(0,split);
            SpannableStringBuilder message=new SpannableStringBuilder();
            caption(message,TextUtils.ellipsize(who,preview.getPaint(),available*0.39f,TextUtils.TruncateAt.END)+"  ");
            message.append(lines[i].substring(split+1));
            out.append(TextUtils.ellipsize(message,preview.getPaint(),available,TextUtils.TruncateAt.END));
            if(i+1<lines.length)out.append('\n');
        }
        if(out.length()>0 && out.charAt(out.length()-1)=='\n')out.delete(out.length()-1,out.length());
        if(out.length()==0)out.append(host.getString(R.string.near_chat));
        preview.setText(out);
    }
    static void caption(SpannableStringBuilder out,String s){
        int start=out.length();out.append(s);
        out.setSpan(new ForegroundColorSpan(MINT),start,out.length(),Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
    }
    Bitmap image(String id){
        if(id.isEmpty() || id.equals("00000000-0000-0000-0000-000000000000"))return null;
        if(pictures.containsKey(id))return pictures.get(id);
        byte[] bytes=ViewerActivity.portrait(id);
        if(bytes==null || bytes.length!=16384)return null;
        int[] c=new int[4096];
        for(int j=0;j<c.length;j++){
            int i=j*4;c[j]=Color.argb(bytes[i+3]&255,bytes[i]&255,bytes[i+1]&255,bytes[i+2]&255);
        }
        Bitmap b=Bitmap.createBitmap(c,64,64,Bitmap.Config.ARGB_8888);
        if(!id.startsWith("bag:"))pictures.put(id,b);return b;
    }
    private void rebuild(boolean follow){
        int scroll=strip.getScrollX();row.removeAllViews();
        for(Tab t:tabs.values()){
            boolean current=t.key.equals(selected);
            boolean local=t.key.equals(LOCAL);
            TextView chip=new TextView(host);
            chip.setGravity(Gravity.CENTER);chip.setTextSize(local?14:16);
            chip.setTypeface(Typeface.DEFAULT_BOLD);
            chip.setTextColor(current && local?0xff101e29:Color.WHITE);
            GradientDrawable bg=new GradientDrawable();
            bg.setColor(current && local?MINT:0xd1192138);
            bg.setCornerRadius(dp(local?18:t.group()?10:22));
            chip.setBackground(bg);chip.setClipToOutline(true);
            Bitmap b=image(t.image);
            if(b!=null){
                android.graphics.drawable.BitmapDrawable art=new android.graphics.drawable.BitmapDrawable(getResources(),b);
                art.setFilterBitmap(true);chip.setForeground(art);
            }else chip.setText(local?t.name:t.name.substring(0,t.name.offsetByCodePoints(0,1)));
            FrameLayout slot=new FrameLayout(host);
            int width=local?Math.max(dp(70),Math.round(chip.getPaint().measureText(t.name))+dp(24)):dp(48);
            slot.addView(chip,new FrameLayout.LayoutParams(width-dp(10),dp(38),Gravity.CENTER));
            if(current){
                View outline=new View(host);GradientDrawable rim=new GradientDrawable();
                rim.setCornerRadius(dp(local?22:t.group()?13:24));rim.setStroke(dp(2),MINT);
                outline.setBackground(rim);slot.addView(outline,new FrameLayout.LayoutParams(width-dp(4),dp(44),Gravity.CENTER));
            }
            int unread=Math.max(0,t.total-seen.getOrDefault(t.key,0));
            if(unread>0){
                TextView badge=new TextView(host);badge.setText(unread>99?"99+":String.valueOf(unread));
                badge.setTextSize(11);badge.setTextColor(Color.WHITE);badge.setGravity(Gravity.CENTER);
                GradientDrawable dot=new GradientDrawable();dot.setColor(0xffba3464);dot.setCornerRadius(dp(10));badge.setBackground(dot);
                slot.addView(badge,new FrameLayout.LayoutParams(dp(21),dp(18),Gravity.END|Gravity.TOP));
            }
            slot.setContentDescription(t.name+(unread>0?" "+unread:""));slot.setSelected(current);
            slot.setOnClickListener(v->{
                if(t.key.equals(selected)||host.hasLower())host.openChat(t.key);
                else select(t.key);
            });
            row.addView(slot,new LayoutParams(width,dp(48)));
            if(follow && current)slot.post(()->strip.smoothScrollTo(Math.max(0,slot.getLeft()-(strip.getWidth()-slot.getWidth())/2),0));
        }
        if(!follow)strip.post(()->strip.scrollTo(scroll,0));
    }
}
