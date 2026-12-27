package com.miaobili.lim;

import android.media.MediaCodec;
import android.media.MediaFormat;
import android.net.Uri;
import android.os.CancellationSignal;

import androidx.media3.common.C;
import androidx.media3.common.DataReader;
import androidx.media3.common.Format;
import androidx.media3.common.MimeTypes;
import androidx.media3.common.util.MediaFormatUtil;
import androidx.media3.common.util.ParsableByteArray;
import androidx.media3.common.util.UnstableApi;
import androidx.media3.exoplayer.source.BundledExtractorsAdapter;
import androidx.media3.extractor.DefaultExtractorsFactory;
import androidx.media3.extractor.DiscardingTrackOutput;
import androidx.media3.extractor.Extractor;
import androidx.media3.extractor.ExtractorOutput;
import androidx.media3.extractor.PositionHolder;
import androidx.media3.extractor.SeekMap;
import androidx.media3.extractor.SeekPoint;
import androidx.media3.extractor.TrackOutput;

import java.io.BufferedInputStream;
import java.io.EOFException;
import java.io.IOException;
import java.net.HttpURLConnection;
import java.net.Proxy;
import java.net.URL;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.ArrayDeque;
import java.util.Arrays;

/**
 * Independent pull decoder, used only on the separation worker. Use the same
 * progressive extractors as the player so MP4 edit lists, fragment timestamps
 * and seek points agree. Only compressed access units reach MediaCodec.
 */
@UnstableApi
final class StemDecoder implements AutoCloseable, ExtractorOutput, TrackOutput, DataReader {
    private static final int MAX_PACKET = 1024 * 1024;
    private final CancellationSignal cancel;
    private final URL url;
    private final BundledExtractorsAdapter extractor =
            new BundledExtractorsAdapter(new DefaultExtractorsFactory());
    private final PositionHolder holder = new PositionHolder();
    private final TrackOutput discard = new DiscardingTrackOutput();
    private volatile HttpURLConnection connection;
    private BufferedInputStream input;
    private long bytePosition, length = -1;
    private SeekMap index;
    private int audioId = -1;
    private Format format;
    private boolean noMoreSamples;
    private final ArrayDeque<Packet> packets = new ArrayDeque<>();
    private byte[] staging = new byte[16384];
    private int staged, queuedBytes;
    private MediaCodec codec;
    private final MediaCodec.BufferInfo info = new MediaCodec.BufferInfo();
    private boolean inputEnded, outputEnded;
    private int channels, encoding;
    private final long targetUs;
    private float[] chunk = new float[8192];
    private long chunkStart;
    private int chunkFrames;
    private float[] tail;
    private int overlap;
    int rate;
    long startFrame, endFrame;

    StemDecoder(String address, long targetUs, CancellationSignal cancel) throws IOException {
        // NativeMediaGateway issues opaque loopback tokens for both local files
        // and remote streams. Never accept another origin, path or redirect.
        if (!address.matches("http://127\\.0\\.0\\.1:[0-9]{1,5}/media/[0-9a-fA-F]{32}")) {
            throw new IOException();
        }
        url = new URL(address);
        this.targetUs = Math.max(0, targetUs);
        this.cancel = cancel;
    }

    private void connect(long position) throws IOException {
        disconnect();
        cancel.throwIfCanceled();
        HttpURLConnection http = (HttpURLConnection) url.openConnection(Proxy.NO_PROXY);
        connection = http;
        http.setConnectTimeout(4000);
        http.setReadTimeout(6000);
        http.setInstanceFollowRedirects(false);
        http.setUseCaches(false);
        http.setRequestProperty("Accept-Encoding", "identity");
        if (position > 0) http.setRequestProperty("Range", "bytes=" + position + "-");
        int status = http.getResponseCode();
        if (status == 206) {
            String range = http.getHeaderField("Content-Range");
            if (range == null || !range.startsWith("bytes " + position + "-")) throw new IOException();
            int slash = range.lastIndexOf('/');
            if (slash > 0 && !range.endsWith("*")) length = Long.parseLong(range.substring(slash + 1));
        } else if (status == 200 && position == 0) {
            length = http.getContentLengthLong();
        } else {
            throw new IOException();
        }
        cancel.throwIfCanceled();
        bytePosition = position;
        input = new BufferedInputStream(http.getInputStream(), 64 * 1024);
    }

    private void openAt(long position) throws IOException {
        connect(position);
        extractor.init(this, Uri.parse(url.toString()), connection.getHeaderFields(),
                position, length, this);
    }

    @Override public int read(byte[] buffer, int offset, int size) throws IOException {
        cancel.throwIfCanceled();
        if (size == 0) return 0;
        if (length >= 0 && bytePosition >= length) return C.RESULT_END_OF_INPUT;
        int count;
        try {
            count = input.read(buffer, offset, size);
            if (count < 0 && length > bytePosition) throw new EOFException();
        } catch (IOException idleConnection) {
            // A paused track may have outlived its HTTP connection. Resume at
            // the reader position, including bytes already peeked by Media3.
            connect(bytePosition);
            count = input.read(buffer, offset, size);
        }
        if (count > 0) bytePosition += count;
        return count;
    }

    @Override public TrackOutput track(int id, int type) {
        if (type != C.TRACK_TYPE_AUDIO) return discard;
        if (audioId == -1) audioId = id;
        // A mux with alternate languages cannot safely be matched by order.
        if (audioId != id) throw new UnsupportedOperationException();
        return this;
    }

    @Override public void endTracks() {
        if (audioId == -1) throw new UnsupportedOperationException();
    }

    @Override public void seekMap(SeekMap map) { index = map; }

    @Override public void format(Format format) {
        if (format.drmInitData != null || (this.format != null
                && !format.sampleMimeType.equals(this.format.sampleMimeType))) {
            throw new UnsupportedOperationException();
        }
        this.format = format;
    }

    private void reserve(int size, int part) {
        if (part != SAMPLE_DATA_PART_MAIN || size < 0 || size > MAX_PACKET - staged) {
            throw new UnsupportedOperationException();
        }
        if (staged + size > staging.length) {
            staging = Arrays.copyOf(staging,
                    Math.min(MAX_PACKET, Math.max(staging.length * 2, staged + size)));
        }
    }

    @Override public int sampleData(DataReader data, int size, boolean allowEnd, int part)
            throws IOException {
        reserve(size, part);
        int count = data.read(staging, staged, size);
        if (count < 0 && !allowEnd) throw new EOFException();
        if (count > 0) staged += count;
        return count;
    }

    @Override public void sampleData(ParsableByteArray data, int size, int part) {
        reserve(size, part);
        data.readBytes(staging, staged, size);
        staged += size;
    }

    private static final class Packet {
        final long pts;
        final byte[] data;
        Packet(long pts, byte[] data) { this.pts = pts; this.data = data; }
    }

    @Override public void sampleMetadata(long pts, int flags, int size, int offset, CryptoData crypto) {
        if (crypto != null || (flags & C.BUFFER_FLAG_ENCRYPTED) != 0 || offset < 0 || size < 0
                || size > staged - offset || queuedBytes + size > MAX_PACKET || packets.size() >= 32) {
            throw new UnsupportedOperationException();
        }
        int end = staged - offset;
        if (size > 0) {
            packets.add(new Packet(pts, Arrays.copyOfRange(staging, end - size, end)));
            queuedBytes += size;
        }
        System.arraycopy(staging, end, staging, 0, offset);
        staged = offset;
    }

    private void fill() throws IOException {
        while (packets.isEmpty() && !noMoreSamples) {
            cancel.throwIfCanceled();
            int result = extractor.read(holder);
            if (result == Extractor.RESULT_SEEK) openAt(holder.position);
            else if (result == Extractor.RESULT_END_OF_INPUT) noMoreSamples = true;
        }
    }

    private Packet take() throws IOException {
        fill();
        Packet next = packets.pollFirst();
        if (next != null) queuedBytes -= next.data.length;
        return next;
    }

    private void begin() throws IOException {
        openAt(0);
        fill();
        if (format == null || format.sampleMimeType == null) throw new UnsupportedOperationException();
        // A short pre-roll restores AAC filter state after a random access.
        long seekUs = Math.max(0, targetUs - 400_000);
        if (seekUs > 0 && index != null && index.isSeekable()) {
            SeekPoint point = index.getSeekPoints(seekUs).first;
            if (point.position > 0) {
                packets.clear();
                staged = queuedBytes = 0;
                noMoreSamples = false;
                openAt(point.position);
                extractor.seek(point.position, seekUs);
            }
        }
        if (MimeTypes.AUDIO_RAW.equals(format.sampleMimeType)) {
            outputFormat(format.sampleRate, format.channelCount, format.pcmEncoding);
            return;
        }
        MediaFormat media = MediaFormat.createAudioFormat(format.sampleMimeType,
                format.sampleRate, format.channelCount);
        MediaFormatUtil.setCsdBuffers(media, format.initializationData);
        if (format.maxInputSize > 0 && format.maxInputSize <= MAX_PACKET) {
            media.setInteger(MediaFormat.KEY_MAX_INPUT_SIZE, format.maxInputSize);
        }
        codec = MediaCodec.createDecoderByType(format.sampleMimeType);
        codec.configure(media, null, null, 0);
        codec.start();
    }

    private void outputFormat(int sampleRate, int count, int pcm) {
        if (!StemMix.supported(sampleRate, count) || (rate != 0 && rate != sampleRate)
                || (pcm != C.ENCODING_PCM_16BIT && pcm != C.ENCODING_PCM_FLOAT)) {
            throw new UnsupportedOperationException();
        }
        rate = sampleRate;
        channels = count;
        encoding = pcm;
    }

    private void decodePcm(ByteBuffer data, long pts) {
        data.order(ByteOrder.LITTLE_ENDIAN);
        boolean floats = encoding == C.ENCODING_PCM_FLOAT;
        if (rate == 0 || data.remaining() > MAX_PACKET) throw new UnsupportedOperationException();
        chunkFrames = data.remaining() / ((floats ? 4 : 2) * channels);
        if (chunk.length < chunkFrames * 2) chunk = new float[chunkFrames * 2];
        chunkStart = StemMix.frame(pts, rate);
        for (int i = 0; i < chunkFrames * 2; i += 2) {
            float l = floats ? data.getFloat() : data.getShort() / 32768f;
            float r = channels == 1 ? l : floats ? data.getFloat() : data.getShort() / 32768f;
            chunk[i] = Float.isFinite(l) ? l : 0;
            chunk[i + 1] = Float.isFinite(r) ? r : 0;
        }
    }

    private boolean decode() throws IOException {
        chunkFrames = 0;
        long started = System.nanoTime();
        while (!outputEnded && chunkFrames == 0) {
            cancel.throwIfCanceled();
            if (System.nanoTime() - started > 12_000_000_000L) throw new IOException();
            if (codec == null) {
                Packet packet = take();
                if (packet == null) return false;
                decodePcm(ByteBuffer.wrap(packet.data), packet.pts);
                continue;
            }
            boolean fed = false;
            if (!inputEnded) {
                int i = codec.dequeueInputBuffer(0);
                if (i >= 0) {
                    Packet packet = take();
                    if (packet == null) {
                        inputEnded = true;
                        codec.queueInputBuffer(i, 0, 0, 0, MediaCodec.BUFFER_FLAG_END_OF_STREAM);
                    } else {
                        ByteBuffer buffer = codec.getInputBuffer(i);
                        buffer.clear();
                        buffer.put(packet.data);
                        codec.queueInputBuffer(i, 0, packet.data.length, packet.pts, 0);
                    }
                    fed = true;
                }
            }
            int i = codec.dequeueOutputBuffer(info, fed ? 0 : 5000);
            if (i == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED) {
                MediaFormat out = codec.getOutputFormat();
                outputFormat(out.getInteger(MediaFormat.KEY_SAMPLE_RATE),
                        out.getInteger(MediaFormat.KEY_CHANNEL_COUNT),
                        out.containsKey(MediaFormat.KEY_PCM_ENCODING)
                                ? out.getInteger(MediaFormat.KEY_PCM_ENCODING) : C.ENCODING_PCM_16BIT);
            } else if (i >= 0) {
                try {
                    outputEnded = (info.flags & MediaCodec.BUFFER_FLAG_END_OF_STREAM) != 0;
                    if (info.size > 0 && (info.flags & MediaCodec.BUFFER_FLAG_CODEC_CONFIG) == 0) {
                        ByteBuffer buffer = codec.getOutputBuffer(i);
                        buffer.position(info.offset);
                        buffer.limit(info.offset + info.size);
                        decodePcm(buffer, info.presentationTimeUs);
                    }
                } finally {
                    codec.releaseOutputBuffer(i, false);
                }
            }
        }
        return chunkFrames != 0;
    }

    /** Read a contiguous 5.78 s window. Keep the overlap and any partial codec
     * output in the decoder, independent of the arrays handed to the extension. */
    float[] next() throws IOException {
        if (tail == null) {
            begin();
            if (!decode()) return null;
            startFrame = Math.max(chunkStart, StemMix.frame(targetUs, rate));
            // Never decode an unindexed file from the beginning for a distant seek.
            if (startFrame - chunkStart > 30L * rate) throw new UnsupportedOperationException();
            tail = new float[(rate / 5) * 2];
        } else {
            startFrame = endFrame - overlap;
        }
        int capacity = rate * 578 / 100;
        float[] samples = new float[capacity * 2];
        if (overlap > 0) System.arraycopy(tail, 0, samples, 0, overlap * 2);
        int written = overlap;
        while (written < capacity) {
            cancel.throwIfCanceled();
            long cursor = startFrame + written;
            if (chunkStart + chunkFrames <= cursor) {
                if (!decode()) break;
                continue;
            }
            long delta = chunkStart - cursor;
            if (delta > rate / 4) throw new IOException();
            if (delta > 0) {
                written += Math.min(capacity - written, (int) delta);
                continue;
            }
            int from = (int) -delta;
            int count = Math.min(capacity - written, chunkFrames - from);
            System.arraycopy(chunk, from * 2, samples, written * 2, count * 2);
            written += count;
        }
        if (written == overlap) return null;
        endFrame = startFrame + written;
        overlap = Math.min(written, rate / 5);
        System.arraycopy(samples, (written - overlap) * 2, tail, 0, overlap * 2);
        return written == capacity ? samples : Arrays.copyOf(samples, written * 2);
    }

    // Invoked only on a cancellation worker. Unblock a pending read without
    // racing MediaCodec or extractor teardown on the decoding thread.
    void abort() {
        HttpURLConnection http = connection;
        if (http != null) http.disconnect();
    }

    private void disconnect() {
        abort();
        connection = null;
        if (input != null) {
            try { input.close(); } catch (IOException ignored) {}
            input = null;
        }
    }

    @Override public void close() {
        try {
            if (codec != null) codec.release();
        } finally {
            try {
                extractor.release();
            } finally {
                disconnect();
            }
        }
    }
}
