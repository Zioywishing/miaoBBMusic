package com.miaobili.lim;

final class CadenceTest {
    private static void pacing(int hz) {
        long period=Math.round(1e9/hz);
        long anchor=3_000_000_000L;
        for(int seed=0;seed<100;seed++) {
            MbxFramePacing pacer=new MbxFramePacing();
            long first=anchor+seed*period/100;
            assert pacer.submission(first,first,hz)==first;
            long previous=0;
            for(int frame=0;frame<3*hz;frame++) {
                long now=anchor+frame*period;
                if(frame%(hz/4)==0)pacer.sync(now);
                long desired=first+frame*period;
                long at=pacer.submission(desired,now,hz);
                assert Math.abs(at-desired)<=period/2;
                long phase=Math.floorMod(at-anchor,period);
                assert phase>=period/6 && phase<=period/2;
                if(frame>0)assert at-previous==period;
                previous=at;
            }
            assert pacer.submission(first,anchor+5_000_000_000L,hz)==first;
        }
    }
    private static void rate(int source, int request, float speed, float display, int expected) {
        MbxFrameCadence policy = new MbxFrameCadence();
        long[] grid = new long[12];
        long last = 0;
        int frames = 0;
        for (int i = 0; i < source * 20; i++) {
            long a = Math.round(i * 1e6 / source), b = Math.round((i+1) * 1e6 / source);
            assert policy.continuous(a,b);
            int n = policy.plan(a,b,request,speed,display,grid);
            for (int j = 0; j < n; j++) {
                assert grid[j]>a && grid[j]<=b && grid[j]>last;
                last = grid[j];
                frames++;
            }
        }
        assert Math.abs(frames - 20 * expected) <= 1 : source + " -> " + request + " got " + frames;
    }
    public static void main(String[] args) {
        for(int hz:new int[]{60,90,120,144})pacing(hz);
        for (int fps : new int[]{24,25,30,50,60}) {
            rate(fps,120,1,60,60);
            rate(fps,120,1,120,120);
            rate(fps,60,1,120,60);
        }
        rate(30,120,1.5f,60,40);
        rate(60,60,2,60,60);
        rate(30,144,1,144,144);
        MbxFrameCadence p=new MbxFrameCadence();
        assert !p.continuous(100,99) && !p.continuous(0,200000) && !p.continuous(1,1);
        assert p.continuous(0,33333) && !p.continuous(33333,100000);
        System.out.println("Video cadence passed: 24/25/30/50/60, 60/120/144 Hz, playback speed, discontinuities");
    }
}
