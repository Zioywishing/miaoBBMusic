#!/usr/bin/env python3
"""Offline interoperability regression. Uses javac, GNU/OpenSSL CLI and local JSON jars only."""
import contextlib
import importlib.util
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import warnings
import zipfile

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
MBX = HERE.parent
LIM = MBX.parents[1]
ANDROID = LIM / "shells/android/app/src"
JAVA = ANDROID / "mbxlab/java/com/miaobili/lim"
CATALOG = ANDROID / "main/java/com/miaobili/lim/ExtensionCatalog.java"
SDK = Path(os.environ.get("ANDROID_HOME", Path.home() / "Android/Sdk"))
ANDROID_JAR = SDK / "platforms/android-35/android.jar"
JSON = Path(os.environ.get("JSON_JAR", "/opt/android-studio/plugins/grazie/lib/org.json-json.jar"))
GSON = Path(os.environ["GSON_JAR"]) if "GSON_JAR" in os.environ else next(
    (SDK / "cmdline-tools").glob("*/lib/external/com/google/code/gson/gson/*/gson-*.jar"))
spec = importlib.util.spec_from_file_location("mbx_pack", MBX / "pack.py")
pack = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pack)


def cli(*args):
    data = io.StringIO()
    with contextlib.redirect_stdout(data):
        pack.main([str(v) for v in args])
    return data.getvalue().strip()


def rejects(fn, *args, reason=None):
    try:
        fn(*args)
    except (ValueError, KeyError, FileExistsError, zipfile.BadZipFile) as error:
        if reason is not None:
            assert reason in str(error), error
        return
    raise AssertionError(f"unexpected success: {args}")


def build_packages(root):
    apple = root / "author.pem"
    pear = root / "other.pem"
    fingerprint = cli("keygen", apple)
    cli("keygen", pear)
    assert apple.stat().st_mode & 0o777 == 0o600
    rejects(cli, "keygen", apple)
    src = root / "src"
    src.mkdir()
    assets = root / "assets"
    extra = assets / "mbx"
    extra.mkdir(parents=True)

    def build(out, plugin="lab.external", version="1", content="first", key=apple):
        fields = [{"id": str(i), "label": f"按钮 {i}", "default": i / 24} for i in range(24)]
        data = {"api": 3, "id": plugin, "version": version, "name": "离线测试", "main": "main.js",
                "parameters": fields, "tasks": fields}
        (src / "plugin.json").write_text(json.dumps(data))
        (src / "main.js").write_text(f"globalThis.__mbxActivate=()=>'{content}';")
        output = root / f"{out}.mbx"
        cli(src, output, *(["--key", key] if key else []))
        return output

    builtin = "dev.miaobili.separation"
    stock = build("assets/builtin", builtin)
    (assets / "builtin.sha256").write_text(pack.digest(stock) + "\n")
    build("assets/mbx/secondary", "lab.secondary", key=None)
    (extra / "lab.secondary.key.sha256").write_text(fingerprint)
    build("second-update", "lab.secondary", "2")
    build("second-foreign", "lab.secondary", "2", key=pear)
    build("bad-builtin", builtin, "2", key=pear)
    build("unsigned-builtin", builtin, "2", key=None)
    build("update", builtin, "2", "official update")
    build("update3", builtin, "3", "third official update")
    old = build("u1")
    assert build("deterministic").read_bytes() == old.read_bytes()
    if shutil.which("bun"):
        ts_outputs = []
        for i, folder in enumerate(("a", "with spaces/另一路径/extra")):
            source_dir = root / folder
            source_dir.mkdir(parents=True)
            (source_dir / "plugin.json").write_bytes((src / "plugin.json").read_bytes())
            (source_dir / "helper.ts").write_text("export const amount = 98765;")
            (source_dir / "main.ts").write_text(
                "import { amount } from './helper'; "
                "export default function run(ctx: any) { ctx.publish({ amount }); }")
            target = root / f"ts-{i}.mbx"
            cli(source_dir, target, "--key", apple)
            bundle = pack.read_archive(target)
            assert b"98765" in bundle["main.js"] and b"__mbxActivate" in bundle["main.js"]
            ts_outputs.append(target.read_bytes())
        if os.name != "nt":
            assert ts_outputs[0] == ts_outputs[1], "controller depends on checkout path"
    info = json.loads(cli("verify", old, "--expect-key", fingerprint))
    assert info["signed"] and info["signer"] == fingerprint
    rejects(cli, "verify", old, "--expect-key", "a" * 64)
    build("u2", version="2", content="second")
    build("foreign", version="3", key=pear)
    unsigned = build("development", key=None)
    assert json.loads(cli("sign", unsigned, root / "signed.mbx", "--key", apple))["signed"]
    assert (root / "signed.mbx").read_bytes() == old.read_bytes()

    # A plugin author may release just one platform. No placeholder entry required.
    fx = root / "effects"
    (fx / "assets").mkdir(parents=True)
    entry = fx / "plugin.json"
    manifest = dict(api=3, id="lab.test.echo", version="1", name="Echo", effect=dict(node="echo"))
    entry.write_text(json.dumps(manifest))
    target = root / "echo.mbx"
    rejects(cli, fx, target)
    js = fx / "assets/filter.js"
    js.write_text("params=>[]")
    cli(fx, target)
    cli("verify", target)
    parameter = dict(id="gain", label="Gain", default=0.5)
    preset = dict(id="quiet", label="Quiet", values={"gain": 0.25})
    manifest.update(parameters=[parameter], presets=[preset])
    entry.write_bytes(pack.encode_manifest(manifest))
    cli(fx, target)
    assert pack.validate(pack.read_archive(target))["presets"] == [preset]
    js.unlink()
    manifest["effect"]["android"] = "test.Echo"
    entry.write_text(json.dumps(manifest))
    rejects(cli, fx, target)
    (fx / "assets/classes.dex").write_bytes(b"dex\n035\0")
    cli(fx, target)
    cli("verify", target)
    echo = pack.read_archive(target)
    for key, value in [("slot", 0), ("source", "/bands/0"), ("presetSlot", None)]:
        owner, metadata = ("effect", manifest["effect"]) if key == "presetSlot" else ("parameter", parameter)
        metadata[key] = value
        entry.write_bytes(pack.encode_manifest(manifest))
        rejects(cli, fx, target, reason=f"{owner}.{key}")
        invalid = root / f"retired-{key}.mbx"
        pack.write({**echo, "plugin.json": entry.read_bytes()}, invalid)
        rejects(cli, "verify", invalid, reason=f"{owner}.{key}")
        del metadata[key]
    for label, values in [("unknown", {"missing": 0.5}), ("bool", {"gain": True}), ("negative", {"gain": -0.1}),
                          ("high", {"gain": 1.1}), ("array", [0.5]), ("empty", {})]:
        entry.write_bytes(pack.encode_manifest(dict(manifest, presets=[dict(preset, values=values)])))
        rejects(cli, fx, target, reason="preset.values")
        pack.write({**echo, "plugin.json": entry.read_bytes()}, root / f"preset-{label}.mbx")
    # Audio input routing uses its own source field, unrelated to legacy parameter mapping.
    ports = pack.parse_manifest((LIM / "extensions/examples/prism/fixtures/dual.json").read_bytes())
    ports["inputs"][0]["source"] = "mid"
    pack.check_ports(ports)

    def malformed(name, files):
        with warnings.catch_warnings(), zipfile.ZipFile(root / (name + ".mbx"), "w") as out:
            warnings.simplefilter("ignore", UserWarning)
            for key, value in files:
                out.writestr(key, value)
        rejects(cli, "verify", root / (name + ".mbx"))
    contents = pack.read_archive(old)
    assert contents[pack.PROOF].startswith(b"MBX-RSA-SHA256-V2\n")
    assert pack.contents(contents).startswith(b"MBX-PAYLOAD-V2\n")
    malformed("traversal", list(contents.items()) + [("assets/../own", b"x")])
    malformed("duplicate", list(contents.items()) + [("main.js", b"shadow")])
    malformed("tampered", dict(contents, **{"main.js": b"malicious"}).items())
    malformed("bad-proof", dict(contents, **{pack.PROOF: b"invalid\n"}).items())
    malformed("stripped", [(k, v) for k, v in contents.items() if k != pack.PROOF])
    malformed("invalid-json", [("plugin.json", b'{"api":1,"api":1}')])
    development = pack.read_archive(unsigned)
    duplicate_api = b'{"api":2,' + development["plugin.json"][1:]
    malformed("duplicate-api", {**development, "plugin.json": duplicate_api}.items())
    duplicate_gain = pack.encode_manifest(manifest).replace(b'"gain":0.25', br'"gain":0.5,"\u0067ain":0.25')
    malformed("duplicate-preset", {**echo, "plugin.json": duplicate_gain}.items())
    current = json.loads(development["plugin.json"])
    assert current.pop("api") == 3
    for label, api in [("legacy", 1), ("legacy-2", 2), ("future", 4), ("string-api", "3"),
                       ("float-api", 3.0), ("bool-api", True), ("missing-api", None)]:
        data = dict(current, api=api) if api is not None else current
        raw = pack.encode_manifest(data)
        (src / "plugin.json").write_bytes(raw)
        archive = root / f"{label}.mbx"
        output = root / "rejected.mbx"
        pack.write({**development, "plugin.json": raw}, archive)
        rejects(cli, src, output, reason="MBX 3 required")
        rejects(cli, "verify", archive, reason="MBX 3 required")
        rejects(cli, "sign", archive, output, "--key", apple, reason="MBX 3 required")
        assert not output.exists()
    malformed("missing-script", [("plugin.json", development["plugin.json"])])
    for label, abi, preloads in [("wrong-abi", 1, []), ("bad-elf", 2, []), ("missing-dep", 2, ["libdep.so"])]:
        data = json.loads(development["plugin.json"])
        data["native"] = {"abi": abi, "interfaces": ["audio.block"], "preload": preloads}
        malformed(label, [("plugin.json", json.dumps(data)), ("main.js", "x"),
                          (pack.LIBS + "libplugin.so", b"not an ELF")])
    upgrades = os.environ.get("MBX_TEST_UPGRADES")
    for major in (1, 2, 3):
        if upgrades:
            source = Path(upgrades) / f"upgrade-{major}.0.0.mbx"
            shutil.copyfile(source, root / f"upgrade-{major}.mbx")
        else:
            out = build(f"upgrade-{major}", "dev.miaobili.upgrade", f"{major}.0.0")
            if major == 3:
                files = pack.read_archive(out)
                files[pack.PROOF] = files[pack.PROOF].replace(b"V2", b"X2", 1)
                pack.write(files, out)
    ndk = Path(os.environ.get("ANDROID_NDK_HOME", SDK / "ndk/28.2.13676358"))
    if ndk.is_dir() and (LIM / "extensions/examples/video/build-mbx.sh").is_file():
        subprocess.run([LIM / "extensions/examples/video/build-mbx.sh", root / "video.mbx",
                        "--key", apple], check=True, env={**os.environ, "ANDROID_NDK_HOME": str(ndk)})
        video = pack.read_archive(root / "video.mbx")
        metadata = pack.validate(video)
        assert metadata["api"] == 3 and metadata["native"]["abi"] == 2
        metadata["native"]["abi"] = 3
        video["plugin.json"] = pack.encode_manifest(metadata)
        rejects(pack.validate, video, reason="native ABI 2")
    packages = os.environ.get("MBX_TEST_PACKAGES")
    if packages and (real := Path(packages) / "separation.mbx").is_file():
        cli("verify", real)
        shutil.copyfile(real, root / "real.mbx")
    rewind = LIM / "extensions/examples/rewind"
    if (rewind / "main.ts").is_file() and shutil.which("bun"):
        cli(rewind, root / "rewind.mbx")
        code = pack.read_archive(root / "rewind.mbx")["main.js"]
        assert b"__mbxActivate" in code
    print("MBX SDK: key handling, signature checks, reproducibility, malformed packages passed")


# These shims provide only Android's files, URIs, device info and asset access.
# No shim implements package management, installation logic or cryptography.
STUBS = {
    "android.content.Context": """public abstract class Context {
        public abstract java.io.File getNoBackupFilesDir();
        public abstract ContentResolver getContentResolver();}""",
    "android.os.CancellationSignal": """public class CancellationSignal {
        private boolean cancelled;
        public void cancel(){cancelled=true;}
        public void throwIfCanceled(){if(cancelled)throw new IllegalStateException("cancelled");}}""",
    "android.content.pm.ApplicationInfo": """public class ApplicationInfo {
        public static final int FLAG_DEBUGGABLE=2; public int flags; }""",
    "android.os.Build": """public class Build { public static String[] SUPPORTED_ABIS={"arm64-v8a"};
        public static class VERSION { public static int SDK_INT=35; }}""",
    "android.net.Uri": """public class Uri { public String path;
        public static Uri parse(String path){Uri u=new Uri();u.path=path;return u;}
        public String getScheme(){return "content";} }""",
    "android.content.ComponentName": """public class ComponentName {
        public ComponentName(Context c,Class<?> t){} public String getPackageName(){return "test";} }""",
    "android.content.ContentResolver": """public class ContentResolver {
        public java.io.InputStream openInputStream(android.net.Uri uri) throws java.io.IOException {
            return java.nio.file.Files.newInputStream(java.nio.file.Path.of(uri.path)); }}""",
    "android.content.res.AssetManager": """public class AssetManager {
        public java.io.InputStream open(String path) throws java.io.IOException {
            return new java.io.FileInputStream(new java.io.File(System.getProperty("mbx.test.dir"),"assets/"+path));}
        public String[] list(String path){String[] files=new java.io.File(System.getProperty("mbx.test.dir"),
            "assets/"+path).list();return files;} }""",
    "android.app.Application": """public class Application extends android.content.Context {
        java.io.File folder(String key){java.io.File dir=new java.io.File(System.getProperty("mbx.test.dir"),key);
            dir.mkdirs();return dir;}
        public java.io.File getCacheDir(){return folder("cache");}
        public java.io.File getFilesDir(){return folder("files");}
        public java.io.File getNoBackupFilesDir(){return folder("no_backup");}
        public android.content.res.AssetManager getAssets(){return new android.content.res.AssetManager();}
        public android.content.ContentResolver getContentResolver(){return new android.content.ContentResolver();}
        public android.content.pm.ApplicationInfo getApplicationInfo(){return new android.content.pm.ApplicationInfo();}}""",
    "android.util.Log": """public class Log {public static int w(String name,String msg){
        System.err.println(name+" "+msg);return 0;} }""",
    "com.miaobili.lim.MbxService": "public class MbxService {}",
}


def compile_tests(root, test=HERE / "StoreTest.java"):
    generated = root / "sources"
    classes = root / "classes"
    generated.mkdir()
    classes.mkdir()
    for name, source in STUBS.items():
        package, short = name.rsplit(".", 1)
        (generated / (short + ".java")).write_text(f"package {package};\n{source}\n")
    java = [JAVA / "MbxApplication.java", JAVA / "MbxModels.java", *JAVA.glob("MbxStore*.java"), *JAVA.glob("MbxVideo*.java")]
    # Compile the actual production sources against the Android SDK first.
    subprocess.run(["javac", "-encoding", "UTF-8", "-d", classes, "-cp", ANDROID_JAR,
                    *java, CATALOG, generated / "MbxService.java"], check=True)
    # Android's JsonReader and Gson's share this API. The real shape/limit validation
    # from ExtensionCatalog runs on the JVM, not the Android jar's stub methods.
    (generated / CATALOG.name).write_text(CATALOG.read_text().replace("android.util.Json", "com.google.gson.stream.Json"))
    cp = os.pathsep.join(str(p) for p in (classes, JSON, GSON, ANDROID_JAR))
    subprocess.run(["javac", "-encoding", "UTF-8", "-cp", cp, "-d", classes,
                    *generated.glob("*.java"), test], check=True)
    subprocess.run(["java", f"-Dmbx.test.dir={root}", "-cp", cp, "com.miaobili.lim." + test.stem], check=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="mbx-selftest-") as tmp:
        work = Path(tmp)
        build_packages(work)
        if os.environ.get("MBX_TEST_ASSETS"):
            shutil.copytree(Path(os.environ["MBX_TEST_ASSETS"]), work / "distribution/assets")
        compile_tests(work)

