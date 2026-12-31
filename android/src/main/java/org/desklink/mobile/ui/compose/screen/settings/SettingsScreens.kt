/*
 * SPDX-FileCopyrightText: 2023 Albert Vaca Cintora <albertvaka@gmail.com>
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.compose.screen.settings

import org.desklink.mobile.ui.compose.IconHues
import org.desklink.mobile.ui.compose.screenTopPadding
import org.desklink.mobile.ui.compose.components.DeskTextField
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.DeskDialog
import android.Manifest
import android.app.StatusBarManager
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.drawable.Icon as AndroidIcon
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import org.desklink.mobile.ui.compose.components.dismissKeyboardOnScroll
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.asPaddingValues
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsBottomHeight
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.ListItemDefaults
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import androidx.core.net.toUri
import androidx.fragment.app.FragmentActivity
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.preference.PreferenceManager
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.launch
import org.apache.commons.io.IOUtils
import org.desklink.mobile.BackgroundService
import org.desklink.mobile.BuildConfig
import org.desklink.mobile.R
import org.desklink.mobile.helpers.CreateFileParams
import org.desklink.mobile.helpers.CreateFileResultContract
import org.desklink.mobile.helpers.DeviceHelper
import org.desklink.mobile.helpers.DeviceHelper.filterInvalidCharactersFromDeviceName
import org.desklink.mobile.helpers.NotificationHelper
import org.desklink.mobile.plugins.Plugin
import org.desklink.mobile.plugins.clipboard.ClipboardTileService
import org.desklink.mobile.plugins.mousereceiver.AccessibilitySetupActivity
import org.desklink.mobile.ui.CustomDevicesActivity
import org.desklink.mobile.ui.ThemeUtil
import org.desklink.mobile.ui.TrustedNetworksActivity
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.components.GroupRow
import org.desklink.mobile.ui.compose.components.LaptopGlyph
import org.desklink.mobile.ui.compose.components.LargeTitle
import org.desklink.mobile.ui.compose.components.ScreenHeader
import org.desklink.mobile.ui.compose.components.SectionLabel
import org.desklink.mobile.ui.compose.tokens
import java.io.InputStreamReader

const val KEY_CONNECT_ON_STARTUP = "connect_on_startup"
const val KEY_APP_THEME = "theme_pref"

/** The selected computer's settings, as the "<desk>" section shows them. */
data class DeskSettings(
    val id: String,
    val name: String,
    /** This phone's clipboard plugin (phone-owned; the desk's own switch is in [remote]). */
    val clipboardOn: Boolean,
    /** This phone's notifications plugin (phone-owned). */
    val notificationsOn: Boolean,
    /** "3C:91:0B:7E", the start of its certificate fingerprint. */
    val key: String,
    /** What the desk itself reports (`desklink.settings`); null from an older desk or before it arrives. */
    val remote: org.desklink.mobile.plugins.desksettings.DeskSettingsState? = null,
    /** What this device says it allows this phone ([org.desklink.mobile.plugins.permissions.PeerPermissions]); null before it reports. */
    val peerReport: org.desklink.mobile.plugins.permissions.PermissionReport? = null,
    /** What this device is, for what can work with it at all ([org.desklink.mobile.plugins.permissions.Compat]); a computer when unknown. */
    val kind: org.desklink.mobile.plugins.permissions.PeerKind = org.desklink.mobile.plugins.permissions.PeerKind.DESKTOP,
    /** The computer's DeskLink version from its identity (informational: a muted line when it differs by major.minor); null when unknown. */
    val peerVersion: String? = null,
    /** What the computer says it can never do ([org.desklink.mobile.protocol.desklinkv9.Caps.lacks]). */
    val lacks: Set<String> = emptySet(),
    /** This phone's media is shown and controlled on the desk. */
    val phoneMediaOn: Boolean = false,
    /** Desk-side switches the desk has not confirmed yet. */
    val pending: Map<String, Boolean> = emptyMap(),
    /** The feature link is up: only then are desk-owned rows live. */
    val ready: Boolean = true,
    /** "Calls on <desk>" (phone-owned, off by default) and "Show caller on <desk>". */
    val callsOn: Boolean = false,
    val showCaller: Boolean = false,
    /** The desk's notifications shown on this phone (phone-owned, off by default). */
    val deskNotificationsOn: Boolean = false,
    /** F4: "Let <desk> control this phone" (glide), off by default. */
    val glideOn: Boolean = false,
    val accessibilityOn: Boolean = false,
    /** F1: "Play <desk>'s sound here" (a phone setting). */
    val deskSoundOn: Boolean = false,
    /** F1: the desk may start its sound here unasked (on by default). */
    val deskMayPlay: Boolean = true,
    /** The microphone (or sound) consent given to this computer is remembered: it may start them without asking. */
    val micConsent: Boolean = false,
    /** F5: "Share contacts with <desk>" (phone-owned, off by default), and whether Android lets DeskLink read them. */
    val contactsOn: Boolean = false,
    val contactsReadable: Boolean = true,
    /** W13: "Show ongoing items on <desk>" (phone-owned, off by default). */
    val activityOn: Boolean = false,
    /** The desk's settings plugin: "Ask on computer" for what is off there (asks.json); null without a link. */
    val asker: org.desklink.mobile.plugins.desksettings.DeskSettingsPlugin? = null,
)

@androidx.compose.runtime.Stable
class SettingsActions(
    /** This phone's own clipboard and notifications plugins (phone settings). */
    val onPhoneClipboard: (Boolean) -> Unit,
    val onPhoneNotifications: (Boolean) -> Unit,
    /** A desk-side switch (`desklink.settings.request {set: {key: value}}`). */
    val onDeskSetting: (String, Boolean) -> Unit,
    val onPhoneMedia: (Boolean) -> Unit,
    val onCalls: (Boolean) -> Unit = {},
    val onShowCaller: (Boolean) -> Unit = {},
    val onDeskNotifications: (Boolean) -> Unit = {},
    val onGlide: (Boolean) -> Unit = {},
    val onDeskSound: (Boolean) -> Unit = {},
    val onDeskMayPlay: (Boolean) -> Unit = {},
    val onMicConsent: (Boolean) -> Unit = {},
    val onContacts: (Boolean) -> Unit = {},
    val onActivity: (Boolean) -> Unit = {},
    val onPairAnother: () -> Unit = {},
    val onYourDevices: () -> Unit = {},
    val onShowCode: () -> Unit = {},
    val onSendClipboard: () -> Unit = {},
    val onChooseNotificationApps: () -> Unit = {},
    val onAddTiles: () -> Unit = {},
    val onOpenBucket: () -> Unit = {},
    val onUnpair: () -> Unit,
    val onEncryptionInfo: () -> Unit,
    /** The theme or wallpaper colours changed: the activity is recreated to apply them. */
    val onRecreate: () -> Unit,
    val onMessage: (String) -> Unit,
)

/** The scroll of the page showing: where its viewport is on screen, so a part of the page can be scrolled to the top of it. */
internal class PageScroll(val state: androidx.compose.foundation.ScrollState) {
    var viewportTop = 0f
}

/** The page is drawn inside the translucent detail pane of the wide layout: it needs no top gap of its own. */
internal val LocalSettingsPane = androidx.compose.runtime.compositionLocalOf { false }

/** The list of sections beside the page (a tablet): its padding is the list pane's. */
internal val LocalSettingsList = androidx.compose.runtime.compositionLocalOf { false }

internal val LocalPageScroll = androidx.compose.runtime.compositionLocalOf<PageScroll?> { null }

@Composable
internal fun SettingsColumn(title: String, onBack: (() -> Unit)?, subtitle: String? = null, flat: Boolean = false, wide: Boolean = false, content: @Composable ColumnScope.() -> Unit) {
    val t = tokens
    // Centred and capped so a 600-840 dp window is not a stretched phone column; side cutouts and the keyboard are kept clear.
    // No page colour of its own: the glow of the shell (or the activity's background) shows through, as on every page of the design.
    val inPane = LocalSettingsPane.current
    val inList = LocalSettingsList.current
    // The same page padding as the other tabs: 12 on a phone, 4 / 12 in a tablet's list pane, 24 inside the glass detail pane.
    val side = when {
        inPane -> PaddingValues(horizontal = 24.dp)
        inList -> PaddingValues(start = 4.dp, end = 12.dp)
        else -> PaddingValues(horizontal = 12.dp)
    }
    val gap = org.desklink.mobile.ui.compose.components.pageGap(inList)
    val inset = org.desklink.mobile.ui.compose.shell.LocalFloatingBarInset.current
    // Behind the floating bar the page runs to the screen's edge, so it takes the keyboard's whole height; elsewhere what is left of it.
    val keyboard = if (inset > 0.dp) Modifier.padding(bottom = WindowInsets.ime.asPaddingValues().calculateBottomPadding()) else Modifier.imePadding()
    // A pushed page: back arrow and title on one row (the design's sub-page bar).
    val header: @Composable () -> Unit = { if (onBack != null) ScreenHeader(onBack) }
    val body: @Composable (androidx.compose.ui.unit.Dp) -> Unit = { top ->
        val scroll = rememberScrollState()
        val page = remember(scroll) { PageScroll(scroll) }
        val topPx = with(androidx.compose.ui.platform.LocalDensity.current) { top.toPx() }
        org.desklink.mobile.ui.compose.TrackAtmosphere(scroll)
        Column(Modifier.fillMaxSize().dismissKeyboardOnScroll().onGloballyPositioned { page.viewportTop = it.positionInRoot().y + topPx }.verticalScroll(scroll).padding(side).padding(top = top)) {
            when {
                // A tab's first page: the shared 36 light title, as Files, Notes and Terminals have.
                onBack == null && !inPane -> Column(Modifier.padding(top = 10.dp)) {
                    // The tab's first page carries the app's mark at the start, like the other tabs.
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        if (org.desklink.mobile.ui.compose.screen.tabs.LocalTitleMark.current) org.desklink.mobile.ui.compose.components.AppMark(size = 32.dp)
                        PageTitle(title)
                    }
                    if (subtitle != null) Text(subtitle, style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = t.textDim)
                }
                // The glass pane's own heading: as the file pane's name.
                onBack == null -> Column {
                    Text(title, style = org.desklink.mobile.ui.compose.DeskLinkType.paneTitle, color = t.text, modifier = Modifier.semantics { heading() })
                    if (subtitle != null) Text(subtitle, style = org.desklink.mobile.ui.compose.DeskLinkType.paneMeta, color = t.textDim)
                }
                else -> Column {
                    PageTitle(title)
                    if (subtitle != null) Text(subtitle, style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = t.textDim, modifier = Modifier.padding(top = 6.dp))
                }
            }
            Spacer(Modifier.height(if (onBack == null && !inPane && !inList) gap - 14.dp else 14.dp))
            Column(verticalArrangement = Arrangement.spacedBy(gap)) {
                androidx.compose.runtime.CompositionLocalProvider(LocalPageScroll provides page, org.desklink.mobile.ui.compose.components.LocalFlatRows provides flat) { content() }
                Spacer(if (inset > 0.dp) Modifier.height(inset + 10.dp) else Modifier.windowInsetsBottomHeight(WindowInsets.navigationBars).padding(bottom = 10.dp))
            }
        }
    }
    Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        val column = Modifier.widthIn(max = if (wide) 900.dp else if (inList) 720.dp else 600.dp).fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Horizontal)).then(keyboard)
        if (inPane) Column(column.padding(top = 12.dp)) { header(); body(0.dp) } else org.desklink.mobile.ui.compose.components.FrostedTop(column, header) { body(it) }
    }
}

/** Bumps on every resume: permissions and system settings change while the person is away. */
@Composable
internal fun rememberResumeTick(): Int {
    var tick by remember { mutableIntStateOf(0) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { tick++ }
    val changes = org.desklink.mobile.helpers.PluginAccess.changes.intValue
    // Once more when what Android starts late (the notification listener) should be up: only then is it said not to be running.
    androidx.compose.runtime.LaunchedEffect(changes) {
        kotlinx.coroutines.delay(org.desklink.mobile.helpers.ListenerRebind.STUCK_AFTER_MS + 1_000)
        tick++
    }
    return tick + changes
}

// ---- settings ------------------------------------------------------------------------------------------------

/** The desk's sound here: 0–100 %, applied as the slider moves. */
@Composable
internal fun DeskSoundVolume(volume: Int, onChange: (Int) -> Unit) {
    var value by remember(volume) { mutableFloatStateOf(volume.toFloat()) }
    val label = stringResource(R.string.settings_desk_sound_volume)
    androidx.compose.foundation.layout.Row(
        // Its words under the others'.
        Modifier.fillMaxWidth().padding(start = org.desklink.mobile.ui.compose.components.rowTextStart(org.desklink.mobile.ui.compose.components.rowTilesFit()), end = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(label, style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = tokens.textDim)
        androidx.compose.material3.Slider(
            value = value,
            onValueChange = { value = it; onChange(it.toInt()) },
            valueRange = 0f..100f,
            modifier = Modifier.weight(1f).padding(start = 12.dp).semantics { contentDescription = label },
        )
    }
}

/** Brands whose adb `pm grant` needs a developer-options switch first. */
private fun needsOemSwitch(): Boolean =
    Build.MANUFACTURER.lowercase() in setOf("oppo", "realme", "oneplus", "xiaomi", "redmi", "poco")

@androidx.annotation.RequiresApi(Build.VERSION_CODES.Q)
@Composable
internal fun ClipboardAutoSyncRows(deskName: String, prefs: android.content.SharedPreferences, onMessage: (String) -> Unit, changed: () -> Unit) {
    val context = LocalContext.current
    val listener = org.desklink.mobile.plugins.clipboard.ClipboardListener
    val resumed = rememberResumeTick()
    // Release builds do not declare the permission, so they have no such switch (Play rejects READ_LOGS).
    if (!listener.workaroundDeclared(context)) return
    if (!listener.readLogsGranted(context)) {
        val command = listener.grantCommand(context)
        val copied = stringResource(R.string.settings_clipboard_auto_copied)
        GroupRow(
            stringResource(R.string.settings_clipboard_auto),
            icon = R.drawable.sym_refresh,
            // ColorOS/OxygenOS and MIUI refuse `pm grant` from adb until a developer switch is on.
            subtitle = listOfNotNull(
                stringResource(R.string.settings_clipboard_auto_grant),
                stringResource(R.string.settings_clipboard_auto_grant_oem).takeIf { needsOemSwitch() },
            ).joinToString("\n"),
            onClick = {
                val cm = context.getSystemService(android.content.ClipboardManager::class.java)
                cm?.setPrimaryClip(android.content.ClipData.newPlainText("adb", command))
                onMessage(copied)
            },
        )
        return
    }
    val on = listener.autoSyncActive(context)
    GroupRow(
        stringResource(R.string.settings_clipboard_auto),
        icon = R.drawable.sym_refresh,
        subtitle = stringResource(if (on) R.string.settings_clipboard_auto_on else R.string.settings_clipboard_auto_off, deskName),
        checked = on,
        onClick = {
            // The one place that may start the watch (and so the one place Android may ask about logs).
            listener.instance(context).setAutoSync(!on)
            changed()
        },
    )
    if (on && !android.provider.Settings.canDrawOverlays(context)) {
        GroupRow(
            stringResource(R.string.settings_clipboard_overlay),
            icon = R.drawable.sym_open_in_new,
            subtitle = stringResource(R.string.settings_clipboard_overlay_summary),
            onClick = {
                org.desklink.mobile.helpers.SystemSettingsOpener.open(
                    context,
                    Intent(android.provider.Settings.ACTION_MANAGE_OVERLAY_PERMISSION, android.net.Uri.parse("package:${context.packageName}")),
                )
            },
        ) { Chevron() }
    }
}

/** Exactly when the clipboard syncs: Android 10+ keeps background apps off it unless automatic sync is on. */
@Composable
fun clipboardSummary(deskName: String): String {
    val context = LocalContext.current
    return when {
        Build.VERSION.SDK_INT < Build.VERSION_CODES.Q -> stringResource(R.string.home_clipboard_on)
        org.desklink.mobile.plugins.clipboard.ClipboardListener.autoSyncActive(context) -> stringResource(R.string.home_clipboard_on_auto, deskName)
        else -> stringResource(R.string.home_clipboard_on_q, deskName)
    }
}

@Composable
internal fun Chevron() = Icon(painterResource(R.drawable.sym_chevron_right), contentDescription = null, tint = tokens.textDim, modifier = Modifier.size(20.dp))

// ---- permissions ------------------------------------------------------------------------------------------------

/**
 * What the person's choices need: opt-in permissions (accessibility, notification access, calls, contacts) count only when a feature that uses them is on.
 * Camera and microphone are asked in context (the scan screen, "Phone as microphone"), so only the first-run setup lists them.
 */
internal data class PermissionNeeds(
    val accessibility: Boolean = true,
    val notificationAccess: Boolean = true,
    val calls: Boolean = true,
    val contacts: Boolean = true,
    val camera: Boolean = true,
    val microphone: Boolean = true,
) {
    companion object {
        /** Before pairing nothing is turned on yet: everything a feature can use, except accessibility, which is asked when the desk first controls the phone. */
        val setup = PermissionNeeds(accessibility = false)

        /**
         * What is still missing, for Home's "Finish setting up" and the post-pairing checklist: everything a feature can use, whether or
         * not it is turned on yet, so the person can allow it all at once. Accessibility only once the person let the desk control the phone.
         */
        fun remaining(context: Context) = setup.copy(accessibility = of(context).accessibility)

        fun of(context: Context): PermissionNeeds {
            val devices = runCatching { org.desklink.mobile.DeskLinkApplication.getInstance().devices.values.filter { it.isPaired } }.getOrDefault(emptyList())
            fun any(check: (org.desklink.mobile.Device) -> Boolean) = devices.any { runCatching { check(it) }.getOrDefault(false) }
            fun plugin(cls: Class<out org.desklink.mobile.plugins.Plugin>) = org.desklink.mobile.plugins.Plugin.getPluginKey(cls)
            return PermissionNeeds(
                accessibility = any { org.desklink.mobile.plugins.inputdevicesreceiver.Glide.allowed(context, it.deviceId) },
                notificationAccess = any {
                    it.isPluginEnabled(plugin(org.desklink.mobile.plugins.notifications.NotificationsPlugin::class.java)) ||
                        it.isPluginEnabled(plugin(org.desklink.mobile.plugins.mprisreceiver.MprisReceiverPlugin::class.java)) ||
                        it.isPluginEnabled(plugin(org.desklink.mobile.plugins.activity.ActivityPlugin::class.java))
                },
                calls = any { it.isPluginEnabled(plugin(org.desklink.mobile.plugins.telephony.TelephonyPlugin::class.java)) },
                contacts = any {
                    it.isPluginEnabled(plugin(org.desklink.mobile.plugins.contacts.ContactsPlugin::class.java)) ||
                        // The application context: an activity's own would check the disk for this preferences file again, on the main thread.
                        org.desklink.mobile.plugins.telephony.TelephonyPlugin.showCaller(context.applicationContext, it.deviceId)
                },
                camera = false,
                microphone = false,
            )
        }
    }
}

internal class PermissionRow(
    @DrawableRes val icon: Int,
    val title: String,
    val summary: String,
    val granted: Boolean,
    /** Android cannot tell whether it is done (OEM settings): an "Open" button, never counted as waiting. */
    val unknown: Boolean = false,
    /** False when nothing the person turned on uses it and it is not granted: the post-pairing checklist leaves it out. */
    val relevant: Boolean = true,
    /** Stable name of the row ("camera", "battery"…), for ordering and for remembering which rows were missing. */
    val id: String = title,
    /** The runtime permissions [allow] asks for; empty for a special access, which opens a system page instead. */
    val permissions: List<String> = emptyList(),
    /** Android will not ask for [permissions] any more: [allow] opens the app's permission page. */
    val blocked: Boolean = false,
    /** What a tap on an "Allowed" row opens: the system page where it can be reviewed or taken back. */
    val review: (() -> Unit)? = null,
    val allow: () -> Unit,
)

/** OEMs whose battery managers freeze or kill a foreground service with the screen off. */
fun needsOemBackgroundSetting(manufacturer: String): Boolean =
    manufacturer.lowercase() in setOf("oppo", "realme", "oneplus", "xiaomi", "redmi", "poco", "vivo", "iqoo", "huawei", "honor", "meizu", "asus", "tecno", "infinix", "samsung")

/**
 * What a permission button does: [request] asks (true when the system request was launched) and, once it is answered,
 * [asked] moves on so rows read the new state. [ask] is the same for buttons that do not need the answer.
 */
internal class PermissionAsker(val request: (Array<String>) -> Boolean, val asked: Int) {
    val ask: (Array<String>) -> Unit = { request(it) }
}

/** Set once the OEM background setting was opened: "Allow all" no longer walks to it every time (its row stays). */
internal const val KEY_OEM_VISITED = "oem_background_visited"

/** The launchers behind every "Allow" button. Nothing is asked until [PermissionAsker.ask] is called from a tap. */
@Composable
internal fun rememberPermissionAsker(): PermissionAsker {
    val context = LocalContext.current
    var asked by remember { mutableIntStateOf(0) }
    // Android 10 also wants a folder chosen by hand before received files can be written. The answer counts only once the
    // folder is chosen (or not), so "Allow all" does not put its next dialog up under the folder picker.
    val folder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null) org.desklink.mobile.plugins.share.ShareDestination.saveStorageLocationPreference(context, uri)
        asked++
    }
    val request = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { result ->
        val pickFolder = Build.VERSION.SDK_INT == Build.VERSION_CODES.Q && result[Manifest.permission.WRITE_EXTERNAL_STORAGE] == true
        if (!pickFolder) asked++
        org.desklink.mobile.helpers.PermissionRecovery.onResult(context, result.values.any { it })
        if (result.values.any { it }) {
            // Plugins that waited for the permission (Share, Find my phone…) load now.
            CoroutineScope(Dispatchers.IO + org.desklink.mobile.helpers.Guarded.handler("background")).launch {
                org.desklink.mobile.helpers.PluginAccess.reloadGranted()
            }
        }
        if (pickFolder) folder.launch(null)
    }
    return PermissionAsker({ permissions -> org.desklink.mobile.helpers.PermissionRecovery.requestOrExplain(context, permissions, onDeclined = { asked++ }, launch = request::launch) }, asked)
}

@Composable
internal fun PermissionsSection(desk: DeskSettings?) {
    val context = LocalContext.current
    val t = tokens
    val tick = rememberResumeTick()
    val asker = rememberPermissionAsker()
    val asked = asker.asked
    val deskName = desk?.name ?: stringResource(R.string.settings_your_computer)
    val ask = asker.ask
    // Access granted but the listener not bound: ask Android to bind it (rate limited, off the main thread, no visible change).
    androidx.compose.runtime.LaunchedEffect(tick) {
        withContext(Dispatchers.IO) { org.desklink.mobile.helpers.ListenerRebind.requestIfNeeded(context.applicationContext) }
    }
    val rows = remember(tick, asked, desk) { permissionRows(context, deskName, ask) }
    val waiting = rows.count { !it.granted && !it.unknown }
    // What counts: rows Android can report on (an "Open"-only page is not a missing permission).
    val counted = rows.filter { it.granted || !it.unknown }
    val doneCount = counted.count { it.granted }
    val missing = rows.filter { !it.granted }
    val allowed = rows.filter { it.granted }
    var showAllowed by androidx.compose.runtime.saveable.rememberSaveable { androidx.compose.runtime.mutableStateOf(false) }
    NeedsAttentionSection(tick, asked, missing.map { it.id })
    // The ring, what waits (or that nothing does) and the one line of advice.
    androidx.compose.foundation.layout.Row(Modifier.padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(16.dp)) {
        SetupRing(doneCount, counted.size)
        androidx.compose.foundation.layout.Column {
            Text(
                if (waiting > 0) org.desklink.mobile.ui.compose.isolatedRun(pluralsString(R.plurals.settings_permissions_waiting, waiting)) else stringResource(R.string.sg_permissions_all_set),
                style = org.desklink.mobile.ui.compose.DeskLinkType.rowTitle, color = if (waiting > 0) t.accentText else t.text,
            )
            Text(stringResource(R.string.settings_perm_hint), style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary, color = t.textDim)
        }
    }
    // What needs an answer first, on one grouped surface; what is allowed folds into one row that opens (or is open when nothing waits).
    GroupCard {
        missing.forEachIndexed { i, row ->
            if (i > 0) InsetDivider(70.dp)
            PermissionRowView(row, null)
        }
        if (allowed.isNotEmpty()) {
            val open = showAllowed || missing.isEmpty()
            if (missing.isNotEmpty()) {
                if (missing.isNotEmpty()) InsetDivider(0.dp)
                androidx.compose.foundation.layout.Row(
                    Modifier.fillMaxWidth().clickable(role = androidx.compose.ui.semantics.Role.Button) { showAllowed = !showAllowed }.heightIn(min = 56.dp).padding(horizontal = 16.dp, vertical = 12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(stringResource(R.string.settings_allowed_count, allowed.size), style = org.desklink.mobile.ui.compose.DeskLinkType.rowTitle, color = t.text, modifier = Modifier.weight(1f))
                    Icon(painterResource(if (open) R.drawable.sym_expand_less else R.drawable.sym_expand_more), contentDescription = null, tint = t.textDim)
                }
            }
            if (open) allowed.forEachIndexed { i, row ->
                if (i > 0 || missing.isNotEmpty()) InsetDivider(70.dp)
                PermissionRowView(row, row.review)
            }
        }
    }
}

/** One permission: a 40 dp tile (accent-tinted once allowed), its words, then a filled "Allow" pill or a quiet "Allowed". */
@Composable
private fun PermissionRowView(row: PermissionRow, onAllowedClick: (() -> Unit)?) {
    val t = tokens
    val big = androidx.compose.ui.platform.LocalDensity.current.fontScale > 1.3f
    val action: @Composable () -> Unit = {
        if (row.granted) Text(stringResource(if (row.id == "oem") R.string.settings_opened else R.string.settings_allowed), style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary, color = t.textDim)
        else org.desklink.mobile.ui.compose.components.AllowButton(stringResource(row.actionLabel()), row.title, row.allow)
    }
    val words: @Composable (Modifier) -> Unit = { m ->
        androidx.compose.foundation.layout.Column(m) {
            Text(row.title, style = org.desklink.mobile.ui.compose.DeskLinkType.rowTitle, color = t.text)
            Text(row.summary, style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary, color = t.textDim)
        }
    }
    val base = Modifier.fillMaxWidth().then(if (row.granted && onAllowedClick != null) Modifier.clickable(onClick = onAllowedClick) else Modifier).heightIn(min = 64.dp).padding(horizontal = 16.dp, vertical = 12.dp)
    // At the largest text, or in a narrow pane (beside the list on a small tablet), the tile goes and the button sits under the words: nothing is squeezed.
    androidx.compose.foundation.layout.BoxWithConstraints {
        if (big || maxWidth < 360.dp) androidx.compose.foundation.layout.Column(base, verticalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(8.dp)) { words(Modifier); action() }
        else androidx.compose.foundation.layout.Row(base, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = androidx.compose.foundation.layout.Arrangement.spacedBy(14.dp)) {
            SettingsTile(row.icon, done = row.granted, size = 40.dp, hue = row.hue().takeIf { !row.granted })
            words(Modifier.weight(1f))
            action()
        }
    }
}

/**
 * "Needs attention" (docs/HEALTH.md): every requirement this phone lacks for a feature, in the model's words, each with its Fix:
 * the one page or prompt of [org.desklink.mobile.plugins.permissions.FixTargets]. Nothing is changed from here, only opened.
 */
@Composable
private fun NeedsAttentionSection(tick: Int, asked: Int, listed: List<String>) {
    val context = LocalContext.current
    val items = notListed(remember(tick, asked) { org.desklink.mobile.plugins.permissions.LocalHealth.attention(context) }, listed)
    if (items.isEmpty()) return
    var after by remember { mutableIntStateOf(0) }
    @Suppress("UNUSED_EXPRESSION") after
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        org.desklink.mobile.helpers.PermissionRecovery.onResult(context, it.values.any { granted -> granted })
        after++
    }
    val activity = org.desklink.mobile.helpers.PermissionRecovery.activityOf(context)
    SettingsSection(stringResource(R.string.health_attention_title), Modifier.overCard())
    GroupCard {
        items.forEachIndexed { i, r ->
            if (i > 0) InsetDivider(70.dp)
            val plan = r.fix?.let(org.desklink.mobile.plugins.permissions.FixTargets::plan)
            val name = stringResource(org.desklink.mobile.plugins.permissions.FixNotices.featureName(r.feature))
            PermissionRowView(
                PermissionRow(
                    R.drawable.sym_info, name, r.reason.words(stringResource(R.string.health_this_phone)), false, id = "health:${r.feature}:${r.id}",
                    allow = { if (plan != null && activity != null) org.desklink.mobile.plugins.permissions.FixTargets.run(activity, plan) { launcher.launch(it) } },
                ),
                null,
            )
        }
    }
}

/** The needs the page's own rows do not ask for already ([listed]: their ids): one thing to allow is one row, never two in other words. */
internal fun notListed(needs: List<org.desklink.mobile.plugins.permissions.Health.Reported>, listed: List<String>) = needs.filter { n ->
    when (n.fix) {
        org.desklink.mobile.plugins.permissions.Health.Fix.OPEN_NOTIFICATIONS -> "notifications"
        org.desklink.mobile.plugins.permissions.Health.Fix.OPEN_BATTERY -> "battery"
        org.desklink.mobile.plugins.permissions.Health.Fix.OPEN_AUTOSTART -> "oem"
        org.desklink.mobile.plugins.permissions.Health.Fix.OPEN_ACCESSIBILITY -> "accessibility"
        org.desklink.mobile.plugins.permissions.Health.Fix.OPEN_LISTENER -> "notification_access"
        org.desklink.mobile.plugins.permissions.Health.Fix.GRANT_CONTACTS -> "contacts"
        org.desklink.mobile.plugins.permissions.Health.Fix.GRANT_CALLS -> "calls"
        org.desklink.mobile.plugins.permissions.Health.Fix.GRANT_CAMERA -> "camera"
        org.desklink.mobile.plugins.permissions.Health.Fix.GRANT_AUDIO -> "microphone"
        else -> null
    } !in listed
}

/** The titles of the missing permissions, in list order: Settings names the first instead of "1 needs your OK". */
fun missingPermissionTitles(context: Context, deskName: String): List<String> =
    permissionRows(context, deskName, request = { }).filter { !it.granted && !it.unknown }.map { it.title }

/** How many permissions a feature needs that are still missing (the amber dot on the Settings tab). */
fun waitingPermissions(context: Context, deskName: String): Int =
    permissionRows(context, deskName, request = { }).count { !it.granted && !it.unknown }

@Composable
private fun pluralsString(id: Int, count: Int) = androidx.compose.ui.res.pluralStringResource(id, count, count)

/** The colour of the feature a permission is for, as everywhere else. */
private fun PermissionRow.hue() = when (id) {
    "calls" -> IconHues.lock
    "contacts", "camera" -> IconHues.clipboard
    "microphone" -> IconHues.sound
    "files" -> IconHues.send
    "location" -> IconHues.unlock
    "battery", "oem" -> IconHues.lock
    "accessibility" -> IconHues.bucket
    else -> IconHues.notes
}

/** What a row's button says: Open for a page Android cannot report on, Open settings once Android stops asking, else Allow. */
@androidx.annotation.StringRes
internal fun PermissionRow.actionLabel(): Int = when {
    unknown -> R.string.settings_open
    blocked -> R.string.perm_open_settings
    else -> R.string.settings_allow
}

/** The permissions DeskLink uses here, each with the system screen that grants it. [sdk] is the running release (a parameter so tests can pick one). */
internal fun permissionRows(
    context: Context,
    desk: String,
    request: (Array<String>) -> Unit,
    needs: PermissionNeeds = PermissionNeeds.of(context),
    sdk: Int = Build.VERSION.SDK_INT,
): List<PermissionRow> {
    fun granted(permission: String) = ContextCompat.checkSelfPermission(context, permission) == PackageManager.PERMISSION_GRANTED
    /** A row that asks Android for [permissions] in one dialog. */
    fun runtime(id: String, @DrawableRes icon: Int, title: String, summary: String, vararg permissions: String) = PermissionRow(
        icon, title, summary, permissions.all(::granted),
        id = id,
        permissions = permissions.toList(),
        blocked = org.desklink.mobile.helpers.PermissionRecovery.blocked(context, permissions.toList()).isNotEmpty(),
        review = { org.desklink.mobile.helpers.SystemSettingsOpener.open(context, Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null))) },
    ) {
        // Approximate location (Android 12+) when precise is needed: Android will not offer the upgrade again, the page does.
        val fine = Manifest.permission.ACCESS_FINE_LOCATION
        if (fine in permissions && !granted(fine) && granted(Manifest.permission.ACCESS_COARSE_LOCATION)) {
            org.desklink.mobile.helpers.SystemSettingsOpener.open(context, Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)))
        } else request(arrayOf(*permissions))
    }
    /** Tries again off the main thread, says so at once, and the rows are read again after it. */
    fun retry(work: () -> Unit) {
        org.desklink.mobile.ui.compose.components.DeskToast.show(context, R.string.settings_trying_again)
        Thread { work(); org.desklink.mobile.helpers.PluginAccess.changed() }.start()
    }
    fun open(intent: Intent) = {
        org.desklink.mobile.helpers.SystemSettingsOpener.open(context, intent)
        Unit
    }
    val prefs = PreferenceManager.getDefaultSharedPreferences(context)
    return buildList {
        if (sdk >= Build.VERSION_CODES.TIRAMISU) {
            add(runtime("notifications", R.drawable.sym_notifications_active, context.getString(R.string.settings_perm_notifications), context.getString(R.string.settings_perm_notifications_summary), Manifest.permission.POST_NOTIFICATIONS))
        }
        if (needs.camera) {
            add(runtime("camera", R.drawable.sym_qr_code_scanner, context.getString(R.string.perm_camera), context.getString(R.string.perm_camera_summary), Manifest.permission.CAMERA))
        }
        add(PermissionRow(
            R.drawable.sym_notifications, context.getString(R.string.settings_perm_notification_access), context.getString(R.string.settings_perm_notification_access_summary, desk),
            NotificationManagerCompat.getEnabledListenerPackages(context).contains(context.packageName),
            // Not counted as waiting while nothing the person turned on needs it.
            unknown = !needs.notificationAccess && !NotificationManagerCompat.getEnabledListenerPackages(context).contains(context.packageName),
            allow = { org.desklink.mobile.helpers.NotificationAccessRoute.open(context) },
            review = { org.desklink.mobile.helpers.SystemSettingsOpener.open(context, Intent(Settings.ACTION_NOTIFICATION_LISTENER_SETTINGS)) },
            relevant = needs.notificationAccess || NotificationManagerCompat.getEnabledListenerPackages(context).contains(context.packageName),
            id = "notification_access",
        ))
        // Allowed in Android's list but not bound: nothing is mirrored, which the row above alone would not say.
        if (needs.notificationAccess && org.desklink.mobile.helpers.ListenerRebind.stuck(context)) {
            add(PermissionRow(
                R.drawable.sym_notifications, context.getString(R.string.settings_listener_unbound_title), context.getString(R.string.settings_listener_unbound_summary, desk),
                granted = false, id = "notification_listener_unbound",
                allow = { retry { org.desklink.mobile.helpers.ListenerRebind.requestIfNeeded(context) } },
            ))
        }
        if (needs.calls && org.desklink.mobile.plugins.telephony.TelephonyPlugin.canCall(context)) {
            val calls = buildList {
                add(Manifest.permission.READ_PHONE_STATE)
                if (sdk >= Build.VERSION_CODES.O) add(Manifest.permission.ANSWER_PHONE_CALLS)
                add(Manifest.permission.CALL_PHONE)
            }.toTypedArray()
            add(runtime("calls", R.drawable.sym_call, context.getString(R.string.settings_perm_calls), context.getString(R.string.settings_perm_calls_summary, desk), *calls))
        }
        if (needs.contacts) {
            add(runtime("contacts", R.drawable.sym_person, context.getString(R.string.settings_perm_contacts), context.getString(R.string.settings_perm_contacts_summary, desk), Manifest.permission.READ_CONTACTS))
        }
        if (needs.microphone) {
            add(runtime("microphone", R.drawable.sym_mic, context.getString(R.string.perm_microphone), context.getString(R.string.perm_microphone_summary, desk), Manifest.permission.RECORD_AUDIO))
        }
        if (sdk < Build.VERSION_CODES.R) {
            add(runtime("files", R.drawable.sym_photo_library, context.getString(R.string.settings_perm_files), context.getString(R.string.settings_perm_files_summary, desk), Manifest.permission.WRITE_EXTERNAL_STORAGE))
        }
        // Limited to trusted networks: without location Android hides the Wi-Fi name, and DeskLink then trusts no network at all.
        if (!org.desklink.mobile.helpers.TrustedNetworkHelper(context).allNetworksAllowed) {
            add(runtime("location", R.drawable.sym_public, context.getString(R.string.setup_later_location), context.getString(R.string.perm_location_summary), Manifest.permission.ACCESS_FINE_LOCATION, Manifest.permission.ACCESS_COARSE_LOCATION))
        }
        val power = context.getSystemService(PowerManager::class.java)
        add(PermissionRow(
            R.drawable.sym_battery_full, context.getString(R.string.settings_perm_battery), context.getString(R.string.settings_perm_battery_summary),
            power?.isIgnoringBatteryOptimizations(context.packageName) == true,
            allow = { org.desklink.mobile.helpers.BatteryExemption.request(context) },
            review = { org.desklink.mobile.helpers.SystemSettingsOpener.open(context, Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)) },
            id = "battery",
        ))
        if (needsOemBackgroundSetting(Build.MANUFACTURER)) {
            add(PermissionRow(
                R.drawable.sym_restart_alt, context.getString(R.string.settings_perm_oem), context.getString(when {
                    org.desklink.mobile.helpers.OemBackground.isXiaomi(Build.MANUFACTURER) -> R.string.settings_perm_oem_summary_xiaomi
                    Build.MANUFACTURER.equals("samsung", ignoreCase = true) -> R.string.settings_perm_oem_summary_samsung
                    else -> R.string.settings_perm_oem_summary
                }, desk),
                granted = org.desklink.mobile.helpers.OemBackground.settled(context, prefs.getBoolean(KEY_OEM_VISITED, false)),
                unknown = true,
                id = "oem",
                review = { org.desklink.mobile.helpers.OemBackground.open(context, Build.MANUFACTURER) },
                allow = {
                    // App info (Battery usage → Allow background activity) underneath, and on
                    // ColorOS its auto-launch list on top; back from that lands on app info.
                    org.desklink.mobile.helpers.SystemSettingsOpener.tryStart(context, Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", context.packageName, null)))
                    org.desklink.mobile.helpers.OemBackground.open(context, Build.MANUFACTURER)
                },
            ))
        }
        if (org.desklink.mobile.helpers.LanListener.failed()) {
            add(PermissionRow(
                R.drawable.sym_info, context.getString(R.string.settings_lan_down_title), context.getString(R.string.settings_lan_down_summary),
                granted = false, id = "lan_listener",
                allow = { retry { org.desklink.mobile.helpers.LanListener.retry() } },
            ))
        }
        add(PermissionRow(
            R.drawable.sym_accessibility_new, context.getString(R.string.settings_perm_accessibility), context.getString(R.string.settings_perm_accessibility_summary, desk),
            // Available, as every other screen reads it: a gate-managed service is idle between uses, not missing.
            org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.available(context),
            unknown = !needs.accessibility && !org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.available(context),
            allow = { AccessibilitySetupActivity.open(context) },
            review = { org.desklink.mobile.helpers.SystemSettingsOpener.open(context, Intent(Settings.ACTION_ACCESSIBILITY_SETTINGS)) },
            relevant = needs.accessibility || org.desklink.mobile.plugins.mousereceiver.AccessibilityGate.available(context),
            id = "accessibility",
        ))
    }
}

// ---- advanced network -------------------------------------------------------------------------------------------------

@Composable
fun NetworkScreen(onBack: () -> Unit) {
    val context = LocalContext.current
    val prefs = remember { PreferenceManager.getDefaultSharedPreferences(context) }
    var revision by remember { mutableIntStateOf(0) }
    @Suppress("UNUSED_EXPRESSION") revision
    var editing by rememberSaveable { mutableStateOf<String?>(null) }
    SettingsColumn(stringResource(R.string.setting_advanced_network), onBack, flat = true) {
        // No relay address, TURN switch or TURN servers here: the relay and its TURN follow BuildConfig.RELAY_ENABLED only.
        SettingsSection(stringResource(R.string.setting_webrtc_transport))
        SettingsGroup {
            GroupRow(
                stringResource(R.string.setting_webrtc_stun_servers),
                subtitle = prefs.getString(DeviceHelper.KEY_WEBRTC_STUN_SERVERS_PREFERENCE, null)?.takeIf(String::isNotBlank)
                    ?: stringResource(R.string.setting_webrtc_stun_servers_description),
                onClick = { editing = DeviceHelper.KEY_WEBRTC_STUN_SERVERS_PREFERENCE },
            )
        }
    }
    editing?.let { key ->
        TextDialog(
            title = stringResource(R.string.setting_webrtc_stun_servers),
            initial = prefs.getString(key, "").orEmpty(),
            confirm = stringResource(android.R.string.ok),
            onDismiss = { editing = null },
        ) { value ->
            editing = null
            prefs.edit { putString(key, value) }
            revision++
        }
    }
}

// ---- shared --------------------------------------------------------------------------------------------------------------------

@Composable
internal fun TextDialog(
    title: String,
    initial: String,
    confirm: String,
    filter: (String) -> String = { it },
    onDismiss: () -> Unit,
    onConfirm: (String) -> Unit,
) {
    var text by rememberSaveable { mutableStateOf(initial) }
    DeskDialog(
        onDismissRequest = onDismiss,
        title = title,
        text = { DeskTextField(text, { text = filter(it) }, Modifier.fillMaxWidth(), label = title, singleLine = true) },
        confirm = DialogAction(confirm) { onConfirm(text.trim()) },
        dismiss = DialogAction(stringResource(R.string.cancel)) { onDismiss() },
    )
}

@Composable
internal fun ChoiceDialog(title: String, options: List<String>, selected: Int, onDismiss: () -> Unit, onChoose: (Int) -> Unit) {
    DeskDialog(
        onDismissRequest = onDismiss,
        title = title,
        // The dialog scrolls its body: four options at a large font size are taller than a phone held sideways.
        text = {
            Column(Modifier.selectableGroup()) {
                options.forEachIndexed { index, option ->
                    ListItem(
                        headlineContent = { Text(option) },
                        leadingContent = { RadioButton(selected = index == selected, onClick = null) },
                        colors = ListItemDefaults.colors(containerColor = Color.Transparent),
                        modifier = Modifier.selectable(selected = index == selected, role = Role.RadioButton) { onChoose(index) },
                    )
                }
            }
        },
        dismiss = DialogAction(stringResource(R.string.cancel)) { onDismiss() },
    )
}

/** For [FragmentActivity] callers that show a plugin's permission dialog. */
fun FragmentActivity.showPluginPermission(plugin: Plugin, optional: Boolean) {
    // Accessibility needs the steps past Android 13's "Restricted setting", not a bare settings link.
    if (!optional && (plugin is org.desklink.mobile.plugins.mousereceiver.MouseReceiverPlugin ||
            plugin is org.desklink.mobile.plugins.lockdevice.LockDevicePlugin)
    ) return AccessibilitySetupActivity.open(this)
    val dialog = if (optional) plugin.optionalPermissionExplanationDialog else plugin.permissionExplanationDialog
    dialog.show(supportFragmentManager, null)
}
