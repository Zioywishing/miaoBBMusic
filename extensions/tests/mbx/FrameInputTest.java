package com.miaobili.lim;

/** No Android or timers required. Model the race between playback and GL. */
final class FrameInputTest {
    public static void main(String[] args) throws Exception {
        MbxFrameInput input=new MbxFrameInput();
        assert !input.pending() && !input.arrive();
        assert input.offer(101,0);
        assert !input.expire(499_999_999L);
        assert !input.offer(202,10);
        assert input.arrive() && !input.arrive();
        // Waiting for a GL slot must not be counted as a missing callback.
        assert input.pending() && input.arrived() && !input.expire(5_000_000_000L);
        assert !input.offer(303,12) && input.timestamp()==101;
        input.consumed();
        assert !input.pending() && input.offer(404,20);
        assert input.expire(500_000_020L);
        assert !input.arrive() && !input.offer(505,600_000_000L);
        for(int i=0;i<100;i++) {
            MbxFrameInput frame=new MbxFrameInput();
            assert frame.offer(i,10);
            java.util.concurrent.FutureTask<Boolean> callback=new java.util.concurrent.FutureTask<>(frame::arrive);
            new Thread(callback).start();
            boolean expired=frame.expire(600_000_000L);
            assert callback.get()!=expired;
            assert frame.arrived()!=expired;
        }
        System.out.println("Decoder delivery, buffer wait, timeout, stale and racing callbacks passed");
    }
}
