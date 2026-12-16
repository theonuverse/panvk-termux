package com.termux.pave

import android.view.HapticFeedbackConstants
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.scaleIn
import androidx.compose.animation.scaleOut
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Keyboard
import androidx.compose.material.icons.outlined.KeyboardCommandKey
import androidx.compose.material.icons.outlined.Mouse
import androidx.compose.material.icons.outlined.Settings
import androidx.compose.material.icons.outlined.Terminal
import androidx.compose.material.icons.outlined.TouchApp
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.key
import androidx.compose.ui.unit.Dp
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.TransformOrigin
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import kotlin.math.roundToInt

private val HANDLE = 44.dp
private val TILE_WIDTH = 76.dp
private val TILE_HEIGHT = 60.dp
private val GAP = 6.dp
private val PANEL_PADDING = 8.dp
private val PANEL_WIDTH = TILE_WIDTH * 3 + GAP * 2 + PANEL_PADDING * 2
private val PANEL_HEIGHT = TILE_HEIGHT * 2 + GAP + PANEL_PADDING * 2

private const val MENU_NONE = 0
private const val MENU_MAIN = 1
private const val MENU_KEYS = 2

/**
 * What the app puts on the desktop, ported from kvmdroid's DisplayControls: a small round button that can be dragged
 * anywhere and that opens a panel beside it with what a phone needs during a session: touch or mouse, the soft keyboard,
 * Settings, the way back to the terminal, and the switch for the extra keys. Switched on, the extra keys get a round
 * button of their own (draggable too) that opens a grid of keys. No shadows: under a see-through circle a shadow shows as
 * a shape inside it. Choosing keeps the panel open (the owner's wish; kvmdroid closes it); a tap beside an open panel
 * closes it; otherwise everything outside the buttons goes to the desktop.
 * With black sides ([barSize] > 0) the two buttons are pills inside them.
 */
@Composable
fun DisplayControls(
    trackpad: Boolean,
    keysShown: Boolean,
    accent: Color,
    onKeyboard: () -> Unit,
    onMode: (trackpad: Boolean) -> Unit,
    onKeys: () -> Unit,
    onSettings: () -> Unit,
    onTerminal: () -> Unit,
    /** Width of the black sides (the short ones of the phone) while the desktop stays inside the corners; 0 otherwise. */
    barSize: Dp = 0.dp,
    lying: Boolean = false,
) {
    var openMenu by rememberSaveable { mutableStateOf(MENU_NONE) }
    // Where the buttons were dragged to, from the top right corner (the keys button: null, under the main one, until moved).
    // The button starts a little below the top edge: Android's recording dot sits in the top right corner.
    val density = LocalDensity.current
    val startY = with(density) { 34.dp.roundToPx() }
    var offX by rememberSaveable { mutableStateOf(0) }
    var offY by rememberSaveable { mutableStateOf(startY) }
    var keysOffX by rememberSaveable { mutableStateOf(0) }
    var keysOffY by rememberSaveable { mutableStateOf<Int?>(null) }
    BackHandler(enabled = openMenu != MENU_NONE) { openMenu = MENU_NONE }
    LaunchedEffect(keysShown) { if (!keysShown && openMenu == MENU_KEYS) openMenu = MENU_NONE }
    val colors = MaterialTheme.colorScheme
    val keysDefaultY = startY + with(density) { (HANDLE + 12.dp).roundToPx() }
    // the choices leave the panel open; Settings and Terminal leave the screen and close it
    val mainPanel: @Composable () -> Unit = {
        Column(Modifier.padding(PANEL_PADDING), verticalArrangement = Arrangement.spacedBy(GAP)) {
            Row(horizontalArrangement = Arrangement.spacedBy(GAP)) {
                Tile(Icons.Outlined.Terminal, "Terminal", "Back to the terminal") { openMenu = MENU_NONE; onTerminal() }
                Tile(Icons.Outlined.TouchApp, "Touch", "Fingers touch the screen", !trackpad) { onMode(false) }
                Tile(Icons.Outlined.Mouse, "Mouse", "Fingers move a pointer", trackpad) { onMode(true) }
            }
            Row(horizontalArrangement = Arrangement.spacedBy(GAP)) {
                Tile(Icons.Outlined.Settings, "Settings", "Settings") { openMenu = MENU_NONE; onSettings() }
                Tile(Icons.Outlined.KeyboardCommandKey, "Keys", "Extra keys button", keysShown) { onKeys() }
                Tile(Icons.Outlined.Keyboard, "Keyboard", "Keyboard") { onKeyboard() }
            }
        }
    }
    if (openMenu != MENU_NONE) Box(Modifier.fillMaxSize().pointerInput(Unit) { detectTapGestures { openMenu = MENU_NONE } })
    if (barSize > 0.dp) {
        // Black sides: the two buttons are pills in them, the menu's top right (the extra keys' top left), and the panels open beside them.
        val thick = (barSize - 16.dp).coerceAtLeast(36.dp)
        val long = 64.dp
        val w = if (lying) thick else long
        val h = if (lying) long else thick
        val across = (barSize - thick) / 2
        // Clear of the rounded corner and Android's recording dot.
        val along = 40.dp
        val panelShape = RoundedCornerShape(24.dp)
        Box(Modifier.fillMaxSize()) {
            val mainPill = if (lying) Modifier.align(Alignment.TopEnd).padding(top = along, end = across)
                else Modifier.align(Alignment.TopEnd).padding(end = along, top = across)
            val keysPill = if (lying) Modifier.align(Alignment.TopStart).padding(top = along, start = across)
                else Modifier.align(Alignment.TopStart).padding(start = along, top = across)
            val mainPanelAt = if (lying) Modifier.align(Alignment.TopEnd).padding(top = along, end = barSize + 8.dp)
                else Modifier.align(Alignment.TopEnd).padding(top = barSize + 8.dp, end = 12.dp)
            val keysPanelAt = if (lying) Modifier.align(Alignment.TopStart).padding(top = along, start = barSize + 8.dp)
                else Modifier.align(Alignment.TopStart).padding(top = barSize + 8.dp, start = 12.dp)
            AnimatedVisibility(openMenu == MENU_MAIN, mainPanelAt, enter = fadeIn() + scaleIn(initialScale = 0.9f), exit = fadeOut() + scaleOut(targetScale = 0.9f)) {
                Surface(color = colors.surfaceContainer, shape = panelShape, border = BorderStroke(1.dp, colors.outlineVariant),
                    modifier = Modifier.pointerInput(Unit) { detectTapGestures { } }) { mainPanel() }
            }
            AnimatedVisibility(openMenu == MENU_KEYS && keysShown, keysPanelAt, enter = fadeIn() + scaleIn(initialScale = 0.9f), exit = fadeOut() + scaleOut(targetScale = 0.9f)) {
                Surface(color = colors.surfaceContainer, shape = panelShape, border = BorderStroke(1.dp, colors.outlineVariant),
                    modifier = Modifier.pointerInput(Unit) { detectTapGestures { } }) { DisplayKeys(ImeBridge.sticky) }
            }
            Pill(if (openMenu == MENU_MAIN) Icons.Rounded.Close else Icons.Rounded.MoreVert, "desktop controls", accent, openMenu == MENU_MAIN, w, h, mainPill) {
                openMenu = if (openMenu == MENU_MAIN) MENU_NONE else MENU_MAIN
            }
            if (keysShown) Pill(Icons.Outlined.KeyboardCommandKey, "extra keys", accent, openMenu == MENU_KEYS, w, h, keysPill) {
                openMenu = if (openMenu == MENU_KEYS) MENU_NONE else MENU_KEYS
            }
        }
        return
    }
    BoxWithConstraints(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.displayCutout).padding(10.dp)) {
        val maxW = constraints.maxWidth
        val maxH = constraints.maxHeight
        // The open one is drawn last, over the other.
        val order = if (openMenu == MENU_MAIN) listOf(MENU_KEYS, MENU_MAIN) else listOf(MENU_MAIN, MENU_KEYS)
        for (menu in order) key(menu) {
            if (menu == MENU_MAIN) {
                FloatingMenu(
                    maxW, maxH, Icons.Rounded.MoreVert, "desktop controls", accent, openMenu == MENU_MAIN, { openMenu = if (it) MENU_MAIN else MENU_NONE },
                    offX, offY, { x, y -> offX = x; offY = y }, PANEL_WIDTH, PANEL_HEIGHT, mainPanel,
                )
            } else if (keysShown) {
                FloatingMenu(
                    maxW, maxH, Icons.Outlined.KeyboardCommandKey, "extra keys", accent, openMenu == MENU_KEYS, { openMenu = if (it) MENU_KEYS else MENU_NONE },
                    keysOffX, keysOffY ?: keysDefaultY, { x, y -> keysOffX = x; keysOffY = y }, KEYS_PANEL_WIDTH, KEYS_PANEL_HEIGHT,
                ) { DisplayKeys(ImeBridge.sticky) }
            }
        }
    }
}

/** A button in a black side: a pill, [width] by [height], that opens or closes its panel on a tap. */
@Composable
private fun Pill(
    icon: ImageVector,
    what: String,
    accent: Color,
    open: Boolean,
    width: androidx.compose.ui.unit.Dp,
    height: androidx.compose.ui.unit.Dp,
    modifier: Modifier,
    onClick: () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val tint = lerp(colors.surfaceContainerHigh, accent, 0.22f)
    Box(
        modifier = modifier
            .size(width, height)
            .clip(RoundedCornerShape(50))
            .background(tint.copy(alpha = if (open) 1f else 0.85f))
            .semantics {
                role = Role.Button
                contentDescription = if (open) "Close $what" else "Open $what"
                onClick { onClick(); true }
            }
            .pointerInput(onClick) { detectTapGestures { onClick() } },
        contentAlignment = Alignment.Center,
    ) {
        Icon(icon, contentDescription = null, tint = lerp(accent, colors.onSurface, 0.55f), modifier = Modifier.size(22.dp))
    }
}

/**
 * A round button, dragged by the finger as soon as it moves (no press and hold) and opening [content] in a panel on a
 * tap: below the button or above it, towards the middle of the screen, lined up with the button's outer edge.
 */
@Composable
private fun FloatingMenu(
    maxW: Int,
    maxH: Int,
    icon: ImageVector,
    what: String,
    accent: Color,
    open: Boolean,
    onOpenChange: (Boolean) -> Unit,
    offX: Int,
    offY: Int,
    onMove: (Int, Int) -> Unit,
    panelWidth: androidx.compose.ui.unit.Dp,
    panelHeight: androidx.compose.ui.unit.Dp,
    content: @Composable () -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val density = LocalDensity.current
    val handle = with(density) { HANDLE.roundToPx() }
    val panelW = with(density) { panelWidth.roundToPx() }
    val panelH = with(density) { panelHeight.roundToPx() }
    val space = with(density) { 8.dp.roundToPx() }
    val x = (maxW - handle + offX).coerceIn(0, (maxW - handle).coerceAtLeast(0))
    val y = offY.coerceIn(0, (maxH - handle).coerceAtLeast(0))
    val rightHalf = x + handle / 2 > maxW / 2
    val below = y + handle + space + panelH <= maxH
    val panelX = (if (rightHalf) x + handle - panelW else x).coerceIn(0, (maxW - panelW).coerceAtLeast(0))
    val panelY = (if (below) y + handle + space else y - space - panelH).coerceIn(0, (maxH - panelH).coerceAtLeast(0))
    val origin = TransformOrigin(if (rightHalf) 1f else 0f, if (below) 0f else 1f)
    // the gesture below outlives a recomposition: it has to read where the button is now, not where it was when it started
    val at by rememberUpdatedState(IntOffset(x - (maxW - handle), y))

    AnimatedVisibility(
        visible = open,
        modifier = Modifier.offset { IntOffset(panelX, panelY) },
        enter = fadeIn() + scaleIn(spring(stiffness = Spring.StiffnessMedium), initialScale = 0.85f, transformOrigin = origin),
        exit = fadeOut() + scaleOut(targetScale = 0.85f, transformOrigin = origin),
    ) {
        Surface(
            color = colors.surfaceContainer,
            shape = RoundedCornerShape(24.dp),
            border = BorderStroke(1.dp, colors.outlineVariant),
            modifier = Modifier.pointerInput(Unit) { detectTapGestures { } }, // a tap between the keys stays here
        ) { content() }
    }

    val tint = lerp(colors.surfaceContainerHigh, accent, 0.22f)
    Box(
        modifier = Modifier
            .offset { IntOffset(x, y) }
            .size(HANDLE)
            .clip(CircleShape)
            .background(tint.copy(alpha = if (open) 1f else 0.7f))
            .semantics {
                role = Role.Button
                contentDescription = if (open) "Close $what" else "Open $what"
                onClick { onOpenChange(!open); true }
            }
            .pointerInput(maxW, maxH, open) {
                // Drags as soon as the finger moves; a tap opens or closes the panel.
                awaitEachGesture {
                    val down = awaitFirstDown()
                    down.consume()
                    var dragged = false
                    var moved = Offset.Zero
                    var cx = at.x
                    var cy = at.y
                    while (true) {
                        val change = awaitPointerEvent().changes.firstOrNull { it.id == down.id } ?: break
                        if (!change.pressed) {
                            change.consume()
                            if (!dragged) onOpenChange(!open)
                            break
                        }
                        val step = change.positionChange()
                        moved += step
                        // The button moves under the finger, so the distance is added up from the steps.
                        if (!dragged && moved.getDistance() > viewConfiguration.touchSlop) dragged = true
                        if (dragged) {
                            cx = (cx + step.x.roundToInt()).coerceIn(handle - maxW, 0)
                            cy = (cy + step.y.roundToInt()).coerceIn(0, maxH - handle)
                            onMove(cx, cy)
                        }
                        change.consume()
                    }
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        Icon(
            if (open && icon == Icons.Rounded.MoreVert) Icons.Rounded.Close else icon, contentDescription = null,
            tint = lerp(accent, colors.onSurface, 0.55f), modifier = Modifier.size(22.dp),
        )
    }
}

/** One choice of the panel: it rounds further while pressed or [on]. */
@Composable
private fun Tile(icon: ImageVector, label: String, description: String, on: Boolean = false, click: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val feedback = LocalView.current
    var pressed by remember { mutableStateOf(false) }
    val corner by animateDpAsState(
        if (pressed || on) 21.dp else 12.dp, spring(dampingRatio = 0.55f, stiffness = Spring.StiffnessMedium), label = "tile corner")
    val content = if (on) colors.onPrimaryContainer else colors.onSurface
    Column(
        modifier = Modifier
            .size(TILE_WIDTH, TILE_HEIGHT)
            .clip(RoundedCornerShape(corner))
            .background(if (on) colors.primaryContainer else if (pressed) colors.secondaryContainer else colors.surfaceContainerHighest)
            .semantics(mergeDescendants = true) {
                role = Role.Button
                contentDescription = description
                selected = on
                onClick { click(); true }
            }
            .pointerInput(click) {
                detectTapGestures(
                    onPress = { pressed = true; tryAwaitRelease(); pressed = false },
                    onTap = { feedback.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP); click() },
                )
            },
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Icon(icon, contentDescription = null, tint = content, modifier = Modifier.size(22.dp))
        Text(label, style = MaterialTheme.typography.labelMedium, color = content, maxLines = 1, modifier = Modifier.padding(top = 2.dp))
    }
}
