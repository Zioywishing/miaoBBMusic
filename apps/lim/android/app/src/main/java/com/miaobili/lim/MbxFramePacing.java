package com.miaobili.lim;

/** Keep the TextureView producer away from the instant the UI latches its
 * next texture. Rephasing each individual picture would amplify audio clock
 * jitter, so keep a common offset until the clock actually drifts. */
final class MbxFramePacing {
    private long vsync, offset;

    void sync(long time) { vsync=time; }

    long submission(long desired,long now,float hz) {
        if(vsync==0 || now-vsync>1_000_000_000L || hz<=0)return desired;
        long period=Math.round(1_000_000_000d/hz);
        long target=vsync+period/3;
        long error=wrap(desired+offset-target,period);
        if(Math.abs(error)>period/6)offset=wrap(offset-error,period);
        return desired+offset;
    }
    private static long wrap(long delta,long period) {
        return Math.floorMod(delta+period/2,period)-period/2;
    }
}
