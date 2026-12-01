package com.termux.wayland

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log

/**
 * Test hooks for the on-device smoke runner, reachable only with the DUMP permission (the adb shell has it, other apps do not):
 *   am broadcast -a com.termux.wayland.CLIP_SET -p com.termux.wayland --es text hello   (sets Android's clipboard)
 *   am broadcast -a com.termux.wayland.CLIP_GET -p com.termux.wayland                   (logs "text=..." with tag twl-clip)
 *   am broadcast -a com.termux.wayland.TOUCH_MODE -p com.termux.wayland --es mode trackpad|direct
 *   am broadcast -a com.termux.wayland.EXTRA_KEYS -p com.termux.wayland --ez on true|false   (pin the extra-keys bar)
 *   am broadcast -a com.termux.wayland.SCALE -p com.termux.wayland --ei scale120 240   (0 = automatic; takes effect at the next window change)
 *   am broadcast -a com.termux.wayland.STOP_SERVICE -p com.termux.wayland               (what the notification's Stop button does)
 *   am broadcast -a com.termux.wayland.KEYBOARD_TOGGLE|IME_STATE ...                    (soft keyboard; IME_STATE logs "shown=.. enabled=.." with tag twl-ime)
 *   am broadcast -a com.termux.wayland.IME_COMMIT|IME_COMPOSE --es text hi ...          (what the keyboard's InputConnection receives)
 *   am broadcast -a com.termux.wayland.IME_DELETE --ei before 1 --ei after 0 ... | IME_FINISH
 */
class DebugReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        TwlConfigAndroid.init(context)
        ClipboardBridge.init(context)
        when (intent.action) {
            "com.termux.wayland.CLIP_SET" -> ClipboardBridge.debugSet(intent.getStringExtra("text") ?: "")
            "com.termux.wayland.CLIP_SET_HTML" -> ClipboardBridge.debugSetHtml(intent.getStringExtra("text") ?: "", intent.getStringExtra("html") ?: "")
            "com.termux.wayland.CONFIG_SET" -> TwlConfig.set(intent.getStringExtra("key").orEmpty(), intent.getStringExtra("value").orEmpty())
            "com.termux.wayland.CONFIG_GET" -> Log.i("twl-config", TwlConfig.load().entries.joinToString(" ") { "${it.key}=${it.value}" })
            // diagnostics (adb only): the first lines of a file the app's user (Termux's) can read, logged with tag twl-file
            "com.termux.wayland.FILE_GET" -> runCatching { java.io.File(intent.getStringExtra("path").orEmpty()).readLines().take(60).forEachIndexed { i, l -> Log.i("twl-file", "${i + 1}: $l") } }.onFailure { Log.i("twl-file", "error: $it") }
            "com.termux.wayland.CLIP_SET_PNG" -> ClipboardBridge.debugSetPng()
            "com.termux.wayland.CLIP_GET_IMAGE" -> Log.i("twl-clip", "image=" + ClipboardBridge.debugGetImage())
            "com.termux.wayland.CLIP_GET" -> Log.i("twl-clip", "text=" + ClipboardBridge.debugGet())
            "com.termux.wayland.WM" -> {
                val cmd = intent.getStringExtra("cmd").orEmpty()
                // a layout change is remembered like the notification button does
                if (cmd.startsWith("mode:") && cmd.substring(5) in listOf("full", "floating", "tiling")) {
                    context.getSharedPreferences("settings", Context.MODE_PRIVATE).edit().putString("wm_mode", cmd.substring(5)).apply()
                }
                Native.wm(cmd)
            }
            "com.termux.wayland.TOUCH_MODE" -> {
                val trackpad = intent.getStringExtra("mode") == "trackpad"
                context.getSharedPreferences("settings", Context.MODE_PRIVATE).edit().putString("touch_mode", if (trackpad) "trackpad" else "direct").apply()
                (DisplayBridge.activity as? MainActivity)?.setTouchMode(trackpad)
            }
            "com.termux.wayland.EXTRA_KEYS" -> {
                val on = intent.getBooleanExtra("on", true)
                context.getSharedPreferences("settings", Context.MODE_PRIVATE).edit().putBoolean("extra_keys", on).apply()
                MainActivity.instance?.setExtraKeysPinned(on)
            }
            "com.termux.wayland.SCALE" -> {
                // 0 = back to automatic
                val v = intent.getIntExtra("scale120", 0)
                context.getSharedPreferences("settings", Context.MODE_PRIVATE).edit().putInt("scale120", v).apply()
            }
            "com.termux.wayland.LAYOUT" -> Native.setLayout(intent.getStringExtra("id").orEmpty())
            "com.termux.wayland.KEYBOARD_TOGGLE" -> ImeBridge.view?.toggleKeyboard()
            "com.termux.wayland.IME_STATE" -> {
                val s = ImeBridge.state
                Log.i("twl-ime", "shown=${ImeBridge.view?.keyboardShown()} enabled=${s.enabled} purpose=${s.purpose} conn=${ImeBridge.view?.connection != null} wantCapture=${ImeBridge.wantCapture} captured=${ImeBridge.view?.hasPointerCapture()}")
            }
            // go through the view's InputConnection when a session exists: the same code a real keyboard reaches
            "com.termux.wayland.IME_COMMIT" -> intent.getStringExtra("text").orEmpty().let { t -> ImeBridge.view?.connection?.commitText(t, 1) ?: Native.imeCommit(t) }
            "com.termux.wayland.IME_COMPOSE" -> intent.getStringExtra("text").orEmpty().let { t -> ImeBridge.view?.connection?.setComposingText(t, 1) ?: Native.imeComposing(t, t.length) }
            "com.termux.wayland.IME_DELETE" -> ImeBridge.view?.connection?.deleteSurroundingText(intent.getIntExtra("before", 0), intent.getIntExtra("after", 0))
            "com.termux.wayland.IME_FINISH" -> ImeBridge.view?.connection?.finishComposingText() ?: Native.imeFinish()
            "com.termux.wayland.STOP_SERVICE" -> context.startService(Intent(context, CompositorService::class.java).setAction(CompositorService.ACTION_STOP))
        }
    }
}
