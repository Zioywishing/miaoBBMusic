package com.miaobili.lim;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;

/**
 * Narrow, read-only ContentProvider exposing verified update APKs under
 * {@code <filesDir>/native/updates/} via {@code content://} URIs with temporary
 * grant permissions, ensuring compatibility with MIUI/HyperOS and stock AOSP installers.
 */
public final class LimUpdateProvider extends ContentProvider {
    static final String MIME_APK = "application/vnd.android.package-archive";
    private static final String[] DEFAULT_COLUMNS = {
            OpenableColumns.DISPLAY_NAME,
            OpenableColumns.SIZE,
    };

    static Uri uriFor(Context context, String apkName) {
        return new Uri.Builder()
                .scheme("content")
                .authority(context.getPackageName() + ".updateprovider")
                .appendPath(apkName)
                .build();
    }

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public String getType(Uri uri) {
        return MIME_APK;
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection,
                        String[] selectionArgs, String sortOrder) {
        File file;
        try {
            file = resolveApk(uri);
        } catch (FileNotFoundException missing) {
            return new MatrixCursor(projection != null ? projection : DEFAULT_COLUMNS, 0);
        }
        String[] cols = projection != null && projection.length > 0 ? projection : DEFAULT_COLUMNS;
        MatrixCursor cursor = new MatrixCursor(cols, 1);
        Object[] row = new Object[cols.length];
        for (int i = 0; i < cols.length; i++) {
            if (OpenableColumns.DISPLAY_NAME.equals(cols[i])) {
                row[i] = file.getName();
            } else if (OpenableColumns.SIZE.equals(cols[i])) {
                row[i] = file.length();
            }
        }
        cursor.addRow(row);
        return cursor;
    }

    @Override
    public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
        if (!"r".equals(mode)) {
            throw new SecurityException("Read-only provider");
        }
        File file = resolveApk(uri);
        return ParcelFileDescriptor.open(file, ParcelFileDescriptor.MODE_READ_ONLY);
    }

    @Override
    public Uri insert(Uri uri, ContentValues values) {
        throw new UnsupportedOperationException("Read-only provider");
    }

    @Override
    public int delete(Uri uri, String selection, String[] selectionArgs) {
        throw new UnsupportedOperationException("Read-only provider");
    }

    @Override
    public int update(Uri uri, ContentValues values, String selection, String[] selectionArgs) {
        throw new UnsupportedOperationException("Read-only provider");
    }

    private File resolveApk(Uri uri) throws FileNotFoundException {
        Context context = getContext();
        if (context == null || uri == null) {
            throw new FileNotFoundException("Missing context or uri");
        }
        List<String> segments = uri.getPathSegments();
        if (segments == null || segments.size() != 1) {
            throw new FileNotFoundException("Invalid update uri");
        }
        String name = segments.get(0);
        if (!isSafeApkName(name)) {
            throw new FileNotFoundException("Invalid update filename");
        }
        try {
            Path root = context.getFilesDir().toPath().toRealPath()
                    .resolve("native").resolve("updates");
            Path resolved = root.resolve(name).toRealPath();
            if (!resolved.startsWith(root) || !Files.isRegularFile(resolved)) {
                throw new FileNotFoundException("Update file outside allowed directory");
            }
            return resolved.toFile();
        } catch (IOException error) {
            throw new FileNotFoundException("Update file unavailable");
        }
    }

    private static boolean isSafeApkName(String name) {
        if (name == null || name.isEmpty() || name.length() > 160
                || !name.endsWith(".apk") || name.startsWith(".") || name.contains("..")) {
            return false;
        }
        for (int i = 0; i < name.length(); i++) {
            char c = name.charAt(i);
            boolean ok = (c >= 'a' && c <= 'z')
                    || (c >= 'A' && c <= 'Z')
                    || (c >= '0' && c <= '9')
                    || c == '.' || c == '-' || c == '_';
            if (!ok) return false;
        }
        return true;
    }
}
