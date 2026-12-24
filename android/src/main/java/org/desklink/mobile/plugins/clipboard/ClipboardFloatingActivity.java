/*
 * SPDX-FileCopyrightText: 2020 Anjani Kumar <anjanik012@gmail.com>
 * SPDX-FileCopyrightText: 2021 Ilmaz Gumerov <ilmaz1309@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.clipboard;

import android.content.Context;
import android.content.Intent;
import android.os.Bundle;
import android.view.WindowManager;
import org.desklink.mobile.ui.compose.components.DeskToast;

import androidx.appcompat.app.AppCompatActivity;

import org.desklink.mobile.R;

/*
    An activity to access the clipboard on Android 10 and later by raising over other apps.
    This is invisible and doesn't require any interaction from the user.
    This should be called when a change in clipboard is detected. This can be done by manually
    when user wants to send the clipboard or by reading system log files which requires a special
    privileged permission android.permission.READ_LOGS.
    https://developer.android.com/reference/android/Manifest.permission#READ_LOGS
    This permission can be gained by only from the adb by the user.
    https://www.reddit.com/r/AndroidBusters/comments/fh60lt/how_to_solve_a_problem_with_the_clipboard_on/
    Like:
    # Enable the READ_LOGS permission. There is no other way to do this for a regular user app.
    adb -d shell pm grant org.desklink.mobile android.permission.READ_LOGS;
    # Allow "Drawing over other apps", also accessible from Settings on the phone.
    # Optional, but makes the feature much more reliable.
    adb -d shell appops set org.desklink.mobile SYSTEM_ALERT_WINDOW allow;
    # Kill the app, new permissions take effect on restart.
    adb -d shell am force-stop org.desklink.mobile;

    Currently this activity is bering triggered from a button in Foreground Notification or quick settings tile.
* */
public class ClipboardFloatingActivity extends AppCompatActivity {

    private static final String KEY_SHOW_TOAST = "SHOW_TOAST";

    private static final String KEY_DEVICE_ID = "DEVICE_ID";

    /** Send to this computer only (the widget's), not to every one that shares the clipboard. */
    public static Intent getIntent(Context context, boolean showToast, String deviceId) {
        return getIntent(context, showToast).putExtra(KEY_DEVICE_ID, deviceId);
    }

    public static Intent getIntent(Context context, boolean showToast) {
        Intent startIntent = new Intent(context.getApplicationContext(), ClipboardFloatingActivity.class);
        startIntent.putExtra(KEY_SHOW_TOAST, showToast);
        startIntent.setFlags(Intent.FLAG_ACTIVITY_CLEAR_TASK | Intent.FLAG_ACTIVITY_NEW_TASK);
        return startIntent;
    }

    @Override
    public void onWindowFocusChanged(boolean hasFocus) {
        super.onWindowFocusChanged(hasFocus);
        if (hasFocus) {
            // We are now sure that clipboard can be accessed from here. A tap (tile, notification,
            // widget) sends whatever is there; the automatic path sends only a new copy.
            boolean asked = shouldShowToast();
            // Every computer that would take it has clipboard sharing off: say so instead of "sent".
            String only = getIntent().getStringExtra(KEY_DEVICE_ID);
            ClipboardPlugin target = null;
            if (only != null) {
                org.desklink.mobile.Device device = org.desklink.mobile.DeskLinkApplication.getInstance().getDevice(only);
                target = device == null ? null : device.getPlugin(ClipboardPlugin.class);
                if (target == null) {
                    DeskToast.system(this, getString(R.string.home_feature_off_for, device == null ? getString(R.string.guide_your_computer) : device.getName()), false);
                    finish();
                    return;
                }
            }
            String ignoring = !asked ? null : target != null ? (target.deskIgnoresClipboard() ? target.getComputerName() : null) : ClipboardPlugin.ignoringComputers();
            if (ignoring != null) {
                ClipboardOffer.INSTANCE.cancel(this);
                DeskToast.system(this, getString(R.string.clipboard_desk_off, ignoring), true);
                finish();
                return;
            }
            if (asked && target != null && !target.linkUp()) {
                ClipboardOffer.INSTANCE.cancel(this);
                DeskToast.system(this, getString(R.string.home_cant_reach, target.getComputerName()), true);
                finish();
                return;
            }
            String noTaker = asked && target == null ? ClipboardPlugin.noTaker(this) : null;
            if (noTaker != null) {
                ClipboardOffer.INSTANCE.cancel(this);
                DeskToast.system(this, noTaker, true);
                finish();
                return;
            }
            boolean sent = target != null ? target.sendNow() : ClipboardListener.instance(this).sync(asked);
            ClipboardOffer.INSTANCE.cancel(this);
            if (asked) {
                boolean tooLarge = !sent && ClipboardListener.instance(this).getLastRefusedTooLarge();
                DeskToast.system(this, sent ? R.string.pref_plugin_clipboard_sent : tooLarge ? R.string.clipboard_too_large : R.string.clipboard_nothing_sent);
            }
            finish();
        }
    }

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        // Only a window is needed (Android 10+ lets the app in focus read the clipboard): an empty, invisible view.
        setContentView(new android.view.View(this));
        WindowManager.LayoutParams wlp = getWindow().getAttributes();
        wlp.dimAmount = 0;
        wlp.flags = WindowManager.LayoutParams.FLAG_LAYOUT_NO_LIMITS |
                WindowManager.LayoutParams.FLAG_NOT_TOUCH_MODAL;

        getWindow().setAttributes(wlp);
    }

    /** The static shortcut starts this with the action; the tile, widget and notification button with the extra. */
    static final String ACTION_SEND_CLIPBOARD = "org.desklink.mobile.action.SEND_CLIPBOARD";

    private boolean shouldShowToast() {
        return getIntent().getBooleanExtra(KEY_SHOW_TOAST, false) || ACTION_SEND_CLIPBOARD.equals(getIntent().getAction());
    }
}

