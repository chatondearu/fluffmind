package io.github.chatondearu.fluffmind

import android.annotation.SuppressLint
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.res.Configuration
import android.graphics.drawable.ColorDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Process
import android.os.SystemClock
import android.view.ViewGroup.LayoutParams
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.FrameLayout
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import android.window.OnBackInvokedDispatcher
import kotlin.concurrent.thread

/** `packages/editor-blocks/src/loopback.ts`'s hosts, as the WebView writes them in a URL. */
private val LOOPBACK = Regex(
    """127(\.\d+){3}|0\.0\.0\.0|\[?::1?]?|\[?::ffff:7f[0-9a-f]{2}:[0-9a-f]{1,4}]?|(.*\.)?localhost\.?""",
)

/** The web app, in a WebView on the server this process runs. */
class MainActivity : Activity() {
    private lateinit var frame: FrameLayout
    private lateinit var web: WebView
    /** Read on the WebView's own threads too (`shouldInterceptRequest`). */
    @Volatile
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
        // From Android 13 the back gesture comes here; `onBackPressed` covers the versions before.
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            onBackInvokedDispatcher.registerOnBackInvokedCallback(
                OnBackInvokedDispatcher.PRIORITY_DEFAULT,
            ) { back() }
        }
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

    /** Why the server did not start, with the logs to copy (nothing is ever sent). */
    private fun fail(error: Throwable) {
        val reason = getString(R.string.start_failed, error.message ?: error.toString())
        val space = (24 * resources.displayMetrics.density).toInt()
        val text = TextView(this).apply {
            text = reason
            setTextIsSelectable(true)
            setPadding(space, space, space, space)
        }
        val copy = Button(this).apply {
            setText(R.string.copy_logs)
            setOnClickListener { copyLogs(reason) }
        }
        frame.removeAllViews()
        frame.addView(
            LinearLayout(this).apply {
                orientation = LinearLayout.VERTICAL
                addView(
                    ScrollView(context).apply { addView(text) },
                    LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, 0, 1f),
                )
                // At the bottom, within reach of a thumb.
                addView(copy, LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT))
            },
        )
    }

    /** The versions, the reason and this process's server lines from logcat (secrets masked). */
    private fun copyLogs(reason: String) {
        thread {
            val lines = runCatching {
                // Cut here: logcat's `-t` would count other tags' lines too.
                val command = arrayOf("logcat", "-d", "--pid=${Process.myPid()}", "-s", "fluffmind")
                Runtime.getRuntime().exec(command).inputStream.bufferedReader()
                    .use { it.readLines() }.takeLast(500).joinToString("\n")
            }.getOrElse { it.toString() }
            val report = "FluffMind ${BuildConfig.VERSION_NAME}, Android ${Build.VERSION.RELEASE} " +
                "(API ${Build.VERSION.SDK_INT}), ${Build.MANUFACTURER} ${Build.MODEL}\n$reason\n\n$lines"
            runOnUiThread {
                getSystemService(ClipboardManager::class.java)
                    .setPrimaryClip(ClipData.newPlainText("FluffMind", report))
                // Android 13 and later say it themselves.
                if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
                    Toast.makeText(this, R.string.logs_copied, Toast.LENGTH_SHORT).show()
                }
            }
        }
    }

    /**
     * A dark mode switch is handled here (manifest), not by a new activity: the page follows by
     * itself, the window keeps the old theme's colours unless told.
     */
    override fun onConfigurationChanged(newConfig: Configuration) {
        super.onConfigurationChanged(newConfig)
        theme.applyStyle(R.style.App, true)
        val colors = theme.obtainStyledAttributes(intArrayOf(android.R.attr.colorBackground))
        window.setBackgroundDrawable(ColorDrawable(colors.getColor(0, 0)))
        colors.recycle()
        val bars = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
            WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
        val dark = newConfig.uiMode and Configuration.UI_MODE_NIGHT_MASK == Configuration.UI_MODE_NIGHT_YES
        window.insetsController?.setSystemBarsAppearance(if (dark) 0 else bars, bars)
    }

    /** The previous page, and from the first one out of the app (its process stays). */
    private fun back() {
        if (web.canGoBack()) web.goBack() else moveTaskToBack(true)
    }

    /** The app may be closed from the recents at any time now: save what the editor holds. */
    override fun onPause() {
        web.evaluateJavascript("window.__fluffmindClose?.start()", null)
        super.onPause()
    }

    @SuppressLint("GestureBackNavigation")
    @Deprecated("Android 11 and 12 only: later versions use the callback of onCreate")
    override fun onBackPressed() = back()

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
         * Any app can listen on another port of the phone, and cookies ignore the port: nothing
         * is asked of one (card android-12). The WebView does not ask here about a redirect's
         * next address: for those the page's `Cross-Origin-Embedder-Policy` is what holds.
         */
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            val url = request.url
            val host = url.host?.lowercase() ?: return null
            if (!LOOPBACK.matches(host) || (url.scheme == "http" && url.authority == server?.authority)) {
                return null
            }
            return WebResourceResponse("text/plain", "utf-8", 403, "Forbidden", emptyMap(), "".byteInputStream())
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
