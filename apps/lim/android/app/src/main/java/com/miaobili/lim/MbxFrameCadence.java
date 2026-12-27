package com.miaobili.lim;

/** Maps source PTS to evenly spaced display targets. No floating point accumulation.
 * Keep source pictures when the requested rate is already exceeded. Bound extra
 * work on sparse streams and never interpolate across an abnormal gap. */
final class MbxFrameCadence {
    private long origin, tick, periodNs, previousGap;

    boolean continuous(long a,long b) {
        long gap=b-a;
        boolean ok = a>=0 && gap>0 && gap<=100_000 &&
                (previousGap==0 || gap*2<=previousGap*3 && gap*3>=previousGap*2);
        previousGap = gap>0 && gap<=100_000 ? gap : 0;
        if (!ok) periodNs=0;
        return ok;
    }

    // targets includes the right endpoint when it coincides with the output grid.
    int plan(long a,long b,int fps,float speed,float displayHz,long[] targets) {
        long step = Math.round(1e9 * speed / Math.max(1.,Math.min(fps,displayHz)));
        if (step<=0 || b<=a || (b-a)*1000L <= step+500_000 || (b-a)*1000L > targets.length*step+500_000) {
            periodNs=0;
            targets[0]=b;
            return 1;
        }
        if (periodNs!=step) {
            origin=a; tick=1; periodNs=step;
        }
        int count=0;
        while(count<targets.length) {
            long target=origin+(tick*step+500)/1000;
            if(target>b+500)break;
            tick++;
            if(target>a+500)targets[count++]=Math.abs(b-target)<=500 ? b : target;
        }
        if(count==0){targets[0]=b;return 1;}
        return count;
    }
}
