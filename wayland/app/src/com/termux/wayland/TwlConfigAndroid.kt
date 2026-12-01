package com.termux.wayland

import android.content.Context
import android.provider.Settings

/** The Android side of [TwlConfig]: the test-mode flag `settings put global twl_test_until <epoch ms>` (set by the device test runner, expires by itself). */
object TwlConfigAndroid {
    fun init(context: Context) {
        val resolver = context.applicationContext.contentResolver
        TwlConfig.testModeCheck = {
            val until = try { Settings.Global.getString(resolver, "twl_test_until")?.toLongOrNull() } catch (e: Exception) { null }
            until != null && System.currentTimeMillis() < until
        }
    }
}
