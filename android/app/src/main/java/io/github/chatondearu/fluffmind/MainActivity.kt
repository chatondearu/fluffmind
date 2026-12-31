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
import android.provider.DocumentsContract
import android.view.ViewGroup.LayoutParams
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.webkit.CookieManager
import android.webkit.URLUtil
import android.webkit.ValueCallback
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
import java.net.HttpURLConnection
import java.net.Proxy
import java.net.URL
import kotlin.concurrent.thread

/** `packages/editor-blocks/src/loopback.ts`'s hosts, as the WebView writes them in a URL. */
private val LOOPBACK = Regex(
    """127(\.\d+){3}|0\.0\.0\.0|\[?::1?]?|\[?::ffff:7f[0-9a-f]{2}:[0-9a-f]{1,4}]?|(.*\.)?localhost\.?""",
)

/** The answers of the system pickers. */
private const val SAVE_TO = 1
private const val PICK_FILES = 2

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
            webChromeClient = Chrome()
            setDownloadListener { url, _, disposition, type, _ -> saveTo(url, disposition, type) }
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
        val context = applicationContext
        thread {
            val started = runCatching { Native.start(context, files).split('\n', limit = 2) }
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

    /** The app's address being downloaded, until the user picked where it goes. */
    private var download: String? = null
    /** The page's file input, waiting for the picker's answer. */
    private var chooser: ValueCallback<Array<Uri>>? = null

    private fun ownServer(url: Uri) = url.scheme == "http" && url.authority == server?.authority

    /** "Save to…": the system's document picker says where a download of the app goes. */
    private fun saveTo(url: String, disposition: String?, type: String?) {
        if (!ownServer(Uri.parse(url))) return
        download = url
        val name = disposition?.let { Regex("filename\\*=UTF-8''([^;]+)").find(it) }
            ?.let { Uri.decode(it.groupValues[1]) }
            ?: URLUtil.guessFileName(url, disposition, type)
        val create = Intent(Intent.ACTION_CREATE_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType(type?.ifEmpty { null } ?: "application/octet-stream")
            .putExtra(Intent.EXTRA_TITLE, name)
        try {
            startActivityForResult(create, SAVE_TO)
        } catch (_: ActivityNotFoundException) {
            Toast.makeText(this, R.string.save_failed, Toast.LENGTH_LONG).show()
        }
    }

    /** Asks the server again, with the page's session, and writes the answer into `target`. */
    private fun save(target: Uri) {
        // Empty if the activity was restarted under the picker: nothing to write then.
        val url = download
        download = null
        val cookie = url?.let { CookieManager.getInstance().getCookie(it) }
        thread {
            var written = false
            val saved = url != null && runCatching {
                val request = URL(url).openConnection(Proxy.NO_PROXY) as HttpURLConnection
                try {
                    request.instanceFollowRedirects = false
                    request.setRequestProperty("Cookie", cookie)
                    check(request.responseCode == 200) { "${request.responseCode}" }
                    request.inputStream.use { from ->
                        contentResolver.openOutputStream(target, "wt")!!.use {
                            written = true
                            from.copyTo(it)
                        }
                    }
                } finally {
                    request.disconnect()
                }
            }.isSuccess
            // Neither half a file nor an empty one left behind; a file the user chose to replace
            // stays as it was when nothing was written into it.
            if (!saved) runCatching {
                val empty = contentResolver.openAssetFileDescriptor(target, "r")!!.use { it.length == 0L }
                if (written || empty) DocumentsContract.deleteDocument(contentResolver, target)
            }
            runOnUiThread {
                val said = if (saved) R.string.saved else R.string.save_failed
                Toast.makeText(applicationContext, said, Toast.LENGTH_LONG).show()
            }
        }
    }

    @Deprecated("Without androidx, this is where an activity's answer comes")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        val picked = data?.takeIf { resultCode == RESULT_OK }
        when (requestCode) {
            SAVE_TO -> picked?.data?.let { save(it) }
            PICK_FILES -> {
                val several = picked?.clipData?.let { clip ->
                    Array(clip.itemCount) { clip.getItemAt(it).uri }
                }
                // Always answered, or the input stays deaf.
                chooser?.onReceiveValue(several ?: picked?.data?.let { arrayOf(it) })
                chooser = null
            }
        }
    }

    private inner class Chrome : WebChromeClient() {
        /** A file input of the page (an import, an attachment): the system's picker. */
        override fun onShowFileChooser(
            view: WebView,
            callback: ValueCallback<Array<Uri>>,
            params: FileChooserParams,
        ): Boolean {
            chooser?.onReceiveValue(null)
            chooser = callback
            val types = params.acceptTypes.filter { '/' in it }.toMutableList()
            // Providers name a zip in several ways: none of them is greyed out.
            if ("application/zip" in types) {
                types += listOf("application/x-zip-compressed", "application/octet-stream")
            }
            val open = Intent(Intent.ACTION_OPEN_DOCUMENT)
                .addCategory(Intent.CATEGORY_OPENABLE)
                .setType("*/*")
                .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, params.mode == FileChooserParams.MODE_OPEN_MULTIPLE)
            if (types.isNotEmpty()) open.putExtra(Intent.EXTRA_MIME_TYPES, types.toTypedArray())
            return try {
                startActivityForResult(open, PICK_FILES)
                true
            } catch (_: ActivityNotFoundException) {
                chooser = null
                false
            }
        }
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
