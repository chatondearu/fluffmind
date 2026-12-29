package io.github.chatondearu.fluffmind

/** The Fluffmind server, in this process (`rust/src/lib.rs`). */
object Native {
    init {
        System.loadLibrary("fluffmind_android")
    }

    /**
     * Starts the server on the first call. Each call answers its address and a fresh session
     * cookie, one per line; throws a RuntimeException with the reason. Blocking.
     */
    external fun start(filesDir: String): String
}
