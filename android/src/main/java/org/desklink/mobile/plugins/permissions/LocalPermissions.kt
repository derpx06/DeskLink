/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.permissions

import android.app.KeyguardManager
import android.content.Context
import android.content.pm.PackageManager
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import androidx.preference.PreferenceManager
import org.desklink.mobile.Device
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.desksettings.Asks

/** The raw facts about THIS device and one peer that the report is made from, so the mapping itself is a pure function. */
data class LocalFacts(
    /** The per-peer screen-share preference ([LocalPermissions.screenGrant]). */
    val screen: Grant,
    /** DeskLink's accessibility service is usable now, or the gate switches it on when needed. */
    val accessibility: Boolean,
    val keyguardLocked: Boolean,
    val glide: Boolean,
    val clipboard: Boolean,
    val notifications: Boolean,
    val files: Boolean,
    val photos: Boolean,
    val contacts: Boolean,
    val calls: Boolean,
    val media: Boolean,
    /** Do Not Disturb access, held by the system. */
    val dndAccess: Boolean,
    val notificationListener: Boolean,
    val contactsPermission: Boolean,
    val callsPermission: Boolean,
    /** The per-peer control preference ([LocalPermissions.controlGrant]); only read while Accessibility is available. */
    val control: Grant = Grant.ON,
    /** Device-wide facts for the `req` list (docs/HEALTH.md). */
    val health: HealthFacts = HealthFacts(),
)

/** What THIS device allows one peer to do to it (the `desklink.permissions` report), from real per-peer switches and OS state. */
object LocalPermissions {
    private fun key(deviceId: String) = "screen_grant_$deviceId"

    /** Whether this device's screen may be shown to [deviceId]: `ask` (every share prompts) unless the person chose otherwise. */
    fun screenGrant(context: Context, deviceId: String): Grant =
        Grant.of(PreferenceManager.getDefaultSharedPreferences(context).getString(key(deviceId), null)) ?: Grant.ASK

    fun setScreenGrant(context: Context, deviceId: String, grant: Grant) {
        PreferenceManager.getDefaultSharedPreferences(context).edit { putString(key(deviceId), grant.wire) }
        PermissionsReporter.changed(context, deviceId)
    }

    private fun controlKey(deviceId: String) = "control_grant_$deviceId"

    /**
     * Whether [deviceId] may control this device while it views its screen: `ask` (the combined "see and control" prompt, once per
     * 10 minutes) unless the person chose otherwise ("Always allow" sets `on`).
     */
    fun controlGrant(context: Context, deviceId: String): Grant =
        Grant.of(PreferenceManager.getDefaultSharedPreferences(context).getString(controlKey(deviceId), null)) ?: Grant.ASK

    fun setControlGrant(context: Context, deviceId: String, grant: Grant) {
        PreferenceManager.getDefaultSharedPreferences(context).edit { putString(controlKey(deviceId), grant.wire) }
        PermissionsReporter.changed(context, deviceId)
    }

    private fun pluginOn(device: Device, cls: Class<out Plugin>) = device.isPluginEnabled(Plugin.getPluginKey(cls))

    private fun granted(context: Context, permissions: List<String>) =
        permissions.all { ContextCompat.checkSelfPermission(context, it) == PackageManager.PERMISSION_GRANTED }

    fun facts(context: Context, device: Device): LocalFacts {
        val id = device.deviceId
        val gallery = org.desklink.mobile.plugins.gallery.GalleryWatcher
        return LocalFacts(
            screen = screenGrant(context, id),
            control = controlGrant(context, id),
            accessibility = org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.available(context),
            keyguardLocked = context.getSystemService(KeyguardManager::class.java)?.isKeyguardLocked == true,
            glide = org.desklink.mobile.plugins.inputdevicesreceiver.Glide.allowed(context, id),
            clipboard = pluginOn(device, org.desklink.mobile.plugins.clipboard.ClipboardPlugin::class.java),
            notifications = pluginOn(device, org.desklink.mobile.plugins.notifications.NotificationsPlugin::class.java),
            files = pluginOn(device, org.desklink.mobile.plugins.share.SharePlugin::class.java),
            photos = gallery.isOn(context, id) && gallery.folders(context, id).isNotEmpty(),
            contacts = pluginOn(device, org.desklink.mobile.plugins.contacts.ContactsPlugin::class.java),
            // A tablet that cannot call lacks nothing for it, whatever its switch was left at.
            calls = pluginOn(device, org.desklink.mobile.plugins.telephony.TelephonyPlugin::class.java) && org.desklink.mobile.plugins.telephony.TelephonyPlugin.canCall(context),
            media = pluginOn(device, org.desklink.mobile.plugins.mprisreceiver.MprisReceiverPlugin::class.java),
            dndAccess = org.desklink.mobile.plugins.battery.DndSync.canSet(context),
            notificationListener = org.desklink.mobile.plugins.notifications.NotificationReceiver.hasReadNotificationsPermission(context),
            contactsPermission = granted(context, Asks.Feature.CONTACTS.permissions()),
            callsPermission = granted(context, Asks.Feature.CALLS.permissions()),
            health = LocalHealth.read(context),
        )
    }

    fun report(context: Context, device: Device, ans: List<FixAnswer> = emptyList()): PermissionReport = runCatching { build(facts(context, device), ans) }
        .getOrElse { PermissionReport.of(emptyMap()) }

    /**
     * The mapping. A switch that is on keeps its grant even when Android withholds what it needs: the key is then `blocked`
     * (so the peer sees why, and reads it as off) instead of silently off. A switch that is off is plain `off` (the peer may ask).
     * Features this kind of device does not host (terminals, unlock, keep-awake) are `off` and `not_supported`.
     */
    fun build(f: LocalFacts, ans: List<FixAnswer> = emptyList()): PermissionReport {
        val grants = LinkedHashMap<String, Grant>()
        val blocked = LinkedHashMap<String, String>()

        fun on(key: String, switch: Boolean, osReason: String? = null) {
            grants[key] = if (switch) Grant.ON else Grant.OFF
            if (switch && osReason != null) blocked[key] = osReason
        }

        grants[Neutral.SCREEN] = f.screen
        // Control needs the accessibility service (else off and blocked), which locks out while the keyguard shows; with it,
        // the person's per-peer choice: on, ask (the combined prompt) or off.
        grants[Neutral.CONTROL] = if (f.accessibility) f.control else Grant.OFF
        when {
            !f.accessibility -> blocked[Neutral.CONTROL] = Neutral.ACCESSIBILITY_OFF
            f.keyguardLocked -> blocked[Neutral.CONTROL] = Neutral.LOCKED
        }
        on(Neutral.GLIDE, f.glide, if (!f.accessibility) Neutral.ACCESSIBILITY_OFF else if (f.keyguardLocked) Neutral.LOCKED else null)
        on(Neutral.CLIPBOARD, f.clipboard)
        on(Neutral.NOTIFICATIONS, f.notifications, Neutral.OS_PERMISSION_MISSING.takeIf { !f.notificationListener })
        on(Neutral.FILES, f.files)
        on(Neutral.PHOTOS, f.photos)
        on(Neutral.CONTACTS, f.contacts, Neutral.OS_PERMISSION_MISSING.takeIf { !f.contactsPermission })
        on(Neutral.CALLS, f.calls, Neutral.OS_PERMISSION_MISSING.takeIf { !f.callsPermission })
        on(Neutral.MEDIA, f.media, Neutral.OS_PERMISSION_MISSING.takeIf { !f.notificationListener })
        // Do Not Disturb: the switch is the peer's (dndSync); what this device grants is the system access.
        on(Neutral.DND, f.dndAccess)
        for (key in listOf(Neutral.TERMINALS, Neutral.UNLOCK, Neutral.KEEP_AWAKE)) {
            grants[key] = Grant.OFF
            blocked[key] = Neutral.NOT_SUPPORTED
        }
        return PermissionReport.of(grants, blocked, req = LocalHealth.req(f), health = Health.SCHEMA, ans = ans)
    }
}
