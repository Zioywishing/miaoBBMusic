package com.miaobili.lim;

import android.util.Log;

import org.json.JSONObject;

import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.channels.FileChannel;
import java.nio.charset.StandardCharsets;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.nio.file.StandardOpenOption;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.List;
import java.util.regex.Pattern;

/**
 * One state file per ID. Each switch publishes the active, fallback and APK
 * references together. Unreferenced files are never discoverable or executable.
 * The main process is the sole writer. The plugin service only reads a snapshot.
 */
final class MbxStore {
    static final Pattern ID = Pattern.compile("[a-zA-Z0-9][a-zA-Z0-9._-]{0,95}");
    static final Pattern SHA = Pattern.compile("[a-f0-9]{64}");
    private static final String STATE = "state.json";
    private final Path root, cache;

    MbxStore(Path noBackup, Path cacheDir) {
        root = noBackup.resolve("mbx2");
        cache = cacheDir.resolve("mbx");
    }

    static final class Ref {
        final String revision, content, signer;
        final long size;

        Ref(String revision, String content, String signer, long size) throws IOException {
            if (!SHA.matcher(revision).matches() || !SHA.matcher(content).matches()
                    || !(signer.isEmpty() || SHA.matcher(signer).matches())
                    || size < 1 || size > MbxStoreArchive.LIMIT) throw new IOException("插件版本记录损坏");
            this.revision = revision;
            this.content = content;
            this.signer = signer;
            this.size = size;
        }

        JSONObject json() throws Exception {
            return new JSONObject().put("revision", revision).put("content", content)
                    .put("signer", signer).put("size", size);
        }

        static Ref parse(JSONObject data, String key) throws Exception {
            if (!data.has(key)) return null;
            JSONObject ref = data.getJSONObject(key);
            return new Ref(ref.getString("revision"), ref.getString("content"),
                    ref.getString("signer"), ref.getLong("size"));
        }

        void verify(MbxStoreArchive.Integrity integrity) throws IOException {
            if (!content.equals(integrity.content) || !signer.equals(integrity.signer))
                throw new IOException("插件完整性校验未通过");
        }

        boolean same(Ref other) {
            return other != null && other.revision.equals(revision);
        }
    }

    static final class Slot {
        final Ref active, previous, builtin;

        Slot(Ref active, Ref previous, Ref builtin) {
            this.active = active;
            this.previous = active.same(previous) ? null : previous;
            this.builtin = builtin;
        }

        Ref revision(String value) {
            if (active.revision.equals(value)) return active;
            if (previous != null && previous.revision.equals(value)) return previous;
            return builtin != null && builtin.revision.equals(value) ? builtin : null;
        }

        boolean bundled() { return active.same(builtin); }

        Slot update(Ref ref) {
            if (active.same(ref)) return this;
            return new Slot(ref, active, builtin);
        }

        Slot fallback() {
            if (previous != null) return new Slot(previous, builtin, builtin);
            if (builtin != null && !bundled()) return new Slot(builtin, null, builtin);
            return null;
        }

        JSONObject json() throws Exception {
            JSONObject state = new JSONObject().put("active", active.json());
            if (previous != null) state.put("previous", previous.json());
            if (builtin != null) state.put("builtin", builtin.json());
            return state;
        }
    }

    Path stage() throws IOException {
        return Files.createTempDirectory(Files.createDirectories(root), ".stage-");
    }

    void cleanStaging() throws IOException {
        if (!Files.isDirectory(root)) return;
        try (DirectoryStream<Path> paths = Files.newDirectoryStream(root, ".stage-*")) {
            for (Path path : paths) {
                Path tomb = path.resolve("removed");
                if (Files.isDirectory(tomb, LinkOption.NOFOLLOW_LINKS)) clean(tomb, null);
                deleteTree(path);
            }
        }
    }

    Path folder(String id) throws IOException {
        if (id == null || !ID.matcher(id).matches()) throw new IOException("插件标识无效");
        Path dir = root.resolve("packages").resolve(id);
        if (Files.isSymbolicLink(dir)) throw new IOException("插件目录无效");
        return dir;
    }

    List<String> ids() throws IOException {
        Path packages = root.resolve("packages");
        List<String> result = new ArrayList<>();
        if (!Files.isDirectory(packages)) return result;
        try (DirectoryStream<Path> dirs = Files.newDirectoryStream(packages)) {
            for (Path p : dirs) {
                String name = p.getFileName().toString();
                if (ID.matcher(name).matches() && Files.isDirectory(p, LinkOption.NOFOLLOW_LINKS)
                        && Files.isRegularFile(p.resolve(STATE), LinkOption.NOFOLLOW_LINKS)) result.add(name);
            }
        }
        Collections.sort(result);
        return result;
    }

    Slot read(String id) throws Exception {
        Path pointer = folder(id).resolve(STATE);
        if (!Files.exists(pointer, LinkOption.NOFOLLOW_LINKS)) return null;
        JSONObject data = ExtensionCatalog.object(MbxStoreArchive.text(pointer, 4096), 4096);
        Ref active = Ref.parse(data, "active");
        if (active == null) throw new IOException("缺少插件活动版本");
        return new Slot(active, Ref.parse(data, "previous"), Ref.parse(data, "builtin"));
    }

    // Move immutable content first. If publishing the pointer fails, the old
    // pointer still names a complete directory and the orphan can be collected.
    void promote(String id, Ref ref, Path stage, Slot next) throws Exception {
        Path dir = Files.createDirectories(folder(id));
        Path dst = dir.resolve(ref.revision);
        if (Files.exists(dst, LinkOption.NOFOLLOW_LINKS)) {
            try {
                ref.verify(MbxStoreArchive.verify(dst));
            } catch (Exception damaged) {
                // This digest has a damaged copy. Keep it until its replacement
                // has been fully verified and is ready for an atomic rename.
                if (Thread.currentThread().isInterrupted()) throw damaged;
                Path old = Files.createTempDirectory(root, ".stage-quarantine-").resolve("old");
                Files.move(dst, old, StandardCopyOption.ATOMIC_MOVE);
                try {
                    Files.move(stage, dst, StandardCopyOption.ATOMIC_MOVE);
                } catch (IOException failed) {
                    Files.move(old, dst, StandardCopyOption.ATOMIC_MOVE);
                    throw failed;
                }
                deleteTree(old.getParent());
            }
        } else {
            Files.move(stage, dst, StandardCopyOption.ATOMIC_MOVE);
        }
        publish(id, next);
    }

    void publish(String id, Slot next) throws Exception {
        Path dir = folder(id);
        if (next == null) {
            // Hide the entire slot atomically even if content cleanup is interrupted.
            Path tomb = Files.createTempDirectory(root, ".stage-remove-").resolve("removed");
            Files.move(dir, tomb, StandardCopyOption.ATOMIC_MOVE);
            try {
                clean(tomb, null);
                deleteTree(tomb.getParent());
            } catch (IOException unavailable) {
                Log.w("MBX.Store", "deferred removal cleanup");
            }
            return;
        }
        Path temp = Files.createTempFile(dir, ".next-", ".tmp");
        try {
            try (FileChannel channel = FileChannel.open(temp, StandardOpenOption.WRITE)) {
                ByteBuffer bytes = ByteBuffer.wrap(next.json().toString().getBytes(StandardCharsets.UTF_8));
                while (bytes.hasRemaining()) channel.write(bytes);
                channel.force(true);
            }
            Files.move(temp, dir.resolve(STATE), StandardCopyOption.ATOMIC_MOVE,
                    StandardCopyOption.REPLACE_EXISTING);
        } finally {
            Files.deleteIfExists(temp);
        }
        // A cleanup problem must not report a failed transaction after commit.
        try { clean(dir, next); }
        catch (IOException unavailable) { Log.w("MBX.Store", "deferred cleanup"); }
    }

    void clean(Path dir, Slot slot) throws IOException {
        try (DirectoryStream<Path> entries = Files.newDirectoryStream(dir)) {
            for (Path file : entries) {
                String name = file.getFileName().toString();
                if (SHA.matcher(name).matches() && (slot == null || slot.revision(name) == null)) {
                    deleteTree(cache.resolve(name));
                    deleteTree(file);
                }
                if (name.startsWith(".next-")) Files.deleteIfExists(file);
            }
        }
    }

    static void deleteTree(Path root) throws IOException {
        if (root == null || !Files.exists(root, LinkOption.NOFOLLOW_LINKS)) return;
        try (var walk = Files.walk(root)) {
            for (Path p : (Iterable<Path>) walk.sorted(Comparator.reverseOrder())::iterator)
                Files.deleteIfExists(p);
        }
    }
}
