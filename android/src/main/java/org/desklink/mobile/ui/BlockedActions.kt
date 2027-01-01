/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui

/**
 * The rule: wherever a feature is blocked, the screen shows ONE action that does it (a button here, Ask on computer, Android's
 * permission dialog or settings page, Copy command), never only instructions. BlockedActionsTest fails for any English string that
 * reads like a manual step ("turn on", "Settings,", "Open DeskLink", "in DeskLink on"...) and is not listed here with its action.
 */
object BlockedActions {
    /** String resource -> the action shown with it. */
    val STRINGS: Map<String, String> = mapOf(
        "audio_desk_broke" to "the Sound tile on Home opens its switch",
        "sound_calls_there_summary" to "the row itself: it opens Android's Bluetooth settings",
        "pair_choose_body" to "the connect choices directly under it",
        "access_guide_step3" to "the guide's Open Accessibility settings button above it",
        "access_guide_restart3" to "the guide's Open Accessibility settings button above it",
        "qr_not_a_pairing_code" to "the scanner it is shown over: scan again",
        "welcome_qr_1" to "the scanner on the same screen",
        "mouse_receiver_service_description" to "none needed: Android's own description of the service, not a blocked state",
        "home_clipboard_on_q" to "the Send clipboard button and tile",
        "settings_clipboard_auto_grant_oem" to "the row copies the adb command (Copy command)",
        "trusted_networks_no_name" to "the Open Location settings button under it",
        "trusted_networks_precise" to "none needed: the app's permission page opens with it",
        "filter_apps_info" to "the switches of the list under it: All, then each app",
        "notif_access_setup_title" to "the dialog's buttons open App info and Notification access",
        "remote_control_waiting_accessibility" to "the other device shows the ask (its Allow opens the accessibility setup); Set up control beside this asks again",
        "remote_control_prompted_there" to "the other device was just shown the ask; Set up control beside this asks again",
        "remote_control_turn_on" to "is the action: opens the accessibility setup",
        "remote_control_accessibility_prompt" to "the notification opens the accessibility setup",
        "accessibility_setup_title" to "the dialog's button opens Accessibility settings",
        "accessibility_setup_step" to "the dialog's button opens Accessibility settings",
        "accessibility_stopped_text" to "the notification opens the accessibility setup",
        "settings_glide_accessibility" to "the Allow row under it opens the accessibility setup",
        "glide_setup_title" to "the card's Open Accessibility settings and Open App info buttons",
        "glide_setup_status_restart" to "none needed: a live status line under the card's buttons",
        "widget_cd_open_app" to "is the action: opens DeskLink",
        "bucket_turn_on" to "is the action",
        "bucket_turn_on_title" to "a question heading: the Turn on the Bucket button is directly under it",
        "bucket_home_off" to "the card opens the Bucket, whose Turn on button turns it on",
        "setup_step_notification_access" to "the step's button opens Android's notification access page",
        "home_turn_on" to "is the action",
        "home_notifications_turn_on" to "is the action",
        "terminal_not_allowed_message" to "the notice's Ask on computer button (Try again on a computer that cannot be asked)",
        "ask_blocked" to "Ask again (and the desk's window shows the request)",
    )

    /** Every place a computer-side switch blocks a feature on the phone -> the asks.json toDesk key its Ask on computer sends. */
    val ASK_ON_COMPUTER: Map<String, String> = mapOf(
        "Terminals tab and terminal screen: terminal access off" to "terminalAccess",
        "Home Unlock action and Settings, Privacy: unlock with this phone off" to "unlockNearby",
        "Settings, Connection: keep the computer awake not allowed" to "keepAwakeAllowed",
        "Settings, Notifications: share Do Not Disturb off at the computer" to "dndSync",
        "Settings, Files: photos and screenshots not accepted" to "galleryAccepted",
        "Settings, Control: Glide off at the computer" to "glide",
        "Settings, Control: control of the computer's screen not approved" to "control",
    )
}
