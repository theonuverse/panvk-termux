package com.termux.pave

import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material3.Icon
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LargeFlexibleTopAppBar
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Slider
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.unit.dp

/**
 * Settings: Jetpack Compose + Material 3 Expressive (large flexible app bar, segmented tiles with big outer corners, expressive motion).
 * Every choice is saved in SharedPreferences "settings" and applied to the running compositor at once.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
class SettingsActivity : ComponentActivity() {
    override fun onCreate(b: Bundle?) {
        super.onCreate(b)
        TwlConfigAndroid.init(this)
        enableEdgeToEdge()
        val prefs = getSharedPreferences("settings", Context.MODE_PRIVATE)
        ThemeState.load(this)
        setContent {
            // the system bar icons follow the chosen appearance, not only Android's
            val dark = themeIsDark()
            androidx.compose.runtime.SideEffect {
                val c = androidx.core.view.WindowCompat.getInsetsController(window, window.decorView)
                c.isAppearanceLightStatusBars = !dark
                c.isAppearanceLightNavigationBars = !dark
            }
            TwlTheme {
                val scroll = TopAppBarDefaults.exitUntilCollapsedScrollBehavior()
                Scaffold(
                    modifier = Modifier.nestedScroll(scroll.nestedScrollConnection),
                    containerColor = MaterialTheme.colorScheme.surface,
                    topBar = { LargeFlexibleTopAppBar(title = { Text("Settings") }, subtitle = { Text("Pave") }, navigationIcon = { BackPill(::toDisplay) }, scrollBehavior = scroll) },
                ) { pad ->
                    LazyColumn(contentPadding = PaddingValues(16.dp, pad.calculateTopPadding(), 16.dp, pad.calculateBottomPadding() + 32.dp)) {
                        item { Body(prefs) }
                    }
                }
            }
        }
    }

    /** Back to the display, wherever Settings was opened from (its own launcher icon and the notification open it without one). */
    private fun toDisplay() {
        startActivity(Intent(this, MainActivity::class.java))
        finish()
    }

    /** The way back: kvmdroid's `BackDisc` (its colours and light shadow) as a pill, the same upright and sideways. */
    @Composable
    private fun BackPill(onBack: () -> Unit) {
        val scheme = MaterialTheme.colorScheme
        Surface(
            onClick = onBack,
            modifier = Modifier.padding(start = 12.dp).minimumInteractiveComponentSize().semantics { role = Role.Button },
            shape = RoundedCornerShape(50),
            color = lerp(scheme.surfaceContainerHighest, scheme.primary, 0.30f),
            contentColor = lerp(scheme.primary, scheme.onSurface, 0.60f),
            shadowElevation = 2.dp,
        ) {
            Box(Modifier.size(56.dp, 40.dp), contentAlignment = Alignment.Center) {
                Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = "Back to the display")
            }
        }
    }

    @Composable
    private fun Body(p: SharedPreferences) {
        val main = MainActivity.instance
        Column {
            Section("Appearance") {
                tile { ChoiceRow("Theme", listOf("System", "Light", "Dark"), listOf("system", "light", "dark").indexOf(ThemeState.mode).coerceAtLeast(0)) { i ->
                    ThemeState.set(this@SettingsActivity, listOf("system", "light", "dark")[i])
                } }
            }
            Section("Display") {
                tile { StepRow("Display scale", SettingsModel.scales.size, SettingsModel.nearest(SettingsModel.scales, p.getInt("scale120", 0)), { SettingsModel.scaleLabel(SettingsModel.scales[it]) }) { i ->
                    p.edit().putInt("scale120", SettingsModel.scales[i]).apply(); MainActivity.instance?.reapplyScale()
                } }
                tile { SwitchRow("Keep screen on", "No display sleep while the desktop is in front", p.getBoolean("keep_screen_on", true)) { on ->
                    p.edit().putBoolean("keep_screen_on", on).apply(); MainActivity.instance?.applyKeepScreenOn()
                } }
            }
            Section("Screen") {
                tile { SwitchRow("Fullscreen", "Hide the status and navigation bars", p.getBoolean("fullscreen", true)) { on ->
                    p.edit().putBoolean("fullscreen", on).apply(); MainActivity.instance?.applyDisplaySettings()
                } }
                tile { SwitchRow("Stay inside the rounded corners", "The desktop is drawn inside the part of the screen the rounded corners and the camera hole do not cut, with black around it (in fullscreen)", p.getBoolean("inside_corners", false)) { on ->
                    p.edit().putBoolean("inside_corners", on).apply(); MainActivity.instance?.applyDisplaySettings()
                } }
                tile { SwitchRow("Highest refresh rate", "Ask the display for its fastest mode", p.getBoolean("high_refresh", true)) { on ->
                    p.edit().putBoolean("high_refresh", on).apply(); MainActivity.instance?.applyDisplaySettings()
                } }
                tile { ChoiceRow("Orientation", listOf("Auto", "Landscape", "Portrait"), listOf("auto", "landscape", "portrait").indexOf(p.getString("orientation", "auto")).coerceAtLeast(0)) { i ->
                    p.edit().putString("orientation", listOf("auto", "landscape", "portrait")[i]).apply(); MainActivity.instance?.applyDisplaySettings()
                } }
                tile { SwitchRow("Picture-in-picture", "Pressing Home leaves a small live picture of the desktop floating over other apps", p.getBoolean("pip", false)) { on ->
                    p.edit().putBoolean("pip", on).apply(); MainActivity.instance?.applyDisplaySettings()
                } }
            }
            Section("Pointer") {
                tile { ChoiceRow("Touch input", SettingsModel.touchModes.map { SettingsModel.touchLabel(it) }, SettingsModel.touchModes.indexOf(p.getString("touch_mode", "direct")).coerceAtLeast(0)) { i ->
                    p.edit().putString("touch_mode", SettingsModel.touchModes[i]).apply(); MainActivity.instance?.setTouchMode(SettingsModel.touchModes[i] == "trackpad")
                } }
                tile { StepRow("Trackpad speed", SettingsModel.speeds.size, SettingsModel.nearestSpeed(p.getFloat("trackpad_speed", 1f)), { SettingsModel.speedLabel(SettingsModel.speeds[it]) }) { i ->
                    p.edit().putFloat("trackpad_speed", SettingsModel.speeds[i]).apply(); MainActivity.instance?.setTrackpadSpeed(SettingsModel.speeds[i])
                } }
            }
            Section("Pointer extras") {
                tile { SwitchRow("Invert scrolling", "Natural scrolling: content follows the fingers", p.getBoolean("invert_scroll", false)) { on ->
                    p.edit().putBoolean("invert_scroll", on).apply(); MainActivity.instance?.applyDisplaySettings()
                } }
            }
            Section("Keyboard") {
                tile { SwitchRow("Soft keyboard with a hardware keyboard", "Still show the on-screen keyboard when a physical one is connected", p.getBoolean("ime_hw", false)) { on ->
                    p.edit().putBoolean("ime_hw", on).apply(); MainActivity.instance?.applyDisplaySettings()
                } }

                tile { LayoutRow(p) }
                tile { SwitchRow("Extra keys", "A second floating button with the keys a touch screen lacks", p.getBoolean("extra_keys", false)) { on ->
                    p.edit().putBoolean("extra_keys", on).apply(); MainActivity.instance?.setExtraKeysPinned(on)
                } }
                tile { InfoRow("Shortcut capture", "Super, Alt+Tab and friends go to Wayland. Enable “Pave key capture” in Accessibility.") { startActivity(Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)) } }
            }
            Section("Clipboard") {
                tile { SwitchRow("Sync clipboard", "Copy and paste between Android and Wayland programs", p.getBoolean("clip_sync", true)) { on ->
                    p.edit().putBoolean("clip_sync", on).apply(); MainActivity.instance?.applyDisplaySettings()
                } }
            }
            Section("Other") {
                tile { InfoRow("Stop compositor", "Closes the Wayland session and all windows") { startService(Intent(this@SettingsActivity, CompositorService::class.java).setAction(CompositorService.ACTION_STOP)); finish() } }
            }
        }
    }

    // ---- segmented tiles: 28 dp outer corners, 6 dp where tiles touch ----

    private class Tiles { val rows = mutableListOf<@Composable () -> Unit>() }
    private val tilesTL = ThreadLocal<Tiles>()
    private fun tile(c: @Composable () -> Unit) { tilesTL.get()!!.rows.add(c) }

    @Composable
    private fun Section(title: String, build: () -> Unit) {
        val t = Tiles(); tilesTL.set(t); build(); tilesTL.remove()
        Text(title, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.primary, modifier = Modifier.padding(12.dp, 24.dp, 12.dp, 8.dp))
        t.rows.forEachIndexed { i, row ->
            val big = 28.dp; val small = 6.dp
            val shape = RoundedCornerShape(if (i == 0) big else small, if (i == 0) big else small, if (i == t.rows.lastIndex) big else small, if (i == t.rows.lastIndex) big else small)
            Surface(shape = shape, color = MaterialTheme.colorScheme.surfaceContainer, modifier = Modifier.fillMaxWidth().padding(bottom = 2.dp)) { row() }
        }
    }

    @Composable
    private fun SwitchRow(title: String, sub: String, initial: Boolean, change: (Boolean) -> Unit) {
        var on by remember { mutableStateOf(initial) }
        Row(Modifier.fillMaxWidth().clickable { on = !on; change(on) }.padding(20.dp, 14.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) { Text(title, style = MaterialTheme.typography.titleMedium); Text(sub, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant) }
            Switch(checked = on, onCheckedChange = { on = it; change(it) })
        }
    }

    /** A slider over a list of choices (the label of the current one on the right); saved when the finger lifts. */
    @Composable
    private fun StepRow(title: String, count: Int, initial: Int, label: (Int) -> String, change: (Int) -> Unit) {
        var v by remember { mutableIntStateOf(initial) }
        Column(Modifier.padding(20.dp, 14.dp)) {
            Row { Text(title, style = MaterialTheme.typography.titleMedium, modifier = Modifier.weight(1f)); Text(label(v), color = MaterialTheme.colorScheme.primary, style = MaterialTheme.typography.labelLarge) }
            Slider(value = v.toFloat(), onValueChange = { v = Math.round(it) }, valueRange = 0f..(count - 1).toFloat(), steps = count - 2, onValueChangeFinished = { change(v) })
        }
    }

    @Composable
    private fun ChoiceRow(title: String, options: List<String>, initial: Int, change: (Int) -> Unit) {
        var cur by remember { mutableIntStateOf(initial) }
        Column(Modifier.padding(20.dp, 14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Text(title, style = MaterialTheme.typography.titleMedium)
            SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
                options.forEachIndexed { i, label ->
                    SegmentedButton(selected = cur == i, onClick = { cur = i; change(i) }, shape = SegmentedButtonDefaults.itemShape(i, options.size)) { Text(label, maxLines = 1) }
                }
            }
        }
    }

    @Composable
    private fun LayoutRow(p: SharedPreferences) {
        var saved by remember { mutableStateOf(p.getString("layout", null)) }
        var open by remember { mutableStateOf(false) }
        InfoRow("Keyboard layout", saved ?: "Automatic (${Layouts.pick(this)})") { open = true }
        if (open) AlertDialog(
            onDismissRequest = { open = false },
            title = { Text("Keyboard layout") },
            text = {
                Column {
                    (listOf<String?>(null) + Layouts.ids).forEach { id ->
                        Text(id ?: "Automatic", style = MaterialTheme.typography.bodyLarge, modifier = Modifier.fillMaxWidth().clickable {
                            if (id == null) p.edit().remove("layout").apply() else p.edit().putString("layout", id).apply()
                            saved = id; Layouts.apply(this@SettingsActivity); open = false
                        }.padding(vertical = 10.dp))
                    }
                }
            },
            confirmButton = { TextButton(onClick = { open = false }) { Text("Close") } },
        )
    }

    @Composable
    private fun InfoRow(title: String, sub: String, click: () -> Unit) {
        Column(Modifier.fillMaxWidth().clickable { click() }.padding(20.dp, 14.dp)) {
            Text(title, style = MaterialTheme.typography.titleMedium)
            Text(sub, style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
        }
    }
}
