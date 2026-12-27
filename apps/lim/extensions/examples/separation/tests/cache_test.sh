#!/usr/bin/env bash
# JDK-only storage tests. The fixture is a file header, never a driver input.
set -euo pipefail
umask 077
here=$(cd -- "$(dirname -- "$0")" && pwd)
root=$(cd -- "$here/../../../../../.." && pwd)
out=${FAST_OUT:-"$root/artifacts/lim-migration/final-e2e/separation-cache"}
mkdir -p "$out"
tmp=$(mktemp -d "$out/cache-test.XXXXXXXX")
trap 'rm -rf -- "$tmp"' EXIT
export TMPDIR="$tmp" JAVA_TOOL_OPTIONS="${JAVA_TOOL_OPTIONS:-} -XX:-UsePerfData -Djava.io.tmpdir=\"$tmp\""
cat > "$tmp/Storage.java" <<'JAVA'
package dev.miaobili.separation;
import java.nio.file.*;
import java.nio.file.attribute.PosixFilePermissions;
import java.util.Arrays;
import java.io.RandomAccessFile;

public final class Storage {
    private static Path root, dir;
    private static OpenClCache open() {
        return OpenClCache.begin(root.toFile(), "3.6.2", "arm64-v8a", "device-A");
    }
    private static Path entry() throws Exception {
        try (var paths = Files.list(dir)) {
            var entries = paths.toList();
            assert entries.size() == 1 : entries;
            return entries.get(0);
        }
    }
    private static byte[] fixture() {
        byte[] b = new byte[81920];
        b[0] = 12;
        return b;
    }
    private static void save(OpenClCache c, String result) throws Exception {
        assert c != null && !c.supplied();
        Files.write(Path.of(c.path()), fixture());
        assert c.publish().equals(result);
        assert c.bytes() == fixture().length;
        c.close();
        assert !Files.exists(Path.of(c.path()));
    }
    public static void main(String[] args) throws Exception {
        root = Path.of(args[0]);
        dir = root.resolve("separation-opencl-v1");
        assert OpenClCache.begin(root.toFile(),"3.6.2","arm64-v8a","unknown") == null;
        save(open(), "created");
        Path file = entry();
        assert !file.toString().contains("device-A");
        assert Files.getPosixFilePermissions(dir).equals(PosixFilePermissions.fromString("rwx------"));
        assert Files.getPosixFilePermissions(file).equals(PosixFilePermissions.fromString("rw-------"));
        try (var loaded = open()) {
            assert loaded.supplied() && !Files.exists(file);
            assert Arrays.equals(fixture(), Files.readAllBytes(Path.of(loaded.path())));
            assert loaded.publish().equals("supplied");
        }
        for (String[] id : new String[][]{
                {"3.6.2","arm64-v8a","device-B"}, {"3.7.0","arm64-v8a","device-A"},
                {"3.6.2","x86_64","device-A"}}) {
            save(OpenClCache.begin(root.toFile(), id[0], id[1], id[2]),"created");
            save(open(), "created");
        }
        byte[] flipped = fixture();
        flipped[120] ^= 32;
        Files.write(entry(), flipped);
        save(open(),"rebuilt");
        Files.write(entry(), new byte[4]);
        save(open(),"rebuilt");
        try (RandomAccessFile big = new RandomAccessFile(entry().toFile(),"rw")) {
            big.setLength(32L*1024*1024+1);
        }
        save(open(),"rebuilt");
        Path other = root.resolve("unrelated");
        Files.writeString(other,"untouched");
        file = entry();
        Files.delete(file);
        Files.createSymbolicLink(file, other.toAbsolutePath());
        save(open(),"rebuilt");
        assert Files.readString(other).equals("untouched");
        // Simulated native process loss, then a fresh invocation.
        OpenClCache abandoned = open();
        assert abandoned.supplied();
        save(open(),"created");
        assert Files.notExists(Path.of(abandoned.path()));
        try (OpenClCache invalid = open()) {
            Files.write(Path.of(invalid.path()),new byte[1024]);
            assert invalid.publish().equals("off");
        }
        try (OpenClCache unconfirmed = open()) {
            Files.write(Path.of(unconfirmed.path()),fixture());
        }
        try (var paths = Files.list(dir)) {assert paths.findAny().isEmpty();}
        Files.delete(dir);
        Files.createSymbolicLink(dir,root.toAbsolutePath());
        assert open()==null;
        System.out.println("PASS cache permissions, restore, version/ABI/system isolation, digest, length, symlinks, crash, no unverified publication");
    }
}
JAVA
mkdir "$tmp/files"
javac --release 17 -d "$tmp" "$here/../OpenClCache.java" "$tmp/Storage.java"
java -ea -cp "$tmp" dev.miaobili.separation.Storage "$tmp/files"
