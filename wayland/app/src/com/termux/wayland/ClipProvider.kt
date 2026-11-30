package com.termux.wayland

import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.database.Cursor
import android.database.MatrixCursor
import android.net.Uri
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import java.io.File
import java.io.FileNotFoundException

/**
 * Serves the image of the last Wayland copy to the apps that paste it: a content URI in the clipboard (read permission is
 * granted by the clipboard itself). Only the newest image is kept, in the app's cache.
 */
class ClipProvider : ContentProvider() {
    override fun onCreate() = true

    private fun file(uri: Uri): File {
        val name = uri.lastPathSegment ?: throw FileNotFoundException()
        if (name.contains('/') || name.contains("..")) throw FileNotFoundException()
        return File(dir(context!!), name).also { if (!it.isFile) throw FileNotFoundException() }
    }

    override fun openFile(uri: Uri, mode: String): ParcelFileDescriptor {
        if (mode != "r") throw FileNotFoundException("read only")
        return ParcelFileDescriptor.open(file(uri), ParcelFileDescriptor.MODE_READ_ONLY)
    }

    override fun getType(uri: Uri) = "image/png"

    override fun query(uri: Uri, projection: Array<out String>?, selection: String?, args: Array<out String>?, order: String?): Cursor? {
        val f = try { file(uri) } catch (e: FileNotFoundException) { return null }
        val cols = projection ?: arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE)
        return MatrixCursor(cols).also { c ->
            c.addRow(cols.map { if (it == OpenableColumns.SIZE) f.length() else f.name })
        }
    }

    override fun insert(uri: Uri, values: ContentValues?): Uri? = null
    override fun delete(uri: Uri, selection: String?, args: Array<out String>?) = 0
    override fun update(uri: Uri, values: ContentValues?, selection: String?, args: Array<out String>?) = 0

    companion object {
        const val AUTHORITY = "com.termux.wayland.clip"

        private fun dir(ctx: Context) = File(ctx.cacheDir, "clip").also { it.mkdirs() }

        /** Writes the image (replacing the older ones) and returns its content URI. */
        fun store(ctx: Context, png: ByteArray): Uri {
            val d = dir(ctx)
            d.listFiles()?.forEach { it.delete() }
            val name = "clip-${System.nanoTime()}.png"
            File(d, name).writeBytes(png)
            return Uri.parse("content://$AUTHORITY/$name")
        }
    }
}
