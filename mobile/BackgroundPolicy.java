package org.monstalights.preview;

/** Elapsed time includes sleep. Duplicate stop callbacks cannot extend a session. */
final class BackgroundPolicy {
    static final long LIMIT=8L*60*60*1000;
    private long start=-1;
    boolean hidden(){return start>=0;}
    void begin(long now){if(!hidden())start=now;}
    long remaining(long now){return hidden()?Math.max(0,LIMIT-(now-start)):LIMIT;}
    boolean expired(long now){return hidden() && remaining(now)==0;}
    void end(){start=-1;}

    static String append(String log,String line){
        String joined=log+line+"\n";
        return tail(joined,6000);
    }
    static String tail(String log,int max){
        if(log.length()<=max)return log;
        return log.substring(log.indexOf('\n',log.length()-max-1)+1);
    }
}
