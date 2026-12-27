#!/usr/bin/env python3
"""Build a deterministic MBX, sign a prebuilt package, or inspect its signature.

    pack.py SOURCE_DIR OUTPUT.mbx [--key PRIVATE.pem]
    pack.py keygen PRIVATE.pem
    pack.py sign INPUT.mbx OUTPUT.mbx --key PRIVATE.pem
    pack.py verify INPUT.mbx [--expect-key SHA256]

Bun is only required to compile .ts entry points. Signing uses the local
OpenSSL CLI. No plugin code is executed to inspect or sign an archive.
"""
import argparse
import base64
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile


LIMIT = 256 << 20
PROOF = "META-INF/MBX.SIG"
LIBS = "native/arm64-v8a/"
LIB = re.compile(r"lib[a-zA-Z0-9_+.-]+\.so")
PROVIDERS = {"stereo-stem-v1", "pcm-v1", "ports-v1", "task-v1", "video-v1"}
SYSTEM = set("""libandroid.so libc.so libdl.so liblog.so libm.so libstdc++.so libz.so
    libEGL.so libGLESv1_CM.so libGLESv2.so libGLESv3.so libOpenSLES.so libOpenMAXAL.so
    libaaudio.so libcamera2ndk.so libjnigraphics.so libmediandk.so libnativewindow.so
    libneuralnetworks.so libvulkan.so libsync.so""".split())
MAX_SIZE = {"plugin.json": 16384, "main.js": 262144, "panel.js": 262144, PROOF: 4096}


def require(valid, message):
    if not valid:
        raise ValueError(message)


def run(args, data=None):
    result = subprocess.run(args, input=data or b"", stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if result.returncode:
        raise ValueError(f"{Path(args[0]).name} failed: {result.stderr.decode('utf8', 'replace')[:600]}")
    return result.stdout


def sha(data):
    return hashlib.sha256(data).hexdigest()


def digest(path):
    hasher = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            hasher.update(chunk)
    return hasher.hexdigest()


def contents(files):
    index = ["MBX-PAYLOAD-V1\n"]
    for name, data in sorted(files.items()):
        if name != PROOF:
            index.append(f"{sha(data)} {len(data)} {name}\n")
    return "".join(index).encode("ascii")


def validate_name(name, directory=False):
    require(re.fullmatch("[a-zA-Z0-9._+/-]{1,384}", name) and "//" not in name and
            not name.startswith("/"), f"invalid path {name!r}")
    parts = name.rstrip("/").split("/")
    require(len(parts) <= 32 and all(p not in ("", ".", "..") and len(p) <= 255 for p in parts),
            f"invalid path {name!r}")
    if directory:
        allowed = name in {"native/", LIBS, "META-INF/"} or name.startswith("assets/")
    else:
        allowed = (name in MAX_SIZE or name.startswith("assets/") or
                   name.startswith(LIBS) and LIB.fullmatch(name[len(LIBS):]))
    require(allowed, f"unsupported runtime file {name!r}")


def unique(pairs):
    data = {}
    for key, value in pairs:
        require(key not in data and len(key) <= 128, f"invalid or duplicate JSON field {key!r}")
        data[key] = value
    return data


def parse_manifest(raw):
    require(len(raw) <= 16384, "plugin.json exceeds 16 KiB")
    data = json.loads(raw.decode("utf8"), object_pairs_hook=unique)
    require(isinstance(data, dict), "expected manifest object")
    budget = 2048

    def visit(v, depth):
        nonlocal budget
        budget -= 1
        require(depth <= 12 and budget >= 0, "manifest structure exceeds host limits")
        if isinstance(v, float):
            require(math.isfinite(v), "non-finite JSON number")
        if isinstance(v, (dict, list)):
            for item in v.values() if isinstance(v, dict) else v:
                visit(item, depth + 1)
    visit(data, 0)
    return data


def encode_manifest(obj):
    return (json.dumps(obj, ensure_ascii=False, separators=(",", ":"), sort_keys=True,
                       allow_nan=False) + "\n").encode("utf8")


def text(value, limit, optional=False):
    require(isinstance(value, str) and (optional or value.strip()) and
            len(value.encode("utf-16-le")) // 2 <= limit and
            not re.search(r"[\x00-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]", value),
            "invalid or oversized manifest text")
    return value


def check_elf(name, data, loaded, symbol=None):
    require(data[:6] == b"\x7fELF\x02\x01" and data[16:20] == b"\x03\x00\xb7\x00",
            f"expected ARM64 ELF shared object {name}")
    tool = os.environ.get("READELF") or shutil.which("readelf") or "llvm-readelf"
    with tempfile.TemporaryDirectory() as tmp:
        lib = Path(tmp) / name
        lib.write_bytes(data)
        info = run([tool, "-dW", lib]).decode("utf8", "replace")
        for kind, dep in re.findall(r"\((NEEDED|SONAME)\)[^\n]*?\[([^\]]+)\]", info):
            if kind == "NEEDED":
                require(dep in loaded, f"missing dependency or incorrect preload order: {dep} in {name}")
            elif not symbol:
                require(dep == name, f"SONAME mismatch: {dep} in {name}")
        if symbol:
            symbols = run([tool, "--dyn-syms", "-W", lib]).decode("utf8", "replace")
            require(re.search(r"\bFUNC\s+(?:GLOBAL|WEAK)\s+(?:DEFAULT|PROTECTED)\s+\d+\s+" +
                              symbol + r"(?:@@\S+)?\s*$", symbols, re.M),
                    f"{name} does not export {symbol}")


def check_ports(manifest):
    masks = []
    for key, maximum in [("inputs", 1), ("outputs", 2)]:
        ports = manifest[key]
        require(isinstance(ports, list) and 1 <= len(ports) <= maximum, f"invalid {key}")
        ids = set()
        for port in ports:
            name = port["id"]
            require(re.fullmatch("[a-zA-Z0-9._-]{1,40}", name) and name not in ids, "invalid port id")
            ids.add(name)
            fmt = manifest["formats"][port["format"]]
            require(fmt["type"] == "audio.pcm" and fmt["channels"] == 2 and
                    fmt["layout"] == "interleaved" and fmt["sample"] == "f32le",
                    "expected interleaved F32LE stereo ports")
            masks.append(set(fmt["rates"]))
    require(set.intersection({44100, 48000}, *masks), "ports have no common 44.1/48 kHz rate")
    if len(manifest["outputs"]) == 2:
        require(manifest["inputs"][0]["id"] == "original" and ids == {"vocal", "backing"},
                "window providers need original -> vocal and backing")


def validate(files):
    require(0 < len(files) <= 1024 and sum(map(len, files.values())) <= LIMIT,
            "unpacked size or file count exceeds host limits")
    for path, payload in files.items():
        validate_name(path)
        require(len(payload) <= MAX_SIZE.get(path, LIMIT), f"{path} exceeds size limit")
    manifest = parse_manifest(files["plugin.json"])
    require(type(manifest["api"]) in (int, float) and manifest["api"] == 1, "api must be 1")
    require(re.fullmatch("[a-zA-Z0-9][a-zA-Z0-9._-]{0,95}", manifest["id"]), "invalid plugin id")
    require(re.fullmatch("[a-zA-Z0-9._+-]{1,64}", manifest["version"]), "invalid plugin version")
    text(manifest["name"], 80)
    text(manifest.get("author", ""), 80, True)
    text(manifest.get("description", ""), 512, True)
    for field in ("parameters", "tasks"):
        fields = manifest.get(field, [])
        require(isinstance(fields, list) and len(fields) <= 16, f"expected up to 16 {field}")
        ids = set()
        for entry in fields:
            key = entry["id"]
            require(re.fullmatch("[a-zA-Z0-9._-]{1,40}", key) and key not in ids, f"invalid {field} id")
            ids.add(key)
            text(entry["label"], 64)
            if field == "parameters":
                default = entry["default"]
                require(type(default) in (int, float) and 0 <= default <= 1, f"invalid default: {key}")
    for role in ("panel", "main"):
        name = role + ".js"
        if role in manifest:
            require(manifest[role] == name and name in files, f"missing or invalid {name}")
        if name in files:
            code = files[name].decode("utf8")
            require(code.strip() and "\0" not in code, f"invalid script {name}")
    provided = {key[len(LIBS):] for key in files if key.startswith(LIBS)}
    if "native" not in manifest:
        require("main.js" in files and not provided, "expected main.js or a declared native entry")
        return manifest
    native = manifest["native"]
    require(type(native["abi"]) in (int, float) and native["abi"] == 1 and
            native["provider"] in PROVIDERS, "unsupported native ABI or provider")
    if native["provider"] == "ports-v1":
        check_ports(manifest)
    preloads = native.get("preload", [])
    require(isinstance(preloads, list) and len(preloads) <= 12, "too many native libraries")
    libs = preloads + ["libplugin.so"]
    require(len(set(libs)) == len(libs) and provided == set(libs) and not provided.intersection(SYSTEM),
            "missing, duplicate or undeclared native library")
    loaded = SYSTEM.copy()
    for lib in libs:
        symbol = None
        if lib == "libplugin.so":
            symbol = "mb_video_v1" if native["provider"] == "video-v1" else "mb_plugin_v1"
        check_elf(lib, files[LIBS + lib], loaded, symbol)
        loaded.add(lib)
    return manifest


def read_archive(path):
    require(path.is_file() and path.stat().st_size <= LIMIT, "invalid or oversized MBX")
    with zipfile.ZipFile(path) as archive:
        files = {}
        seen = set()
        total = 0
        require(len(archive.infolist()) <= 1024, "too many files")
        for info in archive.infolist():
            name = info.orig_filename
            validate_name(name, info.is_dir())
            require(name not in seen and info.filename == name, "duplicate or malformed file")
            seen.add(name)
            total += info.file_size
            require(total <= LIMIT and info.file_size <= MAX_SIZE.get(name, LIMIT), "oversized payload")
            if not info.is_dir():
                files[name] = archive.read(info)
    return files


def compile_ts(src, controller):
    with tempfile.TemporaryDirectory() as tmp:
        entry = src
        if controller:
            entry = Path(tmp) / "activate.ts"
            # Bun's identifier minifier counts characters in the import specifier.
            # Use a stable name without moving the source or its relative dependencies.
            try:
                (entry.parent / "controller.ts").symlink_to(src.resolve(strict=True))
                specifier = "./controller.ts"
            except (OSError, NotImplementedError):
                # Creating symlinks may require a privilege on Windows.
                specifier = str(src.resolve(strict=True))
            entry.write_text(f"import activate from {json.dumps(specifier)};\n"
                             "globalThis.__mbxActivate = activate;\n", encoding="utf8")
        out = Path(tmp) / "entry.js"
        run(["bun", "build", entry, "--target=browser", "--format=iife", "--minify", "--outfile", out])
        return out.read_bytes()


def read_source(folder, key):
    require(folder.is_dir(), "expected a plugin directory")
    files = {}
    total = 0

    def add(path):
        nonlocal total
        require(path.is_file() and not path.is_symlink(), f"expected regular file {path}")
        name = path.relative_to(folder).as_posix()
        validate_name(name)
        require(not key or not path.samefile(key), "refusing to bundle the signing key")
        size = path.stat().st_size
        total += size
        require(size <= MAX_SIZE.get(name, LIMIT) and total <= LIMIT and len(files) < 1024,
                "unpacked size or file count exceeds host limits")
        files[name] = path.read_bytes()
    add(folder / "plugin.json")
    for role in ("main", "panel"):
        src, built = folder / (role + ".ts"), folder / (role + ".js")
        if src.exists() and not built.exists():
            require(not src.is_symlink(), "TS entry must be a regular source file")
            files[built.name] = compile_ts(src, role == "main")
        elif built.exists():
            add(built)
    for root in [folder / "native", folder / "assets"]:
        if not root.exists():
            continue
        require(root.is_dir() and not root.is_symlink(), "unexpected symlink or file")
        for path in root.rglob("*"):
            require(not path.is_symlink(), "symlinks are not runtime files")
            if not path.is_dir():
                add(path)
    return files


def check_public(der):
    require(0 < len(der) < 1024, "invalid signing key")
    public = run(["openssl", "rsa", "-pubin", "-inform", "DER", "-text", "-noout"], der)
    bits = re.search(rb"Public-Key:\s*\((\d+) bit\)", public)
    require(bits and 2048 <= int(bits[1]) <= 4096, "expected 2048–4096 bit RSA")
    require(run(["openssl", "pkey", "-pubin", "-inform", "DER", "-outform", "DER"], der) == der,
            "invalid public key encoding")
    return sha(der)


def private_public(key):
    return run(["openssl", "pkey", "-in", key, "-pubout", "-outform", "DER"])


def sign(files, key):
    pub = private_public(key)
    fingerprint = check_public(pub)
    manifest = parse_manifest(files["plugin.json"])
    manifest["signing"] = {"algorithm": "SHA256withRSA", "keySha256": fingerprint}
    files["plugin.json"] = encode_manifest(manifest)
    signature = run(["openssl", "dgst", "-sha256", "-sign", key], contents(files))
    files[PROOF] = (b"MBX-RSA-SHA256-V1\n" + base64.b64encode(pub) + b"\n"
                    + base64.b64encode(signature) + b"\n")


def verify(files, manifest, expected=None):
    if PROOF not in files:
        require(not expected and "signing" not in manifest, "missing author signature")
        return ""
    fields = files[PROOF].split(b"\n")
    require(len(fields) == 4 and not fields[-1] and fields[0] == b"MBX-RSA-SHA256-V1", "bad proof")
    public = base64.b64decode(fields[1], validate=True)
    signature = base64.b64decode(fields[2], validate=True)
    fingerprint = check_public(public)
    require(not expected or fingerprint == expected, "wrong signing key")
    signing = manifest.get("signing", {})
    require(signing.get("algorithm") == "SHA256withRSA" and signing.get("keySha256") == fingerprint,
            "signature identity mismatch")
    with tempfile.TemporaryDirectory() as tmp:
        pub, proof = Path(tmp) / "key.der", Path(tmp) / "sig"
        pub.write_bytes(public)
        proof.write_bytes(signature)
        run(["openssl", "dgst", "-sha256", "-keyform", "DER", "-verify", pub,
             "-signature", proof], contents(files))
    return fingerprint


def write(files, out):
    require(out.suffix.lower() == ".mbx", "output must end in .mbx")
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent) as tmp:
        target = Path(tmp) / "pending.mbx"
        with zipfile.ZipFile(target, "w") as z:
            for name, data in sorted(files.items()):
                entry = zipfile.ZipInfo(name)
                entry.external_attr = 0o100444 << 16
                z.writestr(entry, data, compress_type=zipfile.ZIP_DEFLATED, compresslevel=5)
        require(target.stat().st_size <= LIMIT, "archive exceeds 256 MiB")
        os.replace(target, out)


def main(args):
    cmd = args[0] if args and args[0] in ("keygen", "verify", "sign", "build") else "build"
    if args and args[0] == cmd:
        args = args[1:]
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("input", type=Path)
    if cmd in ("build", "sign"):
        parser.add_argument("output", type=Path)
        parser.add_argument("--key", type=Path, required=cmd == "sign")
    if cmd == "verify":
        parser.add_argument("--expect-key", metavar="SHA256")
    opts = parser.parse_args(args)
    if cmd == "keygen":
        key = run(["openssl", "genpkey", "-algorithm", "RSA", "-pkeyopt", "rsa_keygen_bits:3072"])
        with os.fdopen(os.open(opts.input, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600), "wb") as out:
            out.write(key)
        print(check_public(private_public(opts.input)))
        return
    if cmd == "verify":
        files = read_archive(opts.input)
        manifest = validate(files)
        signer = verify(files, manifest, opts.expect_key)
        path = opts.input
    else:
        if opts.key:
            require(not opts.output.resolve() == opts.key.resolve(), "output cannot replace the signing key")
        if cmd == "build":
            files = read_source(opts.input, opts.key)
        else:
            files = read_archive(opts.input)
            verify(files, validate(files))
        if opts.key:
            sign(files, opts.key)
        manifest = validate(files)
        signer = verify(files, manifest)
        write(files, opts.output)
        path = opts.output
    print(json.dumps({"id": manifest["id"], "version": manifest["version"], "signer": signer,
                      "signed": bool(signer), "revision": digest(path), "sizeBytes": path.stat().st_size},
                     ensure_ascii=False))


if __name__ == "__main__":
    try:
        main(sys.argv[1:])
    except (OSError, ValueError, KeyError, TypeError, zipfile.BadZipFile, RuntimeError) as err:
        raise SystemExit(f"MBX: {err}")

