package io.github.chatondearu.fluffmind

import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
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
import android.os.ext.SdkExtensions
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.util.Log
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
import java.io.File
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.Proxy
import java.net.URL
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import kotlin.concurrent.thread

/** `packages/editor-blocks/src/loopback.ts`'s hosts, as the WebView writes them in a URL. */
private val LOOPBACK = Regex(
    """127(\.\d+){3}|0\.0\.0\.0|\[?::1?]?|\[?::ffff:7f[0-9a-f]{2}:[0-9a-f]{1,4}]?|(.*\.)?localhost\.?""",
)

/** The answers of the system pickers. */
private const val SAVE_TO = 1
private const val PICK_FILES = 2
private const val TAKE_PHOTO = 3

/** The page's vault files (`/api/attachments/<path>`): opened or saved, never shown here. */
private fun isAttachment(url: Uri) = url.path?.startsWith("/api/attachments/") == true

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
            setDownloadListener { url, _, disposition, type, _ ->
                val address = Uri.parse(url)
                if (ownServer(address) && isAttachment(address)) {
                    offer(address)
                } else {
                    val name = disposition?.let { Regex("filename\\*=UTF-8''([^;]+)").find(it) }
                        ?.let { Uri.decode(it.groupValues[1]) }
                        ?: URLUtil.guessFileName(url, disposition, type)
                    saveTo(url, name, type)
                }
            }
        }
        SharedFiles.sweep(this)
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
        save()
        super.onPause()
    }

    private fun save() = web.evaluateJavascript("window.__fluffmindClose?.save()", null)

    /** Brings the other devices' changes; the page hears of them from its event stream. */
    override fun onStart() {
        super.onStart()
        // Whether this activity knows its server yet or not: a new one of a living process
        // does not, and its server is running. Does nothing before the server exists.
        thread { Native.foreground() }
    }

    /**
     * Sends the phone's changes (card android-6): the editor saves first, and the service is
     * started now, while the system still allows it.
     */
    override fun onStop() {
        super.onStop()
        if (server == null) return
        // Again: a keyboard may have committed its text since `onPause`.
        save()
        val saved = CountDownLatch(1)
        SyncService.pageSaved = saved
        try {
            startForegroundService(Intent(this, SyncService::class.java))
        } catch (e: IllegalStateException) {
            // Refused (the app is not seen as on screen any more): run without it.
            Log.w("fluffmind", "leave: no service: ${e.message}")
            thread {
                saved.await(SAVE_WAIT_MS, TimeUnit.MILLISECONDS)
                Native.leave()
            }
        }
        whenSaved(saved, SystemClock.elapsedRealtime() + SAVE_WAIT_MS)
    }

    /** Counts `saved` down once the page has no save in flight, or is gone. */
    private fun whenSaved(saved: CountDownLatch, until: Long) {
        if (isDestroyed) return saved.countDown()
        web.evaluateJavascript("window.__fluffmindClose?.saved() ?? true") {
            if (it == "true") {
                saved.countDown()
            } else if (SystemClock.elapsedRealtime() < until) {
                frame.postDelayed({ whenSaved(saved, until) }, 100)
            }
        }
    }

    @SuppressLint("GestureBackNavigation")
    @Deprecated("Android 11 and 12 only: later versions use the callback of onCreate")
    override fun onBackPressed() = back()

    override fun onDestroy() {
        // Nothing left to wait for: the leave run must not hang on a page that is gone.
        SyncService.pageSaved?.countDown()
        frame.removeAllViews()
        web.destroy()
        super.onDestroy()
    }

    /** The app's address being downloaded, until the user picked where it goes. */
    private var download: String? = null
    /** The page's file input, waiting for the picker's answer. */
    private var chooser: ValueCallback<Array<Uri>>? = null

    private fun ownServer(url: Uri) = url.scheme == "http" && url.authority == server?.authority

    /** "Open in new tab" and a PDF's "Open": a WebView has no tabs and shows no PDF. */
    private fun offer(url: Uri) {
        val name = url.lastPathSegment ?: return
        val choices = arrayOf(getString(R.string.open_in), getString(R.string.save_to))
        AlertDialog.Builder(this)
            .setTitle(name)
            .setItems(choices) { _, choice ->
                if (choice == 0) openIn(url.toString(), name) else saveTo(url.toString(), name, SharedFiles.typeOf(name))
            }
            .show()
    }

    /**
     * The server's answer for `url`, asked again with the page's session, handed to `write` with
     * its type. Another app gets the bytes only: never this address or the cookie.
     */
    private fun fetch(url: String, cookie: String?, write: (InputStream, String?) -> Unit) {
        val request = URL(url).openConnection(Proxy.NO_PROXY) as HttpURLConnection
        try {
            request.instanceFollowRedirects = false
            request.setRequestProperty("Cookie", cookie)
            check(request.responseCode == 200) { "${request.responseCode}" }
            request.inputStream.use { write(it, request.contentType) }
        } finally {
            request.disconnect()
        }
    }

    /** "Open in…": a copy in the app's cache, readable by the app the user picks, that once. */
    private fun openIn(url: String, name: String) {
        val cookie = CookieManager.getInstance().getCookie(url)
        thread {
            val (file, uri) = SharedFiles.create(this, name)
            var type: String? = null
            val copied = runCatching {
                fetch(url, cookie) { from, served ->
                    type = served
                    file.outputStream().use { from.copyTo(it) }
                }
            }.isSuccess
            runOnUiThread {
                if (!copied) {
                    Toast.makeText(applicationContext, R.string.open_failed, Toast.LENGTH_LONG).show()
                    return@runOnUiThread
                }
                if (isDestroyed) return@runOnUiThread
                val view = Intent(Intent.ACTION_VIEW)
                    .setDataAndType(uri, type ?: SharedFiles.typeOf(name))
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                view.clipData = ClipData.newRawUri(name, uri)
                startActivity(Intent.createChooser(view, getString(R.string.open_in)))
            }
        }
    }

    /** "Save to…": the system's document picker says where a download of the app goes. */
    private fun saveTo(url: String, name: String, type: String?) {
        if (!ownServer(Uri.parse(url))) return
        download = url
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
                fetch(url, cookie) { from, _ ->
                    contentResolver.openOutputStream(target, "wt")!!.use {
                        written = true
                        from.copyTo(it)
                    }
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
                answer(several ?: picked?.data?.let { arrayOf(it) })
            }
            TAKE_PHOTO -> {
                // The camera wrote where it was told: the answer carries nothing.
                val taken = photo?.takeIf { resultCode == RESULT_OK && it.first.length() > 0 }
                photo = null
                answer(taken?.let { arrayOf(it.second) })
            }
        }
    }

    /** Where the camera was told to write. */
    private var photo: Pair<File, Uri>? = null

    /** The file input is always answered (`null`: cancelled), or it stays deaf. */
    private fun answer(files: Array<Uri>?) {
        chooser?.onReceiveValue(files)
        chooser = null
    }

    private fun ask(intent: Intent, request: Int) {
        try {
            startActivityForResult(intent, request)
        } catch (_: ActivityNotFoundException) {
            Toast.makeText(this, R.string.no_app, Toast.LENGTH_LONG).show()
            answer(null)
        }
    }

    private fun takePhoto() {
        val name = "photo-${SimpleDateFormat("yyyyMMdd-HHmmss", Locale.ROOT).format(Date())}.jpg"
        val target = SharedFiles.create(this, name)
        photo = target
        val capture = Intent(MediaStore.ACTION_IMAGE_CAPTURE)
            .putExtra(MediaStore.EXTRA_OUTPUT, target.second)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION)
        capture.clipData = ClipData.newRawUri(name, target.second)
        ask(capture, TAKE_PHOTO)
    }

    /** The system's photo picker: from Android 13, and on 11 and 12 once updated by Play. */
    private fun hasPhotoPicker() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU ||
        SdkExtensions.getExtensionVersion(Build.VERSION_CODES.R) >= 2

    @SuppressLint("NewApi")
    private fun pickPhotos(several: Boolean) {
        val pick = Intent(MediaStore.ACTION_PICK_IMAGES).setType("image/*")
        if (several) pick.putExtra(MediaStore.EXTRA_PICK_IMAGES_MAX, MediaStore.getPickImagesMaxLimit())
        ask(pick, PICK_FILES)
    }

    private fun pickDocuments(types: List<String>, several: Boolean) {
        val open = Intent(Intent.ACTION_OPEN_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType("*/*")
            .putExtra(Intent.EXTRA_ALLOW_MULTIPLE, several)
        if (types.isNotEmpty()) open.putExtra(Intent.EXTRA_MIME_TYPES, types.toTypedArray())
        ask(open, PICK_FILES)
    }

    private inner class Chrome : WebChromeClient() {
        /**
         * A file input of the page. One that takes images (an attachment) asks first: the
         * camera, the photo picker or the files. Another (an import) goes to the files.
         */
        override fun onShowFileChooser(
            view: WebView,
            callback: ValueCallback<Array<Uri>>,
            params: FileChooserParams,
        ): Boolean {
            answer(null)
            chooser = callback
            // `accept` holds types and extensions; the pickers take types.
            val types = params.acceptTypes.filter { it.isNotBlank() }
                .map { it.trim() }
                .map { if ('/' in it) it else SharedFiles.typeOf(it) }
                .distinct()
                .toMutableList()
            // Providers name a zip in several ways: none of them is greyed out.
            if ("application/zip" in types) {
                types += listOf("application/x-zip-compressed", "application/octet-stream")
            }
            val several = params.mode == FileChooserParams.MODE_OPEN_MULTIPLE
            if ("image/jpeg" !in types) {
                pickDocuments(types, several)
                return true
            }
            val sources = buildList<Pair<Int, () -> Unit>> {
                add(R.string.take_photo to { takePhoto() })
                if (hasPhotoPicker()) add(R.string.pick_photos to { pickPhotos(several) })
                add(R.string.pick_files to { pickDocuments(types, several) })
            }
            AlertDialog.Builder(this@MainActivity)
                .setItems(sources.map { getString(it.first) }.toTypedArray()) { _, i -> sources[i].second() }
                .setOnCancelListener { answer(null) }
                .show()
            return true
        }
    }

    private inner class Client : WebViewClient() {
        /** Only the app's own server loads here; web and mail links open in their app. */
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            val url = request.url
            if (!request.isForMainFrame) return false
            if (ownServer(url)) {
                // A new tab is this view here (`window.open`, `target=_blank`).
                if (!isAttachment(url)) return false
                offer(url)
                return true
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
