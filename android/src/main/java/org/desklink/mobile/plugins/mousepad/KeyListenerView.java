/*
 * SPDX-FileCopyrightText: 2014 Saikrishna Arcot <saiarcot895@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
*/

package org.desklink.mobile.plugins.mousepad;

import android.content.Context;
import android.util.AttributeSet;
import android.util.SparseIntArray;
import android.view.KeyEvent;
import android.view.View;
import androidx.annotation.Nullable;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputConnection;

import org.desklink.mobile.DeskLinkApplication;
import org.desklink.mobile.NetworkPacket;

public class KeyListenerView extends View {

    private String deviceId;

    public static final SparseIntArray SpecialKeysMap = new SparseIntArray();

    static {
        int i = 0;
        SpecialKeysMap.put(KeyEvent.KEYCODE_DEL, ++i);              // 1
        SpecialKeysMap.put(KeyEvent.KEYCODE_TAB, ++i);              // 2
        SpecialKeysMap.put(KeyEvent.KEYCODE_ENTER, 12);
        ++i;        // 3 is not used, return is 12 instead
        SpecialKeysMap.put(KeyEvent.KEYCODE_DPAD_LEFT, ++i);        // 4
        SpecialKeysMap.put(KeyEvent.KEYCODE_DPAD_UP, ++i);          // 5
        SpecialKeysMap.put(KeyEvent.KEYCODE_DPAD_RIGHT, ++i);       // 6
        SpecialKeysMap.put(KeyEvent.KEYCODE_DPAD_DOWN, ++i);        // 7
        SpecialKeysMap.put(KeyEvent.KEYCODE_PAGE_UP, ++i);          // 8
        SpecialKeysMap.put(KeyEvent.KEYCODE_PAGE_DOWN, ++i);        // 9
        SpecialKeysMap.put(KeyEvent.KEYCODE_MOVE_HOME, ++i);    // 10
        SpecialKeysMap.put(KeyEvent.KEYCODE_MOVE_END, ++i);     // 11
        SpecialKeysMap.put(KeyEvent.KEYCODE_NUMPAD_ENTER, ++i); // 12
        SpecialKeysMap.put(KeyEvent.KEYCODE_FORWARD_DEL, ++i);  // 13
        SpecialKeysMap.put(KeyEvent.KEYCODE_ESCAPE, ++i);       // 14
        SpecialKeysMap.put(KeyEvent.KEYCODE_SYSRQ, ++i);        // 15
        SpecialKeysMap.put(KeyEvent.KEYCODE_SCROLL_LOCK, ++i);  // 16
        SpecialKeysMap.put(KeyEvent.KEYCODE_INSERT, ++i);       // 17
        ++i;           // 18 Caps Lock (key row only: a hardware Caps Lock stays local)
        ++i;           // 19 Num Lock (likewise)
        ++i;           // 20
        SpecialKeysMap.put(KeyEvent.KEYCODE_F1, ++i);           // 21
        SpecialKeysMap.put(KeyEvent.KEYCODE_F2, ++i);           // 22
        SpecialKeysMap.put(KeyEvent.KEYCODE_F3, ++i);           // 23
        SpecialKeysMap.put(KeyEvent.KEYCODE_F4, ++i);           // 24
        SpecialKeysMap.put(KeyEvent.KEYCODE_F5, ++i);           // 25
        SpecialKeysMap.put(KeyEvent.KEYCODE_F6, ++i);           // 26
        SpecialKeysMap.put(KeyEvent.KEYCODE_F7, ++i);           // 27
        SpecialKeysMap.put(KeyEvent.KEYCODE_F8, ++i);           // 28
        SpecialKeysMap.put(KeyEvent.KEYCODE_F9, ++i);           // 29
        SpecialKeysMap.put(KeyEvent.KEYCODE_F10, ++i);          // 30
        SpecialKeysMap.put(KeyEvent.KEYCODE_F11, ++i);          // 31
        SpecialKeysMap.put(KeyEvent.KEYCODE_F12, ++i);          // 21
    }

    public void setDeviceId(String id) {
        deviceId = id;
    }

    /** Off in the desk screen's View mode (and before control is granted): nothing typed is sent. */
    private boolean inputEnabled = true;

    public void setInputEnabled(boolean enabled) {
        inputEnabled = enabled;
    }

    @Nullable
    private StickyModifiers stickyModifiers;

    /** Ctrl/Alt/Super toggled on screen apply to the next key. */
    public void setStickyModifiers(@Nullable StickyModifiers modifiers) {
        stickyModifiers = modifiers;
    }

    public KeyListenerView(Context context, AttributeSet set) {
        super(context, set);

        setFocusable(true);
        setFocusableInTouchMode(true);
    }

    @Override
    public InputConnection onCreateInputConnection(EditorInfo outAttrs) {
        // A compact keyboard in landscape too: without NO_EXTRACT_UI Android
        // replaces the whole screen with its own editing box, hiding the
        // desktop being typed into.
        outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN | EditorInfo.IME_FLAG_NO_EXTRACT_UI;
        // Plain text without suggestions: keys go out as they are typed, and
        // the keyboard keeps its microphone — voice typing composes, then
        // commits (KeyInputConnection sends both). A raw-key type hid the
        // microphone; a password type made Android 15+ treat the keyboard as
        // sensitive (screenshots black) and lost typed text.
        outAttrs.inputType = android.text.InputType.TYPE_CLASS_TEXT
            | android.text.InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS;
        connection = new KeyInputConnection(this, true);
        return connection;
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return true;
    }

    @Nullable
    private androidx.core.util.Consumer<NetworkPacket> packetSink;

    /** Tests read the packets here instead of going through the device's plugin. */
    public void setPacketSink(@Nullable androidx.core.util.Consumer<NetworkPacket> sink) {
        packetSink = sink;
    }

    @Nullable
    private KeyInputConnection connection;

    /** Sends one packet to the desk; false (and nothing sent) when input is off or control is not ready. */
    private boolean emit(NetworkPacket np) {
        if (!inputEnabled) {
            return false;
        }
        if (packetSink != null) {
            packetSink.accept(np);
            return true;
        }
        MousePadPlugin plugin = DeskLinkApplication.getInstance().getDevicePlugin(deviceId, MousePadPlugin.class);
        if (plugin == null) {
            return false;
        }
        plugin.sendPacket(np);
        return true;
    }

    private static NetworkPacket request() {
        return new NetworkPacket(MousePadPlugin.PACKET_TYPE_MOUSEPAD_REQUEST);
    }

    public void sendChars(CharSequence chars) {
        if (chars.length() == 0) {
            return;
        }
        if (stickyModifiers != null && stickyModifiers.getAny()) {
            // A shortcut: the modifiers go with the first character only (never half a surrogate pair).
            int first = Character.charCount(Character.codePointAt(chars, 0));
            final NetworkPacket np = request();
            np.set("key", chars.subSequence(0, first).toString().toLowerCase(java.util.Locale.ROOT));
            stickyModifiers.applyTo(np);
            emit(np);
            if (chars.length() > first) {
                sendText(chars.subSequence(first, chars.length()).toString());
            }
            return;
        }
        sendText(chars.toString());
    }

    /** Long text goes in the plugin's 200-char packets (REMOTE-INPUT-1), never one oversized packet. */
    private void sendText(String text) {
        for (String chunk : MousePadPlugin.Companion.chunks(text)) {
            final NetworkPacket np = request();
            np.set("key", chunk);
            emit(np);
        }
    }

    /** One desk key by its `specialKey` code, with the latched modifiers. */
    public void sendSpecial(int code) {
        final NetworkPacket np = request();
        np.set("specialKey", code);
        sendKeyPressPacket(np);
    }

    /** What the keyboard believes is typed is no longer what the desk's cursor follows: start it over. */
    public void resetTextMirror() {
        if (connection != null) {
            connection.reset();
        }
    }

    /** Re-reads the field in the keyboard, only while it is on screen: never the thing that opens it. */
    void restartKeyboardIfShown() {
        androidx.core.view.WindowInsetsCompat insets = androidx.core.view.ViewCompat.getRootWindowInsets(this);
        if (insets == null || !insets.isVisible(androidx.core.view.WindowInsetsCompat.Type.ime())) {
            return;
        }
        android.view.inputmethod.InputMethodManager imm =
            (android.view.inputmethod.InputMethodManager) getContext().getSystemService(Context.INPUT_METHOD_SERVICE);
        if (imm != null) {
            imm.restartInput(this);
        }
    }

    private void sendKeyPressPacket(final NetworkPacket np) {
        if (!inputEnabled) {
            return;
        }
        if (stickyModifiers != null) {
            stickyModifiers.applyTo(np);
        }
        emit(np);
    }

    private static boolean isModifierKey(int keyCode) {
        return keyCode == KeyEvent.KEYCODE_SHIFT_LEFT || keyCode == KeyEvent.KEYCODE_SHIFT_RIGHT
            || keyCode == KeyEvent.KEYCODE_CTRL_LEFT || keyCode == KeyEvent.KEYCODE_CTRL_RIGHT
            || keyCode == KeyEvent.KEYCODE_ALT_LEFT || keyCode == KeyEvent.KEYCODE_ALT_RIGHT
            || keyCode == KeyEvent.KEYCODE_META_LEFT || keyCode == KeyEvent.KEYCODE_META_RIGHT
            || keyCode == KeyEvent.KEYCODE_CAPS_LOCK || keyCode == KeyEvent.KEYCODE_NUM_LOCK
            || keyCode == KeyEvent.KEYCODE_FUNCTION;
    }

    /**
     * Hardware-keyboard keys go on the way down, as they are pressed (a held Backspace or arrow repeats, and a tap is not
     * delayed by how long the key is held); the key-up only consumes what the down sent.
     */
    @Override
    public boolean onKeyDown(int keyCode, KeyEvent event) {
        if (isPhoneKey(keyCode, event)) {
            return false;
        }
        sendHardwareKey(keyCode, event);
        return true;
    }

    @Override
    public boolean onKeyUp(int keyCode, KeyEvent event) {
        return !isPhoneKey(keyCode, event);
    }

    /** Back, the volume keys and the like are for this phone, not for the computer: never swallowed. */
    private static boolean isPhoneKey(int keyCode, KeyEvent event) {
        return event.isSystem() && SpecialKeysMap.get(keyCode, -1) == -1;
    }

    private final HardwareKeys hardwareKeys = new HardwareKeys();

    private void sendHardwareKey(int keyCode, KeyEvent event) {

        // NOTE: Most keyboards, and specifically the Android default keyboard when
        // entering non-ascii characters, will not trigger KeyEvent events as documented
        // here: http://developer.android.com/reference/android/view/KeyEvent.html

        //Log.e("KeyDown", "------------");
        //Log.e("KeyDown", "keyChar:" + (int) event.getDisplayLabel());
        //Log.e("KeyDown", "utfChar:" + (char)event.getUnicodeChar());
        //Log.e("KeyDown", "intUtfChar:" + event.getUnicodeChar());

        if (isModifierKey(keyCode)) {
            // A hardware Shift or Ctrl on its own is not a character: it rides along with the next key.
            return;
        }

        final NetworkPacket np = request();

        // AltGr makes a character (@ on a German keyboard): sent as that, not as Alt with the plain letter.
        final int altGr = HardwareKeys.altGr(event);
        boolean modifier = false;
        if (event.isAltPressed() && altGr == 0) {
            np.set("alt", true);
            modifier = true;
        }

        if (event.isCtrlPressed()) {
            np.set("ctrl", true);
            modifier = true;
        }

        if (event.isShiftPressed()) {
            np.set("shift", true);
        }

        if (event.isMetaPressed()) {
            np.set("super", true);
            modifier = true;
        }

        int specialKey = SpecialKeysMap.get(keyCode, -1);

        if (specialKey != -1) {
            hardwareKeys.clear();
            np.set("specialKey", specialKey);
        } else if (event.getDisplayLabel() != 0 && modifier) {
            //Alt will change the utf symbol to non-ascii characters, we want the plain original letter
            //Since getDisplayLabel will always have a value, we have to check for special keys before
            hardwareKeys.clear();
            char keyCharacter = event.getDisplayLabel();
            np.set("key", String.valueOf(keyCharacter).toLowerCase(java.util.Locale.ROOT));
        } else {
            //A normal key, but still not handled by the KeyInputConnection (happens with numbers)
            final int typed = altGr != 0 ? altGr : event.getUnicodeChar();
            if (typed == 0) return; // a key with no character (a function key the map does not know)
            final String text = hardwareKeys.compose(typed);
            if (text == null) return; // an accent, waiting for its letter
            np.set("key", text);
        }

        sendKeyPressPacket(np);
    }

}
