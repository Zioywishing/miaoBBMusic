package dev.miaobili.separation;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.charset.StandardCharsets;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.attribute.PosixFilePermissions;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;

import static java.nio.file.LinkOption.NOFOLLOW_LINKS;
import static java.nio.file.StandardCopyOption.ATOMIC_MOVE;
import static java.nio.file.StandardCopyOption.REPLACE_EXISTING;

/**
 * One private, disposable MNN OpenCL program cache. The process-wide model
 * permit covers this entire transaction. MNN only sees the scratch name.
 */
final class OpenClCache implements AutoCloseable {
    // Both digests are enforced by build-native.sh before stripping the library.
    private static final String MODEL = "5a4d97e51579be342817f6db0f87e8b840b191e93e0e08c7dbfbd82154407223";
    private static final String LIBRARY = "7bd8c46c8e756d5b8cea55d9530d07fe7bbfb52d89050a11078f9f0def558489";
    private static final long LIMIT = 32L * 1024 * 1024;
    private final Path work;
    private final String prefix;
    private String previous;
    private boolean damaged;
    private long bytes;

    private OpenClCache(Path work, String prefix) {
        this.work = work;
        this.prefix = prefix;
    }

    private static MessageDigest sha256() {
        try { return MessageDigest.getInstance("SHA-256"); }
        catch (NoSuchAlgorithmException impossible) { throw new AssertionError(impossible); }
    }

    private static String hex(byte[] raw) {
        StringBuilder out = new StringBuilder(raw.length * 2);
        for (byte b : raw) out.append(Character.forDigit((b >> 4) & 15, 16))
                .append(Character.forDigit(b & 15, 16));
        return out.toString();
    }

    static OpenClCache begin(File privateCache, String version, String abi, String fingerprint) {
        if (privateCache == null || version == null || version.isEmpty()
                || abi == null || abi.isEmpty() || fingerprint == null
                || fingerprint.isEmpty() || "unknown".equals(fingerprint)) return null;
        OpenClCache cache = null;
        try {
            String scope = "cl-v1/fast/buffer/fp32/1x4x2048x256\n" + MODEL + "\n" + LIBRARY
                    + "\n" + version + "\n" + abi + "\n" + fingerprint;
            String key = hex(sha256().digest(scope.getBytes(StandardCharsets.UTF_8)));
            Path dir = privateCache.toPath().resolve("separation-opencl-v1");
            if (!Files.exists(dir, NOFOLLOW_LINKS)) Files.createDirectory(dir);
            if (!Files.isDirectory(dir, NOFOLLOW_LINKS)) return null;
            Files.setPosixFilePermissions(dir, PosixFilePermissions.fromString("rwx------"));
            Path part = Files.createTempFile(dir, "mnn-", ".part",
                    PosixFilePermissions.asFileAttribute(PosixFilePermissions.fromString("rw-------")));
            cache = new OpenClCache(part, key + "-");
            cache.restore(dir);
            return cache;
        } catch (IOException | RuntimeException unavailable) {
            if (cache != null) cache.close();
            return null;
        }
    }

    private void restore(Path dir) throws IOException {
        try (DirectoryStream<Path> entries = Files.newDirectoryStream(dir)) {
            for (Path file : entries) {
                if (file.equals(work)) continue;
                String name = file.getFileName().toString();
                if (name.startsWith("mnn-") && name.endsWith(".part")) {
                    Files.deleteIfExists(file);
                    continue;
                }
                if (!name.matches("[0-9a-f]{64}-[0-9a-f]{64}\\.bin")) continue;
                if (previous == null && name.startsWith(prefix)) {
                    String digest = inspect(file);
                    if (digest != null && name.equals(prefix + digest + ".bin")) {
                        // Consume before calling the driver. A process crash cannot
                        // keep feeding a poisonous binary to the next connection.
                        Files.move(file, work, ATOMIC_MOVE, REPLACE_EXISTING);
                        previous = digest;
                        continue;
                    }
                    damaged = true;
                }
                Files.deleteIfExists(file);
            }
        }
    }

    // Stream the digest with bounded memory. CLRuntime additionally verifies
    // its FlatBuffer, device, driver and individual kernel build identities.
    private static String inspect(Path file) throws IOException {
        if (!Files.isRegularFile(file, NOFOLLOW_LINKS)) return null;
        long size = Files.size(file);
        if (size < 64 || size > LIMIT) return null;
        MessageDigest hash = sha256();
        byte[] buffer = new byte[64 * 1024];
        try (InputStream in = Files.newInputStream(file, NOFOLLOW_LINKS)) {
            int used = 0;
            while (used < 4) {
                int read = in.read(buffer, used, 4 - used);
                if (read <= 0) return null;
                used += read;
            }
            int root = ByteBuffer.wrap(buffer).order(ByteOrder.LITTLE_ENDIAN).getInt();
            if (root < 4 || (root & 3) != 0 || root > size - 4) return null;
            hash.update(buffer, 0, used);
            int read;
            while ((read = in.read(buffer)) > 0) {
                used += read;
                if (used > size) return null;
                hash.update(buffer, 0, read);
            }
            if (used != size) return null;
        }
        return hex(hash.digest());
    }

    String path() { return work.toString(); }
    boolean supplied() { return previous != null; }
    long bytes() { return bytes; }

    // Only called after the entire fixed reference has passed. "supplied" does
    // not imply every program was accepted by the device's OpenCL driver.
    String publish() {
        try {
            String digest = inspect(work);
            if (digest == null) return "off";
            long length = Files.size(work);
            Files.move(work, work.resolveSibling(prefix + digest + ".bin"), ATOMIC_MOVE);
            bytes = length;
            if (previous != null) return previous.equals(digest) ? "supplied" : "refreshed";
            return damaged ? "rebuilt" : "created";
        } catch (IOException | RuntimeException unavailable) {
            return "off";
        }
    }

    @Override public void close() {
        try { Files.deleteIfExists(work); }
        catch (IOException | RuntimeException ignored) { /* Discarded on next startup. */ }
    }
}
