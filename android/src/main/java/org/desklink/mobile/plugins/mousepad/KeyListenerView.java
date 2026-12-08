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
        ++i;           // 17
        ++i;           // 18
        ++i;           // 19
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
        return new KeyInputConnection(this, true);
    }

    @Override
    public boolean onCheckIsTextEditor() {
        return true;
    }

    public void sendChars(CharSequence chars) {
        if (!inputEnabled || chars.length() == 0) {
            return;
        }
        MousePadPlugin plugin = DeskLinkApplication.getInstance().getDevicePlugin(deviceId, MousePadPlugin.class);
        if (plugin == null) {
            return;
        }
        if (stickyModifiers != null && stickyModifiers.getAny()) {
            // A shortcut: the modifiers go with the first character only.
            final NetworkPacket np = new NetworkPacket(MousePadPlugin.PACKET_TYPE_MOUSEPAD_REQUEST);
            final String text = chars.toString();
            final int first = text.offsetByCodePoints(0, 1);
            np.set("key", text.substring(0, first).toLowerCase(java.util.Locale.ROOT));
            stickyModifiers.applyTo(np);
            plugin.sendPacket(np);
            if (text.length() > first) {
                plugin.sendText(text.substring(first));
            }
            return;
        }
        plugin.sendText(chars.toString());
    }

    private void sendKeyPressPacket(final NetworkPacket np) {
        if (!inputEnabled) {
            return;
        }
        MousePadPlugin plugin = DeskLinkApplication.getInstance().getDevicePlugin(deviceId, MousePadPlugin.class);
        if (plugin == null) {
            return;
        }
        if (stickyModifiers != null) {
            stickyModifiers.applyTo(np);
        }
        plugin.sendPacket(np);
    }

    /**
     * Hardware-keyboard keys go on the way down, as they are pressed (a held Backspace or arrow repeats, and a tap is not
     * delayed by how long the key is held); the key-up only consumes what the down sent.
     */
    @Override
    public boolean onKeyDown(int keyCode, KeyEvent event) {
        if (keyCode == KeyEvent.KEYCODE_BACK) {
            //We don't want to swallow the back button press
            return false;
        }
        sendHardwareKey(keyCode, event);
        return true;
    }

    @Override
    public boolean onKeyUp(int keyCode, KeyEvent event) {
        return keyCode != KeyEvent.KEYCODE_BACK;
    }

    private void sendHardwareKey(int keyCode, KeyEvent event) {

        // NOTE: Most keyboards, and specifically the Android default keyboard when
        // entering non-ascii characters, will not trigger KeyEvent events as documented
        // here: http://developer.android.com/reference/android/view/KeyEvent.html

        //Log.e("KeyDown", "------------");
        //Log.e("KeyDown", "keyChar:" + (int) event.getDisplayLabel());
        //Log.e("KeyDown", "utfChar:" + (char)event.getUnicodeChar());
        //Log.e("KeyDown", "intUtfChar:" + event.getUnicodeChar());

        final NetworkPacket np = new NetworkPacket(MousePadPlugin.PACKET_TYPE_MOUSEPAD_REQUEST);

        boolean modifier = false;
        if (event.isAltPressed()) {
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
            np.set("specialKey", specialKey);
        } else if (event.getDisplayLabel() != 0 && modifier) {
            //Alt will change the utf symbol to non-ascii characters, we want the plain original letter
            //Since getDisplayLabel will always have a value, we have to check for special keys before
            char keyCharacter = event.getDisplayLabel();
            np.set("key", String.valueOf(keyCharacter).toLowerCase(java.util.Locale.ROOT));
        } else {
            //A normal key, but still not handled by the KeyInputConnection (happens with numbers)
            np.set("key", String.valueOf((char) event.getUnicodeChar()));
        }

        sendKeyPressPacket(np);
    }

}
