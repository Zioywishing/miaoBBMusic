import android.app.Instrumentation;
import android.os.Looper;
import android.os.SystemClock;
import android.view.InputDevice;
import android.view.MotionEvent;

/** One two-finger gesture for the foreground fixture gallery. No app hooks. */
public final class GalleryPinch {
    private final Instrumentation input = new Instrumentation();
    private final long start = SystemClock.uptimeMillis();

    private void send(int action, float y, float... xs) {
        MotionEvent.PointerProperties[] fingers = new MotionEvent.PointerProperties[xs.length];
        MotionEvent.PointerCoords[] points = new MotionEvent.PointerCoords[xs.length];
        for (int i = 0; i < xs.length; i++) {
            fingers[i] = new MotionEvent.PointerProperties();
            fingers[i].id = i;
            fingers[i].toolType = MotionEvent.TOOL_TYPE_FINGER;
            points[i] = new MotionEvent.PointerCoords();
            points[i].x = xs[i];
            points[i].y = y;
            points[i].pressure = 1;
            points[i].size = 1;
        }
        MotionEvent event = MotionEvent.obtain(start, SystemClock.uptimeMillis(), action,
                xs.length, fingers, points, 0, 0, 1, 1, 0, 0, InputDevice.SOURCE_TOUCHSCREEN, 0);
        try {
            input.sendPointerSync(event);
        } finally {
            event.recycle();
        }
        SystemClock.sleep(18);
    }

    public static void main(String[] args) {
        Looper.prepare();
        GalleryPinch gesture = new GalleryPinch();
        float x = Float.parseFloat(args[0]), y = Float.parseFloat(args[1]);
        float d = Math.min(x, y) / 5;
        int second = 1 << MotionEvent.ACTION_POINTER_INDEX_SHIFT;
        gesture.send(MotionEvent.ACTION_DOWN, y, x - d);
        gesture.send(MotionEvent.ACTION_POINTER_DOWN | second, y, x - d, x + d);
        for (int i = 1; i <= 12; i++) {
            float r = d * (1 + i / 12f);
            gesture.send(MotionEvent.ACTION_MOVE, y, x - r, x + r);
        }
        gesture.send(MotionEvent.ACTION_POINTER_UP | second, y, x - 2 * d, x + 2 * d);
        // This drag exceeds the paging threshold. Only translation may change.
        for (int i = 1; i <= 12; i++) {
            gesture.send(MotionEvent.ACTION_MOVE, y, x - 2 * d - i * d / 8);
        }
        gesture.send(MotionEvent.ACTION_UP, y, x - 3.5f * d);
    }
}
