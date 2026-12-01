package com.termux.wayland

import android.content.Context
import android.widget.FrameLayout
import androidx.compose.animation.animateContentSize
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.layout.boundsInRoot
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.ComposeView
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

/**
 * The on-screen control hub (ported from the earlier app): a round, draggable button that opens a panel with what is needed during a session:
 * the soft keyboard, touch / trackpad mode, the extra keys bar, the window layout and the settings. Only the button and the panel take touches;
 * everything else falls through to the desktop below.
 */
class FloatingMenu(
    ctx: Context,
    private val onMode: () -> Unit,
    private val onKeyboard: () -> Unit,
    private val onExtraKeys: () -> Unit,
    private val onLayout: () -> Unit,
    private val onSettings: () -> Unit,
    /** run a command of the application menu (through Termux) */
    private val onLaunch: (String) -> Unit,
    /** the on-screen mouse buttons: Android button bit (1 left, 2 right), pressed */
    private val onMouseButton: (Int, Boolean) -> Unit,
) : FrameLayout(ctx) {
    private var mouseButtons by mutableStateOf(false)
    fun showMouseButtons(on: Boolean) { mouseButtons = on }

    private var deskAt by mutableStateOf<IntOffset?>(null)
    private var deskApps by mutableStateOf<List<AppEntry>>(emptyList())

    /** The empty desktop was right-clicked at (x, y) device pixels: the application menu opens there. */
    fun showDesktopMenu(x: Float, y: Float) {
        if (deskApps.isEmpty()) deskApps = DesktopEntries.scan()
        deskAt = IntOffset(x.roundToInt(), y.roundToInt())
    }

    private var trackpadOn by mutableStateOf(false)
    private var keysOn by mutableStateOf(false)
    private var layoutName by mutableStateOf("full")

    fun setTrackpad(on: Boolean) { trackpadOn = on }
    fun setExtraKeysShown(on: Boolean) { keysOn = on }
    fun setLayout(name: String) { layoutName = name }

    init {
        val cv = ComposeView(ctx)
        cv.setContent {
            TwlTheme {
              Box(Modifier.fillMaxSize()) {
                DesktopMenu()
                if (mouseButtons) MouseButtons()
                var open by remember { mutableStateOf(false) }
                var off by remember { mutableStateOf(IntOffset(0, 0)) }
                BoxWithConstraints(Modifier.fillMaxSize().padding(12.dp), contentAlignment = Alignment.CenterEnd) {
                    val maxW = constraints.maxWidth.toFloat()
                    val maxH = constraints.maxHeight.toFloat()
                    val circle = with(LocalDensity.current) { 52.dp.toPx() }
                    Surface(
                        modifier = Modifier.offset { off }.animateContentSize()
                            .onGloballyPositioned { c ->
                                // an opened panel is wider than the circle: shift it back on screen instead of letting it run off an edge
                                if (open) {
                                    val r = c.boundsInRoot()
                                    val dx = when { r.left < 8f -> 8f - r.left; r.right > maxW + 24f -> maxW + 24f - r.right; else -> 0f }
                                    if (kotlin.math.abs(dx) > 0.5f) off = IntOffset(off.x + dx.roundToInt(), off.y)
                                }
                            }
                            .pointerInput(Unit) {
                                // drag as soon as the finger moves, so no press-and-hold is needed
                                awaitEachGesture {
                                    val down = awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                                    var dragging = false
                                    do {
                                        val ev = awaitPointerEvent(PointerEventPass.Initial)
                                        val ch = ev.changes.firstOrNull { it.id == down.id } ?: break
                                        if (!dragging && (ch.position - down.position).getDistance() > viewConfiguration.touchSlop) dragging = true
                                        if (dragging) {
                                            val d = ch.positionChange()
                                            off = IntOffset((off.x + d.x.roundToInt()).coerceIn(-(maxW - circle).toInt(), 0), (off.y + d.y.roundToInt()).coerceIn(-(maxH / 2).toInt(), (maxH / 2 - circle).toInt()))
                                            ch.consume()
                                        }
                                    } while (ev.changes.any { it.pressed })
                                }
                            },
                        shape = if (open) RoundedCornerShape(22.dp) else CircleShape,
                        color = MaterialTheme.colorScheme.surfaceContainerHighest.copy(alpha = if (open) 0.96f else 0.6f),
                        contentColor = MaterialTheme.colorScheme.onSurface,
                        shadowElevation = 4.dp,
                    ) {
                        if (!open) {
                            TextButton(onClick = { open = true }, modifier = Modifier.size(52.dp)) { Text("☰", style = MaterialTheme.typography.titleLarge) }
                        } else {
                            Column(Modifier.padding(10.dp), verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(6.dp)) {
                                Row(horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(6.dp)) {
                                    Action("Keyboard") { onKeyboard() }
                                    Action(if (trackpadOn) "Trackpad" else "Touch", active = trackpadOn) { onMode() }
                                }
                                Row(horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(6.dp)) {
                                    Action("Keys", active = keysOn) { onExtraKeys() }
                                    Action("Windowed", active = layoutName != "full") { onLayout() }
                                }
                                Row(horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(6.dp)) {
                                    Action("Settings") { open = false; onSettings() }
                                    Action("Close") { open = false }
                                }
                            }
                        }
                    }
                }
              }
            }
        }
        addView(cv)
    }

    /** Two round buttons at the bottom left (trackpad mode): hold one while another finger moves the pointer to drag. */
    @Composable
    private fun MouseButtons() {
        Row(Modifier.fillMaxSize().padding(start = 16.dp, bottom = 96.dp), verticalAlignment = Alignment.Bottom) {
            for ((label, bit) in listOf("L" to 1, "R" to 2)) {
                Surface(
                    modifier = Modifier.padding(end = 12.dp).size(64.dp).pointerInput(bit) {
                        awaitEachGesture {
                            awaitFirstDown(requireUnconsumed = false)
                            onMouseButton(bit, true)
                            waitForUpOrCancellation()
                            onMouseButton(bit, false)
                        }
                    },
                    shape = CircleShape, color = MaterialTheme.colorScheme.surfaceContainerHighest.copy(alpha = 0.7f), shadowElevation = 3.dp,
                ) { Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { Text(label, style = MaterialTheme.typography.titleLarge) } }
            }
        }
    }

    @Composable
    private fun DesktopMenu() {
        val at = deskAt ?: return
        var section by remember(at) { mutableStateOf<String?>(null) }
        val groups = remember(deskApps) { DesktopEntries.grouped(deskApps) }
        Box(Modifier.offset { at }) {
            DropdownMenu(expanded = true, onDismissRequest = { deskAt = null }) {
                val close = { deskAt = null }
                if (section == null) {
                    DesktopEntries.quick(deskApps).forEach { a -> DropdownMenuItem(text = { Text(a.name) }, onClick = { close(); onLaunch(a.exec) }) }
                    if (DesktopEntries.quick(deskApps).isNotEmpty()) HorizontalDivider()
                    if (groups.isEmpty()) DropdownMenuItem(text = { Text("No applications found") }, onClick = close)
                    groups.forEach { (name, apps) -> DropdownMenuItem(text = { Text("$name  \u25B8") }, onClick = { section = name }) }
                    HorizontalDivider()
                    DropdownMenuItem(text = { Text("Settings") }, onClick = { close(); onSettings() })
                } else {
                    DropdownMenuItem(text = { Text("\u25C2  $section") }, onClick = { section = null })
                    HorizontalDivider()
                    (groups.firstOrNull { it.first == section }?.second ?: emptyList()).forEach { a -> DropdownMenuItem(text = { Text(a.name) }, onClick = { close(); onLaunch(a.exec) }) }
                }
            }
        }
    }

    @Composable
    private fun Action(label: String, active: Boolean = false, click: () -> Unit) {
        if (active) FilledTonalButton(onClick = click) { Text(label, maxLines = 1) } else OutlinedButton(onClick = click) { Text(label, maxLines = 1) }
    }
}
