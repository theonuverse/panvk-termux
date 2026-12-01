package com.termux.wayland

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Handler
import android.os.Looper
import java.io.ByteArrayOutputStream

/**
 * Wayland <-> Android clipboard: text, HTML and images (PNG; other image types are converted). The compositor calls
 * [fromWayland] (through JNI, on its own thread) when a Wayland client copies; [pushToWayland] hands Android's clipboard to the
 * compositor. Android 10+ only lets the focused app read the clipboard, so the app also pushes when its window gets focus.
 * Images go to Android through [ClipProvider] (a content URI), and are read back through the content resolver.
 */
object ClipboardBridge {
    private var cm: ClipboardManager? = null
    private var appContext: Context? = null
    private val main = Handler(Looper.getMainLooper())
    /** What last crossed the bridge in either direction: a change we caused ourselves must not echo back. */
    @Volatile private var last: String? = null

    private const val MAX_TEXT = 4 shl 20
    private const val MAX_IMAGE = 32 shl 20

    /** the Settings switch "Sync clipboard": off = Wayland and Android clipboards stay separate */
    @Volatile var sync = true

    fun init(context: Context) {
        if (cm != null) return
        val app = context.applicationContext
        val manager = app.getSystemService(ClipboardManager::class.java) ?: return
        manager.addPrimaryClipChangedListener { pushToWayland() }
        appContext = app
        cm = manager
    }

    private fun signature(text: String?, html: String?, image: ByteArray?) =
        "t:${text?.hashCode()}:${text?.length}|h:${html?.hashCode()}:${html?.length}|i:${image?.contentHashCode()}:${image?.size}"

    /** Called from the compositor thread via JNI: the types a Wayland client offered (text/plain, text/html, image/png) and their bytes. */
    @JvmStatic
    fun fromWayland(mimes: Array<String>, data: Array<ByteArray>) {
        if (!sync) return
        val items = mimes.zip(data).toMap()
        val text = items["text/plain"]?.toString(Charsets.UTF_8)
        val html = items["text/html"]?.toString(Charsets.UTF_8)
        val png = items["image/png"]
        last = signature(text, html, png)
        main.post {
            val ctx = appContext ?: return@post
            val clip = when {
                png != null -> ClipData("Wayland", arrayOf("image/png"), ClipData.Item(ClipProvider.store(ctx, png))).also {
                    if (text != null) it.addItem(ctx.contentResolver, ClipData.Item(text))
                }
                html != null -> ClipData.newHtmlText("Wayland", text ?: html.replace(Regex("<[^>]*>"), ""), html)
                text != null -> ClipData.newPlainText("Wayland", text)
                else -> null
            }
            if (clip != null) cm?.setPrimaryClip(clip)
        }
    }

    /** Smoke-test hooks (see DebugReceiver). */
    fun debugSet(text: String) {
        cm?.setPrimaryClip(ClipData.newPlainText("debug", text))
    }

    fun debugGet(): String {
        val clip = try { cm?.primaryClip } catch (e: SecurityException) { null } ?: return "<unreadable>"
        return if (clip.itemCount == 0) "<empty>" else clip.getItemAt(0).coerceToText(null).toString()
    }

    /** html set from the debug receiver, for the smoke runner */
    fun debugSetHtml(text: String, html: String) {
        cm?.setPrimaryClip(ClipData.newHtmlText("debug", text, html))
    }

    /** An image on the Android clipboard (a 16x16 red PNG, through ClipProvider like a real image copy), for the smoke runner. */
    fun debugSetPng() {
        val ctx = appContext ?: return
        val bmp = Bitmap.createBitmap(16, 16, Bitmap.Config.ARGB_8888).also { it.eraseColor(0xFFFF0000.toInt()) }
        val png = ByteArrayOutputStream().also { bmp.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
        cm?.setPrimaryClip(ClipData("debug", arrayOf("image/png"), ClipData.Item(ClipProvider.store(ctx, png))))
    }

    /** What the Android clipboard holds as an image: "png <bytes> valid|invalid" or "none" (a Wayland image copy arrives as a content URI). */
    fun debugGetImage(): String {
        val ctx = appContext ?: return "no-context"
        val clip = try { cm?.primaryClip } catch (e: SecurityException) { null } ?: return "unreadable"
        for (i in 0 until clip.itemCount) {
            val uri = clip.getItemAt(i).uri ?: continue
            val type = ctx.contentResolver.getType(uri) ?: clip.description.getMimeType(0)
            val bytes = readImage(ctx, uri, type) ?: continue
            return "png ${bytes.size} " + if (bytes.size > 8 && bytes[1] == 'P'.code.toByte() && bytes[2] == 'N'.code.toByte()) "valid" else "invalid"
        }
        return "none"
    }

    fun pushToWayland() {
        if (!sync) return
        val manager = cm ?: return
        val ctx = appContext ?: return
        val clip = try { manager.primaryClip } catch (e: SecurityException) { null } ?: return
        if (clip.itemCount == 0) return
        var text: String? = null
        var html: String? = null
        var image: ByteArray? = null
        for (i in 0 until clip.itemCount) {
            val item = clip.getItemAt(i)
            if (text == null) text = item.text?.toString()
            if (html == null) html = item.htmlText
            val uri = item.uri
            if (image == null && uri != null) {
                val type = try { ctx.contentResolver.getType(uri) } catch (e: Exception) { null }
                if (type != null && type.startsWith("image/")) image = readImage(ctx, uri, type)
            }
        }
        if (text == null && html == null && image == null) text = clip.getItemAt(0).coerceToText(ctx)?.toString()
        if (text != null && text.length > MAX_TEXT) text = null
        if (text.isNullOrEmpty() && html == null && image == null) return
        val sig = signature(text, html, image)
        if (sig == last) return
        last = sig
        val mimes = ArrayList<String>()
        val data = ArrayList<ByteArray>()
        if (!text.isNullOrEmpty()) { mimes.add("text/plain"); data.add(text.toByteArray(Charsets.UTF_8)) }
        if (html != null && html.length <= MAX_TEXT) { mimes.add("text/html"); data.add(html.toByteArray(Charsets.UTF_8)) }
        if (image != null) { mimes.add("image/png"); data.add(image) }
        Native.clipboardDataFromAndroid(mimes.toTypedArray(), data.toTypedArray())
    }

    /** The image behind a clip URI as PNG bytes (other formats are decoded and re-encoded); null when unreadable or too big. */
    private fun readImage(ctx: Context, uri: android.net.Uri, type: String): ByteArray? = try {
        val bytes = ctx.contentResolver.openInputStream(uri)?.use { it.readNBytes(MAX_IMAGE + 1) }
        when {
            bytes == null || bytes.size > MAX_IMAGE -> null
            type == "image/png" -> bytes
            else -> BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.let { bmp ->
                ByteArrayOutputStream().also { bmp.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray().takeIf { it.size <= MAX_IMAGE }
            }
        }
    } catch (e: Exception) {
        null
    }
}
