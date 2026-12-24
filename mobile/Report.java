package org.monstalights.preview;

import android.app.AlertDialog;
import android.content.*;
import android.net.*;
import android.os.*;
import android.provider.Settings;
import android.widget.*;
import java.io.OutputStream;
import java.nio.charset.StandardCharsets;

/** Fixed lifecycle markers and numeric status only. No logcat or session payloads. */
final class Report {
    private static final String STORE="diagnostic_events";
    static final int SAVE=827;
    private static final String NEW="https://github.com/Deluxe0111/Monsta-Lights-Viewer/issues/new";
    private static String log(Context c){return c.getSharedPreferences(STORE,0).getString("recent","");}
    static void clear(Context c){c.getSharedPreferences(STORE,0).edit().clear().apply();}
    static void event(Context c,String marker){
        String status=ViewerActivity.panel(490);
        if(status==null || !status.matches("phase=[0-9]+ eventAge=-?[0-9]+ lost=[01]"))status="unknown";
        String flags="";
        try{
            PowerManager pm=c.getSystemService(PowerManager.class);
            ConnectivityManager cm=c.getSystemService(ConnectivityManager.class);
            NetworkCapabilities caps=cm.getNetworkCapabilities(cm.getActiveNetwork());
            flags=" net="+(caps==null?"none":caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)?"wifi":"other")+
                (caps!=null && caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)?"+":"")+
                (pm.isDeviceIdleMode()?" idle":"")+(pm.isPowerSaveMode()?" saver":"")+
                (pm.isIgnoringBatteryOptimizations(c.getPackageName())?" unrestricted":"");
        }catch(RuntimeException ignored){}
        String line=(SystemClock.elapsedRealtime()/1000)+"s "+marker+" "+status+flags;
        c.getSharedPreferences(STORE,0).edit().putString("recent",BackgroundPolicy.append(log(c),line)).apply();
    }
    static void battery(ViewerActivity host){
        try{host.startActivity(new Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS));}
        catch(ActivityNotFoundException missing){
            try{host.startActivity(new Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS,Uri.parse("package:"+host.getPackageName())));}
            catch(ActivityNotFoundException ignored){error(host);}
        }
    }
    private static void error(Context c){Toast.makeText(c,R.string.report_error,Toast.LENGTH_LONG).show();}
    static void save(ViewerActivity host,Uri uri,String data){
        if(uri==null || !"content".equals(uri.getScheme()) || data==null){error(host);return;}
        new Thread(()->{
            try(OutputStream out=host.getContentResolver().openOutputStream(uri,"wt")){
                out.write(data.getBytes(StandardCharsets.UTF_8));
            }catch(Exception failure){host.runOnUiThread(()->error(host));}
        },"diagnostic-export").start();
    }
    static void show(ViewerActivity host){
        event(host,"report preview");
        String version;
        try{version=host.getPackageManager().getPackageInfo(host.getPackageName(),0).versionName;}
        catch(Exception missing){version="unknown";}
        String header="Monsta Lights "+version+" / Android API "+Build.VERSION.SDK_INT;
        String recent=log(host), full=header+"\n"+recent;
        String excerpt=BackgroundPolicy.tail(recent,720);
        LinearLayout body=new LinearLayout(host);
        body.setOrientation(LinearLayout.VERTICAL);
        int pad=(int)(16*host.getResources().getDisplayMetrics().density);
        body.setPadding(pad,pad,pad,pad);
        ScrollView scroll=new ScrollView(host);scroll.addView(body);
        TextView note=new TextView(host);note.setText(R.string.report_notice);body.addView(note);
        CheckBox include=new CheckBox(host);include.setText(R.string.report_include);body.addView(include);
        TextView preview=new TextView(host);preview.setTextSize(12);preview.setTextIsSelectable(true);
        preview.setText(header+"\n"+excerpt);body.addView(preview);
        Button open=new Button(host);open.setText(R.string.report_open);body.addView(open);
        Button expand=new Button(host);expand.setText(R.string.report_full);body.addView(expand);
        Button save=new Button(host);save.setText(R.string.report_save);body.addView(save);
        Button erase=new Button(host);erase.setText(R.string.report_clear);body.addView(erase);
        AlertDialog dialog=new AlertDialog.Builder(host).setTitle(R.string.report_issue).setView(scroll)
            .setNegativeButton(android.R.string.cancel,null).create();
        expand.setOnClickListener(v->{preview.setText(full);expand.setVisibility(android.view.View.GONE);});
        open.setOnClickListener(v->{
            String text=header+"\n\nSteps to reproduce\n1. \n\nExpected\n\nActual\n"+
                (include.isChecked()?"\nRecent diagnostics\n```\n"+excerpt+"```\n":"");
            Uri uri=Uri.parse(NEW).buildUpon().appendQueryParameter("title","[Android] ")
                .appendQueryParameter("body",text).build();
            try{host.startActivity(new Intent(Intent.ACTION_VIEW,uri));dialog.dismiss();}
            catch(ActivityNotFoundException missing){error(host);}
        });
        save.setOnClickListener(v->{
            host.exportLog=full;
            try{host.startActivityForResult(new Intent(Intent.ACTION_CREATE_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                .setType("text/plain").putExtra(Intent.EXTRA_TITLE,"Monsta-Lights-debug.txt"),SAVE);}
            catch(ActivityNotFoundException missing){host.exportLog=null;error(host);}
        });
        erase.setOnClickListener(v->{clear(host);dialog.dismiss();});
        dialog.show();
    }
}
