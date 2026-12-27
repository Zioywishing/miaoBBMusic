#!/usr/bin/env python3
"""Run the portable pixel test, cross-compile both ARM64 artifacts, test host lifetime."""
from pathlib import Path
import importlib.util
import os
import subprocess
import sys
import tempfile

sys.dont_write_bytecode = True
HERE = Path(__file__).resolve().parent
SDK = HERE.parents[1] / "mbx"
spec = importlib.util.spec_from_file_location("store_suite", SDK / "pack_tests/run.py")
suite = importlib.util.module_from_spec(spec)
spec.loader.exec_module(suite)

# Only replace the platform calls. Compile and run the real MbxVideo.class.
suite.STUBS.update({
    "android.content.Context": """public class Context {
        public Context getApplicationContext(){return this;}
        public boolean bindService(Intent i, ServiceConnection c, int flags){return false;}
        public void unbindService(ServiceConnection c){} }""",
    "android.content.Intent": "public class Intent {public Intent(Context c, Class<?> cls){}}",
    "android.os.Process": "public class Process {public static int myUid(){return 1234;}}",
    "android.os.Looper": "public class Looper {public static Looper getMainLooper(){return new Looper();}}",
    "android.os.Handler": """import java.util.*;
        public class Handler {public Handler(Looper l) {}
          static Map<Runnable,Long> timers=new LinkedHashMap<>();
          public boolean post(Runnable r){r.run();return true;}
          public boolean postDelayed(Runnable r,long ms){timers.put(r,ms);return true;}
          public void removeCallbacks(Runnable r){timers.remove(r);}
          public static void advance(long delay) {
              for(var entry:new ArrayList<>(timers.entrySet()))
                  if (entry.getValue()<=delay && timers.remove(entry.getKey())!=null) entry.getKey().run();
          } }""",
    "android.os.IBinder": """public interface IBinder {
        int FIRST_CALL_TRANSACTION=1, FLAG_ONEWAY=1;
        boolean transact(int code,Parcel data,Parcel response,int flags) throws RemoteException;}""",
    "android.os.Binder": """public class Binder implements IBinder {
        public static int getCallingUid(){return 1234;}
        public boolean transact(int code,Parcel data,Parcel response,int flags) throws RemoteException {
            return onTransact(code,data,response,flags);}
        protected boolean onTransact(int code,Parcel data,Parcel response,int flags) throws RemoteException {return false;} }""",
    "android.os.Parcel": """import java.util.*; public class Parcel {
        private final Queue<Object> data=new LinkedList<>();
        public static Parcel obtain(){return new Parcel();}
        public void recycle(){data.clear();}
        public void writeInterfaceToken(String t){data.add(t);}
        public void enforceInterface(String t){if(!t.equals(data.remove()))throw new AssertionError();}
        public void writeStrongBinder(IBinder b){data.add(b);}
        public IBinder readStrongBinder(){return (IBinder)data.remove();}
        public void writeString(String s){data.add(s);}
        public void writeFloatArray(float[] v){data.add(v);}
        public void writeLong(long n){data.add(n);}
        public void writeInt(int n){data.add(n);}
        public int readInt(){return (Integer)data.remove();}
        public float[] createFloatArray(){return (float[])data.remove();}
    }""",
    "android.graphics.Paint": """public class Paint {
        public ColorFilter setColorFilter(ColorFilter f){return f;} }""",
    "android.graphics.ColorFilter": "public class ColorFilter {}",
    "android.graphics.ColorMatrixColorFilter": """public class ColorMatrixColorFilter extends ColorFilter {
        public ColorMatrixColorFilter(float[] data){} }""",
    "android.view.TextureView": """public class TextureView { public android.graphics.Paint paint;
        public void setLayerPaint(android.graphics.Paint p){paint=p;}
        public boolean isAttachedToWindow(){return true;}
        public boolean isHardwareAccelerated(){return true;} }""",
})


def test(tmp):
    desktop = tmp / "silver_test"
    subprocess.run(["c++", "-std=c++17", "-O2", "-Wall", "-Wextra", "-Werror",
                    "-fsanitize=undefined", "-fno-sanitize-recover=all",
                    HERE / "silver_test.cpp", "-o", desktop], check=True)
    subprocess.run([desktop], check=True)
    ndk = Path(os.environ.get("ANDROID_NDK_HOME", suite.SDK / "ndk/28.2.13676358"))
    tools = ndk / "toolchains/llvm/prebuilt" / os.environ.get("NDK_HOST_TAG", "linux-x86_64") / "bin"
    native = tmp / "libmbxvideo.so"
    subprocess.run([tools / "aarch64-linux-android27-clang++", "-std=c++17", "-fPIC", "-shared",
                    "-fvisibility=hidden", "-Wall", "-Wextra", "-Werror", "-O2", "-fno-exceptions",
                    "-fno-rtti", "-static-libstdc++", suite.ANDROID / "mbxlab/cpp/video.cpp",
                    "-landroid", "-ldl", "-Wl,--exclude-libs,ALL,-z,max-page-size=16384,--no-undefined",
                    "-o", native], check=True)
    exports = subprocess.check_output([tools / "llvm-nm", "-D", "--defined-only", native]).decode()
    assert all("Java_com_miaobili_lim_MbxVideo" + name in exports
               for name in ("_prepare", "_verify", "Service_evaluate"))
    bundle = tmp / "silver.mbx"
    subprocess.run([HERE / "build-mbx.sh", bundle], check=True)
    suite.cli("verify", bundle)
    suite.compile_tests(tmp, HERE / "VideoControlTest.java")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="mbx-video-test-") as temp:
        test(Path(temp))

