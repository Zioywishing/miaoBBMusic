"""Check pause pixels or stream synthetic, real-time HLS / HTTP-FLV to MBX Lab."""
import argparse
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
import subprocess
import tempfile
import threading
import time


PROBE = "com.miaobili.lim.mbxlab.fixtures/com.miaobili.lim.MbxFrameProbe"
ENCODE = [
    "ffmpeg", "-nostdin", "-loglevel", "error",
    "-re", "-f", "lavfi", "-i", "testsrc2=size=1280x720:rate=30",
    "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo",
    "-c:v", "libx264", "-threads", "3", "-preset", "ultrafast", "-g", "30",
    "-b:v", "2800k", "-c:a", "aac",
]


def adb(*args):
    return subprocess.check_output(["adb", *args], text=True).strip()


def probe(*extras):
    result = adb("shell", "am", "instrument", "-w", *extras, PROBE)
    print(result, flush=True)
    if "PASS" not in result or "FAIL" in result:
        raise SystemExit(1)


class Stream(SimpleHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_GET(self):
        if self.path != "/live.flv":
            return super().do_GET()
        self.send_response(200)
        self.send_header("Content-Type", "video/x-flv")
        self.end_headers()
        with subprocess.Popen(ENCODE + [
            "-f", "flv", "-flvflags", "no_duration_filesize", "pipe:1"
        ], stdout=subprocess.PIPE) as encoder:
            try:
                while chunk := encoder.stdout.read1(65536):
                    self.wfile.write(chunk)
            except (BrokenPipeError, ConnectionResetError):
                pass
            finally:
                encoder.terminate()


def live(seconds, stream):
    with tempfile.TemporaryDirectory() as temp, ThreadingHTTPServer(
        ("127.0.0.1", 0), partial(Stream, directory=temp)
    ) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        port = int(adb("reverse", "tcp:0", f"tcp:{server.server_port}"))
        try:
            arguments = ("-e", "port", str(port), "-e", "seconds", str(seconds),
                         "-e", "stream", stream)
            if stream == "flv":
                return probe(*arguments)
            playlist = Path(temp, "live.m3u8")
            with subprocess.Popen(ENCODE + [
                "-f", "hls", "-hls_time", "1",
                "-hls_list_size", "6", "-hls_flags", "delete_segments+temp_file",
                str(playlist),
            ]) as encoder:
                try:
                    deadline = time.monotonic() + 20
                    while not playlist.exists() or playlist.read_text().count("#EXTINF") < 5:
                        if encoder.poll() is not None or time.monotonic() > deadline:
                            raise RuntimeError("HLS encoder did not provide an initial window")
                        time.sleep(.25)
                    initial = playlist.read_bytes()
                    probe(*arguments)
                    current = playlist.read_bytes()
                    if initial == current or b"#EXT-X-ENDLIST" in current:
                        raise RuntimeError("HLS window stopped moving")
                finally:
                    encoder.terminate()
        finally:
            adb("reverse", "--remove", f"tcp:{port}")
            server.shutdown()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--live", type=int, metavar="SECONDS")
    parser.add_argument("--stream", choices=["hls", "flv"], default="hls")
    options = parser.parse_args()
    if options.live is None:
        probe()
    elif options.live < 6:
        parser.error("Use at least six seconds for live tests")
    else:
        live(options.live, options.stream)
