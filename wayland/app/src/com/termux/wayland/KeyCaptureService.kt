package com.termux.wayland

import android.accessibilityservice.AccessibilityService
import android.view.KeyEvent
import android.view.accessibility.AccessibilityEvent

/** Key-event filter only (it never reads the screen): gives the compositor the keys (Super, Alt+Tab, Esc ...) Android would otherwise use itself. */
class KeyCaptureService : AccessibilityService() {
    override fun onKeyEvent(e: KeyEvent): Boolean = MainActivity.instance?.injectKey(e) ?: false
    override fun onAccessibilityEvent(e: AccessibilityEvent?) {}
    override fun onInterrupt() {}
}
