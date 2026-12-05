package com.termux.wayland

import android.content.Context
import android.text.InputType
import android.view.KeyEvent
import android.view.SurfaceView
import android.view.WindowInsets
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager

/**
 * The compositor's SurfaceView, and a text editor as far as Android's input method is concerned: the soft keyboard's
 * composing/committed text goes to the compositor (Native.ime*), which hands it to the focused client's text input or types
 * it as key events when the client has none.
 */
class ImeSurfaceView(context: Context) : SurfaceView(context) {
    private val imm = context.getSystemService(InputMethodManager::class.java)
    /** the connection of the running input session (test hooks use it to go through the same code as a real keyboard) */
    @Volatile var connection: CompositorInputConnection? = null
    private var autoShown = false
    /** takes a key before the keyboard app sees it; true = consumed */
    var onRawKey: ((KeyEvent) -> Boolean)? = null

    init {
        isFocusable = true
        isFocusableInTouchMode = true
    }

    override fun onCheckIsTextEditor() = true

    // A key from a physical (or injected) keyboard must not detour through the keyboard app: Gboard takes it and sends it
    // again on its own, and the copies can arrive out of order (a release before its press leaves the key stuck).
    override fun onKeyPreIme(keyCode: Int, event: KeyEvent): Boolean = onRawKey?.invoke(event) == true || super.onKeyPreIme(keyCode, event)

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
        val s = ImeBridge.state
        outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN or EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_ACTION_NONE
        if (s.enabled) {
            outAttrs.inputType = inputTypeFor(s.purpose, s.hint)
            outAttrs.initialSelStart = charOffset(s.text, s.anchor)
            outAttrs.initialSelEnd = charOffset(s.text, s.cursor)
        } else {
            // a client without a text input (a terminal): plain, uncorrected text, committed as it is typed
            outAttrs.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD
        }
        return CompositorInputConnection(this).also { connection = it }
    }

    /** The active text input changed: restart the input session when its type changed, show/hide the keyboard with it. */
    fun onImeState(old: ImeState, new: ImeState) {
        if (old.enabled != new.enabled || old.purpose != new.purpose || old.hint != new.hint) imm.restartInput(this)
        // the keyboard is not opened here: a text input turning on is not a request for it (a window just got the focus). MainActivity opens it
        // after a tap that caused it (`KeyboardPolicy`); leaving the field hides what that tap opened.
        if (!new.enabled && old.enabled && autoShown) {
            hideKeyboard()
            autoShown = false
        }
    }

    /** Capture the pointer while a lock/confine is active (needs window focus: MainActivity calls this again when it returns). */
    fun applyCapture() {
        if (ImeBridge.wantCapture) {
            if (hasWindowFocus()) requestPointerCapture()
        } else {
            releasePointerCapture()
        }
    }

    fun keyboardShown() = rootWindowInsets?.isVisible(WindowInsets.Type.ime()) == true

    fun showKeyboard() {
        requestFocus()
        imm.showSoftInput(this, 0)
    }

    fun hideKeyboard() = imm.hideSoftInputFromWindow(windowToken, 0)

    /** Opens the keyboard for a tap on a text field; it closes again when the field goes away. */
    fun showForTap() {
        if (!keyboardShown()) showKeyboard()
        autoShown = true
    }

    /** The user's own toggle (three-finger tap, notification button): from then on the keyboard stays until toggled again. */
    fun toggleKeyboard() {
        autoShown = false
        if (keyboardShown()) hideKeyboard() else showKeyboard()
    }

    companion object {
        /** zwp_text_input_v3 content purpose and hint -> Android's inputType. */
        fun inputTypeFor(purpose: Int, hint: Int): Int {
            var t = when (purpose) {
                2, 3 -> InputType.TYPE_CLASS_NUMBER
                9 -> InputType.TYPE_CLASS_NUMBER or InputType.TYPE_NUMBER_VARIATION_PASSWORD
                4 -> InputType.TYPE_CLASS_PHONE
                5 -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
                6 -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS
                7 -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PERSON_NAME
                8 -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_PASSWORD
                10 -> InputType.TYPE_CLASS_DATETIME or InputType.TYPE_DATETIME_VARIATION_DATE
                11 -> InputType.TYPE_CLASS_DATETIME or InputType.TYPE_DATETIME_VARIATION_TIME
                12 -> InputType.TYPE_CLASS_DATETIME
                13 -> InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD // terminal
                else -> InputType.TYPE_CLASS_TEXT
            }
            if (t and InputType.TYPE_MASK_CLASS == InputType.TYPE_CLASS_TEXT) {
                if (hint and 2 != 0) t = t or InputType.TYPE_TEXT_FLAG_AUTO_CORRECT      // spellcheck
                if (hint and 4 != 0) t = t or InputType.TYPE_TEXT_FLAG_CAP_SENTENCES     // auto capitalization
                if (hint and 16 != 0) t = t or InputType.TYPE_TEXT_FLAG_CAP_CHARACTERS   // uppercase
                if (hint and 32 != 0) t = t or InputType.TYPE_TEXT_FLAG_CAP_WORDS        // titlecase
                if (hint and (64 or 128) != 0) t = t or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS // hidden text, sensitive data
                if (hint and 512 != 0) t = t or InputType.TYPE_TEXT_FLAG_MULTI_LINE
            }
            return t
        }

        /** Wayland gives UTF-8 byte offsets, Android wants UTF-16 offsets. */
        fun charOffset(text: String, byteOffset: Int): Int {
            val bytes = text.toByteArray()
            return String(bytes, 0, byteOffset.coerceIn(0, bytes.size)).length
        }
    }
}

/** What Android's keyboard sends: composing text, committed text, deletions; key events go to the activity like any key. */
class CompositorInputConnection(private val view: ImeSurfaceView) : BaseInputConnection(view, false) {
    private var composing = ""

    override fun commitText(text: CharSequence, newCursorPosition: Int): Boolean {
        // Ctrl/Alt armed in the extra-keys bar: a typed letter is a key press (Ctrl+C), not text
        if (ImeBridge.sticky.active && text.length == 1) {
            val code = StickyKeys.keyForChar(text[0])
            if (code != null) {
                composing = ""
                ImeBridge.sticky.pressKey(code)
                view.post { ImeBridge.extraKeys?.refresh() }
                return true
            }
        }
        composing = ""
        Native.imeCommit(text.toString())
        return true
    }

    override fun setComposingText(text: CharSequence, newCursorPosition: Int): Boolean {
        composing = text.toString()
        Native.imeComposing(composing, composing.length)
        return true
    }

    override fun finishComposingText(): Boolean {
        if (composing.isNotEmpty()) Native.imeFinish()
        composing = ""
        return true
    }

    override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
        Native.imeDelete(beforeLength, afterLength)
        return true
    }

    override fun deleteSurroundingTextInCodePoints(beforeLength: Int, afterLength: Int) = deleteSurroundingText(beforeLength, afterLength)

    // the text around the cursor as the client reported it (zwp_text_input_v3 set_surrounding_text)
    override fun getTextBeforeCursor(n: Int, flags: Int): CharSequence {
        val s = ImeBridge.state
        val end = ImeSurfaceView.charOffset(s.text, s.cursor)
        return s.text.substring((end - n).coerceAtLeast(0), end)
    }

    override fun getTextAfterCursor(n: Int, flags: Int): CharSequence {
        val s = ImeBridge.state
        val start = ImeSurfaceView.charOffset(s.text, s.cursor)
        return s.text.substring(start, (start + n).coerceAtMost(s.text.length))
    }

    override fun getSelectedText(flags: Int): CharSequence? {
        val s = ImeBridge.state
        val (a, b) = ImeSurfaceView.charOffset(s.text, s.anchor) to ImeSurfaceView.charOffset(s.text, s.cursor)
        return if (a == b) null else s.text.substring(minOf(a, b), maxOf(a, b))
    }

    override fun setSelection(start: Int, end: Int) = true

    /** The keyboard's action button (Enter / Go / Search ...) is Enter for the client. */
    override fun performEditorAction(editorAction: Int): Boolean {
        Native.key(KeyEvent.KEYCODE_ENTER, true)
        Native.key(KeyEvent.KEYCODE_ENTER, false)
        return true
    }
}
