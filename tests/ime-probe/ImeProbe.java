package com.miaobili.lim.imeprobe;

import android.app.Activity;
import android.app.Instrumentation;
import android.app.UiAutomation;
import android.provider.Settings;
import android.content.Intent;
import android.os.Bundle;
import android.os.SystemClock;
import android.text.Editable;
import android.content.pm.ActivityInfo;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.widget.EditText;

/** Real Android text pipeline. No replacement keyboard, clipboard or network access. */
public final class ImeProbe extends Instrumentation {
    private Activity activity;
    private EditText editor;
    private InputConnection ic;
    private int checks;
    private Integer restoreRotation;
    private volatile Throwable failure;

    @Override public void onCreate(Bundle arguments) {
        super.onCreate(arguments);
        start();
    }

    private static EditText find(View v) {
        if (v instanceof EditText && v.isShown()) return (EditText)v;
        if (v instanceof ViewGroup) {
            ViewGroup group = (ViewGroup)v;
            for (int i = 0; i < group.getChildCount(); i++) {
                EditText input = find(group.getChildAt(i));
                if (input != null) return input;
            }
        }
        return null;
    }

    private void check(boolean pass, String what) {
        if (!pass) throw new AssertionError(what);
        checks++;
    }

    private void ui(Runnable task) {
        runOnMainSync(() -> {
            try { task.run(); }
            catch (Throwable t) { failure = t; }
        });
        if (failure != null) throw new AssertionError(failure);
    }

    private void settle() {
        SystemClock.sleep(340);
        waitForIdleSync();
    }

    private View root() {
        return activity.getWindow().getDecorView();
    }

    private void touch(float x, float y, int action, long downTime) {
        MotionEvent.PointerProperties finger = new MotionEvent.PointerProperties();
        finger.id = 0;
        finger.toolType = MotionEvent.TOOL_TYPE_FINGER;
        MotionEvent.PointerCoords point = new MotionEvent.PointerCoords();
        point.x = x;
        point.y = y;
        point.pressure = action == MotionEvent.ACTION_UP ? 0 : 1;
        MotionEvent e = MotionEvent.obtain(downTime, SystemClock.uptimeMillis(), action, 1,
                new MotionEvent.PointerProperties[]{finger}, new MotionEvent.PointerCoords[]{point},
                0, 0, 1, 1, 0, 0, android.view.InputDevice.SOURCE_TOUCHSCREEN, 0);
        activity.dispatchTouchEvent(e);
        e.recycle();
    }

    private void tap(float x, float y) {
        long t = SystemClock.uptimeMillis();
        touch(x, y, MotionEvent.ACTION_DOWN, t);
        touch(x, y, MotionEvent.ACTION_UP, t);
    }

    private void verify(String text, int a, int b, int start, int end) {
        settle();
        ui(() -> {
            check(editor == find(root()), "session identity changed during input");
            Editable value = editor.getText();
            check(text.contentEquals(value), "unexpected edit after frame " + checks);
            check(editor.getSelectionStart() == a && editor.getSelectionEnd() == b, "selection " + checks);
            check(BaseInputConnection.getComposingSpanStart(value) == start
                    && BaseInputConnection.getComposingSpanEnd(value) == end, "composing " + checks);
        });
    }

    private void rotate(boolean portrait) {
        ui(() -> activity.setRequestedOrientation(portrait
                ? ActivityInfo.SCREEN_ORIENTATION_PORTRAIT : ActivityInfo.SCREEN_ORIENTATION_LANDSCAPE));
        // Some tablets ignore an app orientation request when rotation is
        // locked. Drive the actual display with the test runner in that case.
        long until = SystemClock.uptimeMillis() + 6000;
        boolean forced = false;
        while (SystemClock.uptimeMillis() < until) {
            settle();
            boolean[] ok = new boolean[1];
            ui(() -> ok[0] = (root().getHeight() > root().getWidth()) == portrait);
            if (ok[0]) break;
            if (!forced && SystemClock.uptimeMillis() > until - 4500) {
                if (restoreRotation == null) {
                    android.content.ContentResolver resolver = activity.getContentResolver();
                    restoreRotation = Settings.System.getInt(resolver, Settings.System.ACCELEROMETER_ROTATION, 1) == 1
                            ? UiAutomation.ROTATION_UNFREEZE
                            : Settings.System.getInt(resolver, Settings.System.USER_ROTATION, 0);
                }
                getUiAutomation().setRotation(portrait ? UiAutomation.ROTATION_FREEZE_0 : UiAutomation.ROTATION_FREEZE_90);
                forced = true;
            }
        }
        ui(() -> {
            check((root().getHeight() > root().getWidth()) == portrait, "orientation");
            check(editor == find(root()), "rotation replaced connection");
            int[] loc = new int[2];
            editor.getLocationInWindow(loc);
            check(loc[0] >= 0 && loc[1] >= 0 && loc[0] + editor.getWidth() <= root().getWidth()
                    && loc[1] + editor.getHeight() <= root().getHeight(), "editor outside viewport");
        });
    }

    private float[] textPoint(int offset) {
        int[] location = new int[2];
        editor.getLocationInWindow(location);
        return new float[]{location[0] + editor.getTotalPaddingLeft()
                + editor.getLayout().getPrimaryHorizontal(offset) - editor.getScrollX(),
                location[1] + editor.getHeight() / 2f};
    }

    private void checkTouchEditing() {
        String words = "alpha bravo charlie";
        ui(() -> {
            ic.setSelection(0, editor.length());
            ic.commitText(words, 1);
        });
        verify(words, words.length(), words.length(), -1, -1);
        ui(() -> {
            float[] start = textPoint(2);
            tap(start[0], start[1]);
        });
        verify(words, 2, 2, -1, -1);
        ui(() -> {
            long t = SystemClock.uptimeMillis();
            float[] a = textPoint(2), b = textPoint(14);
            touch(a[0], a[1], MotionEvent.ACTION_DOWN, t);
            touch(b[0], b[1], MotionEvent.ACTION_MOVE, t);
            // Check while the finger is down. A normal tap only commits on UP.
            check(editor.getSelectionStart() == 14 && editor.getSelectionEnd() == 14, "finger scrub");
            touch(b[0], b[1], MotionEvent.ACTION_UP, t);
        });
        verify(words, 14, 14, -1, -1);
        long down = SystemClock.uptimeMillis();
        ui(() -> {
            float[] middle = textPoint(8);
            touch(middle[0], middle[1], MotionEvent.ACTION_DOWN, down);
        });
        SystemClock.sleep(android.view.ViewConfiguration.getLongPressTimeout() + 240L);
        ui(() -> {
            float[] middle = textPoint(8);
            touch(middle[0], middle[1], MotionEvent.ACTION_UP, down);
        });
        verify(words, 6, 11, -1, -1);
        ui(() -> ic.commitText("中", 1));
        verify("alpha 中 charlie", 7, 7, -1, -1);
    }

    private void runChecks() {
        Intent launch = new Intent(Intent.ACTION_MAIN)
                .setClassName("com.miaobili.lim.fixtures", "com.miaobili.lim.MainActivity")
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        activity = startActivitySync(launch);
        // Synthetic dispatchTouchEvent calls do not reset the device idle timer.
        // Keep only this foreground test window on, without changing system settings.
        ui(() -> activity.getWindow().addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON));
        settle();
        ui(() -> {
            check(root().getWidth() > root().getHeight(), "landscape tablet required");
            // Search is the last button on the centred, vertical tablet rail.
            float dp = activity.getResources().getDisplayMetrics().density;
            float margin = root().getWidth() < 1280 * dp ? 24f : 32f;
            tap((margin + 30f) * dp, root().getHeight() / 2f + 124f * dp);
        });
        settle();
        ui(() -> {
            editor = find(root());
            check(editor != null && editor.getWidth() > 100 && editor.getAlpha() > 0, "real search control missing");
            int[] p = new int[2];
            editor.getLocationInWindow(p);
            tap(p[0] + 30, p[1] + editor.getHeight() / 2f);
        });
        settle();
        ui(() -> {
            check(editor.hasFocus(), "touch failed to focus");
            EditorInfo info = new EditorInfo();
            ic = editor.onCreateInputConnection(info);
            check(ic != null && (info.imeOptions & EditorInfo.IME_MASK_ACTION) == EditorInfo.IME_ACTION_SEARCH, "IME search action");
            ic.setComposingText("ni", 1);
        });
        verify("ni", 2, 2, 0, 2);
        ui(() -> ic.setComposingText("你好", 1));
        verify("你好", 2, 2, 0, 2);
        ui(() -> ic.finishComposingText());
        verify("你好", 2, 2, -1, -1);
        ui(() -> ic.commitText("🌱世界", 1));
        verify("你好🌱世界", 6, 6, -1, -1);
        ui(() -> ic.setSelection(4, 1));
        verify("你好🌱世界", 4, 1, -1, -1);
        ui(() -> ic.commitText("的", 1));
        verify("你的世界", 2, 2, -1, -1);
        ui(() -> {
            ic.beginBatchEdit();
            ic.commitText("🎵", 1);
            ic.deleteSurroundingTextInCodePoints(1, 0);
            ic.endBatchEdit();
        });
        verify("你的世界", 2, 2, -1, -1);
        ui(() -> ic.commitText("甲\r\n乙", 1));
        verify("你的甲乙世界", 4, 4, -1, -1);
        checkTouchEditing();
        ui(() -> {
            ic.setSelection(0, editor.length());
            ic.commitText("测试输入", 1);
            ic.setSelection(2, 2);
            editor.requestLayout();
            editor.invalidate();
        });
        verify("测试输入", 2, 2, -1, -1);
        StringBuilder longText = new StringBuilder();
        for (int i = 0; i < 50; i++) longText.append("长文字🌱");
        ui(() -> {
            ic.setSelection(0, editor.length());
            ic.commitText(longText.toString(), 1);
        });
        verify(longText.toString(), longText.length(), longText.length(), -1, -1);
        ui(() -> {
            check(editor.getScrollX() > 0, "long line did not scroll");
            ic.setSelection(0, 0);
        });
        verify(longText.toString(), 0, 0, -1, -1);
        ui(() -> {
            check(editor.getScrollX() <= 1, "caret did not scroll back");
            ic.setSelection(0, editor.length());
            ic.commitText("测试输入", 1);
            ic.setSelection(2, 2);
        });
        verify("测试输入", 2, 2, -1, -1);
        rotate(true);
        verify("测试输入", 2, 2, -1, -1);
        rotate(false);
        verify("测试输入", 2, 2, -1, -1);
        ui(() -> {
            check(editor.hasFocus(), "rotation lost focus");
            ic = editor.onCreateInputConnection(new EditorInfo());
        });
        // Submitting through EditorInfo unmounts the original connection.
        // The next control gets its value from the app's submitted search route.
        ui(() -> ic.performEditorAction(EditorInfo.IME_ACTION_SEARCH));
        settle();
        ui(() -> {
            EditText next = find(root());
            check(next != null && next != editor, "search submission did not change sessions");
            check("测试输入".contentEquals(next.getText()), "native route lost the draft");
            ic.commitText("过期消息", 1);
            editor = next;
        });
        verify("测试输入", 4, 4, -1, -1);
    }

    private void releaseWindow() {
        if (restoreRotation != null) getUiAutomation().setRotation(restoreRotation);
        if (activity != null) runOnMainSync(() -> activity.getWindow().clearFlags(
                android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON));
    }

    @Override public void onStart() {
        Bundle result = new Bundle();
        try {
            try { runChecks(); } finally { releaseWindow(); }
            result.putString("stream", "LIM IME PASS " + checks + " checks\n");
            finish(Activity.RESULT_OK, result);
        } catch (Throwable problem) {
            result.putString("stream", "LIM IME FAIL " + checks + " " + problem + "\n");
            finish(Activity.RESULT_CANCELED, result);
        }
    }
}
