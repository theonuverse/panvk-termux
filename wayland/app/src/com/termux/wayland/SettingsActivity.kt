package com.termux.wayland

import android.app.Activity
import android.app.AlertDialog
import android.content.Context
import android.content.Intent
import android.content.res.ColorStateList
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.os.Bundle
import android.provider.Settings
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.SeekBar
import android.widget.Switch
import android.widget.TextView

/**
 * The settings screen, in the launcher's Material 3 look (segmented tiles with large outer corners, primary-coloured section titles, switches,
 * sliders, segmented choices) built from plain Views. Every choice is saved in SharedPreferences "settings" and applied to the running compositor at once.
 */
class SettingsActivity : Activity() {
    private val prefs by lazy { getSharedPreferences("settings", Context.MODE_PRIVATE) }
    private val pal by lazy { Palette(this) }
    private lateinit var list: LinearLayout
    private var tiles = ArrayList<View>()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.setDecorFitsSystemWindows(false)
        window.statusBarColor = Color.TRANSPARENT
        window.navigationBarColor = Color.TRANSPARENT
        window.decorView.systemUiVisibility = if (pal.dark) 0 else View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR or View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
        list = LinearLayout(this).apply { orientation = LinearLayout.VERTICAL; setPadding(dp(16), 0, dp(16), dp(40)) }
        val scroll = ScrollView(this).apply { setBackgroundColor(pal.surface); addView(list) }
        scroll.setOnApplyWindowInsetsListener { v, insets ->
            val bars = insets.getInsets(WindowInsets.Type.systemBars())
            v.setPadding(0, bars.top, 0, bars.bottom); insets
        }
        setContentView(scroll)
        build()
    }

    private fun dp(v: Int) = Math.round(v * resources.displayMetrics.density)
    private fun text(t: String, sp: Float, color: Int, bold: Boolean = false) = TextView(this).apply {
        text = t; setTextSize(TypedValue.COMPLEX_UNIT_SP, sp); setTextColor(color); if (bold) typeface = Typeface.create(typeface, Typeface.BOLD)
    }

    private fun build() {
        list.removeAllViews()
        list.addView(text("Settings", 34f, pal.onSurface).apply { setPadding(dp(12), dp(40), 0, 0) })
        list.addView(text("Termux:Wayland", 15f, pal.onVariant).apply { setPadding(dp(12), dp(2), 0, dp(4)) })

        section("Display")
        val scale = SettingsModel.nearest(SettingsModel.scales, prefs.getInt("scale120", 0))
        slider("Display scale", SettingsModel.scales.size, scale, { SettingsModel.scaleLabel(SettingsModel.scales[it]) }) { i ->
            prefs.edit().putInt("scale120", SettingsModel.scales[i]).apply()
            MainActivity.instance?.reapplyScale()
        }
        toggle("Keep screen on", "No display sleep while the desktop is in front", prefs.getBoolean("keep_screen_on", true)) { on ->
            prefs.edit().putBoolean("keep_screen_on", on).apply()
            MainActivity.instance?.applyKeepScreenOn()
        }
        endSection()

        section("Windows")
        segmented("Window mode", SettingsModel.modes.map { SettingsModel.modeShort(it) }, SettingsModel.modes.indexOf(prefs.getString("wm_mode", "full")).coerceAtLeast(0)) { i ->
            prefs.edit().putString("wm_mode", SettingsModel.modes[i]).apply()
            Native.wm("mode:" + SettingsModel.modes[i])
        }
        endSection()

        section("Pointer")
        segmented("Touch input", SettingsModel.touchModes.map { SettingsModel.touchLabel(it) }, SettingsModel.touchModes.indexOf(prefs.getString("touch_mode", "direct")).coerceAtLeast(0)) { i ->
            prefs.edit().putString("touch_mode", SettingsModel.touchModes[i]).apply()
            MainActivity.instance?.setTouchMode(SettingsModel.touchModes[i] == "trackpad")
        }
        slider("Trackpad speed", SettingsModel.speeds.size, SettingsModel.nearestSpeed(prefs.getFloat("trackpad_speed", 1f)), { SettingsModel.speedLabel(SettingsModel.speeds[it]) }) { i ->
            prefs.edit().putFloat("trackpad_speed", SettingsModel.speeds[i]).apply()
            MainActivity.instance?.setTrackpadSpeed(SettingsModel.speeds[i])
        }
        endSection()

        section("Keyboard")
        val saved = prefs.getString("layout", null)
        info("Keyboard layout", if (saved != null) saved else "Automatic (${Layouts.pick(this)})") {
            val opts = listOf("Automatic") + Layouts.ids
            AlertDialog.Builder(this).setTitle("Keyboard layout").setItems(opts.toTypedArray()) { _, i ->
                if (i == 0) prefs.edit().remove("layout").apply() else prefs.edit().putString("layout", Layouts.ids[i - 1]).apply()
                Layouts.apply(this); build()
            }.show()
        }
        toggle("Extra keys bar", "Always show Esc, Tab, Ctrl, Alt and arrows above the soft keyboard", prefs.getBoolean("extra_keys", false)) { on ->
            prefs.edit().putBoolean("extra_keys", on).apply()
            MainActivity.instance?.setExtraKeysPinned(on)
        }
        info("Shortcut capture", "Super, Alt+Tab and friends go to Wayland. Enable “Termux:Wayland key capture” in Accessibility.") {
            startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS))
        }
        endSection()

        section("Other")
        info("Stop compositor", "Closes the Wayland session and all windows") {
            startService(Intent(this, CompositorService::class.java).setAction(CompositorService.ACTION_STOP)); finish()
        }
        endSection()
    }

    // ---- tiles: 28 dp outer corners, 6 dp where tiles touch (the launcher's grouped list look) ----

    private fun section(title: String) {
        tiles = ArrayList()
        list.addView(text(title, 14f, pal.primary, bold = true).apply { setPadding(dp(12), dp(24), dp(12), dp(8)) })
    }

    private fun endSection() {
        val big = dp(28).toFloat(); val small = dp(6).toFloat()
        tiles.forEachIndexed { i, v ->
            val top = if (i == 0) big else small
            val bottom = if (i == tiles.lastIndex) big else small
            val bg = GradientDrawable().apply { setColor(pal.tile); cornerRadii = floatArrayOf(top, top, top, top, bottom, bottom, bottom, bottom) }
            v.background = if (v.isClickable) RippleDrawable(ColorStateList.valueOf(pal.primary and 0x00FFFFFF or 0x33000000), bg, bg) else bg
            list.addView(v, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT).apply { bottomMargin = dp(2) })
        }
    }

    private fun tile(vertical: Boolean = true) = LinearLayout(this).apply {
        orientation = if (vertical) LinearLayout.VERTICAL else LinearLayout.HORIZONTAL
        setPadding(dp(20), dp(14), dp(20), dp(14)); tiles.add(this)
    }

    private fun info(title: String, sub: String, onClick: () -> Unit) {
        tile().apply {
            addView(text(title, 17f, pal.onSurface)); addView(text(sub, 14f, pal.onVariant))
            isClickable = true; setOnClickListener { onClick() }
        }
    }

    private fun toggle(title: String, sub: String, on: Boolean, change: (Boolean) -> Unit) {
        tile(false).apply {
            gravity = Gravity.CENTER_VERTICAL
            val col = LinearLayout(context).apply { orientation = LinearLayout.VERTICAL; addView(text(title, 17f, pal.onSurface)); addView(text(sub, 14f, pal.onVariant)) }
            addView(col, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            val sw = Switch(context).apply { isChecked = on; setOnCheckedChangeListener { _, v -> change(v) }; tintSwitch(this) }
            addView(sw)
            isClickable = true; setOnClickListener { sw.toggle() }
        }
    }

    private fun tintSwitch(s: Switch) {
        val states = arrayOf(intArrayOf(android.R.attr.state_checked), intArrayOf())
        s.thumbTintList = ColorStateList(states, intArrayOf(pal.onPrimary, pal.onVariant))
        s.trackTintList = ColorStateList(states, intArrayOf(pal.primary, pal.track))
    }

    private fun slider(title: String, count: Int, index: Int, label: (Int) -> String, change: (Int) -> Unit) {
        tile().apply {
            val head = LinearLayout(context)
            head.addView(text(title, 17f, pal.onSurface), LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
            val value = text(label(index), 15f, pal.primary, bold = true)
            head.addView(value)
            addView(head)
            addView(SeekBar(context).apply {
                max = count - 1; progress = index
                progressTintList = ColorStateList.valueOf(pal.primary); thumbTintList = ColorStateList.valueOf(pal.primary)
                progressBackgroundTintList = ColorStateList.valueOf(pal.track)
                setOnSeekBarChangeListener(object : SeekBar.OnSeekBarChangeListener {
                    override fun onProgressChanged(s: SeekBar, p: Int, user: Boolean) { value.text = label(p) }
                    override fun onStartTrackingTouch(s: SeekBar) {}
                    override fun onStopTrackingTouch(s: SeekBar) = change(s.progress)
                })
            })
        }
    }

    private fun segmented(title: String, options: List<String>, selected: Int, pick: (Int) -> Unit) {
        tile().apply {
            addView(text(title, 17f, pal.onSurface))
            val row = LinearLayout(context).apply { setPadding(0, dp(10), 0, 0) }
            val buttons = ArrayList<TextView>()
            fun paint(sel: Int) = buttons.forEachIndexed { i, b ->
                val r = dp(20).toFloat()
                val left = if (i == 0) r else 0f; val right = if (i == buttons.lastIndex) r else 0f
                b.background = GradientDrawable().apply {
                    cornerRadii = floatArrayOf(left, left, right, right, right, right, left, left)
                    if (i == sel) setColor(pal.primaryContainer) else { setColor(Color.TRANSPARENT); setStroke(dp(1), pal.track) }
                }
                b.setTextColor(if (i == sel) pal.onPrimaryContainer else pal.onSurface)
            }
            options.forEachIndexed { i, o ->
                val b = text(o, 14f, pal.onSurface).apply {
                    gravity = Gravity.CENTER; setPadding(dp(8), dp(10), dp(8), dp(10)); maxLines = 1
                    setOnClickListener { paint(i); pick(i) }
                }
                buttons.add(b)
                row.addView(b, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.MATCH_PARENT, 1f))
            }
            paint(selected)
            addView(row)
        }
    }
}
