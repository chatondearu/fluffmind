package io.github.chatondearu.fluffmind

import android.annotation.SuppressLint
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.net.Uri
import android.os.Bundle
import android.os.SystemClock
import android.view.WindowInsets
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import android.widget.TextView
import kotlin.concurrent.thread

/** The web app, in a WebView on the server this process runs. */
class MainActivity : Activity() {
    private lateinit var frame: FrameLayout
    private lateinit var web: WebView
    private var server: Uri? = null
    private var openedAt = 0L

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0) {
            WebView.setWebContentsDebuggingEnabled(true)
        }
        web = WebView(this).apply {
            settings.javaScriptEnabled = true
            settings.domStorageEnabled = true
            webViewClient = Client()
            // The page's alert, confirm and beforeunload dialogs.
            webChromeClient = WebChromeClient()
        }
        frame = FrameLayout(this).apply {
            addView(web)
            // Android 15 draws the app under the system bars and the keyboard.
            setOnApplyWindowInsetsListener { view, insets ->
                val bars = insets.getInsets(
                    WindowInsets.Type.systemBars() or
                        WindowInsets.Type.displayCutout() or
                        WindowInsets.Type.ime(),
                )
                view.setPadding(bars.left, bars.top, bars.right, bars.bottom)
                WindowInsets.CONSUMED
            }
        }
        window.setDecorFitsSystemWindows(false)
        setContentView(frame)
        open()
    }

    /** Starts the server if needed and loads the app with a fresh session. */
    private fun open() {
        openedAt = SystemClock.elapsedRealtime()
        val files = filesDir.path
        thread {
            val started = runCatching { Native.start(files).split('\n', limit = 2) }
            runOnUiThread {
                if (isDestroyed) return@runOnUiThread
                started.fold(
                    { (url, cookie) ->
                        server = Uri.parse(url)
                        CookieManager.getInstance().setCookie(url, cookie) { web.loadUrl(url) }
                    },
                    { fail(it) },
                )
            }
        }
    }

    private fun fail(error: Throwable) {
        frame.removeAllViews()
        frame.addView(
            TextView(this).apply {
                text = getString(R.string.start_failed, error.message ?: error.toString())
                setTextIsSelectable(true)
                val space = (24 * resources.displayMetrics.density).toInt()
                setPadding(space, space, space, space)
            },
        )
    }

    /** The app may be closed from the recents at any time now: save what the editor holds. */
    override fun onPause() {
        web.evaluateJavascript("window.__fluffmindClose?.start()", null)
        super.onPause()
    }

    @Deprecated("OnBackInvokedCallback needs Android 13")
    override fun onBackPressed() {
        if (web.canGoBack()) web.goBack() else moveTaskToBack(true)
    }

    override fun onDestroy() {
        frame.removeAllViews()
        web.destroy()
        super.onDestroy()
    }

    private inner class Client : WebViewClient() {
        /** Only the app's own server loads here; web and mail links open in their app. */
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            val url = request.url
            if (!request.isForMainFrame || (url.scheme == "http" && url.authority == server?.authority)) {
                return false
            }
            if (url.scheme in setOf("http", "https", "mailto")) {
                try {
                    startActivity(Intent(Intent.ACTION_VIEW, url))
                } catch (_: ActivityNotFoundException) {
                    // No app for it: the link does nothing.
                }
            }
            return true
        }

        /**
         * The session ended ("Lock" in the app): no secret opens this server, so sign in
         * again. Not twice within 5 s, should the server refuse the new session too.
         */
        override fun onReceivedHttpError(
            view: WebView,
            request: WebResourceRequest,
            response: WebResourceResponse,
        ) {
            val again = SystemClock.elapsedRealtime() - openedAt > 5_000
            if (request.isForMainFrame && response.statusCode == 401 && again) open()
        }
    }
}
