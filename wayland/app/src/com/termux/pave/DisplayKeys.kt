package com.termux.pave

import android.view.HapticFeedbackConstants
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import android.view.KeyEvent
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** A key of the grid: an Android key code, or a symbol typed by the compositor's layout; held keys repeat when [repeat]. */
private class DKey(val label: String, val code: Int, val description: String = label, val symbol: Boolean = false, val repeat: Boolean = false)

private fun symbol(char: String, description: String) = DKey(char, 0, description, symbol = true)

private const val COLUMNS = 4
private const val ROWS = 4

/** Pages of 4 x 4 keys to swipe between. Rows of four; a page with fewer keys leaves the rest empty. */
private val PAGES: List<List<DKey>> = listOf(
    listOf(
        DKey("ESC", KeyEvent.KEYCODE_ESCAPE, "Escape"), DKey("TAB", KeyEvent.KEYCODE_TAB, "Tab"),
        DKey("DEL", KeyEvent.KEYCODE_FORWARD_DEL, "Delete", repeat = true), DKey("INS", KeyEvent.KEYCODE_INSERT, "Insert"),
        DKey("CTRL", StickyKeys.CTRL, "Control"), DKey("ALT", StickyKeys.ALT, "Alt"), DKey("SHIFT", StickyKeys.SHIFT, "Shift"), DKey("SUPER", StickyKeys.SUPER, "Super"),
        DKey("HOME", KeyEvent.KEYCODE_MOVE_HOME, "Home"), DKey("↑", KeyEvent.KEYCODE_DPAD_UP, "Up", repeat = true),
        DKey("END", KeyEvent.KEYCODE_MOVE_END, "End"), DKey("PGUP", KeyEvent.KEYCODE_PAGE_UP, "Page up", repeat = true),
        DKey("←", KeyEvent.KEYCODE_DPAD_LEFT, "Left", repeat = true), DKey("↓", KeyEvent.KEYCODE_DPAD_DOWN, "Down", repeat = true),
        DKey("→", KeyEvent.KEYCODE_DPAD_RIGHT, "Right", repeat = true), DKey("PGDN", KeyEvent.KEYCODE_PAGE_DOWN, "Page down", repeat = true),
    ),
    (1..12).map { DKey("F$it", KeyEvent.KEYCODE_F1 + it - 1) } +
        listOf(DKey("PRTSC", KeyEvent.KEYCODE_SYSRQ, "Print screen"), DKey("CAPS", KeyEvent.KEYCODE_CAPS_LOCK, "Caps lock"),
            DKey("MENU", KeyEvent.KEYCODE_MENU, "Menu"), DKey("PAUSE", KeyEvent.KEYCODE_BREAK, "Pause")),
    listOf(
        symbol("~", "Tilde"), symbol("|", "Bar"), symbol("\\", "Backslash"), symbol("`", "Backtick"),
        symbol("-", "Minus"), symbol("_", "Underscore"), symbol("/", "Slash"), symbol("=", "Equals"),
        symbol("[", "Left bracket"), symbol("]", "Right bracket"), symbol("{", "Left brace"), symbol("}", "Right brace"),
    ),
)

val KEYS_KEY_WIDTH = 54.dp
val KEYS_KEY_HEIGHT = 46.dp
val KEYS_GAP = 6.dp
val KEYS_PADDING = 8.dp
val KEYS_PANEL_WIDTH = KEYS_KEY_WIDTH * COLUMNS + KEYS_GAP * (COLUMNS - 1) + KEYS_PADDING * 2
val KEYS_PANEL_HEIGHT = KEYS_KEY_HEIGHT * ROWS + KEYS_GAP * (ROWS - 1) + KEYS_PADDING * 2 + 18.dp

/**
 * The keys a touch screen lacks, as in kvmdroid's `DisplayKeys`: pages of 4 x 4 to swipe between (Esc, Tab, Del, Ins, the
 * modifiers, Home/End, PgUp/PgDn and the arrows; F1-F12 and a few more; symbols). Ctrl, Alt, Shift and Super are sticky
 * (`StickyKeys`): one tap holds them for the next key (from here or from a keyboard), a second tap locks them, a third releases.
 */
@Composable
fun DisplayKeys(sticky: StickyKeys, modifier: Modifier = Modifier) {
    val pager = rememberPagerState { PAGES.size }
    Column(modifier.padding(KEYS_PADDING), horizontalAlignment = Alignment.CenterHorizontally) {
        HorizontalPager(pager, Modifier.size(KEYS_KEY_WIDTH * COLUMNS + KEYS_GAP * (COLUMNS - 1), KEYS_KEY_HEIGHT * ROWS + KEYS_GAP * (ROWS - 1))) { page ->
            Column(verticalArrangement = Arrangement.spacedBy(KEYS_GAP)) {
                for (row in 0 until ROWS) {
                    Row(horizontalArrangement = Arrangement.spacedBy(KEYS_GAP)) {
                        for (col in 0 until COLUMNS) {
                            val key = PAGES[page].getOrNull(row * COLUMNS + col)
                            if (key == null) {
                                Box(Modifier.size(KEYS_KEY_WIDTH, KEYS_KEY_HEIGHT))
                            } else if (StickyKeys.isModifier(key.code)) {
                                ImeBridge.stickyVersion // StickyKeys is not observable: this recomposes the cap when it changes
                                ModifierCap(key, sticky.state(key.code)) { sticky.tapModifier(key.code) }
                            } else {
                                KeyCap(key) {
                                    if (key.symbol) {
                                        Native.typeText(key.label)
                                        sticky.afterKey()
                                    } else {
                                        sticky.pressKey(key.code)
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        Row(Modifier.padding(top = 10.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            repeat(PAGES.size) { i ->
                Box(Modifier.size(6.dp).clip(CircleShape).background(
                    if (i == pager.currentPage) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant))
            }
        }
    }
}

private val keySpring = spring<androidx.compose.ui.unit.Dp>(dampingRatio = 0.55f, stiffness = Spring.StiffnessMedium)

/** A key shaped like the panel's tiles: it rounds further while pressed. */
@Composable
private fun KeyCap(key: DKey, send: () -> Unit) {
    val feedback = LocalView.current
    val scope = rememberCoroutineScope()
    var pressed by remember { mutableStateOf(false) }
    val corner by animateDpAsState(if (pressed) 21.dp else 12.dp, keySpring, label = "key corner")
    Box(
        modifier = Modifier
            .size(KEYS_KEY_WIDTH, KEYS_KEY_HEIGHT)
            .clip(RoundedCornerShape(corner))
            .background(if (pressed) MaterialTheme.colorScheme.secondaryContainer else MaterialTheme.colorScheme.surfaceContainerHighest)
            .semantics { role = Role.Button; contentDescription = key.description }
            .pointerInput(key) {
                // Unlike kvmdroid, nothing is sent at the touch itself: swiping to another page starts on a key and must not type it.
                detectTapGestures(onPress = {
                    pressed = true
                    var repeated = false
                    val repeater = if (key.repeat) scope.launch { delay(380); repeated = true; while (true) { send(); delay(55) } } else null
                    val released = tryAwaitRelease()
                    repeater?.cancel()
                    if (released && !repeated) {
                        feedback.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
                        send()
                    }
                    pressed = false
                })
            },
        contentAlignment = Alignment.Center,
    ) {
        Text(key.label, style = if (key.label.length == 1) MaterialTheme.typography.titleMedium else MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.onSurface, textAlign = TextAlign.Center, maxLines = 1)
    }
}

/** Ctrl, Alt, Shift, Super: tinted when held for the next key, strongly when locked (with a dot). */
@Composable
private fun ModifierCap(key: DKey, state: StickyKeys.State, onTap: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val feedback = LocalView.current
    val (container, content) = when (state) {
        StickyKeys.State.LOCK -> colors.primary to colors.onPrimary
        StickyKeys.State.ONCE -> colors.primaryContainer to colors.onPrimaryContainer
        StickyKeys.State.OFF -> colors.surfaceContainerHighest to colors.onSurface
    }
    val corner by animateDpAsState(if (state != StickyKeys.State.OFF) 21.dp else 12.dp, keySpring, label = "modifier corner")
    Box(
        modifier = Modifier
            .size(KEYS_KEY_WIDTH, KEYS_KEY_HEIGHT)
            .clip(RoundedCornerShape(corner))
            .background(container)
            .semantics {
                role = Role.Switch
                contentDescription = key.description + when (state) {
                    StickyKeys.State.LOCK -> ", locked"
                    StickyKeys.State.ONCE -> ", on for the next key"
                    StickyKeys.State.OFF -> ""
                }
            }
            .pointerInput(key) { detectTapGestures { feedback.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP); onTap() } },
        contentAlignment = Alignment.Center,
    ) {
        Text(key.label, style = MaterialTheme.typography.labelLarge, color = content, maxLines = 1)
        if (state == StickyKeys.State.LOCK) {
            Box(Modifier.align(Alignment.TopEnd).padding(top = 5.dp, end = 6.dp).size(5.dp).clip(CircleShape).background(content))
        }
    }
}
