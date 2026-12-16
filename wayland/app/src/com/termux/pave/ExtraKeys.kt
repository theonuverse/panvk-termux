package com.termux.pave

import android.content.Context
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.view.Gravity
import android.view.View
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.TextView

/**
 * Row of keys a touch screen lacks: Esc, Tab, sticky Ctrl/Alt/Shift/Super, arrows, Home/End/PgUp/PgDn, Del (the row scrolls). Then F1-F12.
 * It does not take focus, so the soft keyboard stays up. The logic (sticky modifiers) is `StickyKeys`.
 */
class ExtraKeys(context: Context, private val sticky: StickyKeys) : HorizontalScrollView(context) {
    private val dp = context.resources.displayMetrics.density
    private val modifierButtons = HashMap<Int, TextView>()
    val barHeight = (44 * dp).toInt()

    init {
        isHorizontalScrollBarEnabled = false
        setBackgroundColor(Color.rgb(32, 33, 36))
        isFocusable = false
        val row = LinearLayout(context).apply { orientation = LinearLayout.HORIZONTAL; gravity = Gravity.CENTER_VERTICAL }
        addView(row, LayoutParams(LayoutParams.WRAP_CONTENT, barHeight))
        fun key(label: String, code: Int) = row.addView(button(label, code, StickyKeys.isModifier(code)))
        key("Esc", 111); key("Tab", 61)
        key("Ctrl", StickyKeys.CTRL); key("Alt", StickyKeys.ALT); key("Shift", StickyKeys.SHIFT); key("Super", StickyKeys.SUPER)
        key("←", 21); key("↑", 19); key("↓", 20); key("→", 22)
        key("Home", 122); key("End", 123); key("PgUp", 92); key("PgDn", 93); key("Del", 112)
        key("-", 69); key("/", 76); key("|", 0)
        for (n in 1..12) key("F$n", android.view.KeyEvent.KEYCODE_F1 + n - 1)
    }

    private fun button(label: String, code: Int, modifier: Boolean): TextView = TextView(context).apply {
        text = label
        setTextColor(Color.WHITE)
        textSize = 14f
        typeface = Typeface.DEFAULT_BOLD
        gravity = Gravity.CENTER
        isFocusable = false
        minWidth = (44 * dp).toInt()
        setPadding((10 * dp).toInt(), 0, (10 * dp).toInt(), 0)
        layoutParams = LinearLayout.LayoutParams(LayoutParams.WRAP_CONTENT, (36 * dp).toInt()).apply { setMargins((3 * dp).toInt(), 0, (3 * dp).toInt(), 0) }
        background = shape(Color.rgb(60, 64, 67))
        if (modifier) modifierButtons[code] = this
        if (code == 0) { // "|" is Shift+Backslash: sent as that
            setOnClickListener { sticky.tapModifier(StickyKeys.SHIFT); sticky.pressKey(73); refresh() }
        } else {
            setOnClickListener {
                if (modifier) sticky.tapModifier(code) else sticky.pressKey(code)
                refresh()
            }
        }
    }

    private fun shape(color: Int) = GradientDrawable().apply { setColor(color); cornerRadius = 8 * dp }

    /** Show which modifiers are armed (lighter) or locked (accent). */
    fun refresh() {
        for ((code, b) in modifierButtons) {
            b.background = shape(when (sticky.state(code)) {
                StickyKeys.State.OFF -> Color.rgb(60, 64, 67)
                StickyKeys.State.ONCE -> Color.rgb(95, 99, 104)
                StickyKeys.State.LOCK -> Color.rgb(26, 115, 232)
            })
        }
    }
}
