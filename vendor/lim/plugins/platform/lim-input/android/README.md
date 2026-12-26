# Android Editable bridge

Add `android/src/main/java` to the Android host's Java source set. The bridge uses the Android SDK and has no application dependencies. Use one `dev.lim.input.LimEditText` per active `ImeConnectionId` on the main looper.

1. Open an `ImeSession` and create the view with the returned connection ID. Configure the input type and action before calling `bind(initial, sink)`. The initial selection is at the end. Attach the view over the text content rectangle, leaving icons and buttons outside its touch region. Use device pixels for layout and clip bounds.
2. Retain the same view across redraws, keyboard insets and rotation. Android draws the editable text, caret, handles and selection toolbar. The LIM layer can keep drawing the surrounding chrome. Avoid drawing the same text in both layers.
3. In `Sink.changed`, reject obsolete IDs and pass the text and four signed UTF-16 offsets to `android_reconcile_editable_for_connection`. Preserve base and extent order. Feed the resulting selection and composing range to the document controller. Call `correct` only when `TextEditEffects.sync_to_ime` requests it, including when the document revision is unchanged. Use -1 for absent composing endpoints.
4. Call `flush()` before reading or submitting a draft, and before replacing an editor. Detach with `unbind()`, remove the old view, then close the matching session. Never reassign an old view to a different ID. A delayed input connection can still own its old Editable.

A horizontal single-finger drag over focused text uses Android Layout hit-testing to move the caret. Long press, selection handles, existing selections, mouse and stylus use standard EditText behavior. No clipboard, network or logging access is needed by this bridge.
