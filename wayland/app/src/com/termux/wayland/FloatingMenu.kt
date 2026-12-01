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
 * The one thing the app adds to the desktop: a round, draggable button that opens a small panel with what a phone needs during a session
 * (soft keyboard, touch / trackpad mode, extra keys bar, settings). Which entries it shows is a setting; Settings and Close are always there.
 * Only the button and the panel take touches; everything else falls through to the desktop below.
 */
class FloatingMenu(
    ctx: Context,
    private val onMode: () -> Unit,
    private val onKeyboard: () -> Unit,
    private val onExtraKeys: () -> Unit,
    private val onSettings: () -> Unit,
    /** the on-screen mouse buttons: Android button bit (1 left, 2 right), pressed */
    private val onMouseButton: (Int, Boolean) -> Unit,
) : FrameLayout(ctx) {
    private var mouseButtons by mutableStateOf(false)
    fun showMouseButtons(on: Boolean) { mouseButtons = on }

    private var trackpadOn by mutableStateOf(false)
    private var keysOn by mutableStateOf(false)
    private var items by mutableStateOf(DEFAULT_ITEMS)

    fun setTrackpad(on: Boolean) { trackpadOn = on }
    fun setExtraKeysShown(on: Boolean) { keysOn = on }
    /** the entries the panel shows (see `DEFAULT_ITEMS`) */
    fun showItems(shown: Set<String>) { items = shown }

    init {
        val cv = ComposeView(ctx)
        cv.setContent {
            TwlTheme {
              Box(Modifier.fillMaxSize()) {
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
                            val entries = buildList<@Composable () -> Unit> {
                                if ("keyboard" in items) add { Action("Keyboard") { onKeyboard() } }
                                if ("touch" in items) add { Action(if (trackpadOn) "Trackpad" else "Touch", active = trackpadOn) { onMode() } }
                                if ("keys" in items) add { Action("Keys", active = keysOn) { onExtraKeys() } }
                                add { Action("Settings") { open = false; onSettings() } }
                                add { Action("Close") { open = false } }
                            }
                            Column(Modifier.padding(10.dp), verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(6.dp)) {
                                entries.chunked(2).forEach { row ->
                                    Row(horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(6.dp)) { row.forEach { it() } }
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
    private fun Action(label: String, active: Boolean = false, click: () -> Unit) {
        if (active) FilledTonalButton(onClick = click) { Text(label, maxLines = 1) } else OutlinedButton(onClick = click) { Text(label, maxLines = 1) }
    }

    companion object {
        /** the entries that can be shown or hidden (Settings and Close are always shown) */
        val ALL_ITEMS = listOf("keyboard" to "Keyboard", "touch" to "Touch / trackpad mode", "keys" to "Extra keys")
        val DEFAULT_ITEMS = ALL_ITEMS.map { it.first }.toSet()
    }
}
