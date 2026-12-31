package io.github.chatondearu.fluffmind

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import android.webkit.MimeTypeMap
import java.io.File
import java.io.FileNotFoundException
import java.util.UUID

/**
 * The only files another app is ever given: copies in the app's cache, each in a folder of its
 * own. Not exported (manifest): an app reads or writes one only through the grant on the intent
 * that names it (the viewer of "Open in…", the camera writing a photo).
 */
class SharedFiles : ContentProvider() {
    companion object {
        private const val FOLDER = "shared"
        private const val KEPT_MS = 24 * 60 * 60 * 1000L

        /** An empty place for a new file called `name`, and the address that names it. */
        fun create(context: Context, name: String): Pair<File, Uri> {
            val id = UUID.randomUUID().toString()
            val folder = File(File(context.cacheDir, FOLDER), id).apply { mkdirs() }
            val safe = name.substringAfterLast('/').takeUnless { it in setOf("", ".", "..") } ?: "file"
            val uri = Uri.Builder().scheme("content").authority("${context.packageName}.files")
                .appendPath(id).appendPath(safe).build()
            return File(folder, safe) to uri
        }

        /** Copies made more than a day ago go: an app given one has read it by then. */
        fun sweep(context: Context) {
            val old = System.currentTimeMillis() - KEPT_MS
            File(context.cacheDir, FOLDER).listFiles()
                ?.filter { it.lastModified() < old }
                ?.forEach { it.deleteRecursively() }
        }

        fun typeOf(name: String): String {
            val extension = name.substringAfterLast('.', "").lowercase()
            // Android 11 does not know AVIF.
            if (extension == "avif") return "image/avif"
            return MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension)
                ?: "application/octet-stream"
        }
    }

    private fun file(uri: Uri): File {
        val root = File(context!!.cacheDir, FOLDER).canonicalFile
        val file = File(root, uri.pathSegments.joinToString("/")).canonicalFile
        if (uri.pathSegments.size != 2 || file.parentFile?.parentFile != root) {
            throw FileNotFoundException(uri.toString())
        }
        return file
    }

    override fun onCreate() = true

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor =
        ParcelFileDescriptor.open(file(uri), ParcelFileDescriptor.parseMode(mode))

    /** The name and size, which the WebView and viewers ask for. */
    override fun query(
        uri: Uri,
        projection: Array<String>?,
        selection: String?,
        selectionArgs: Array<String>?,
        sortOrder: String?,
    ): Cursor {
        val file = file(uri)
        val columns = projection ?: arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        return MatrixCursor(columns).apply {
            addRow(
                columns.map {
                    when (it) {
                        OpenableColumns.DISPLAY_NAME -> file.name
                        OpenableColumns.SIZE -> file.length()
                        else -> null
                    }
                },
            )
        }
    }

    override fun getType(uri: Uri) = typeOf(uri.lastPathSegment.orEmpty())

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null

    override fun update(uri: Uri, values: ContentValues?, selection: String?, selectionArgs: Array<String>?) = 0

    override fun delete(uri: Uri, selection: String?, selectionArgs: Array<String>?) = 0
}
