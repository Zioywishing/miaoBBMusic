package com.miaobili.lim;

import android.os.Handler;
import android.os.HandlerThread;
import android.view.Choreographer;
import android.view.Surface;
import java.util.ArrayDeque;
import java.util.TreeMap;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import com.miaobili.lim.MbxFrameGl.Slot;

/** One playback epoch. Only the GL thread mutates the timeline and pending jobs.
 * Keep originals until presentation. The worker receives separate leased slots. */
final class MbxFramePipe {
    final MbxFrameHost.Session session;
    final int width,height;
    final float speed;
    private final long epoch;
    private final MbxFrameHost host;
    private final MbxFrameGl gl = new MbxFrameGl();
    private final HandlerThread thread = new HandlerThread("mbx-frame-gl");
    private final Handler handler;
    private final MbxFrameCadence cadence = new MbxFrameCadence();
    private final MbxFramePacing pacing = new MbxFramePacing();
    private Choreographer displayClock;
    private final Choreographer.FrameCallback sync = new Choreographer.FrameCallback() {
        @Override public void doFrame(long nanos) {
            if(closed || failed)return;
            pacing.sync(nanos);
            displayClock.postFrameCallbackDelayed(this,250);
        }
    };
    private final long[] targets = new long[12];
    private final ArrayDeque<Job> work = new ArrayDeque<>();
    private final TreeMap<Long,Picture> timeline = new TreeMap<>();
    private Slot previous;
    private long last = -1, shown = -1;
    private boolean running;
    private final MbxFrameInput delivery = new MbxFrameInput();
    private volatile long baseUs, referenceNs;
    private volatile int originals;
    private volatile boolean closed, playing, reconnect;
    volatile Surface input;
    volatile boolean failed;

    private static final class Picture {
        final Slot slot;
        final boolean source;
        boolean suppress;
        Picture(Slot slot, boolean source) { this.slot=slot; this.source=source; }
    }
    private static final class Job {
        final long a,b,at;
        final Slot before,current;
        final Picture fallback;
        Job(long a,long b,long at,Slot before,Slot current,Picture fallback) {
            this.a=a;this.b=b;this.at=at;
            this.before=before==null ? null : before.retain();
            this.current=current.retain();
            this.fallback=fallback;
        }
        void release() {
            if(before!=null)before.drop();
            current.drop();
        }
    }

    MbxFramePipe(MbxFrameHost host, MbxFrameHost.Session s, int width,int height,float speed) {
        this.host=host; session=s; this.width=width; this.height=height; this.speed=speed;
        epoch=host.nextEpoch();
        session.epoch=epoch;
        session.width=width;
        session.height=height;
        thread.start();
        handler=new Handler(thread.getLooper());
        handler.post(() -> guarded(() -> {
            gl.open(width,height);
            gl.decoder.setOnFrameAvailableListener(ignored -> {
                if(delivery.arrive())guarded(this::advance);
            },handler);
            input=gl.input;
        }));
    }
    void attach(Surface display) {
        handler.post(() -> guarded(() -> {
            gl.attach(display);
            displayClock=Choreographer.getInstance();
            displayClock.postFrameCallback(sync);
            session.status="正在处理 "+width+" × "+height+" 视频";
        }));
    }
    synchronized void clock(long us,boolean active) {
        long now=System.nanoTime();
        // Media3 reports sampled audio positions. Filter sub-frame jitter
        // without allowing drift or smoothing a real discontinuity.
        if (active && playing && referenceNs!=0) {
            long predicted=baseUs+Math.round((now-referenceNs)*speed/1000.0);
            long drift=us-predicted;
            if (Math.abs(drift)<24_000) us=predicted+drift/12;
        }
        baseUs=us;
        referenceNs=now;
        boolean resume=active && !playing;
        playing=active;
        if (resume) handler.post(tick);
    }
    private synchronized long due(long pts) {
        return referenceNs+Math.round((pts-baseUs)*1000.0/speed);
    }
    boolean hasPending() {
        return !failed && (delivery.pending() || originals>0);
    }
    boolean decoderTimedOut(long now) {
        // Wait for a busy GL looper to catch up before reconnecting the
        // decoder. Its EGL producer has to release the window first.
        if(delivery.expire(now))handler.post(() -> reconnect=true);
        return reconnect;
    }
    boolean offer(long pts,long lead) {
        if (closed || failed || delivery.pending() || originals>=4) return false;
        if (lead>100_000*speed && playing) return false;
        if (!playing && originals>0) return false;
        return delivery.offer(pts,System.nanoTime());
    }
    private void fail(String why) {
        if (!failed && !closed) {
            failed=true;
            session.fail(why+"，已恢复原画");
        }
    }
    private void guarded(Runnable op) {
        if (closed || failed) return;
        try { op.run(); }
        catch (RuntimeException | LinkageError | OutOfMemoryError e) {
            android.util.Log.w("MbxFrames","video path failed",e);
            fail("视频帧处理不可用");
        }
    }

    private void capture(Slot current) {
        long pts=delivery.timestamp();
        try {
            gl.capture(current);
        } catch (RuntimeException | LinkageError | OutOfMemoryError e) {
            current.drop();
            throw e;
        }
        session.frames++;
        if (pts<=shown || timeline.containsKey(pts)) {
            current.drop();
            return;
        }
        Picture source=new Picture(current,true);
        timeline.put(pts,source);
        originals++;
        boolean pair=previous!=null && cadence.continuous(last,pts);
        if ("interpolate".equals(session.mode)) {
            if(pair) {
                int count=cadence.plan(last,pts,session.targetFps,speed,host.refreshHz,targets);
                for(int i=0;i<count;i++) if(targets[i]<pts) {
                    // When a non-integer grid ends before B, use B unless the last
                    // interpolant actually becomes available in time.
                    Picture backup = i==count-1 ? source : null;
                    work.add(new Job(last,pts,targets[i],previous,current,backup));
                }
            }
        } else {
            boolean history=pair && "temporal".equals(session.mode);
            work.add(new Job(history?last:-1,pts,pts,history?previous:null,current,null));
        }
        if(previous!=null)previous.drop();
        previous=current.retain();
        last=pts;
    }
    private void pump() {
        if (running || closed || failed) return;
        while(!work.isEmpty()) {
            Job j=work.element();
            long deadline=due(j.at);
            Slot out=null;
            if (playing && j.at>shown && deadline>System.nanoTime()) {
                out=gl.take(false);
                if(out==null) {
                    // Leave a still-useful job queued. A due picture or a GL
                    // fence will free room without racing the next original.
                    session.outputWaits++;
                    return;
                }
            }
            work.remove();
            if (out!=null) {
                Slot result=out;
                running=session.submit(epoch,j.a,j.b,j.at,deadline,j.before==null?null:j.before.buffer,
                        j.current.buffer,out.buffer,speed,code -> {
                            j.release();
                            synchronized (this) {
                                if (closed || !handler.post(() -> complete(j,result,code))) result.drop();
                            }
                        });
                if (running) return;
                out.drop();
            }
            session.bypassed++;
            j.release();
        }
    }
    private void complete(Job j,Slot result,int code) {
        running=false;
        if (closed || failed || code!=0 || j.at<=shown || due(j.at)<System.nanoTime()) {
            result.drop();
            if(code==2 || code==0)session.late++;
            else session.bypassed++;
        } else {
            Picture replaced=timeline.put(j.at,new Picture(result,j.at==j.b));
            if (replaced!=null)replaced.slot.drop();
            if(j.fallback!=null)j.fallback.suppress=true;
            session.completed++;
            if(j.at==j.b) session.changedFrames++;
        }
        guarded(this::advance);
    }
    private final Runnable tick=() -> guarded(this::advance);
    private void advance() {
        handler.removeCallbacks(tick);
        if(delivery.arrived()) {
            Slot current=gl.take(true);
            if(current!=null) {
                capture(current);
                delivery.consumed();
            } else session.inputWaits++;
        }
        long delay=present();
        pump();
        // A delivered input stays in the SurfaceTexture, blocking the next
        // codec release until it is consumed. Never overwrite a leased slot.
        if(delivery.arrived() || (!running && !work.isEmpty()))delay=Math.min(delay,3);
        if(delay!=Long.MAX_VALUE && (playing || shown<0))handler.postDelayed(tick,delay);
    }
    private long present() {
        long delay=Long.MAX_VALUE;
        // Submit ahead of the UI compositor. The media clock already determines
        // the target grid, so a delayed callback must not shift the next one.
        long now=System.nanoTime();
        Picture chosen=null;
        while (!timeline.isEmpty()) {
            long at=timeline.firstKey();
            long remaining=pacing.submission(due(at)-2_000_000,now,host.refreshHz)-now;
            if(shown>=0 && (!playing || remaining>0)) {
                if (playing) delay=Math.max(1,Math.min(16,remaining/1_000_000));
                break;
            }
            Picture p=timeline.pollFirstEntry().getValue();
            if(p.source)originals--;
            if(p.suppress)p.slot.drop();
            else {
                if(chosen!=null){chosen.slot.drop();session.coalesced++;}
                chosen=p;
            }
            shown=at;
        }
        if(chosen!=null)try {
            if(session.epoch==epoch && host.active()==session) {
                host.displayedBuffer=gl.show(chosen.slot);
                session.presented++;
                if(!chosen.source)session.inserted++;
            }
        } finally { chosen.slot.drop(); }
        return delay;
    }

    void close() {
        CountDownLatch released=new CountDownLatch(1);
        synchronized(this) {
            closed=true;
            handler.post(() -> {
                try {
                    handler.removeCallbacks(tick);
                    if(displayClock!=null)displayClock.removeFrameCallback(sync);
                    for(Job job:work)job.release();
                    for(Picture p:timeline.values())p.slot.drop();
                    if(previous!=null)previous.drop();
                    gl.close();
                } finally {
                    released.countDown();
                    thread.quitSafely();
                }
            });
        }
        // Disconnect the EGL producer before MediaCodec reconnects the same Surface.
        // There is no join with the plugin thread or the IPC lane.
        try { released.await(300,TimeUnit.MILLISECONDS); }
        catch(InterruptedException e){ Thread.currentThread().interrupt(); }
    }
}
