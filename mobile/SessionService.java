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
    private boolean hidden;
    static boolean ready(){return current!=null;}
    static boolean background(boolean hide){
        SessionService s=current;
        if(hide && s==null)return false;
        if(!ViewerActivity.command(63,hide?"1":"0"))return false;
        if(s!=null){
            s.hidden=hide;
            if(hide && !s.cpu.isHeld())s.cpu.acquire(30*60*1000L);
            if(!hide && s.cpu.isHeld())s.cpu.release();
        }
        return true;
    }
    private final Runnable check=new Runnable(){
        public void run(){
            if(!ViewerActivity.command(62,"")){stopSelf();return;}
            main.postDelayed(this,3000);
        }
    };
    @Override public int onStartCommand(Intent request,int flags,int id){
        if(request==null || END.equals(request.getAction())){
            if(current==this)ViewerActivity.logout();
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
            check.run();
        }catch(RuntimeException denied){
            Toast.makeText(this,R.string.session_failed,Toast.LENGTH_LONG).show();
            stopSelf();
        }
        return START_NOT_STICKY;
    }
    @Override public void onTaskRemoved(Intent intent){ViewerActivity.logout();stopSelf();}
    @Override public void onDestroy(){
        main.removeCallbacks(check);
        if(current==this){
            current=null;
            if(cpu.isHeld())cpu.release();
            if(hidden)ViewerActivity.logout();
        }
        stopForeground(STOP_FOREGROUND_REMOVE);
        super.onDestroy();
    }
    @Override public IBinder onBind(Intent intent){return null;}
}
