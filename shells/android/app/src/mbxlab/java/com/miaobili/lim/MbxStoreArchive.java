package com.miaobili.lim;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.security.KeyFactory;
import java.security.MessageDigest;
import java.security.Signature;
import java.security.interfaces.RSAPublicKey;
import java.security.spec.X509EncodedKeySpec;
import java.util.Arrays;
import java.util.Base64;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.regex.Pattern;
import java.util.zip.CRC32;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/** MBX 2 wire format, also implemented by extensions/mbx/pack.py. No plugin code runs here. */
final class MbxStoreArchive {
    static final long LIMIT = 256L << 20;
    static final String PROOF = "META-INF/MBX.SIG";
    static final String LIBS = "native/android-arm64/";
    static final Pattern LIB = Pattern.compile("lib[a-zA-Z0-9_+.-]+\\.so");
    private static final Pattern NAME = Pattern.compile("[a-zA-Z0-9._+/-]{1,384}");
    private static final int MAX_FILES = 1024;
    private static final long RESERVE = 2L << 20;
    private static final char[] HEX = "0123456789abcdef".toCharArray();

    static final class Integrity {
        final String content, signer;
        final Map<String, String> hashes;

        Integrity(String content, String signer, Map<String, String> hashes) {
            this.content = content;
            this.signer = signer;
            this.hashes = hashes;
        }
    }

    static String text(Path path, int limit) throws IOException {
        if (!Files.isRegularFile(path, LinkOption.NOFOLLOW_LINKS) || Files.size(path) > limit)
            throw new IOException("插件文件缺失或超出大小限制");
        byte[] data = Files.readAllBytes(path);
        if (data.length > limit) throw new IOException("插件文件过大");
        return StandardCharsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(data)).toString();
    }

    private static void space(Path dir, long needed) throws IOException {
        if (dir.toFile().getUsableSpace() < needed + RESERVE)
            throw new IOException("存储空间不足，请释放空间后重试");
    }

    static String digest(InputStream in) throws Exception {
        MessageDigest sha = MessageDigest.getInstance("SHA-256");
        byte[] buffer = new byte[65536];
        long remaining = LIMIT;
        for (int n; (n = in.read(buffer)) != -1; ) {
            checkThread();
            if ((remaining -= n) < 0) throw new IOException("安装包超过 256 MiB");
            sha.update(buffer, 0, n);
        }
        return hex(sha.digest());
    }

    static String copy(InputStream in, Path file) throws Exception {
        if (in == null) throw new IOException("无法打开插件文件");
        MessageDigest sha = MessageDigest.getInstance("SHA-256");
        byte[] buf = new byte[65536];
        long size = 0, nextCheck = 0;
        try (OutputStream out = Files.newOutputStream(file)) {
            for (int n; (n = in.read(buf)) != -1; ) {
                checkThread();
                if ((size += n) > LIMIT) throw new IOException("安装包超过 256 MiB");
                if (size >= nextCheck) {
                    space(file.getParent(), n);
                    nextCheck = size + 1024 * 1024;
                }
                out.write(buf, 0, n);
                sha.update(buf, 0, n);
            }
        }
        return hex(sha.digest());
    }

    private static void checkThread() throws IOException {
        if (Thread.currentThread().isInterrupted()) throw new IOException("已取消导入");
    }

    private static void validateName(String name, boolean dir) throws IOException {
        if (!NAME.matcher(name).matches() || name.startsWith("/") || name.contains("//"))
            throw new IOException("安装包文件名无效");
        String[] parts = name.split("/");
        if (parts.length > 32) throw new IOException("安装包目录过深");
        for (String part : parts)
            if (part.equals("..") || part.equals(".") || part.length() > 255)
                throw new IOException("安装包路径无效");
        if (name.matches("native/(linux|windows)-(x86_64|arm64)/" + (dir ? "" : "[a-zA-Z0-9_.+-]+"))) return;
        if (dir) {
            if (name.equals("native/") || name.equals(LIBS) || name.equals("META-INF/")
                    || name.startsWith("assets/")) return;
        } else if (name.equals("plugin.json") || name.equals("panel.js") || name.equals("main.js")
                || name.equals(PROOF) || name.startsWith("assets/")
                || (name.startsWith(LIBS) && LIB.matcher(name.substring(LIBS.length())).matches())) {
            return;
        }
        throw new IOException("不支持的插件文件或 CPU 架构");
    }

    private static long maxLength(String name) {
        if (name.equals("plugin.json")) return 16384;
        if (name.equals(PROOF)) return 4096;
        if (name.equals("main.js") || name.equals("panel.js")) return 262144;
        return LIMIT;
    }

    static void unpack(Path archive, Path staging) throws Exception {
        byte[] buf = new byte[65536];
        try (ZipFile zip = new ZipFile(archive.toFile())) {
            if (zip.size() > MAX_FILES) throw new IOException("安装包文件过多");
            long total = 0;
            Set<String> names = new HashSet<>();
            var entries = zip.entries();
            while (entries.hasMoreElements()) {
                ZipEntry e = entries.nextElement();
                String name = e.getName();
                validateName(name, e.isDirectory());
                if (!names.add(name)) throw new IOException("安装包包含重名文件");
                if (e.getSize() < 0 || e.getSize() > maxLength(name)
                        || e.getCompressedSize() < 0 || e.getCompressedSize() > LIMIT
                        || (total += e.getSize()) > LIMIT)
                    throw new IOException("安装包解压后超过大小限制");
            }
            if (!names.contains("plugin.json")) throw new IOException("缺少 plugin.json");
            space(staging, total);
            entries = zip.entries();
            while (entries.hasMoreElements()) {
                ZipEntry e = entries.nextElement();
                if (e.isDirectory()) continue;
                Path dst = staging.resolve(e.getName());
                Files.createDirectories(dst.getParent());
                long left = e.getSize();
                CRC32 crc = new CRC32();
                // Open an exclusive file first, then seal it before the first byte of
                // dynamically loaded code is written (Android 14 and higher).
                try (InputStream input = zip.getInputStream(e);
                     OutputStream output = Files.newOutputStream(dst, StandardOpenOption.CREATE_NEW)) {
                    if (!dst.toFile().setReadOnly()) throw new IOException("无法保护插件安装文件");
                    for (int n; (n = input.read(buf)) != -1; ) {
                        checkThread();
                        if ((left -= n) < 0) throw new IOException("解压数据超出声明长度");
                        crc.update(buf, 0, n);
                        output.write(buf, 0, n);
                    }
                }
                if (left != 0 || crc.getValue() != e.getCrc()) throw new IOException("安装包内容损坏");
            }
        }
    }

    // Build a deterministic inventory over the actual runtime bytes. ZIP ordering,
    // timestamps and compression are not part of the author signature. The exact
    // transport file still has its own SHA-256 revision for install confirmation.
    static Integrity verify(Path root) throws Exception {
        if (!Files.isDirectory(root, LinkOption.NOFOLLOW_LINKS)) throw new IOException("未找到插件版本");
        Map<String, String> hashes = new TreeMap<>();
        Map<String, Long> sizes = new TreeMap<>();
        byte[] buf = new byte[65536];
        MessageDigest sha = MessageDigest.getInstance("SHA-256");
        long total = 0;
        boolean proof = false;
        try (var files = Files.walk(root, 33)) {
            for (Path file : (Iterable<Path>) files::iterator) {
                if (file.equals(root)) continue;
                if (Files.isSymbolicLink(file)) throw new IOException("插件目录不可包含链接");
                if (Files.isDirectory(file, LinkOption.NOFOLLOW_LINKS)) continue;
                if (!Files.isRegularFile(file, LinkOption.NOFOLLOW_LINKS))
                    throw new IOException("无效的插件文件");
                String name = root.relativize(file).toString();
                validateName(name, false);
                if (name.equals(PROOF)) { proof = true; continue; }
                long size = Files.size(file);
                if (size > maxLength(name) || (total += size) > LIMIT || hashes.size() >= MAX_FILES)
                    throw new IOException("已安装文件超过大小限制");
                long left = size;
                try (InputStream input = Files.newInputStream(file)) {
                    for (int n; (n = input.read(buf)) != -1; ) {
                        checkThread();
                        if ((left -= n) < 0) throw new IOException("插件文件已变化");
                        sha.update(buf, 0, n);
                    }
                }
                if (left != 0) throw new IOException("插件文件已变化");
                hashes.put(name, hex(sha.digest()));
                sizes.put(name, size);
            }
        }
        StringBuilder inventory = new StringBuilder("MBX-PAYLOAD-V2\n");
        for (Map.Entry<String, String> e : hashes.entrySet())
            inventory.append(e.getValue()).append(' ').append(sizes.get(e.getKey())).append(' ')
                    .append(e.getKey()).append('\n');
        byte[] bytes = inventory.toString().getBytes(StandardCharsets.US_ASCII);
        String signer = proof ? validateProof(text(root.resolve(PROOF), 4096), bytes) : "";
        return new Integrity(hex(sha.digest(bytes)), signer, hashes);
    }

    private static String validateProof(String proof, byte[] bytes) throws IOException {
        try {
            String[] fields = proof.split("\n", -1);
            if (fields.length != 4 || !fields[3].isEmpty() || !fields[0].equals("MBX-RSA-SHA256-V2"))
                throw new IllegalArgumentException();
            byte[] encoded = Base64.getDecoder().decode(fields[1]);
            RSAPublicKey key = (RSAPublicKey) KeyFactory.getInstance("RSA")
                    .generatePublic(new X509EncodedKeySpec(encoded));
            if (key.getModulus().bitLength() < 2048 || key.getModulus().bitLength() > 4096
                    || !Arrays.equals(key.getEncoded(), encoded)) throw new IllegalArgumentException();
            byte[] signature = Base64.getDecoder().decode(fields[2]);
            if (!Base64.getEncoder().encodeToString(encoded).equals(fields[1])
                    || !Base64.getEncoder().encodeToString(signature).equals(fields[2]))
                throw new IllegalArgumentException();
            Signature verifier = Signature.getInstance("SHA256withRSA");
            verifier.initVerify(key);
            verifier.update(bytes);
            if (!verifier.verify(signature)) throw new IllegalArgumentException();
            return hex(MessageDigest.getInstance("SHA-256").digest(encoded));
        } catch (Exception invalid) {
            throw new IOException("作者签名校验未通过", invalid);
        }
    }

    static String hex(byte[] bytes) {
        StringBuilder out = new StringBuilder(bytes.length * 2);
        for (byte b : bytes) out.append(HEX[(b & 255) >>> 4]).append(HEX[b & 15]);
        return out.toString();
    }

    private MbxStoreArchive() {}
}
