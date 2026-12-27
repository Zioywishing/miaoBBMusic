package com.miaobili.lim;

import android.app.Activity;
import android.content.ContentResolver;
import android.content.Context;
import android.content.Intent;
import android.content.res.AssetFileDescriptor;
import android.database.Cursor;
import android.net.Uri;
import android.os.CancellationSignal;
import android.os.Handler;
import android.os.Looper;
import android.provider.OpenableColumns;
import android.util.JsonReader;
import android.util.JsonToken;

import java.io.BufferedReader;
import java.io.DataInputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.InputStreamReader;
import java.io.OutputStream;
import java.lang.ref.WeakReference;
import java.nio.charset.StandardCharsets;
import java.nio.file.FileAlreadyExistsException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Locale;
import java.util.concurrent.Executor;
import java.util.concurrent.Executors;
import java.util.regex.Pattern;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/** One foreground SAF request per Activity. Provider I/O never runs on the LIM looper. */
final class LimDocuments {
    private static final int MIB = 1024 * 1024;
    private static final Executor IO = Executors.newCachedThreadPool();
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static final Pattern LRC_TIME = Pattern.compile("\\[[0-9]{1,3}:[0-5][0-9](?:[.:][0-9]{1,3})?\\]");
    private static final String SRT_CLOCK = "[0-9]{1,2}:[0-5][0-9]:[0-5][0-9][.,][0-9]{3}";
    private static final Pattern SRT_TIME = Pattern.compile(SRT_CLOCK + "\\s*-->\\s*" + SRT_CLOCK);
    private static final Pattern LABEL = Pattern.compile("[\\p{L}\\p{M}\\p{N} _.,+()（）\\[\\]【】《》-]{1,80}");
    private static int nextCode;

    // A blocked provider must not retain an Activity that has been destroyed.
    private final WeakReference<MainActivity> owner;
    private Request pending;
    private boolean closed;

    private static final class Request {
        // Android routes by a 16-bit code. Never truncate the caller's 64-bit ID.
        final int code = 0x4000 | (nextCode++ & 0x3fff);
        final long id;
        final String kind;
        final String source;
        final CancellationSignal signal = new CancellationSignal();
        boolean answered;

        Request(long id, String kind, String source) {
            this.id = id;
            this.kind = kind;
            this.source = source;
        }
    }

    LimDocuments(MainActivity activity) {
        owner = new WeakReference<>(activity);
    }

    // These methods are called by android_documents.rs only for explicit user actions.
    // Null means a result will follow. A synchronous rejection has no callback.
    String open(long id, String kind) {
        switch (kind) {
            case "plugin": kind = "mbplugin"; break;
            case "subtitle": kind = "lyrics"; break;
            case "controller": case "mbplugin": case "json": case "lyrics": case "lrc": case "srt": break;
            default: return "不支持此导入格式";
        }
        // Providers disagree on the MIME types of .mbplugin, .lrc and .srt.
        // Check the selected document's actual suffix and contents in the worker.
        return launch(new Request(id, kind, null), new Intent(Intent.ACTION_OPEN_DOCUMENT)
                .setType("*/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, false));
    }

    String save(long id, String path, String name) {
        String kind = extension(name);
        if (name.contains("/") || name.contains("\\") || name.indexOf('\0') >= 0
                || name.contains("\r") || name.contains("\n") || !name.equals(name.trim())
                || !new File(path).isAbsolute()) return "导出文件名或路径无效";
        String type;
        switch (kind) {
            case "json": type = "application/json"; break;
            case "png": type = "image/png"; break;
            case "m3u8": type = "application/vnd.apple.mpegurl"; break;
            // text/plain can cause DocumentsUI to append .txt to .lrc.
            case "txt": type = "text/plain"; break;
            case "srt": case "vtt": case "lrc": type = "application/octet-stream"; break;
            default: return "仅支持另存为 JSON、M3U8、LRC 或 PNG";
        }
        return launch(new Request(id, kind, path), new Intent(Intent.ACTION_CREATE_DOCUMENT)
                .setType(type).putExtra(Intent.EXTRA_TITLE, name));
    }

    private String launch(Request request, Intent intent) {
        MainActivity activity = owner.get();
        if (closed || activity == null || activity.isFinishing() || activity.isDestroyed()) {
            return "当前界面已关闭";
        }
        if (pending != null) return "请先完成当前文件操作";
        intent.addCategory(Intent.CATEGORY_OPENABLE).putExtra(Intent.EXTRA_LOCAL_ONLY, true);
        pending = request;
        try {
            activity.startActivityForResult(intent, request.code);
            return null;
        } catch (RuntimeException failure) {
            pending = null;
            return "无法打开系统文件选择器";
        }
    }

    boolean onActivityResult(int code, int result, Intent data) {
        Request request = pending;
        if (request == null || request.code != code) return false;
        if (request.answered) return true;
        request.answered = true;
        MainActivity activity = owner.get();
        if (closed || activity == null || activity.isFinishing() || activity.isDestroyed()) {
            close();
            return true;
        }
        if (result == Activity.RESULT_CANCELED) {
            MAIN.post(() -> finish(request, null, null));
            return true;
        }
        Uri uri = data == null ? null : data.getData();
        if (result != Activity.RESULT_OK || data == null || uri == null
                || !ContentResolver.SCHEME_CONTENT.equals(uri.getScheme())
                || uri.getAuthority() == null || uri.getAuthority().isEmpty()
                || (data.getClipData() != null && data.getClipData().getItemCount() > 1)) {
            MAIN.post(() -> finish(request, null, "请选择一个设备上的可读写文档"));
            return true;
        }
        Context app = activity.getApplicationContext();
        IO.execute(() -> transfer(app, request, uri));
        return true;
    }

    void close() {
        closed = true;
        Request request = pending;
        pending = null;
        // Cancellation can involve a synchronous call to the provider.
        if (request != null && request.answered) IO.execute(request.signal::cancel);
    }

    private static native boolean nativeResult(MainActivity activity, long id, String path, String error);

    private void finish(Request request, String path, String error) {
        MainActivity activity = owner.get();
        boolean delivered = false;
        try {
            if (pending != request) return;
            pending = null;
            if (!closed && activity != null && !activity.isDestroyed() && !activity.isFinishing()) {
                delivered = nativeResult(activity, request.id, path, error);
            }
        } finally {
            if (!delivered && request.source == null && path != null) {
                IO.execute(() -> discard(new File(path)));
            }
        }
    }

    // A provider exception can contain a URI, a grant token or a private path.
    // Only our own messages cross into the UI.
    private static final class Rejected extends IOException {
        private static final long serialVersionUID = 1L;

        Rejected(String message) { super(message); }
    }

    private void transfer(Context app, Request request, Uri uri) {
        try {
            String path = request.source == null
                    ? readDocument(app, request, uri) : writeDocument(app, request, uri);
            if (!MAIN.post(() -> finish(request, path, null)) && request.source == null) {
                discard(new File(path));
            }
        } catch (Rejected error) {
            MAIN.post(() -> finish(request, null, error.getMessage()));
        } catch (IOException | RuntimeException error) {
            String message = request.source == null
                    ? "无法读取文档，请检查文件和剩余空间后重试" : "另存失败，请检查目标位置和剩余空间";
            MAIN.post(() -> finish(request, null, message));
        }
    }

    private static String extension(String name) {
        if (name == null) return "";
        int dot = name.lastIndexOf('.');
        return dot <= 0 ? "" : name.substring(dot + 1).toLowerCase(Locale.ROOT);
    }

    private static void discard(File file) {
        try {
            Files.deleteIfExists(file.toPath());
        } catch (IOException ignored) {
            // Only abandoned imports in the private cache reach this path.
        }
    }

    private static AssetFileDescriptor handle(ContentResolver resolver, Uri uri, String mode,
                                              CancellationSignal signal) throws IOException {
        signal.throwIfCanceled();
        AssetFileDescriptor fd = resolver.openAssetFileDescriptor(uri, mode, signal);
        if (fd == null) throw new IOException();
        // The provider's cancellation signal covers opening the file. Once
        // open, close the descriptor too so an abandoned pipe can wake up.
        signal.setOnCancelListener(() -> {
            try {
                fd.close();
            } catch (IOException ignored) {
                // The copying thread may have closed it first.
            }
        });
        return fd;
    }

    private static File temporary(File cache, String name, String kind) throws IOException {
        // The subtitle importer uses the stem as its label when the file has
        // no title tag. Only an ordinary, single-component label may survive.
        if ("lrc".equals(kind) || "srt".equals(kind)) {
            String label = name.substring(0, name.lastIndexOf('.')).trim();
            if (LABEL.matcher(label).matches() && !label.startsWith(".")
                    && label.getBytes(StandardCharsets.UTF_8).length <= 240) {
                Path folder = Files.createDirectories(cache.toPath().resolve("lim-subtitles"));
                if (!Files.isSymbolicLink(folder)) {
                    try {
                        return Files.createFile(folder.resolve(label + "." + kind)).toFile();
                    } catch (FileAlreadyExistsException occupied) {
                        // An older request may still own that file.
                    }
                }
            }
        }
        return File.createTempFile("lim-import-", "." + kind, cache);
    }

    private static String readDocument(Context app, Request request, Uri uri) throws IOException {
        ContentResolver resolver = app.getContentResolver();
        String name;
        long declared = -1;
        String[] fields = {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
        try (Cursor cursor = resolver.query(uri, fields, null, null, null, request.signal)) {
            if (cursor == null || !cursor.moveToFirst()) throw new Rejected("无法读取文档信息");
            int column = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME);
            name = column < 0 ? null : cursor.getString(column);
            int size = cursor.getColumnIndex(OpenableColumns.SIZE);
            if (size >= 0 && !cursor.isNull(size)) declared = cursor.getLong(size);
        }
        String kind = extension(name);
        if ("controller".equals(request.kind)) {
            if (!("json".equals(kind) || "txt".equals(kind) || "srt".equals(kind)
                    || "vtt".equals(kind) || "lrc".equals(kind)))
                throw new Rejected("请选择 JSON、TXT、LRC、SRT 或 VTT 文件");
        } else if ("lyrics".equals(request.kind)) {
            if (!"lrc".equals(kind) && !"srt".equals(kind)) throw new Rejected("请选择 .lrc 或 .srt 字幕文件");
        } else if (!request.kind.equals(kind)) {
            throw new Rejected("请选择 ." + request.kind + " 文件");
        }
        // Match the host's backup and subtitle limits. Model plugins may be much larger.
        int limit = "controller".equals(request.kind) ? 32768 : ("mbplugin".equals(kind) ? 256 : "json".equals(kind) ? 5 : 1) * MIB;
        if (declared > limit) throw tooLarge(limit);
        request.signal.throwIfCanceled();
        File cache = app.getCacheDir();
        if (cache == null) throw new IOException();
        File file = temporary(cache, name, kind);
        boolean ready = false;
        try {
            try (AssetFileDescriptor fd = handle(resolver, uri, "r", request.signal);
                 InputStream input = fd.createInputStream();
                 OutputStream output = Files.newOutputStream(file.toPath())) {
                copy(input, output, limit, declared, request.signal);
            }
            request.signal.throwIfCanceled();
            validate(file.toPath(), kind);
            ready = true;
            return file.getAbsolutePath();
        } finally {
            if (!ready) discard(file);
        }
    }

    private static String writeDocument(Context app, Request request, Uri uri) throws IOException {
        Path file = new File(request.source).toPath().toRealPath();
        if ((!file.startsWith(app.getFilesDir().toPath().toRealPath())
                && !file.startsWith(app.getCacheDir().toPath().toRealPath()))
                || !Files.isRegularFile(file)) {
            throw new Rejected("仅支持导出应用内生成的文件");
        }
        int limit = ("png".equals(request.kind) ? 64 : 16) * MIB;
        long size = Files.size(file);
        if (size > limit) throw tooLarge(limit);
        validate(file, request.kind);
        try (InputStream input = Files.newInputStream(file);
             AssetFileDescriptor fd = handle(app.getContentResolver(), uri, "wt", request.signal);
             OutputStream output = fd.createOutputStream()) {
            copy(input, output, limit, size, request.signal);
        }
        return request.source;
    }

    private static Rejected tooLarge(int limit) {
        return new Rejected("文件不能超过 " + limit / MIB + " MiB");
    }

    // A provider can omit SIZE, report a stale value, or stream through a pipe.
    private static void copy(InputStream input, OutputStream output, int limit, long declared,
                             CancellationSignal signal) throws IOException {
        byte[] buffer = new byte[32 * 1024];
        int total = 0;
        while (true) {
            signal.throwIfCanceled();
            int count = input.read(buffer, 0, Math.min(buffer.length, limit - total + 1));
            if (count < 0) break;
            if (count == 0) throw new IOException();
            total += count;
            if (total > limit) throw tooLarge(limit);
            signal.throwIfCanceled();
            output.write(buffer, 0, count);
        }
        if (total == 0) throw new Rejected("文件内容为空");
        if (declared > 0 && total != declared) throw new Rejected("文件大小发生变化，请重试");
        output.flush();
    }

    // Verify the container without extracting plugin entries or decoding an
    // image. NativeHost remains responsible for schema, plugin and cue checks.
    private static void validate(Path file, String kind) throws IOException {
        Rejected invalid = new Rejected("文件内容与 ." + kind + " 格式不符");
        if ("mbplugin".equals(kind)) {
            try (ZipFile archive = new ZipFile(file.toFile())) {
                ZipEntry manifest = archive.getEntry("manifest.json");
                if (manifest == null || manifest.isDirectory() || manifest.getSize() <= 0
                        || manifest.getSize() > MIB) throw invalid;
            } catch (java.util.zip.ZipException error) {
                throw invalid;
            }
            return;
        }
        if ("png".equals(kind)) {
            try (DataInputStream data = new DataInputStream(Files.newInputStream(file))) {
                if (data.readLong() != 0x89504e470d0a1a0aL || data.readInt() != 13
                        || data.readInt() != 0x49484452) throw invalid;
            }
            return;
        }
        try (BufferedReader text = new BufferedReader(new InputStreamReader(
                Files.newInputStream(file), StandardCharsets.UTF_8.newDecoder()))) {
            if ("json".equals(kind)) {
                try (JsonReader reader = new JsonReader(text)) {
                    JsonToken first = reader.peek();
                    if (first != JsonToken.BEGIN_OBJECT && first != JsonToken.BEGIN_ARRAY) throw invalid;
                    reader.skipValue();
                    if (reader.peek() != JsonToken.END_DOCUMENT) throw invalid;
                }
                return;
            }
            if ("m3u8".equals(kind)) {
                if (!"#EXTM3U".equals(text.readLine())) throw invalid;
                return;
            }
            if ("txt".equals(kind) || "vtt".equals(kind)) {
                String first = text.readLine();
                if (first == null || first.indexOf('\0') >= 0
                        || "vtt".equals(kind) && !first.replace("\uFEFF","").startsWith("WEBVTT")) throw invalid;
                String rest;
                while ((rest = text.readLine()) != null) if (rest.indexOf('\0') >= 0) throw invalid;
                return;
            }
            Pattern time = "lrc".equals(kind) ? LRC_TIME : SRT_TIME;
            boolean timestamp = false;
            String line;
            while ((line = text.readLine()) != null) {
                if (line.indexOf('\0') >= 0) throw invalid;
                if (!timestamp) timestamp = time.matcher(line).find();
            }
            if (!timestamp) throw invalid;
        } catch (java.nio.charset.CharacterCodingException error) {
            throw new Rejected("请使用 UTF-8 编码的文本文件");
        } catch (android.util.MalformedJsonException | java.io.EOFException error) {
            throw invalid;
        }
    }
}
