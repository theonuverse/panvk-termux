package com.termux.wayland

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log

/**
 * Test hooks for the on-device smoke runner, reachable only with the DUMP permission (the adb shell has it, other apps do not):
 *   am broadcast -a com.termux.wayland.CLIP_SET -p com.termux.wayland --es text hello   (sets Android's clipboard)
 *   am broadcast -a com.termux.wayland.CLIP_GET -p com.termux.wayland                   (logs "text=..." with tag twl-clip)
 *   am broadcast -a com.termux.wayland.STOP_SERVICE -p com.termux.wayland               (what the notification's Stop button does)
 */
class DebugReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        ClipboardBridge.init(context)
        when (intent.action) {
            "com.termux.wayland.CLIP_SET" -> ClipboardBridge.debugSet(intent.getStringExtra("text") ?: "")
            "com.termux.wayland.CLIP_GET" -> Log.i("twl-clip", "text=" + ClipboardBridge.debugGet())
            "com.termux.wayland.STOP_SERVICE" -> context.startService(Intent(context, CompositorService::class.java).setAction(CompositorService.ACTION_STOP))
        }
    }
}
