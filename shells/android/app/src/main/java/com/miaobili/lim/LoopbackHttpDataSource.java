package com.miaobili.lim;

import android.net.Uri;

import androidx.annotation.Nullable;
import androidx.media3.common.C;
import androidx.media3.common.PlaybackException;
import androidx.media3.common.util.UnstableApi;
import androidx.media3.datasource.BaseDataSource;
import androidx.media3.datasource.DataSourceException;
import androidx.media3.datasource.DataSpec;
import androidx.media3.datasource.DefaultHttpDataSource;
import androidx.media3.datasource.HttpDataSource;
import androidx.media3.datasource.HttpUtil;
import androidx.media3.datasource.TransferListener;

import java.io.IOException;
import java.io.InputStream;
import java.io.InterruptedIOException;
import java.net.HttpURLConnection;
import java.net.Proxy;
import java.net.URL;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * HttpDataSource that always connects to the local NativeMediaGateway loopback
 * address (`127.0.0.1` / `localhost` / `::1`) via {@link Proxy#NO_PROXY}, so
 * system/Wi-Fi/VPN HTTP proxies never intercept local media streams, while
 * delegating any non-loopback HTTP(S) URI to Media3's {@link DefaultHttpDataSource}.
 */
@UnstableApi
final class LoopbackHttpDataSource extends BaseDataSource implements HttpDataSource {
    private static final int CONNECT_TIMEOUT_MS = 8_000;
    private static final int READ_TIMEOUT_MS = 15_000;

    static final class Factory implements HttpDataSource.Factory {
        private final DefaultHttpDataSource.Factory fallback = new DefaultHttpDataSource.Factory();
        private final Map<String, String> defaultProperties = new HashMap<>();
        @Nullable private TransferListener transferListener;

        Factory setTransferListener(@Nullable TransferListener listener) {
            this.transferListener = listener;
            this.fallback.setTransferListener(listener);
            return this;
        }

        @Override
        public HttpDataSource.Factory setDefaultRequestProperties(Map<String, String> properties) {
            synchronized (defaultProperties) {
                defaultProperties.clear();
                defaultProperties.putAll(properties);
            }
            fallback.setDefaultRequestProperties(properties);
            return this;
        }

        @Override
        public HttpDataSource createDataSource() {
            Map<String, String> snapshot;
            synchronized (defaultProperties) {
                snapshot = new HashMap<>(defaultProperties);
            }
            LoopbackHttpDataSource source = new LoopbackHttpDataSource(fallback.createDataSource(), snapshot);
            if (transferListener != null) {
                source.addTransferListener(transferListener);
            }
            return source;
        }
    }

    private final DefaultHttpDataSource delegate;
    private final Map<String, String> defaultProperties;
    private final Map<String, String> requestProperties = new HashMap<>();

    @Nullable private DataSpec dataSpec;
    @Nullable private HttpURLConnection connection;
    @Nullable private InputStream inputStream;
    private boolean usingDelegate;
    private boolean opened;
    private int responseCode = -1;
    private long bytesToRead;
    private long bytesRead;

    private LoopbackHttpDataSource(DefaultHttpDataSource delegate, Map<String, String> defaultProperties) {
        super(/* isNetwork= */ true);
        this.delegate = delegate;
        this.defaultProperties = defaultProperties;
    }

    private static boolean isLoopback(@Nullable Uri uri) {
        if (uri == null || !"http".equalsIgnoreCase(uri.getScheme())) {
            return false;
        }
        String host = uri.getHost();
        return "127.0.0.1".equals(host)
                || "localhost".equalsIgnoreCase(host)
                || "::1".equals(host)
                || "[::1]".equals(host);
    }

    @Override
    @Nullable
    public Uri getUri() {
        if (usingDelegate) return delegate.getUri();
        return connection == null ? null : Uri.parse(connection.getURL().toString());
    }

    @Override
    public int getResponseCode() {
        if (usingDelegate) return delegate.getResponseCode();
        return connection == null || responseCode <= 0 ? -1 : responseCode;
    }

    @Override
    public Map<String, List<String>> getResponseHeaders() {
        if (usingDelegate) return delegate.getResponseHeaders();
        if (connection == null) return Collections.emptyMap();
        Map<String, List<String>> raw = connection.getHeaderFields();
        if (raw == null) return Collections.emptyMap();
        Map<String, List<String>> filtered = new HashMap<>();
        for (Map.Entry<String, List<String>> entry : raw.entrySet()) {
            if (entry.getKey() != null) {
                filtered.put(entry.getKey(), entry.getValue());
            }
        }
        return filtered;
    }

    @Override
    public void setRequestProperty(String name, String value) {
        requestProperties.put(name, value);
        delegate.setRequestProperty(name, value);
    }

    @Override
    public void clearRequestProperty(String name) {
        requestProperties.remove(name);
        delegate.clearRequestProperty(name);
    }

    @Override
    public void clearAllRequestProperties() {
        requestProperties.clear();
        delegate.clearAllRequestProperties();
    }

    @Override
    public long open(DataSpec spec) throws HttpDataSourceException {
        if (!isLoopback(spec.uri)) {
            usingDelegate = true;
            return delegate.open(spec);
        }
        usingDelegate = false;
        this.dataSpec = spec;
        bytesRead = 0;
        bytesToRead = 0;
        transferInitializing(spec);

        HttpURLConnection conn;
        String responseMessage;
        try {
            URL url = new URL(spec.uri.toString());
            conn = (HttpURLConnection) url.openConnection(Proxy.NO_PROXY);
            conn.setConnectTimeout(CONNECT_TIMEOUT_MS);
            conn.setReadTimeout(READ_TIMEOUT_MS);
            conn.setInstanceFollowRedirects(false);
            conn.setUseCaches(false);
            conn.setRequestMethod(spec.getHttpMethodString());

            Map<String, String> headers = new HashMap<>(defaultProperties);
            headers.putAll(requestProperties);
            headers.putAll(spec.httpRequestHeaders);
            for (Map.Entry<String, String> entry : headers.entrySet()) {
                conn.setRequestProperty(entry.getKey(), entry.getValue());
            }
            String range = HttpUtil.buildRangeRequestHeader(spec.position, spec.length);
            if (range != null) {
                conn.setRequestProperty("Range", range);
            }
            conn.setRequestProperty("Accept-Encoding", "identity");
            conn.connect();
            this.connection = conn;
            this.responseCode = conn.getResponseCode();
            responseMessage = conn.getResponseMessage();
        } catch (IOException error) {
            closeConnectionQuietly();
            throw HttpDataSourceException.createForIOException(
                    error, spec, HttpDataSourceException.TYPE_OPEN);
        }

        if (responseCode < 200 || responseCode > 299) {
            Map<String, List<String>> headers = getResponseHeaders();
            if (responseCode == 416) {
                long documentSize = HttpUtil.getDocumentSize(conn.getHeaderField("Content-Range"));
                if (spec.position == documentSize) {
                    opened = true;
                    transferStarted(spec);
                    return spec.length != C.LENGTH_UNSET ? spec.length : 0;
                }
            }
            closeConnectionQuietly();
            IOException cause = responseCode == 416
                    ? new DataSourceException(PlaybackException.ERROR_CODE_IO_READ_POSITION_OUT_OF_RANGE)
                    : null;
            throw new InvalidResponseCodeException(
                    responseCode, responseMessage, cause, headers, spec, new byte[0]);
        }

        long bytesToSkip = responseCode == 200 && spec.position != 0 ? spec.position : 0;
        if (spec.length != C.LENGTH_UNSET) {
            bytesToRead = spec.length;
        } else {
            long contentLength = HttpUtil.getContentLength(
                    conn.getHeaderField("Content-Length"),
                    conn.getHeaderField("Content-Range"));
            bytesToRead = contentLength != C.LENGTH_UNSET
                    ? Math.max(0L, contentLength - bytesToSkip)
                    : C.LENGTH_UNSET;
        }

        try {
            inputStream = conn.getInputStream();
            if (bytesToSkip > 0) {
                skipFully(bytesToSkip, spec);
            }
        } catch (IOException error) {
            closeConnectionQuietly();
            if (error instanceof HttpDataSourceException) {
                throw (HttpDataSourceException) error;
            }
            throw new HttpDataSourceException(
                    error, spec, PlaybackException.ERROR_CODE_IO_UNSPECIFIED,
                    HttpDataSourceException.TYPE_OPEN);
        }

        opened = true;
        transferStarted(spec);
        return bytesToRead;
    }

    private void skipFully(long bytesToSkip, DataSpec spec) throws IOException {
        byte[] skipBuffer = new byte[4096];
        long remaining = bytesToSkip;
        while (remaining > 0) {
            if (Thread.currentThread().isInterrupted()) {
                throw new HttpDataSourceException(
                        new InterruptedIOException(), spec,
                        PlaybackException.ERROR_CODE_IO_UNSPECIFIED,
                        HttpDataSourceException.TYPE_OPEN);
            }
            int read = inputStream.read(skipBuffer, 0, (int) Math.min(remaining, skipBuffer.length));
            if (read == -1) {
                throw new HttpDataSourceException(
                        spec, PlaybackException.ERROR_CODE_IO_READ_POSITION_OUT_OF_RANGE,
                        HttpDataSourceException.TYPE_OPEN);
            }
            remaining -= read;
        }
    }

    @Override
    public int read(byte[] buffer, int offset, int readLength) throws HttpDataSourceException {
        if (usingDelegate) {
            return delegate.read(buffer, offset, readLength);
        }
        if (readLength == 0) {
            return 0;
        }
        try {
            if (bytesToRead != C.LENGTH_UNSET) {
                long remaining = bytesToRead - bytesRead;
                if (remaining == 0) {
                    return C.RESULT_END_OF_INPUT;
                }
                readLength = (int) Math.min(readLength, remaining);
            }
            if (inputStream == null) {
                return C.RESULT_END_OF_INPUT;
            }
            int read = inputStream.read(buffer, offset, readLength);
            if (read == -1) {
                return C.RESULT_END_OF_INPUT;
            }
            bytesRead += read;
            bytesTransferred(read);
            return read;
        } catch (IOException error) {
            throw HttpDataSourceException.createForIOException(
                    error, dataSpec, HttpDataSourceException.TYPE_READ);
        }
    }

    @Override
    public void close() throws HttpDataSourceException {
        if (usingDelegate) {
            usingDelegate = false;
            delegate.close();
            return;
        }
        try {
            if (inputStream != null) {
                try {
                    inputStream.close();
                } catch (IOException error) {
                    throw new HttpDataSourceException(
                            error, dataSpec, PlaybackException.ERROR_CODE_IO_UNSPECIFIED,
                            HttpDataSourceException.TYPE_CLOSE);
                }
            }
        } finally {
            inputStream = null;
            closeConnectionQuietly();
            if (opened) {
                opened = false;
                transferEnded();
            }
        }
    }

    private void closeConnectionQuietly() {
        if (connection != null) {
            try {
                connection.disconnect();
            } catch (Exception ignored) {
                // Ignore disconnect failures during cleanup.
            }
            connection = null;
        }
    }
}
