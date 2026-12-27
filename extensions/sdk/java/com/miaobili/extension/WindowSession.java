package com.miaobili.extension;

import android.annotation.TargetApi;
import android.os.CancellationSignal;
import android.os.OperationCanceledException;
import android.os.Parcel;
import android.os.SharedMemory;

import com.miaobili.extension.AudioPluginService.WindowProcessor;
import com.miaobili.extension.AudioPluginService.Wire;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.function.BiConsumer;

/** Per-callback capability. Only the window worker touches the provider and samples. */
@TargetApi(27)
final class WindowSession {
    private final ThreadPoolExecutor worker;
    private final WindowProcessor processor;
    private final BiConsumer<Long, String> reply;
    private final boolean dual;
    private Request current;
    private boolean closed;
    private long lastTicket;
    private boolean prepared; // worker-confined

    WindowSession(ThreadPoolExecutor worker, WindowProcessor processor, BiConsumer<Long, String> reply) {
        this.worker = worker;
        this.processor = processor;
        dual = processor.dualStems();
        this.reply = reply;
    }

    void receive(int code, Parcel data) {
        if (data.dataAvail() < 16 || data.readInt() != Wire.VOCAL_WINDOW
                || data.readInt() != Wire.WINDOW_VERSION) {
            throw new IllegalArgumentException("window protocol");
        }
        long ticket = data.readLong();
        if (ticket <= 0) throw new IllegalArgumentException("window id");
        if (code == Wire.WINDOW_CANCEL) {
            if (data.dataAvail() != 0) throw new IllegalArgumentException("cancel size");
            synchronized (this) {
                if (current != null && current.ticket == ticket) cancelCurrent();
            }
            return;
        }
        Request next = new Request(ticket);
        boolean accepted = false;
        try {
            if (code == Wire.WINDOW_RUN) {
                next.frames = data.readInt();
                next.rate = data.readInt();
                next.startUs = data.readLong();
                if (!Wire.validWindow(next.frames, next.rate) || next.startUs < 0) {
                    throw new IllegalArgumentException("window format");
                }
                next.input = SharedMemory.CREATOR.createFromParcel(data);
                next.output = SharedMemory.CREATOR.createFromParcel(data);
                if (dual) {
                    if (data.dataAvail() < 20) throw new IllegalArgumentException("window options");
                    next.epoch = data.readLong();
                    if (next.epoch <= 0) throw new IllegalArgumentException("window epoch");
                    next.deadlineNs = data.readLong();
                    next.parameters = Wire.readParameters(data, null);
                }
                int bytes = next.frames * 2 * Float.BYTES;
                if (next.input == null || next.output == null
                        || next.input.getSize() != bytes || next.output.getSize() != bytes * (dual ? 2 : 1)) {
                    throw new IllegalArgumentException("window region");
                }
            }
            if (data.dataAvail() != 0) throw new IllegalArgumentException("trailing window data");
            synchronized (this) {
                if (closed || ticket <= lastTicket) return;
                lastTicket = ticket;
                if (current == null) {
                    current = next;
                    worker.execute(next);
                    accepted = true;
                }
            }
        } finally {
            if (!accepted) next.release();
        }
        if (!accepted) reply.accept(ticket, dual ? Wire.WINDOW_NOT_READY : "上一窗口尚未结束");
    }

    private void cancelCurrent() {
        Request old = current;
        current = null;
        old.discard = true;
        if (worker.remove(old)) {
            old.release();
        } else {
            // Never run an author's cancellation listener under a Binder lock.
            new Thread(old.cancel::cancel, "LIM cancel window").start();
        }
    }

    synchronized void close() {
        if (closed) return;
        closed = true;
        if (current != null) cancelCurrent();
        worker.execute(() -> {
            try { processor.close(); }
            catch (Throwable ignored) { /* End of this binding, no remaining client. */ }
        });
    }

    private final class Request implements Runnable {
        final long ticket;
        final CancellationSignal cancel = new CancellationSignal();
        volatile boolean discard;
        int frames, rate;
        long startUs, epoch, deadlineNs;
        SharedMemory input, output;
        float[] parameters;

        Request(long ticket) { this.ticket = ticket; }

        void release() {
            if (input != null) input.close();
            if (output != null) output.close();
        }

        void check() {
            if (discard || (dual && input != null && System.nanoTime() >= deadlineNs)) {
                throw new OperationCanceledException();
            }
            cancel.throwIfCanceled();
        }

        boolean process() throws Exception {
            check();
            if (input == null) {
                if (!prepared) processor.prepare(cancel);
                check();
                prepared = true;
                return true;
            }
            if (!prepared) throw new IllegalStateException("prepare required");
            float[] stereo = new float[2 * frames];
            ByteBuffer read = input.mapReadOnly();
            try {
                read.order(ByteOrder.nativeOrder()).asFloatBuffer().get(stereo);
            } finally {
                SharedMemory.unmap(read);
            }
            Wire.requireFinite(stereo);
            check();
            float[] voice = dual
                    ? processor.separate(stereo, rate, startUs, cancel, parameters, epoch, deadlineNs)
                    : processor.separate(stereo, rate, startUs, cancel);
            check();
            if (dual && voice != null && voice.length == 0) return false;
            if (voice == null || voice.length != stereo.length * (dual ? 2 : 1)) {
                throw new IllegalArgumentException("output length");
            }
            Wire.requireFinite(voice);
            ByteBuffer write = output.mapReadWrite();
            try {
                write.order(ByteOrder.nativeOrder()).asFloatBuffer().put(voice);
            } finally {
                SharedMemory.unmap(write);
            }
            return true;
        }

        @Override public void run() {
            String error = "";
            try {
                if (!process()) error = Wire.WINDOW_SKIPPED;
            } catch (AudioPluginService.WindowNotReadyException notReady) {
                error = Wire.WINDOW_NOT_READY;
            } catch (UnsupportedOperationException unsupported) {
                error = Wire.WINDOW_UNSUPPORTED;
            } catch (OperationCanceledException cancelled) {
                // Explicit host cancellations are discarded below, so an
                // expired dual window can safely yield the following window.
                error = dual ? Wire.WINDOW_NOT_READY : "长窗处理已取消";
            } catch (OutOfMemoryError exhausted) {
                error = "人声处理内存不足";
            } catch (Throwable failure) {
                error = (input == null ? "人声模型准备失败" : "人声窗口处理失败")
                        + " · " + failure.getClass().getSimpleName();
            } finally {
                release();
            }
            synchronized (WindowSession.this) {
                if (closed || discard || current != this) return;
                current = null;
            }
            reply.accept(ticket, error);
        }
    }
}
