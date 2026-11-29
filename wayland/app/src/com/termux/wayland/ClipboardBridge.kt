package com.termux.wayland

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Handler
import android.os.Looper

/**
 * Wayland <-> Android clipboard (text only). The compositor calls [fromWayland] (through JNI, on its own thread) when a
 * Wayland client copies; [pushToWayland] hands Android's clipboard to the compositor. Android 10+ only lets the focused
 * app read the clipboard, so the app also pushes when its window gets focus.
 */
object ClipboardBridge {
    private var cm: ClipboardManager? = null
    private val main = Handler(Looper.getMainLooper())
    /** The last text that crossed the bridge in either direction: a change we caused ourselves must not echo back. */
    @Volatile private var last: String? = null

    fun init(context: Context) {
        if (cm != null) return
        val manager = context.applicationContext.getSystemService(ClipboardManager::class.java) ?: return
        manager.addPrimaryClipChangedListener { pushToWayland() }
        cm = manager
    }

    /** Called from the compositor thread via JNI. */
    @JvmStatic
    fun fromWayland(text: String) {
        last = text
        main.post { cm?.setPrimaryClip(ClipData.newPlainText("Wayland", text)) }
    }

    /** Smoke-test hooks (see DebugReceiver). */
    fun debugSet(text: String) {
        cm?.setPrimaryClip(ClipData.newPlainText("debug", text))
    }

    fun debugGet(): String {
        val clip = try { cm?.primaryClip } catch (e: SecurityException) { null } ?: return "<unreadable>"
        return if (clip.itemCount == 0) "<empty>" else clip.getItemAt(0).coerceToText(null).toString()
    }

    fun pushToWayland() {
        val manager = cm ?: return
        val clip = try { manager.primaryClip } catch (e: SecurityException) { null } ?: return
        if (clip.itemCount == 0) return
        val text = clip.getItemAt(0).coerceToText(null)?.toString() ?: return
        if (text.isEmpty() || text == last) return
        last = text
        Native.clipboardFromAndroid(text)
    }
}
