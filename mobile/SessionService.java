package org.monstalights.preview;

import android.app.*;
import android.content.Intent;
import android.os.*;
import android.widget.Toast;

/** Hosts an existing in-process session only. Never restarts a login. */
public final class SessionService extends Service {
    private static final String CHANNEL="online_session", END="org.monstalights.preview.LOGOUT";
    private static SessionService current;
    private final Handler main=new Handler(Looper.getMainLooper());
    private PowerManager.WakeLock cpu;
    private final BackgroundPolicy timer=new BackgroundPolicy();
    private long nextSample;
    static boolean ownsSession(){return current!=null && current.timer.hidden();}
    private final Runnable timeout=()->{
        if(timer.expired(SystemClock.elapsedRealtime())){
            Report.event(this,"eight-hour timeout");
            ViewerActivity.logout();
            release();
            stopSelf();
        }
    };
    private void release(){
        timer.end();
        main.removeCallbacks(timeout);
        if(cpu!=null && cpu.isHeld())cpu.release();
    }
    static boolean ready(){return current!=null;}
    static boolean background(boolean hide){
        SessionService s=current;
        if(hide && s==null)return false;
        long now=SystemClock.elapsedRealtime();
        if(s!=null && s.timer.expired(now)){
            s.timeout.run();
            if(hide)return false;
        }
        if(!ViewerActivity.command(63,hide?"1":"0"))return false;
        if(s!=null){
            if(hide && !s.timer.hidden()){
                s.timer.begin(now);
                s.nextSample=now+30000;
                s.main.postDelayed(s.timeout,s.timer.remaining(now));
                try{s.cpu.acquire(s.timer.remaining(now));}
                catch(RuntimeException denied){Report.event(s,"wake lock denied");}
                Report.event(s,"background");
            }else if(!hide && s.timer.hidden()){
                Report.event(s,"foreground");
                s.release();
            }
        }
        return true;
    }
    private final Runnable check=new Runnable(){
        public void run(){
            long now=SystemClock.elapsedRealtime();
            if(timer.expired(now)){timeout.run();return;}
            if(!ViewerActivity.command(62,"")){
                Report.event(SessionService.this,"session ended");
                release();stopSelf();return;
            }
            if(timer.hidden() && now>=nextSample){
                Report.event(SessionService.this,cpu.isHeld()?"active":"cpu lock absent");
                nextSample=now+(timer.remaining(now)>BackgroundPolicy.LIMIT-180000?30000:300000);
            }
            main.postDelayed(this,3000);
        }
    };
    @Override public int onStartCommand(Intent request,int flags,int id){
        if(request==null || END.equals(request.getAction())){
            if(current==this){Report.event(this,"notification logout");ViewerActivity.logout();release();}
            stopSelf();return START_NOT_STICKY;
        }
        if(current==this)return START_NOT_STICKY;
        try{
            NotificationManager nm=getSystemService(NotificationManager.class);
            nm.createNotificationChannel(new NotificationChannel(CHANNEL,getString(R.string.session_channel),NotificationManager.IMPORTANCE_LOW));
            Intent open=new Intent(this,ViewerActivity.class).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP|Intent.FLAG_ACTIVITY_CLEAR_TOP);
            PendingIntent back=PendingIntent.getActivity(this,0,open,PendingIntent.FLAG_IMMUTABLE);
            PendingIntent leave=PendingIntent.getService(this,1,new Intent(this,SessionService.class).setAction(END),PendingIntent.FLAG_IMMUTABLE);
            Notification n=new Notification.Builder(this,CHANNEL)
                .setSmallIcon(android.R.drawable.stat_notify_chat)
                .setContentTitle(getString(R.string.session_channel))
                .setContentText(getString(R.string.session_return))
                .setContentIntent(back).setVisibility(Notification.VISIBILITY_SECRET)
                .setOngoing(true).setOnlyAlertOnce(true)
                .addAction(new Notification.Action.Builder(android.R.drawable.ic_menu_close_clear_cancel,getString(R.string.logout),leave).build())
                .build();
            startForeground(42,n);
            if(!nm.areNotificationsEnabled() || nm.getNotificationChannel(CHANNEL).getImportance()==NotificationManager.IMPORTANCE_NONE)
                throw new IllegalStateException();
            cpu=getSystemService(PowerManager.class).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK,"MonstaLights:Session");
            cpu.setReferenceCounted(false);
            current=this;
            Report.event(this,"service ready");
            check.run();
        }catch(RuntimeException denied){
            Report.event(this,"service failed");
            Toast.makeText(this,R.string.session_failed,Toast.LENGTH_LONG).show();
            stopSelf();
        }
        return START_NOT_STICKY;
    }
    @Override public void onTaskRemoved(Intent intent){Report.event(this,"task removed");ViewerActivity.logout();release();stopSelf();}
    @Override public void onDestroy(){
        main.removeCallbacks(check);
        if(current==this){
            current=null;
            Report.event(this,timer.hidden()?"service lost":"service stopped");
            if(timer.hidden())ViewerActivity.logout();
            release();
        }
        stopForeground(STOP_FOREGROUND_REMOVE);
        super.onDestroy();
    }
    @Override public IBinder onBind(Intent intent){return null;}
}
