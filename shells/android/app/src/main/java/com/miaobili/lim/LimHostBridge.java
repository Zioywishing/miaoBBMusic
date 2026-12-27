package com.miaobili.lim;

/**
 * Unidirectional outbound bridge from Rust background workers and GL thread to the Android UI thread.
 * Matches INTERFACE_CONTRACT.md §2.3 verbatim. Never holds application locks or blocks on UI.
 */
interface LimHostBridge {
    /** Called by background Tokio/Controller threads via coalesced HostWakeup; posts to main looper only. */
    void wakeFromWorker();

    /** Called on the GL thread at the end of a frame/event to dispatch drained commands asynchronously on UI. */
    void postCommands(String commandsJson, byte[][] blobs);
}
