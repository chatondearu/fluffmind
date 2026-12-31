package io.github.chatondearu.fluffmind

import android.content.Context

/** The Fluffmind server, in this process (`rust/src/lib.rs`). */
object Native {
    init {
        System.loadLibrary("fluffmind_android")
    }

    /**
     * Starts the server on the first call. Each call answers its address and a fresh session
     * cookie, one per line; throws a RuntimeException with the reason. Blocking.
     * [context] (the application's) is what HTTPS certificates are checked with.
     */
    external fun start(context: Context, filesDir: String): String

    /** The app came to the foreground: every sync target runs. Returns without waiting. */
    external fun foreground()

    /** The app is being left: every sync target runs. Blocking. */
    external fun leave()
}
