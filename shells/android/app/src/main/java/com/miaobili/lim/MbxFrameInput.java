package com.miaobili.lim;

/** One decoder release at a time. Only the wait for the SurfaceTexture
 * callback is timed. A delivered frame may still be waiting for a GL slot. */
final class MbxFrameInput {
    private enum State { EMPTY, WAITING, ARRIVED, EXPIRED }
    private State state=State.EMPTY;
    private long since, pts;

    synchronized boolean offer(long timestamp, long now) {
        if(state!=State.EMPTY)return false;
        pts=timestamp;
        since=now;
        state=State.WAITING;
        return true;
    }
    synchronized boolean arrive() {
        if(state!=State.WAITING)return false;
        state=State.ARRIVED;
        return true;
    }
    synchronized boolean expire(long now) {
        if(state!=State.WAITING || now-since<500_000_000L)return false;
        // Close this input to late callbacks before the renderer reconnects.
        state=State.EXPIRED;
        return true;
    }
    synchronized boolean pending() { return state!=State.EMPTY; }
    synchronized boolean arrived() { return state==State.ARRIVED; }
    synchronized long timestamp() { return pts; }
    synchronized void consumed() { state=State.EMPTY; }
}
