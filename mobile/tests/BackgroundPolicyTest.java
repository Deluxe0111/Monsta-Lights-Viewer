package org.monstalights.preview;

public class BackgroundPolicyTest {
    static void check(boolean b){if(!b)throw new AssertionError();}
    public static void main(String[] args){
        BackgroundPolicy p=new BackgroundPolicy();
        long h=3600000L;
        check(!p.expired(20*h));
        p.begin(0);
        p.begin(h);
        check(p.remaining(7*h)==h);
        check(!p.expired(8*h-1));
        check(p.expired(8*h) && p.expired(10*h));
        p.end();
        p.begin(12*h);
        check(!p.expired(19*h) && p.expired(20*h));
        String log="";
        for(int i=0;i<2000;i++)log=BackgroundPolicy.append(log,"event "+i);
        check(log.length()<=6000 && log.startsWith("event ") && log.endsWith("event 1999\n"));
        check(BackgroundPolicy.tail(log,800).length()<=800);
        System.out.println("Background timer and log tests passed");
    }
}
