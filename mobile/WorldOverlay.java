package org.monstalights.preview;

import android.app.AlertDialog;
import android.content.*;
import android.graphics.*;
import android.graphics.drawable.GradientDrawable;
import android.os.SystemClock;
import android.text.*;
import android.view.*;
import android.widget.*;
import java.util.ArrayList;

final class WorldOverlay extends FrameLayout {
    private final ViewerActivity host;
    private final int slop;
    private float x,y;
    private boolean held,tracking;
    private long token,waiting;
    private String tags="",object="",actor="";
    private final ArrayList<TextView> cards=new ArrayList<>();
    private FrameLayout wheel;
    private final ImageView veil;
    private String overlayKey="",texture="";
    private void updateOverlay(String value){
        if(value.equals(overlayKey))return;
        if(value.isEmpty()){
            veil.setImageDrawable(null);veil.setVisibility(GONE);texture="";overlayKey="";return;
        }
        String[] f=value.split("\t");
        if(f.length!=5)return;
        if(!texture.equals(f[0])){
            byte[] rgba=ViewerActivity.portrait("overlay:"+f[0]);
            if(rgba==null || rgba.length!=256*256*4)return;
            int[] pixels=new int[256*256];
            for(int i=0;i<pixels.length;i++){
                int j=i*4;
                pixels[i]=Color.argb(rgba[j+3]&255,rgba[j]&255,rgba[j+1]&255,rgba[j+2]&255);
            }
            veil.setImageBitmap(Bitmap.createBitmap(pixels,256,256,Bitmap.Config.ARGB_8888));texture=f[0];
        }
        veil.setColorFilter(Color.rgb(Integer.parseInt(f[1]),Integer.parseInt(f[2]),Integer.parseInt(f[3])),PorterDuff.Mode.MULTIPLY);
        veil.setImageAlpha(Integer.parseInt(f[4]));
        veil.setVisibility(VISIBLE);overlayKey=value;
    }
    private AlertDialog dialog;
    private static final String NIL="00000000-0000-0000-0000-000000000000";
    private final Runnable hold=()->{
        if(!tracking)return;
        tracking=false;held=true;
        ViewerActivity.reset();
        performHapticFeedback(HapticFeedbackConstants.LONG_PRESS);
        pick(true);
    };
    WorldOverlay(ViewerActivity a){
        super(a);host=a;slop=ViewConfiguration.get(a).getScaledTouchSlop();
        veil=new ImageView(a);veil.setVisibility(GONE);veil.setScaleType(ImageView.ScaleType.FIT_XY);
        addView(veil,new LayoutParams(-1,-1));
    }
    int dp(float n){return Math.round(n*getResources().getDisplayMetrics().density);}
    String str(int id){return host.getString(id);}
    void cancelHold(){tracking=false;removeCallbacks(hold);}
    boolean gesture(MotionEvent e){
        int a=e.getActionMasked();
        if(a==MotionEvent.ACTION_DOWN){
            cancelHold();held=false;
            if(host.online()){
                tracking=true;x=e.getX();y=e.getY();
                postDelayed(hold,ViewConfiguration.getLongPressTimeout());
            }
        }else if(a==MotionEvent.ACTION_CANCEL || e.getPointerCount()!=1 ||
                Math.hypot(e.getX()-x,e.getY()-y)>slop)cancelHold();
        if(a==MotionEvent.ACTION_UP){
            if(tracking)pick(false);
            cancelHold();
        }
        return held;
    }
    private void pick(boolean longPress){
        if(!host.online() || getWidth()==0 || getHeight()==0)return;
        token++;
        if(ViewerActivity.command(longPress?21:20,token+"\t"+x/getWidth()+"\t"+y/getHeight()) && longPress)
            waiting=SystemClock.uptimeMillis()+2000;
    }
    void start(){removeCallbacks(refresh);post(refresh);}
    void stop(){
        removeCallbacks(refresh);cancelHold();closeWheel();waiting=0;
        if(dialog!=null)dialog.dismiss();
        updateOverlay("");
        tags="";for(TextView t:cards)t.setVisibility(GONE);
    }
    private final Runnable refresh=new Runnable(){
        private int quiet;
        public void run(){
            if(host.online()){
                updateOverlay(ViewerActivity.panel(15));
                String rows=ViewerActivity.panel(300);
                if(!rows.equals(tags)){tags=rows;showTags(rows);quiet=0;}
                else if(quiet<20)quiet++;
                if(waiting!=0){
                    String res=ViewerActivity.panel(301);
                    if(res.startsWith(token+"\t")){
                        waiting=0;
                        String[] f=res.split("\t");
                        if(f.length==4)showWheel(f);
                    }else if(SystemClock.uptimeMillis()>waiting)waiting=0;
                }
                if(dialog==null && wheel==null && waiting==0){
                    String d=ViewerActivity.panel(303);
                    if(!d.isEmpty())script(d);
                }
            }else if(!overlayKey.isEmpty() || !tags.isEmpty() || wheel!=null || dialog!=null){
                stop();
            }
            postDelayed(this,!host.online()?400:waiting==0 && quiet>=20?100:50);
        }
    };
    private GradientDrawable bg(int colour,float radius){
        GradientDrawable d=new GradientDrawable();d.setColor(colour);d.setCornerRadius(dp(radius));
        return d;
    }
    private void line(SpannableStringBuilder b,String text,int colour,float scale){
        if(text.isEmpty())return;
        if(b.length()>0)b.append('\n');
        int start=b.length();b.append(text);
        b.setSpan(new android.text.style.ForegroundColorSpan(colour),start,b.length(),33);
        b.setSpan(new android.text.style.RelativeSizeSpan(scale),start,b.length(),33);
    }
    private void showTags(String rows){
        int count=0;
        for(String row:rows.split("\n")){
            String[] f=row.split("\t",-1);
            if(f.length!=6 || count>=32)continue;
            if(count==cards.size()){
                TextView t=new TextView(host);t.setGravity(Gravity.CENTER);
                t.setBackground(bg(0xc0181d2a,9));t.setPadding(dp(9),dp(4),dp(9),dp(4));
                t.setMaxLines(6);t.setEllipsize(TextUtils.TruncateAt.END);t.setTextSize(13);
                t.setIncludeFontPadding(false);addView(t,0,new LayoutParams(-2,-2));cards.add(t);
            }
            TextView t=cards.get(count++);
            String content=row.substring(row.indexOf('\t',row.indexOf('\t')+1)+1);
            if(!content.equals(t.getTag())){
                SpannableStringBuilder b=new SpannableStringBuilder();
                line(b,f[2],0xff9fead9,.82f);line(b,f[3],Color.WHITE,1.08f);
                line(b,f[4],0xffb8c8e1,.84f);line(b,f[5],0xffffe5ae,1f);
                t.setText(b);t.setTag(content);
            }
            t.setMaxWidth(Math.min(dp(220),getWidth()/2));t.setVisibility(VISIBLE);
            t.measure(MeasureSpec.UNSPECIFIED,MeasureSpec.UNSPECIFIED);
            t.setX(Math.max(0,Math.min(getWidth()-t.getMeasuredWidth(),Float.parseFloat(f[0])*getWidth()-t.getMeasuredWidth()/2f)));
            t.setY(Math.max(dp(4),Float.parseFloat(f[1])*getHeight()-t.getMeasuredHeight()));
        }
        for(int i=count;i<cards.size();i++)cards.get(i).setVisibility(GONE);
    }
    boolean closeWheel(){
        if(wheel==null)return false;
        removeView(wheel);wheel=null;return true;
    }
    private void showWheel(String[] f){showWheel(f,false);}
    private void showWheel(String[] f,boolean more){
        closeWheel();object=f[1];actor=f[2];
        boolean self=f[3].equals("1"),avatar=!NIL.equals(actor),body=actor.equals(object);
        wheel=new FrameLayout(host);wheel.setBackgroundColor(0x38000000);
        wheel.setOnClickListener(v->closeWheel());addView(wheel,new LayoutParams(-1,-1));
        int[] options=more?new int[]{15,16,17,12,18}:!avatar?new int[]{0,1,2,3,4,6,8,11,14}:
            body?(self?new int[]{5,2,12}:new int[]{5,13,11,12}):
            self?new int[]{0,3,4,10,2,12}:new int[]{0,3,5,13,11,12};
        String[] labels=getResources().getStringArray(R.array.radial);
        int w=Math.min(dp(88),getWidth()/4),h=dp(44);
        float rx=Math.min(dp(138),(getWidth()-w)/2f),ry=Math.min(dp(126),(getHeight()-h)/2f);
        float cx=Math.max(rx+w/2f,Math.min(getWidth()-rx-w/2f,x));
        float cy=Math.max(ry+h/2f,Math.min(getHeight()-ry-h/2f,y));
        for(int i=0;i<=options.length;i++){
            boolean centre=i==options.length;
            int op=centre?-1:options[i];
            double angle=2*Math.PI*i/options.length;
            TextView b=new TextView(host);b.setText(centre?str(android.R.string.cancel):labels[op]);
            b.setTextColor(centre?Color.WHITE:0xffaef7df);b.setGravity(Gravity.CENTER);b.setTextSize(13);
            b.setBackground(bg(centre?0xf0444857:0xfa182330,20));
            b.setOnClickListener(v->{closeWheel();if(op==14 || op==18)showWheel(f,op==14);else if(op>=0)choose(op);});
            wheel.addView(b,new LayoutParams(w,h));
            b.setX(cx-w/2f+(centre?0:(float)Math.sin(angle)*rx));
            b.setY(cy-h/2f-(centre?0:(float)Math.cos(angle)*ry));
        }
    }

    private void show(AlertDialog.Builder b){
        AlertDialog next=b.create();dialog=next;
        next.setOnDismissListener(d->{if(dialog==next)dialog=null;});
        next.show();
    }
    private void notice(){Toast.makeText(host,R.string.rejected,Toast.LENGTH_SHORT).show();}
    private boolean action(long id,int op,int amount){
        if(id!=token || !ViewerActivity.command(22,id+"\t"+op+"\t"+amount)){notice();return false;}
        return true;
    }
    private void choose(int op){
        final long id=token;
        if(op==12){
            host.getSystemService(android.content.ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("UUID",object));
        }else if(op==13)host.openChat("d"+actor);
        else if(op==10)show(new AlertDialog.Builder(host).setMessage(R.string.detach_confirm)
            .setPositiveButton(android.R.string.ok,(d,k)->action(id,10,0)).setNegativeButton(android.R.string.cancel,null));
        else if(action(id,op,0) && (op==3 || op==4 || op==5 || op==6 || op==8 || op>=15)){
            String label=getResources().getStringArray(R.array.radial)[op];
            show(new AlertDialog.Builder(host).setTitle(label).setMessage(R.string.world_wait)
                .setNegativeButton(android.R.string.cancel,null));
            AlertDialog pending=dialog;
            postDelayed(new Runnable(){
                int tries=0;
                public void run(){
                    if(dialog!=pending || !pending.isShowing() || !host.online())return;
                    String data=ViewerActivity.panel(302),prefix=id+"\t"+op+"\t";
                    if(!data.startsWith(prefix)){
                        if(++tries<80)postDelayed(this,125);else pending.setMessage(str(R.string.world_timeout));
                        return;
                    }
                    String body=data.substring(prefix.length());
                    if(body.isEmpty() || (op==8 && body.equals("-1"))){pending.setMessage(str(R.string.world_empty));return;}
                    if(op>=15){
                        pending.dismiss();
                        show(new AlertDialog.Builder(host).setTitle(label).setMessage(body)
                            .setPositiveButton(label,(d,k)->action(id,op+10,0))
                            .setNegativeButton(android.R.string.cancel,null));
                    }else if(op==6 || op==8){
                        pending.dismiss();
                        String[] parts=body.split("\t",-1);
                        if(op==6)prices(id,parts);
                        else confirm(id,9,Integer.parseInt(parts[0]),parts[1]+"\n"+parts[2]);
                    }else pending.setMessage(body);
                }
            },100);
        }
    }
    private void prices(long id,String[] amounts){
        String[] choices=new String[amounts.length];
        for(int i=0;i<amounts.length;i++)choices[i]=amounts[i].equals("0")?str(R.string.custom_amount):"L$"+amounts[i];
        show(new AlertDialog.Builder(host).setTitle(object).setItems(choices,(d,k)->{
            int price=Integer.parseInt(amounts[k]);
            if(price>0)confirm(id,7,price,"");
            else{
                EditText input=new EditText(host);input.setInputType(InputType.TYPE_CLASS_NUMBER);
                show(new AlertDialog.Builder(host).setTitle(R.string.custom_amount).setView(input)
                    .setPositiveButton(android.R.string.ok,(a,b)->{
                        try{int n=Integer.parseInt(input.getText().toString());if(n>0)confirm(id,7,n,"");else notice();}
                        catch(NumberFormatException ex){notice();}
                    }).setNegativeButton(android.R.string.cancel,null));
            }
        }).setNegativeButton(android.R.string.cancel,null));
    }
    private void confirm(long id,int op,int amount,String name){
        String verb=getResources().getStringArray(R.array.radial)[op==7?6:8];
        show(new AlertDialog.Builder(host).setTitle(verb+" · L$"+amount).setMessage(op==9?name:object)
            .setPositiveButton(verb+" L$"+amount,(d,k)->action(id,op,amount))
            .setNegativeButton(android.R.string.cancel,null));
    }
    private void script(String raw){
        String[] f=raw.split("\t",-1);
        if(f.length<4)return;
        AlertDialog.Builder b=new AlertDialog.Builder(host).setTitle(f[1]);
        LinearLayout box=new LinearLayout(host);box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(16),dp(6),dp(16),dp(6));
        TextView message=new TextView(host);message.setText(f[2]);message.setTextSize(16);box.addView(message);
        if(f.length==4 && f[3].equals("!!llTextBox!!")){
            EditText input=new EditText(host);input.setSingleLine(true);box.addView(input);
            b.setPositiveButton(android.R.string.ok,(d,k)->ViewerActivity.command(23,f[0]+"\t0\t"+input.getText()));
        }else{
            GridLayout grid=new GridLayout(host);grid.setColumnCount(3);box.addView(grid);
            for(int row=(f.length-4)/3;row>=0;row--)for(int col=0;col<3;col++){
                int index=row*3+col;
                if(index+3>=f.length)continue;
                Button button=new Button(host);button.setText(f[index+3]);button.setAllCaps(false);
                button.setOnClickListener(v->{
                    if(ViewerActivity.command(23,f[0]+"\t"+index))dialog.dismiss();else notice();
                });
                GridLayout.LayoutParams lp=new GridLayout.LayoutParams(GridLayout.spec(GridLayout.UNDEFINED),GridLayout.spec(col,1f));
                lp.width=0;grid.addView(button,lp);
            }
        }
        ScrollView scroll=new ScrollView(host);scroll.addView(box);
        b.setView(scroll).setNegativeButton(android.R.string.cancel,(d,k)->ViewerActivity.command(23,f[0]+"\t-1"));
        b.setOnCancelListener(d->ViewerActivity.command(23,f[0]+"\t-1"));
        show(b);
    }
}
