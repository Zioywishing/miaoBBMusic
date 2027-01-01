package dev.lim.input;

import android.annotation.SuppressLint;
import android.content.Context;
import android.graphics.Rect;
import android.text.Editable;
import android.text.SpanWatcher;
import android.text.Spannable;
import android.text.Spanned;
import android.text.TextWatcher;
import android.view.MotionEvent;
import android.view.ViewConfiguration;
import android.view.inputmethod.BaseInputConnection;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;
import android.widget.EditText;

/**
 * One editable per LIM ImeConnectionId. Android owns its InputConnection, caret,
 * handles, selection toolbar and composing spans. The host owns styling, placement,
 * commands and focus policy. All coordinates and offsets here are native pixels
 * and UTF-16 code units respectively. No application callback survives unbind().
 */
@SuppressLint({"AppCompatCustomView", "ViewConstructor"})
public final class LimEditText extends EditText {
    public interface Sink {
        void changed(long connection, String value, int base, int extent, int composingStart, int composingEnd);
        void focus(long connection, boolean focused);
    }

    public final long connection;
    private Sink sink;
    private InputConnection input;
    private boolean queued;
    private final Runnable update = this::flush;
    private final int slop;
    private boolean dragCandidate, dragging;
    private float startX, startY;

    private final SpanWatcher spans = new SpanWatcher() {
        @Override public void onSpanAdded(Spannable s, Object span, int start, int end) {
            if ((s.getSpanFlags(span) & Spanned.SPAN_COMPOSING) != 0) schedule();
        }
        @Override public void onSpanChanged(Spannable s, Object span, int a, int b, int c, int d) {
            if ((s.getSpanFlags(span) & Spanned.SPAN_COMPOSING) != 0) schedule();
        }
        // Removed spans no longer expose their old flags. finishComposingText
        // can be entirely span-only, with no selection or text notification.
        @Override public void onSpanRemoved(Spannable s, Object span, int start, int end) {
            schedule();
        }
    };

    public LimEditText(Context context, long connection) {
        super(context);
        this.connection = connection;
        slop = ViewConfiguration.get(context).getScaledTouchSlop();
        setSaveEnabled(false);
        setFreezesText(false);
        setFocusableInTouchMode(true);
        addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
            @Override public void onTextChanged(CharSequence s, int start, int before, int count) {}
            @Override public void afterTextChanged(Editable text) {
                if (text.getSpanStart(spans) < 0) {
                    text.setSpan(spans, 0, text.length(), Spanned.SPAN_INCLUSIVE_INCLUSIVE);
                }
                schedule();
            }
        });
    }

    public void bind(String initial, Sink listener) {
        int len = initial != null ? initial.length() : 0;
        bind(initial, len, len, listener);
    }

    public void bind(String initial, int selectionBase, int selectionExtent, Sink listener) {
        unbind();
        String safe = initial != null ? initial : "";
        setText(safe);
        CharSequence text = getText();
        if (text == null) text = safe;
        int clampedBase = clampSelectionOffset(text, selectionBase);
        int clampedExtent = clampSelectionOffset(text, selectionExtent);
        setSelection(clampedBase, clampedExtent);
        sink = listener;
    }

    private static int clampSelectionOffset(CharSequence text, int offset) {
        int pos = Math.max(0, Math.min(offset, text.length()));
        if (splitsPair(text, pos)) pos--;
        return pos;
    }

    public void unbind() {
        sink = null;
        input = null;
        queued = false;
        removeCallbacks(update);
    }

    @Override public InputConnection onCreateInputConnection(EditorInfo info) {
        input = super.onCreateInputConnection(info);
        return input;
    }

    /** Apply only corrections explicitly requested by TextEditEffects.sync_to_ime.
     * Preserve the IME and directional selection, even on a span-only edit. */
    public void correct(String text, int base, int extent, int start, int end) {
        Sink owner = sink;
        sink = null;
        beginBatchEdit();
        try {
            Editable value = getText();
            BaseInputConnection.removeComposingSpans(value);
            if (!text.contentEquals(value)) value.replace(0, value.length(), text);
            setSelection(base, extent);
            if (start >= 0 && end > start && input != null) input.setComposingRegion(start, end);
        } finally {
            endBatchEdit();
            sink = owner;
        }
    }

    @Override protected void onFocusChanged(boolean focused, int direction, Rect previous) {
        if (!focused) flush();
        super.onFocusChanged(focused, direction, previous);
        if (sink != null) sink.focus(connection, focused);
    }

    @Override protected void onSelectionChanged(int start, int end) {
        super.onSelectionChanged(start, end);
        schedule();
    }

    private void schedule() {
        if (sink == null || !hasFocus() || queued) return;
        queued = true;
        post(update);
    }

    /** Flush a pending batch before a submit, loss of focus or a host frame. */
    public void flush() {
        if (!queued) return;
        queued = false;
        removeCallbacks(update);
        if (sink == null) return;
        Editable text = getText();
        int a = getSelectionStart(), b = getSelectionEnd();
        int s = BaseInputConnection.getComposingSpanStart(text);
        int e = BaseInputConnection.getComposingSpanEnd(text);
        if (splitsPair(text, a) || splitsPair(text, b) || splitsPair(text, s) || splitsPair(text, e)) {
            // Offsets can briefly point inside an emoji during an IME batch.
            // Never forward such a snapshot, including on explicit flush.
            return;
        }
        sink.changed(connection, text.toString(), a, b, s, e);
    }

    private static boolean splitsPair(CharSequence text, int offset) {
        return offset > 0 && offset < text.length()
                && Character.isSurrogatePair(text.charAt(offset - 1), text.charAt(offset));
    }

    // Single-finger horizontal cursor scrubbing complements native long-press
    // selection. Never take a drag away from an active selection, handle or
    // context menu. Android Layout performs bidi, emoji and glyph hit-testing.
    @SuppressLint("ClickableViewAccessibility")
    @Override public boolean onTouchEvent(MotionEvent event) {
        int action = event.getActionMasked();
        if (action == MotionEvent.ACTION_DOWN) {
            Rect clip = getClipBounds();
            if (clip != null && !clip.contains((int)event.getX(), (int)event.getY())) return false;
            startX = event.getX();
            startY = event.getY();
            dragging = false;
            dragCandidate = hasFocus() && !hasSelection() && event.getToolType(0) == MotionEvent.TOOL_TYPE_FINGER;
        } else if (action == MotionEvent.ACTION_MOVE && dragCandidate) {
            float dx = Math.abs(event.getX() - startX), dy = Math.abs(event.getY() - startY);
            if (hasSelection() || event.getPointerCount() != 1 || dy > Math.max(slop, dx)
                    || event.getEventTime() - event.getDownTime() >= ViewConfiguration.getLongPressTimeout()) {
                dragCandidate = false;
            } else if (dx > slop && dx > dy) {
                dragCandidate = false;
                dragging = true;
                MotionEvent cancel = MotionEvent.obtain(event);
                cancel.setAction(MotionEvent.ACTION_CANCEL);
                super.onTouchEvent(cancel);
                cancel.recycle();
            }
        }
        if (!dragging) return super.onTouchEvent(event);
        if (action == MotionEvent.ACTION_MOVE || action == MotionEvent.ACTION_UP) {
            int offset = getOffsetForPosition(event.getX(), event.getY());
            if (offset >= 0 && !splitsPair(getText(), offset)) {
                setSelection(offset);
                bringPointIntoView(offset);
            }
        }
        if (action == MotionEvent.ACTION_UP || action == MotionEvent.ACTION_CANCEL) dragging = false;
        return true;
    }
}
