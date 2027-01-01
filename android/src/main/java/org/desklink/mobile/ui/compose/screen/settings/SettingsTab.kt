/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.settings

import org.desklink.mobile.ui.compose.IconHues
import org.desklink.mobile.ui.compose.hueTint
import org.desklink.mobile.ui.compose.components.DeskToast
import org.desklink.mobile.ui.compose.components.DialogAction
import org.desklink.mobile.ui.compose.components.DeskDialog
import android.Manifest
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.media.RingtoneManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.DrawableRes
import androidx.annotation.StringRes
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.height
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.layout.positionInRoot
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringArrayResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.content.ContextCompat
import androidx.core.content.edit
import androidx.core.net.toUri
import androidx.preference.PreferenceManager
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.apache.commons.io.IOUtils
import org.desklink.mobile.BackgroundService
import org.desklink.mobile.BuildConfig
import org.desklink.mobile.R
import org.desklink.mobile.protocol.desklinkv9.Caps
import org.desklink.mobile.helpers.CreateFileParams
import org.desklink.mobile.helpers.CreateFileResultContract
import org.desklink.mobile.helpers.DeviceHelper
import org.desklink.mobile.helpers.DeviceHelper.filterInvalidCharactersFromDeviceName
import org.desklink.mobile.helpers.NotificationHelper
import org.desklink.mobile.plugins.desksettings.DeskSettingsPlugin
import org.desklink.mobile.plugins.mousereceiver.AccessibilitySetupActivity
import org.desklink.mobile.ui.CustomDevicesActivity
import org.desklink.mobile.ui.ThemeUtil
import org.desklink.mobile.ui.TrustedNetworksActivity
import org.desklink.mobile.ui.compose.MonoFamily
import org.desklink.mobile.ui.compose.components.AllowRow
import org.desklink.mobile.ui.compose.components.GroupRow
import org.desklink.mobile.ui.compose.SecondaryButton
import org.desklink.mobile.ui.compose.components.DeskSearchField
import org.desklink.mobile.ui.compose.components.HeroCard
import org.desklink.mobile.ui.compose.components.IconTile
import org.desklink.mobile.ui.compose.components.StatusDot
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import org.desklink.mobile.ui.compose.components.glass
import org.desklink.mobile.ui.compose.DeskLinkType
import org.desklink.mobile.ui.compose.screenTopPadding
import org.desklink.mobile.ui.compose.components.SectionLabel
import org.desklink.mobile.ui.compose.screen.sound.SoundRows
import org.desklink.mobile.ui.compose.tokens
import java.io.InputStreamReader

/**
 * The six sections, the same on the computer (docs/protocol: settings_rows.json), and the pages under Advanced. A route is a
 * page's [route], optionally with a "#anchor" (a part of a long page: "sharing#files"), or "advanced/network".
 */
enum class SettingsPage(val route: String, @StringRes val title: Int, @StringRes val summary: Int, @DrawableRes val icon: Int, val hue: androidx.compose.ui.graphics.Color) {
    DEVICE("device", R.string.sg_device, R.string.sg_device_summary, R.drawable.ic_device_phone_32dp, IconHues.computer),
    SHARING("sharing", R.string.sg_sharing, R.string.sg_sharing_summary, R.drawable.sym_share, IconHues.link),
    CONTROL("control", R.string.sg_control, R.string.sg_control_summary, R.drawable.sym_mouse, IconHues.bucket),
    PRIVACY("privacy", R.string.sg_privacy, R.string.sg_privacy_summary, R.drawable.sym_shield, IconHues.lock),
    UPDATES("updates", R.string.sg_updates, R.string.sg_updates_summary, R.drawable.sym_download, IconHues.unlock),
    ADVANCED("advanced", R.string.sg_advanced, if (org.desklink.mobile.BuildConfig.RELAY_ENABLED) R.string.sg_advanced_summary else R.string.sg_advanced_summary_local, R.drawable.sym_tune, IconHues.more),
    ;

    /** This page at one of its parts ("sharing#files"). */
    fun at(anchor: String) = "$route#$anchor"

    companion object {
        const val NETWORK = "advanced/network"
        const val PERMISSIONS = "advanced/permissions"
        const val ABOUT = "advanced/about"

        /** Theme, accent colour, wallpaper colours and reduce motion: a page of its own under This device (the "Style" row opens it). */
        const val APPEARANCE = "device/appearance"

        /** The ten pages before the six sections, so a route kept by an old notification or saved state still lands. */
        private val LEGACY = mapOf(
            "connection" to "device", "appearance" to "device", "notifications" to "sharing#notifications",
            "clipboard" to "sharing#clipboard", "calls" to "sharing#calls", "sound" to "sharing#sound", "files" to "sharing#files",
        )

        /** [route] in today's names (an old page name becomes its section and part). */
        fun canonical(route: String?): String? = route?.let { LEGACY[it] ?: it }

        fun of(route: String?): SettingsPage? = canonical(route)?.substringBefore('#')?.let { r -> entries.firstOrNull { it.route == r } }

        /** The part of the page a route points at, or null. */
        fun anchorOf(route: String?): String? = canonical(route)?.substringAfter('#', "")?.ifEmpty { null }

        /** The pages that exist whether or not a computer is paired. */
        val WITHOUT_COMPUTER = listOf(DEVICE, UPDATES, ADVANCED)

        /** The section a route belongs to ("advanced/network" is under Advanced). */
        fun groupOf(route: String): SettingsPage? = of(canonical(route)?.substringBefore('/'))
    }
}

/**
 * The Settings tab: a list of six sections (the computer's own, same order), each its own page on the tab's back
 * stack. [route] is the page showing (null: the list). Only options people change are here; the rest
 * are fixed defaults.
 */
@Composable
fun SettingsTab(
    desk: DeskSettings?,
    actions: SettingsActions,
    route: String?,
    onOpen: (String) -> Unit,
    onBack: () -> Unit,
    waitingPermissions: Int,
    about: @Composable () -> Unit,
    /** Opens the computers sheet; null hides the "Switch" button. */
    onSwitchComputer: (() -> Unit)? = null,
    /** The "Get started" guide: opens it (in the pane when the list is beside the page, else as a page). */
    onGuide: () -> Unit = {},
    /** The guide's body, drawn as the detail pane when [route] is [GUIDE_ROUTE] (the argument is the back action, null in the pane). */
    guide: @Composable (onBack: (() -> Unit)?) -> Unit = {},
    /** Beside the list a page is chosen, not pushed: replaces the page open. */
    onSelect: (String) -> Unit = onOpen,
    /** Whether the tab shows the list beside the page (so Back leaves Settings from a first-level page). */
    onSplit: (Boolean) -> Unit = {},
    /** The update controls: the body of the Updates page. */
    updates: @Composable () -> Unit = {},
    /** What the search field starts with (a link into the search, and the screenshots). */
    initialQuery: String = "",
    /** The build knows where to look for updates (otherwise the Updates page says so and the list must not claim daily checks). */
    updatesConfigured: Boolean = true,
    /** Counts links into Settings (a Home step, a notice): one to a part already open scrolls to it again. */
    linkCount: Int = 0,
) {
    // From 600 dp wide and 400 dp high (a tablet, an unfolded phone, a floating window; not a phone on its side) the list of pages sits
    // beside the open page, as on the computer; otherwise the list and each page are screens of their own. Every row
    // is on its page either way. Crossing the width (a rotation) drops the scroll offsets and the search text.
    androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxSize()) {
        val listWidth = (maxWidth * 0.41f).coerceAtLeast(280.dp)
        val split = maxWidth >= SPLIT_AT && maxHeight >= SPLIT_MIN_HEIGHT
        androidx.compose.runtime.SideEffect { onSplit(split) }
        if (split) {
            val pages = if (desk == null) SettingsPage.WITHOUT_COMPUTER else SettingsPage.entries
            // A route that is not a page of this list (stale, or one with no computer paired) shows the first page.
            val guideShown = route == GUIDE_ROUTE
            val shown = if (guideShown) GUIDE_ROUTE else route?.takeIf { SettingsPage.groupOf(it) in pages } ?: pages.first().route
            val aboutShown = shown == SettingsPage.ABOUT
            val selected = if (guideShown || aboutShown) null else SettingsPage.groupOf(shown)
            androidx.compose.foundation.layout.Row(Modifier.fillMaxSize()) {
                Box(Modifier.width(listWidth).fillMaxHeight()) { androidx.compose.runtime.CompositionLocalProvider(LocalSettingsList provides true) { SettingsList(desk, actions, onSelect, waitingPermissions, onSwitchComputer, onGuide, selected = selected, guideSelected = guideShown, aboutSelected = aboutShown, split = true, initialQuery = initialQuery, updatesConfigured = updatesConfigured) } }
                // The open page sits in the design's translucent, rounded detail pane; the list beside it has no panel.
                Box(Modifier.weight(1f).fillMaxHeight().screenTopPadding().padding(end = 22.dp, bottom = 18.dp).glass(androidx.compose.foundation.shape.RoundedCornerShape(28.dp)), contentAlignment = Alignment.TopCenter) {
                    Box(Modifier.widthIn(max = 640.dp).fillMaxHeight()) {
                        androidx.compose.runtime.CompositionLocalProvider(LocalSettingsPane provides true) {
                        // A section's page has no back arrow here (the list is beside it); a page below it goes up to its page.
                        if (guideShown) guide(null)
                        else SettingsRoute(desk, actions, shown, onOpen, if (shown.contains('/')) onBack else null, waitingPermissions, about, onSwitchComputer, onGuide, updates, initialQuery, updatesConfigured, linkCount)
                        }
                    }
                }
            }
        } else {
            if (route == GUIDE_ROUTE) org.desklink.mobile.ui.compose.shell.AboveFloatingBar { guide(onBack) }
            else SettingsRoute(desk, actions, route, onOpen, onBack, waitingPermissions, about, onSwitchComputer, onGuide, updates, initialQuery, updatesConfigured, linkCount)
        }
    }
}

/** The Settings route of the "Get started" guide: a pane beside the list on a wide window, a page otherwise. */
const val GUIDE_ROUTE = "guide"

/** Where the tab is narrower than this, the list and a page are separate screens. */
private val SPLIT_AT = 600.dp
// A small floating window (640x420) still splits, both panes scroll; a phone on its side (about 360 high) does not.
private val SPLIT_MIN_HEIGHT = 400.dp

@Composable
private fun SettingsRoute(
    desk: DeskSettings?, actions: SettingsActions, route: String?, onOpen: (String) -> Unit, onBack: (() -> Unit)?,
    waitingPermissions: Int, about: @Composable () -> Unit, onSwitchComputer: (() -> Unit)?, onGuide: () -> Unit, updates: @Composable () -> Unit, initialQuery: String = "", updatesConfigured: Boolean = true, linkCount: Int = 0,
) {
    // The list keeps its place and its search while a page is open; each page starts at its own top.
    val holder = androidx.compose.runtime.saveable.rememberSaveableStateHolder()
    org.desklink.mobile.ui.compose.shell.PageSwap(route, depth = { r -> if (r == null) 0 else 1 + r.count { it == '/' } }, contentKey = { it?.substringBefore('#') }) { route ->
    val group = route?.let(SettingsPage::groupOf)
    if (route == null) holder.SaveableStateProvider("list") {
        SettingsList(desk, actions, onOpen, waitingPermissions, onSwitchComputer, onGuide, initialQuery = initialQuery, updatesConfigured = updatesConfigured)
    } else when {
        route == SettingsPage.NETWORK -> NetworkScreen(onBack ?: {})
        route == SettingsPage.PERMISSIONS -> SettingsColumn(stringResource(R.string.settings_permissions), onBack, flat = true) { PermissionsSection(desk) }
        route == SettingsPage.APPEARANCE -> SettingsColumn(stringResource(R.string.sg_appearance), onBack, subtitle = stringResource(R.string.appearance_subtitle), flat = true, wide = true) { AppearancePage(actions) }
        route == SettingsPage.ABOUT -> androidx.compose.runtime.CompositionLocalProvider(org.desklink.mobile.ui.compose.components.LocalFlatRows provides true) { org.desklink.mobile.ui.compose.shell.AboveFloatingBar { about() } }
        group != null -> SettingsGroupPage(group, SettingsPage.anchorOf(route), linkCount, desk, actions, onOpen, onBack, updates)
        else -> SettingsList(desk, actions, onOpen, waitingPermissions, onSwitchComputer, onGuide, initialQuery = initialQuery, updatesConfigured = updatesConfigured)
    }
    }
}

/**
 * The list: the computer, a search over every setting, four quick switches, then the six sections as full-width rows (Advanced
 * carries a pill while permissions wait). Searching replaces them with matching rows, each under its section; a result opens that
 * section at that row's part. Nothing here is a new setting: every row is still on its page.
 */
@Composable
private fun SettingsList(
    desk: DeskSettings?, actions: SettingsActions, onOpen: (String) -> Unit, waitingPermissions: Int, onSwitchComputer: (() -> Unit)?, onGuide: () -> Unit,
    /** The page open beside the list: marked in it. */
    selected: SettingsPage? = null,
    /** The guide is the pane open: its row is marked. */
    guideSelected: Boolean = false,
    /** And About's, which opens from this list as well as from Advanced. */
    aboutSelected: Boolean = false,
    /** Beside a page: the quick switches are on the pages, so the list leaves them out and shows the pages. */
    split: Boolean = false,
    initialQuery: String = "",
    updatesConfigured: Boolean = true,
) {
    val context = LocalContext.current
    val t = tokens
    // At the largest text the icons go: they leave the words a sliver ("Notification|s"), as on the computer card before.
    val roomy = androidx.compose.ui.platform.LocalDensity.current.fontScale <= org.desklink.mobile.ui.compose.TextScale.LARGE
    val pages = remember(desk != null) { if (desk == null) SettingsPage.WITHOUT_COMPUTER else SettingsPage.entries }
    val name = desk?.name ?: stringResource(R.string.settings_your_computer)
    var query by rememberSaveable { mutableStateOf(initialQuery) }
    // "Automatic checks on/off" for the Updates row, kept current while the pages sit beside the list (the update file's own switch).
    var autoChecks by remember { mutableStateOf(org.desklink.mobile.update.UpdateStore(context).enabled) }
    androidx.compose.runtime.DisposableEffect(Unit) {
        val file = context.applicationContext.getSharedPreferences(org.desklink.mobile.update.UpdateStore.FILE, android.content.Context.MODE_PRIVATE)
        val listener = android.content.SharedPreferences.OnSharedPreferenceChangeListener { _, _ -> autoChecks = org.desklink.mobile.update.UpdateStore(context).enabled }
        file.registerOnSharedPreferenceChangeListener(listener)
        onDispose { file.unregisterOnSharedPreferenceChangeListener(listener) }
    }
    val entries = remember(name, pages, desk != null, desk?.kind, desk?.lacks) { SettingsIndex.entries(context, name, pages, hasDesk = desk != null, computer = desk?.kind.let { it == null || it == org.desklink.mobile.plugins.permissions.PeerKind.DESKTOP }, lacks = desk?.lacks.orEmpty()) }
    val missing = remember(waitingPermissions, name) { if (waitingPermissions > 0) missingPermissionTitles(context, name) else emptyList() }
    val results = remember(entries, query) { SettingsSearch.search(entries, query) }
    SettingsColumn(stringResource(R.string.settings), null) {
        if (desk != null) ComputerCard(desk, { onOpen(SettingsPage.DEVICE.route) }, onSwitchComputer)
        DeskSearchField(query, { query = it }, stringResource(R.string.settings_search), stringResource(R.string.palette_clear))
        if (query.isNotBlank()) {
            if (results.isEmpty()) {
                // The same empty search as Home's: what was not found, what to try, and a way back to the full list.
                org.desklink.mobile.ui.compose.components.EmptyState(
                    R.drawable.sym_search, stringResource(R.string.settings_search_none, query.trim()), stringResource(R.string.settings_search_none_body),
                    Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
                ) {
                    org.desklink.mobile.ui.compose.components.PillButton(stringResource(R.string.all_clear_search), { query = "" }, kind = org.desklink.mobile.ui.compose.components.PillKind.GLASS)
                }
            }
            results.groupBy { it.page }.forEach { (page, found) ->
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    SettingsSection(stringResource(page.title))
                    // The section itself is left out when rows of it match too: "Sharing" under the label "Sharing" says nothing.
                    val rows = found.filter { !it.isPage || found.size == 1 }
                    // Each page's matches on one card, as the list they come from is drawn.
                    GroupCard {
                        rows.forEachIndexed { i, e ->
                            GroupRow(e.title, icon = page.icon, hue = page.hue, subtitle = e.summary, onClick = { onOpen(e.route) }) { Chevron() }
                            if (i < rows.lastIndex) InsetDivider(org.desklink.mobile.ui.compose.components.rowTextStart(roomy))
                        }
                    }
                }
            }
            return@SettingsColumn
        }
        GroupCard {
            pages.forEach { page ->
                val waiting = page == SettingsPage.ADVANCED && waitingPermissions > 0
                // Accessibility's card lives on Screen and control: its row carries the dot too, so the way there is visible from the root.
                val accessibilityTitle = stringResource(R.string.settings_perm_accessibility)
                val controlWaiting = page == SettingsPage.CONTROL && accessibilityTitle in missing
                PageRow(
                    page, roomy,
                    when {
                        controlWaiting -> stringResource(R.string.settings_permission_named, accessibilityTitle)
                        // At the largest text the short count: the named line would break inside a word in the narrow list.
                        waiting -> missing.firstOrNull()?.takeIf { roomy }?.let { first ->
                            if (missing.size == 1) stringResource(R.string.settings_permission_named, first)
                            else androidx.compose.ui.res.pluralStringResource(R.plurals.settings_permission_named_more, missing.size - 1, first, missing.size - 1)
                        } ?: androidx.compose.ui.res.pluralStringResource(R.plurals.settings_permissions_waiting, waitingPermissions, waitingPermissions)
                        page == SettingsPage.UPDATES -> stringResource(updatesSummary(updatesConfigured, autoChecks), BuildConfig.VERSION_NAME.substringBefore('-'))
                        else -> stringResource(page.summary, name)
                    },
                    needsOk = waiting || controlWaiting,
                    selected = page == selected,
                    onClick = { onOpen(page.route) },
                )
                InsetDivider(if (roomy) 66.dp else 16.dp)
            }
            MoreRow(R.drawable.sym_info, IconHues.notes, stringResource(R.string.guide_open), stringResource(R.string.guide_open_summary), roomy, guideSelected, onGuide) { Chevron() }
            InsetDivider(if (roomy) 66.dp else 16.dp)
            MoreRow(
                R.drawable.sym_devices, IconHues.clipboard, stringResource(R.string.about),
                stringResource(R.string.version, BuildConfig.VERSION_NAME.substringBefore('-')), roomy, aboutSelected, { onOpen(SettingsPage.ABOUT) },
            ) { Chevron() }
            InsetDivider(if (roomy) 66.dp else 16.dp)
            val repo = stringResource(R.string.source_code_url)
            MoreRow(
                R.drawable.sym_star, IconHues.notes, stringResource(R.string.star_on_github), stringResource(R.string.star_on_github_summary), roomy, false,
                { org.desklink.mobile.helpers.SystemSettingsOpener.openInBrowser(context, repo) },
            ) { Icon(painterResource(R.drawable.sym_open_in_new), contentDescription = null, tint = t.textDim, modifier = Modifier.size(18.dp)) }
        }
        if (desk != null && !split) {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                SettingsSection(stringResource(R.string.settings_quick_switches))
                val quickContext = LocalContext.current
                val canCall = org.desklink.mobile.plugins.telephony.TelephonyPlugin.canCall(quickContext)
                val (soundOn, toggleSound) = org.desklink.mobile.ui.compose.screen.sound.deskSoundSwitch(desk.id, desk.name)
                // One short line each: what a switch does is on its page, the list is for flipping them.
                GroupCard {
                    GroupRow(
                        stringResource(R.string.settings_quick_clipboard), icon = R.drawable.sym_content_paste,
                        subtitle = if (desk.clipboardOn) stringResource(R.string.settings_quick_clipboard_on, desk.name) else stringResource(R.string.home_clipboard_off),
                        checked = desk.clipboardOn, onClick = { actions.onPhoneClipboard(!desk.clipboardOn) },
                    )
                    InsetDivider(if (roomy) 66.dp else 16.dp)
                    GroupRow(
                        stringResource(R.string.settings_quick_notifications), icon = R.drawable.sym_notifications,
                        subtitle = stringResource(R.string.settings_quick_notifications_summary, desk.name),
                        checked = desk.notificationsOn, onClick = { actions.onPhoneNotifications(!desk.notificationsOn) },
                    )
                    InsetDivider(if (roomy) 66.dp else 16.dp)
                    GroupRow(
                        stringResource(R.string.settings_quick_calls), icon = R.drawable.sym_call,
                        subtitle = if (canCall) stringResource(R.string.settings_quick_calls_summary, desk.name) else stringResource(R.string.everything_calls_cant),
                        checked = desk.callsOn && canCall, enabled = canCall, onClick = { actions.onCalls(!desk.callsOn) },
                    )
                    InsetDivider(if (roomy) 66.dp else 16.dp)
                    GroupRow(
                        stringResource(R.string.settings_quick_sound), icon = R.drawable.sym_volume_up,
                        subtitle = stringResource(R.string.settings_quick_sound_summary, desk.name),
                        checked = soundOn, onClick = toggleSound,
                    )
                }
            }
        }
        Text(
            stringResource(R.string.settings_version, BuildConfig.VERSION_NAME), style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall, color = t.textDim,
            modifier = Modifier.fillMaxWidth().padding(top = 4.dp), textAlign = androidx.compose.ui.text.style.TextAlign.Center,
        )
    }
}

/** The computer on its own card: its name and key, how it is reached right now, and Switch (the computers sheet on Home). Opens its page. */
@Composable
private fun ComputerCard(desk: DeskSettings, onOpen: () -> Unit, onSwitch: (() -> Unit)?) {
    val t = tokens
    val status = stringResource(if (desk.ready) R.string.connection_connected else R.string.connection_offline)
    val switchLabel = stringResource(R.string.settings_switch_computer)
    val measurer = androidx.compose.ui.text.rememberTextMeasurer()
    val density = androidx.compose.ui.platform.LocalDensity.current
    val nameStyle = org.desklink.mobile.ui.compose.DeskLinkType.rowTitle
    // What Switch and the whole name need side by side: measured, not guessed, so the name is never broken for the button.
    val needed = remember(desk.name, switchLabel, density.fontScale) {
        measurer.measure(desk.name, nameStyle).size.width + measurer.measure(switchLabel, org.desklink.mobile.ui.compose.DeskLinkType.rowSummary.copy(fontWeight = FontWeight.Medium)).size.width
    }
    @Composable fun info(modifier: Modifier) = Row(modifier.padding(horizontal = 16.dp, vertical = 12.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        if (org.desklink.mobile.ui.compose.components.rowTilesFit()) SettingsTile(R.drawable.sym_desktop_windows, hue = IconHues.computer)
        Column {
            Text(desk.name, style = nameStyle, lineHeight = 22.sp)
            // One muted line, not a card: only when the computer's DeskLink differs by major.minor (docs/UPDATES.md 6.8).
            when (val skew = org.desklink.mobile.update.UpdateSkew.of(org.desklink.mobile.BuildConfig.VERSION_NAME, desk.peerVersion)) {
                is org.desklink.mobile.update.UpdateSkew.PeerOlder -> Text(stringResource(R.string.update_skew_older, skew.peer), style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall, color = t.textDim)
                is org.desklink.mobile.update.UpdateSkew.PeerNewer -> Text(stringResource(R.string.update_skew_newer, skew.peer), style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall, color = t.textDim)
                org.desklink.mobile.update.UpdateSkew.None -> Unit
            }
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                StatusDot(if (desk.ready) t.mintText else t.textFaint, size = 7.dp)
                Text(status, style = org.desklink.mobile.ui.compose.DeskLinkType.metaSmall, color = if (desk.ready) t.mintText else t.textDim)
            }
        }
    }
    GroupCard { androidx.compose.foundation.layout.BoxWithConstraints(Modifier.fillMaxWidth()) {
        // The words' start, the info's end padding, the button's own and the card's: 66 + 16 + 32 + 4 dp.
        val stack = onSwitch != null && with(density) { needed + 118.dp.toPx() } > constraints.maxWidth
        Column(Modifier.fillMaxWidth()) {
            if (stack) {
                info(Modifier.fillMaxWidth().clickable(role = Role.Button, onClick = onOpen).heightIn(min = 56.dp))
                org.desklink.mobile.ui.compose.DeskTextButton(switchLabel, onSwitch!!, Modifier.padding(start = org.desklink.mobile.ui.compose.components.rowTextStart(org.desklink.mobile.ui.compose.components.rowTilesFit()) - 16.dp, bottom = 4.dp).align(Alignment.Start))
            } else {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    info(Modifier.weight(1f).clickable(role = Role.Button, onClick = onOpen).heightIn(min = 56.dp))
                    if (onSwitch != null) org.desklink.mobile.ui.compose.DeskTextButton(switchLabel, onSwitch, Modifier.padding(end = 4.dp))
                }
            }
        }
    } }
}

/**
 * A section of the list: a 38 dp neutral tile, the title (16 sp, medium), one short line and a chevron, on the list's one grouped
 * surface. [needsOk] adds the "Needs your OK" chip (beside the title at normal text, under the line at the largest).
 */
@Composable
private fun PageRow(page: SettingsPage, roomy: Boolean, summary: String, needsOk: Boolean, selected: Boolean = false, onClick: () -> Unit) {
    val t = tokens
    // The chip sits beside the title only while the text is not enlarged; larger, it goes under the line so no word is squeezed.
    val chipBeside = androidx.compose.ui.platform.LocalDensity.current.fontScale <= 1.05f && !LocalSettingsList.current
    // Beside a page the list can be taller than the screen: the open page's row is scrolled into view.
    val bring = remember { androidx.compose.foundation.relocation.BringIntoViewRequester() }
    androidx.compose.runtime.LaunchedEffect(selected) { if (selected) { androidx.compose.runtime.withFrameNanos { }; bring.bringIntoView() } }
    // The amber dot sent the person here: the row that needs their OK is scrolled into view and lit for a moment (it fades, or with
    // reduced motion just stops, instead of staying lit).
    var flash by remember { androidx.compose.runtime.mutableStateOf(needsOk) }
    val reduced = org.desklink.mobile.ui.compose.components.rememberReducedMotion()
    // Only on the chosen tab, once its slide is over: the pager builds this page off screen beside Terminals, and scrolling a row into
    // view there turned the pager to Settings (a tap on Terminals opened Settings).
    val settled = org.desklink.mobile.ui.compose.shell.LocalPageSettled.current
    androidx.compose.runtime.LaunchedEffect(needsOk, settled) {
        flash = needsOk
        if (needsOk && settled) { kotlinx.coroutines.delay(org.desklink.mobile.ui.compose.shell.TabMotion.SLIDE_MS.toLong()); bring.bringIntoView(); kotlinx.coroutines.delay(1600); flash = false }
    }
    val lit by androidx.compose.animation.core.animateFloatAsState(if (flash) 1f else 0f, androidx.compose.animation.core.tween(if (reduced) 0 else 600), label = "needs-ok")
    Row(
        Modifier.fillMaxWidth().bringIntoViewRequester(bring).rowWash(t.accentContainer, if (selected) 1f else lit)
            .semantics { if (selected) this.selected = true }.clickable(role = Role.Button, onClick = onClick).heightIn(min = 64.dp).padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (roomy) SettingsTile(page.icon, hue = page.hue)
        Column(Modifier.weight(1f)) {
            Text(stringResource(page.title), style = DeskLinkType.rowTitle, color = t.text)
            Text(org.desklink.mobile.ui.compose.isolatedRun(summary), style = DeskLinkType.rowSummary, color = t.textDim)
            if (needsOk && !chipBeside) Box(Modifier.padding(top = 6.dp)) { NeedsChip() }
        }
        if (needsOk && chipBeside) NeedsChip()
        Chevron()
    }
}

/** The open or pointed-at row of a card: a rounded wash 6 dp inside its edges (a full-width band ran over the card's outline and corners). */
private fun Modifier.rowWash(color: androidx.compose.ui.graphics.Color, strength: Float): Modifier = if (strength <= 0f) this else drawBehind {
    val inset = 6.dp.toPx()
    drawRoundRect(
        color.copy(alpha = color.alpha * strength), androidx.compose.ui.geometry.Offset(inset, inset),
        androidx.compose.ui.geometry.Size(size.width - inset * 2, size.height - inset * 2), androidx.compose.ui.geometry.CornerRadius(18.dp.toPx()),
    )
}

/** The last rows of the list's group, which are not sections: the guide, About and GitHub. */
@Composable
private fun MoreRow(
    @androidx.annotation.DrawableRes icon: Int, hue: androidx.compose.ui.graphics.Color, title: String, line: String,
    roomy: Boolean, selected: Boolean, onClick: () -> Unit, end: @Composable () -> Unit,
) {
    val t = tokens
    Row(
        Modifier.fillMaxWidth().rowWash(t.accentContainer, if (selected) 1f else 0f)
            .semantics { if (selected) this.selected = true }.clickable(role = Role.Button, onClick = onClick).heightIn(min = 64.dp).padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (roomy) SettingsTile(icon, hue = hue)
        Column(Modifier.weight(1f)) {
            Text(title, style = DeskLinkType.rowTitle, color = t.text)
            Text(line, style = DeskLinkType.rowSummary, color = t.textDim)
        }
        end()
    }
}

@Composable
private fun SettingsGroupPage(page: SettingsPage, anchor: String?, linkCount: Int, desk: DeskSettings?, actions: SettingsActions, onOpen: (String) -> Unit, onBack: (() -> Unit)?, updates: @Composable () -> Unit) {
    val context = LocalContext.current
    val prefs = remember { PreferenceManager.getDefaultSharedPreferences(context) }
    @Suppress("UNUSED_VARIABLE") val resumed = rememberResumeTick()
    var revision by remember { mutableIntStateOf(0) }
    @Suppress("UNUSED_EXPRESSION") revision
    SettingsColumn(stringResource(page.title), onBack, flat = true) {
        run {
            when (page) {
                SettingsPage.DEVICE -> {
                    ConnectionGroup(desk, actions, prefs) { revision++ }
                    SettingsSection(stringResource(R.string.sg_appearance), Modifier.overCard())
                    AppearanceGroup(actions, prefs, onOpen) { revision++ }
                    AlwaysOnGroup()
                }
                SettingsPage.SHARING -> if (desk == null) NoComputer() else {
                    // Each part of this long page can be the place a link lands (a Home step, a notice): scrolled to its header.
                    Anchored("notifications", anchor, linkCount, null) { NotificationsGroup(desk, actions, prefs) { revision++ } }
                    Anchored("clipboard", anchor, linkCount, stringResource(R.string.sg_clipboard)) { ClipboardGroup(desk, actions, prefs) { revision++ } }
                    Anchored("calls", anchor, linkCount, stringResource(R.string.sg_calls)) { CallsGroup(desk, actions) }
                    Anchored("sound", anchor, linkCount, stringResource(R.string.sg_sound)) { SoundGroup(desk, actions) }
                    Anchored("files", anchor, linkCount, stringResource(R.string.sg_files)) { FilesGroup(desk, actions, prefs) { revision++ } }
                }
                SettingsPage.CONTROL -> ControlGroup(desk, actions, prefs) { revision++ }
                SettingsPage.PRIVACY -> PrivacyGroup(desk, actions, prefs) { revision++ }
                SettingsPage.UPDATES -> updates()
                SettingsPage.ADVANCED -> AdvancedGroup(desk, actions, prefs, onOpen) { revision++ }
            }
        }
    }
}

/** Which summary the Updates row shows: nothing is checked in a build with no update address, whatever the switch says. */
@StringRes
internal fun updatesSummary(configured: Boolean, automatic: Boolean): Int = when {
    !configured -> R.string.sg_updates_summary_unset
    automatic -> R.string.sg_updates_summary_on
    else -> R.string.sg_updates_summary_off
}

/** One part of a long page, under [header] (none: the part's own headings); a link that names it scrolls it to the top of the page. */
@Composable
private fun Anchored(id: String, anchor: String?, linkCount: Int, header: String?, content: @Composable () -> Unit) {
    val page = LocalPageScroll.current
    var top by remember { mutableFloatStateOf(0f) }
    // Clear of the strip where the bar above fades out.
    val clear = with(androidx.compose.ui.platform.LocalDensity.current) { org.desklink.mobile.ui.compose.components.SoftEdge.toPx() }
    androidx.compose.runtime.LaunchedEffect(anchor, linkCount) {
        if (anchor == id && page != null) {
            // Two frames: the page below has laid out, so the part's place is known (no animation: reduced motion needs none).
            androidx.compose.runtime.withFrameNanos { }
            androidx.compose.runtime.withFrameNanos { }
            page.state.scrollTo((top - page.viewportTop - clear + page.state.value).toInt().coerceAtLeast(0))
        }
    }
    Column(Modifier.onGloballyPositioned { top = it.positionInRoot().y }, verticalArrangement = Arrangement.spacedBy(14.dp)) {
        if (header != null) SettingsSection(header)
        content()
    }
}

// ---- shared pieces ------------------------------------------------------------------------------------------

/** A desk-owned switch: asks the desk, shows "Saving…" until its report, "Waiting for <desk>…" without the link. */
@Composable
private fun DeskSwitch(desk: DeskSettings, actions: SettingsActions, key: String, title: String, icon: Int, summary: String, reported: Boolean, notAllowedHere: Boolean = false, notAvailable: Boolean = false) {
    val remote = desk.remote
    val live = desk.ready && remote != null
    val pending = key in desk.pending
    val on = DeskSettingsPlugin.shown(key, reported, desk.pending)
    val subtitle = when {
        // A peer that cannot host this at all (a phone cannot keep awake): shown, greyed, with why.
        notAvailable -> stringResource(R.string.settings_not_available_on, desk.name)
        !live -> stringResource(R.string.settings_waiting_for, desk.name)
        notAllowedHere -> stringResource(R.string.settings_turn_on_at, desk.name)
        pending -> stringResource(R.string.settings_saving)
        else -> summary
    }
    GroupRow(
        title,
        icon = icon,
        subtitle = subtitle,
        // Off at the computer (or not possible there) is off, whatever was once chosen: an "on" switch over "Off on X" contradicts itself.
        checked = on && !notAllowedHere && !notAvailable,
        enabled = live && !pending && !notAllowedHere && !notAvailable,
        onClick = { actions.onDeskSetting(key, !on) },
        // Not while saving: that answers itself in a moment.
        onDisabledClick = if (pending) null else ({ actions.onMessage("$title: $subtitle") }),
    )
}

@Composable
private fun NoComputer() {
    Text(stringResource(R.string.sg_needs_computer), style = org.desklink.mobile.ui.compose.DeskLinkType.rowSummary, color = tokens.textDim, modifier = Modifier.padding(horizontal = 6.dp))
}

private fun granted(context: android.content.Context, permission: String) =
    ContextCompat.checkSelfPermission(context, permission) == PackageManager.PERMISSION_GRANTED

// ---- groups ---------------------------------------------------------------------------------------------------

@Composable
private fun ConnectionGroup(desk: DeskSettings?, actions: SettingsActions, prefs: android.content.SharedPreferences, changed: () -> Unit) {
    val context = LocalContext.current
    val t = tokens
    var editingName by rememberSaveable { mutableStateOf(false) }
    SettingsGroup {
        GroupRow(
            stringResource(R.string.settings_phone_name),
            icon = R.drawable.sym_badge,
            subtitle = DeviceHelper.getDeviceName(context),
            onClick = { editingName = true },
        ) { Icon(painterResource(R.drawable.sym_edit), contentDescription = null, tint = t.textDim, modifier = Modifier.size(20.dp)) }
        GroupRow(
            stringResource(R.string.settings_connect_on_startup),
            icon = R.drawable.sym_restart_alt,
            subtitle = stringResource(R.string.settings_connect_on_startup_summary),
            checked = prefs.getBoolean(KEY_CONNECT_ON_STARTUP, true),
            onClick = { prefs.edit { putBoolean(KEY_CONNECT_ON_STARTUP, !prefs.getBoolean(KEY_CONNECT_ON_STARTUP, true)) }; changed() },
        )
        // Where the computer has it too (Connection): ask it to stay awake while this phone is connected, if it allows that.
        if (desk != null) {
            val keepAwakeHere = org.desklink.mobile.plugins.permissions.Compat.supported(org.desklink.mobile.plugins.permissions.PeerKind.PHONE, desk.kind, org.desklink.mobile.plugins.permissions.Neutral.KEEP_AWAKE)
            // Off at the computer and it can be asked: one row with the state and an Ask button, not a dimmed switch and a second row.
            if (keepAwakeHere && !DeskSettingsPlugin.keepAwakeUsable(desk.remote, desk.peerReport) && deskAskable(desk, "keepAwakeAllowed")) {
                AskRow(desk, "keepAwakeAllowed", stringResource(R.string.settings_keep_awake, desk.name), R.drawable.sym_coffee, stringResource(R.string.settings_turn_on_at, desk.name))
            } else {
                DeskSwitch(desk, actions, DeskSettingsPlugin.KEEP_AWAKE, stringResource(R.string.settings_keep_awake, desk.name), R.drawable.sym_coffee, stringResource(R.string.settings_keep_awake_summary), desk.remote?.keepAwake == true, notAllowedHere = !DeskSettingsPlugin.keepAwakeUsable(desk.remote, desk.peerReport), notAvailable = !org.desklink.mobile.plugins.permissions.Compat.supported(org.desklink.mobile.plugins.permissions.PeerKind.PHONE, desk.kind, org.desklink.mobile.plugins.permissions.Neutral.KEEP_AWAKE))
            }
        }
    }
    SettingsGroup {
        // The computer's name and key are the card at the top of Settings (and Privacy has the encryption row): not said twice here.
        GroupRow(stringResource(R.string.home_pair_another), icon = R.drawable.sym_add, subtitle = stringResource(R.string.sum_home_pair_another), onClick = actions.onPairAnother) { Chevron() }
        GroupRow(stringResource(R.string.show_code_title), icon = R.drawable.sym_qr_code_scanner, subtitle = stringResource(R.string.sum_show_code), onClick = actions.onShowCode) { Chevron() }
        GroupRow(stringResource(R.string.your_devices_title), icon = R.drawable.sym_devices, subtitle = stringResource(R.string.sum_your_devices), onClick = actions.onYourDevices) { Chevron() }
    }
    val invalidName = stringResource(R.string.invalid_device_name)
    if (editingName) {
        TextDialog(
            title = stringResource(R.string.device_rename_title),
            initial = DeviceHelper.getDeviceName(context),
            confirm = stringResource(R.string.device_rename_confirm),
            filter = { filterInvalidCharactersFromDeviceName(it).take(DeviceHelper.MAX_DEVICE_NAME_LENGTH) },
            onDismiss = { editingName = false },
        ) { name ->
            editingName = false
            if (name.isBlank()) {
                actions.onMessage(invalidName)
            } else {
                // MainActivity listens for this key and announces the new name.
                prefs.edit { putString(DeviceHelper.KEY_DEVICE_NAME_PREFERENCE, name) }
                changed()
            }
        }
    }
}

@Composable
private fun NotificationsGroup(desk: DeskSettings?, actions: SettingsActions, prefs: android.content.SharedPreferences, changed: () -> Unit) {
    val context = LocalContext.current
    if (desk == null) return NoComputer()
    val keys = DeskSettingsPlugin
    val ringKey = stringResource(R.string.findmyphone_preference_key_ringtone)
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        if (result.resultCode == Activity.RESULT_OK) {
            val uri = androidx.core.content.IntentCompat.getParcelableExtra(result.data ?: return@rememberLauncherForActivityResult, RingtoneManager.EXTRA_RINGTONE_PICKED_URI, Uri::class.java)
            if (uri != null) {
                prefs.edit { putString(ringKey, uri.toString()) }
                changed()
            }
        }
    }
    val ringtone = prefs.getString(ringKey, null)?.let(Uri::parse) ?: Settings.System.DEFAULT_RINGTONE_URI
    // The ringtone's name is the media provider's to give (a disk and binder read): worked out in the background, shown when it is.
    val ringtoneTitle by androidx.compose.runtime.produceState("", ringtone) {
        value = kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
            runCatching { RingtoneManager.getRingtone(context, ringtone)?.getTitle(context) }.getOrNull().orEmpty()
        }
    }
    SettingsSection(stringResource(R.string.sg_notifications_phone, desk.name))
    SettingsGroup {
        GroupRow(
            stringResource(R.string.settings_phone_notifications, desk.name),
            icon = R.drawable.sym_notifications,
            subtitle = stringResource(R.string.settings_desk_notifications_summary),
            checked = desk.notificationsOn,
            onClick = { actions.onPhoneNotifications(!desk.notificationsOn) },
        )
        if (desk.notificationsOn) {
            GroupRow(
                stringResource(R.string.sg_choose_apps),
                icon = R.drawable.sym_tune,
                subtitle = stringResource(R.string.sg_choose_apps_summary),
                onClick = actions.onChooseNotificationApps,
            ) { Chevron() }
            // The computer's own switch for showing this phone's notifications (it was only reachable on the computer).
            DeskSwitch(desk, actions, DeskSettingsPlugin.NOTIFICATIONS, stringResource(R.string.settings_desk_shows_notifications, desk.name), R.drawable.sym_notifications_active, stringResource(R.string.settings_desk_shows_notifications_summary, desk.name), desk.remote?.notifications == true)
            val defaultPrefs = androidx.preference.PreferenceManager.getDefaultSharedPreferences(context)
            val privateKey = org.desklink.mobile.plugins.notifications.NotificationPrivacy.key(desk.id)
            var showPrivate by remember(privateKey) { mutableStateOf(defaultPrefs.getBoolean(privateKey, false)) }
            GroupRow(
                stringResource(R.string.settings_private_notifications, desk.name),
                icon = R.drawable.sym_lock,
                subtitle = stringResource(R.string.settings_private_notifications_summary),
                checked = showPrivate,
                onClick = { showPrivate = !showPrivate; defaultPrefs.edit { putBoolean(privateKey, showPrivate) } },
            )
            if (!org.desklink.mobile.plugins.notifications.NotificationReceiver.hasReadNotificationsPermission(context)) {
                AllowRow(stringResource(R.string.settings_perm_notification_access), stringResource(R.string.settings_perm_notification_access_summary, desk.name)) {
                    org.desklink.mobile.helpers.NotificationAccessRoute.open(context)
                }
            }
        }
    }
    SettingsSection(stringResource(R.string.sg_notifications_desk, desk.name))
    SettingsGroup {
        GroupRow(
            stringResource(R.string.settings_desk_notifications_here, desk.name),
            icon = R.drawable.sym_notifications_active,
            subtitle = stringResource(R.string.settings_desk_notifications_here_summary, desk.name),
            checked = desk.deskNotificationsOn,
            onClick = { actions.onDeskNotifications(!desk.deskNotificationsOn) },
        )
        if (desk.deskNotificationsOn && Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && !granted(context, Manifest.permission.POST_NOTIFICATIONS)) {
            AllowRow(stringResource(R.string.settings_perm_notifications), stringResource(R.string.settings_perm_notifications_summary)) {
                org.desklink.mobile.helpers.SystemSettingsOpener.open(context, Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName))
            }
        }
        DeskSwitch(desk, actions, keys.COMMAND_ALERTS, stringResource(R.string.settings_command_alerts), R.drawable.sym_notifications_active, stringResource(R.string.settings_command_alerts_summary), desk.remote?.commandAlerts == true)
        // W13: phone-only; the computer shows the items while "Show <computer>'s notifications here" is on.
        GroupRow(
            stringResource(R.string.settings_activity_on, desk.name),
            icon = R.drawable.sym_notifications_active,
            subtitle = stringResource(R.string.settings_activity_on_summary),
            checked = desk.activityOn,
            onClick = { actions.onActivity(!desk.activityOn) },
        )
        // W14: the switch lives at the computer; the phone shows it, and asks for Do Not Disturb access only once it is on.
        val dndSync = desk.remote?.dndSync == true
        if (!dndSync && deskAskable(desk, "dndSync")) {
            AskRow(desk, "dndSync", stringResource(R.string.settings_dnd_share, desk.name), R.drawable.sym_notifications, stringResource(R.string.settings_turn_on_at, desk.name))
        } else {
            val dndSubtitle = stringResource(if (Caps.DND_NONE in desk.lacks) R.string.cant_dnd else if (!desk.ready || desk.remote == null) R.string.settings_waiting_for else if (dndSync) R.string.settings_dnd_share_on else R.string.settings_turn_on_at, desk.name)
            val dndWhy = stringResource(R.string.settings_dnd_share, desk.name) + ": " + dndSubtitle
            GroupRow(
                stringResource(R.string.settings_dnd_share, desk.name),
                icon = R.drawable.sym_notifications,
                subtitle = dndSubtitle,
                checked = dndSync,
                enabled = false,
                onDisabledClick = { actions.onMessage(dndWhy) },
            )
        }
        if (dndSync && !org.desklink.mobile.plugins.battery.DndSync.canSet(context)) {
            AllowRow(stringResource(R.string.settings_dnd_access), stringResource(R.string.settings_dnd_access_summary, desk.name)) {
                org.desklink.mobile.helpers.SystemSettingsOpener.open(context, Intent(Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS))
            }
        }
        // Where the ring sound lives: the desk "rings" this phone through Notifications.
        GroupRow(
            stringResource(R.string.select_ringtone),
            icon = R.drawable.sym_vibration,
            subtitle = ringtoneTitle.ifEmpty { null },
            onClick = {
                val intent = Intent(RingtoneManager.ACTION_RINGTONE_PICKER)
                    .putExtra(RingtoneManager.EXTRA_RINGTONE_TYPE, RingtoneManager.TYPE_NOTIFICATION)
                    .putExtra(RingtoneManager.EXTRA_RINGTONE_SHOW_DEFAULT, true)
                    .putExtra(RingtoneManager.EXTRA_RINGTONE_SHOW_SILENT, false)
                    .putExtra(RingtoneManager.EXTRA_RINGTONE_DEFAULT_URI, Settings.System.DEFAULT_NOTIFICATION_URI)
                    .putExtra(RingtoneManager.EXTRA_RINGTONE_EXISTING_URI, ringtone)
                runCatching { picker.launch(intent) }
            },
        ) { Chevron() }
    }
}

/** The always-on notification (Android keeps DeskLink running while it shows): its channel's settings. Sits with the phone's own rows. */
@Composable
private fun AlwaysOnGroup() {
    val context = LocalContext.current
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        SettingsGroup {
            GroupRow(
                stringResource(R.string.setting_persistent_notification_oreo),
                icon = R.drawable.sym_notifications,
                subtitle = stringResource(R.string.setting_persistent_notification_description),
                onClick = {
                    org.desklink.mobile.helpers.SystemSettingsOpener.open(
                        context,
                        Intent(Settings.ACTION_CHANNEL_NOTIFICATION_SETTINGS)
                            .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
                            .putExtra(Settings.EXTRA_CHANNEL_ID, NotificationHelper.Channels.PERSISTENT),
                    )
                },
            )
        }
    }
}

@Composable
private fun ClipboardGroup(desk: DeskSettings?, actions: SettingsActions, prefs: android.content.SharedPreferences, changed: () -> Unit) {
    if (desk == null) return NoComputer()
    SettingsGroup {
        GroupRow(
            stringResource(R.string.settings_phone_clipboard),
            icon = R.drawable.sym_content_paste,
            subtitle = clipboardSummary(desk.name),
            checked = desk.clipboardOn,
            onClick = { actions.onPhoneClipboard(!desk.clipboardOn) },
        )
        if (desk.clipboardOn && Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            // Why the phone's copies need a tap on Android 10+, what to do about it, and what happened last.
            GroupRow(clipboardStatus(desk), icon = R.drawable.sym_info)
            ClipboardAutoSyncRows(desk.name, prefs, actions.onMessage, changed)
        }
        DeskSwitch(desk, actions, DeskSettingsPlugin.CLIPBOARD, stringResource(R.string.settings_desk_clipboard, desk.name), R.drawable.sym_content_paste, stringResource(R.string.settings_desk_clipboard_summary, desk.name), desk.remote?.clipboard == true)
        if (desk.clipboardOn) {
            GroupRow(stringResource(R.string.home_send_clipboard, desk.name), icon = R.drawable.sym_upload, subtitle = stringResource(R.string.sum_home_send_clipboard), onClick = actions.onSendClipboard) { Chevron() }
        }
    }
}

/** One line: when the phone's clipboard last reached the computer, or why it would not. */
@Composable
private fun clipboardStatus(desk: DeskSettings): String {
    val context = LocalContext.current
    return when (org.desklink.mobile.plugins.clipboard.ClipboardStatus.why(desk.clipboardOn, desk.ready)) {
        org.desklink.mobile.plugins.clipboard.ClipboardStatus.Why.SHARING_OFF -> stringResource(R.string.settings_clipboard_status_off, desk.name)
        org.desklink.mobile.plugins.clipboard.ClipboardStatus.Why.NOT_CONNECTED -> stringResource(R.string.settings_clipboard_status_offline, desk.name)
        org.desklink.mobile.plugins.clipboard.ClipboardStatus.Why.OK -> {
            val at = org.desklink.mobile.plugins.clipboard.ClipboardStatus.lastSent(context, desk.id)
            if (at == 0L) stringResource(R.string.settings_clipboard_status_never)
            else stringResource(R.string.settings_clipboard_status_last, org.desklink.mobile.helpers.TimeWords.ago(at, System.currentTimeMillis(), stringResource(R.string.time_just_now)))
        }
    }
}

@Composable
private fun CallsGroup(desk: DeskSettings?, actions: SettingsActions) {
    val context = LocalContext.current
    if (desk == null) return NoComputer()
    val can = org.desklink.mobile.plugins.telephony.TelephonyPlugin.canCall(context)
    SettingsGroup {
        GroupRow(
            stringResource(R.string.settings_calls_on, desk.name),
            icon = R.drawable.sym_call,
            subtitle = if (can) stringResource(R.string.settings_calls_on_summary, desk.name) else stringResource(R.string.everything_calls_cant),
            checked = desk.callsOn && can,
            enabled = can,
            onClick = { actions.onCalls(!desk.callsOn) },
        )
        if (desk.callsOn && can) {
            GroupRow(
                stringResource(R.string.settings_show_caller, desk.name),
                icon = R.drawable.sym_person,
                subtitle = stringResource(R.string.settings_show_caller_summary),
                checked = desk.showCaller,
                onClick = { actions.onShowCaller(!desk.showCaller) },
            )
            // Answering and hanging up need ANSWER_PHONE_CALLS too: without it the desk's Answer button did nothing, with no row here.
            val calls = buildList {
                add(Manifest.permission.READ_PHONE_STATE)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) add(Manifest.permission.ANSWER_PHONE_CALLS)
                add(Manifest.permission.CALL_PHONE)
            }
            if (!calls.all { granted(context, it) }) {
                AllowRow(stringResource(R.string.sg_calls_permission), stringResource(R.string.sg_calls_permission_summary, desk.name), calls) {
                    actions.onCalls(true)
                }
            }
        }
    }
}

@Composable
private fun SoundGroup(desk: DeskSettings?, actions: SettingsActions) {
    if (desk == null) return NoComputer()
    val context = LocalContext.current
    // Read again on every resume: access is granted on Android's page, away from here.
    val tick = rememberResumeTick()
    val listenerOn = remember(tick) { org.desklink.mobile.helpers.NotificationAccessRoute.enabled(context) }
    SettingsGroup {
        // The same switches as Home's Sound tile, then what each side may do unasked.
        SoundRows(desk.id, desk.name, desk.ready, desk.kind == org.desklink.mobile.plugins.permissions.PeerKind.DESKTOP, mic = Caps.MIC_NONE !in desk.lacks)
        GroupRow(
            stringResource(R.string.settings_desk_may_play, desk.name),
            icon = R.drawable.sym_volume_up,
            subtitle = stringResource(R.string.settings_desk_may_play_summary, desk.name),
            checked = desk.deskMayPlay,
            onClick = { actions.onDeskMayPlay(!desk.deskMayPlay) },
        )
        // Allowed once with "remember": turned off here, the computer has to ask again.
        if (desk.micConsent) {
            GroupRow(
                stringResource(R.string.settings_mic_consent, desk.name),
                icon = R.drawable.sym_mic,
                subtitle = stringResource(R.string.settings_mic_consent_summary, desk.name),
                checked = true,
                onClick = { actions.onMicConsent(false) },
            )
        }
        GroupRow(
            stringResource(R.string.settings_phone_media, desk.name),
            icon = R.drawable.sym_music_note,
            subtitle = if (listenerOn) null else stringResource(R.string.settings_phone_media_summary),
            checked = desk.phoneMediaOn,
            onClick = {
                // Sound from this phone is read from its notifications: turned on without access, the guided setup opens.
                if (!desk.phoneMediaOn && !listenerOn) org.desklink.mobile.helpers.NotificationAccessRoute.open(context)
                actions.onPhoneMedia(!desk.phoneMediaOn)
            },
        )
    }
}

@Composable
private fun ControlGroup(desk: DeskSettings?, actions: SettingsActions, prefs: android.content.SharedPreferences, changed: () -> Unit) {
    val context = LocalContext.current
    val res = LocalResources.current
    if (desk == null) return NoComputer()
    var choosingSpeed by rememberSaveable { mutableStateOf(false) }
    val speedKey = stringResource(R.string.mousepad_sensitivity_key)
    val scrollKey = stringResource(R.string.mousepad_scroll_direction)
    val speedValues = stringArrayResource(R.array.mousepad_sensitivity_values)
    val speedNames = stringArrayResource(R.array.mousepad_sensitivity_entries)
    val speed = prefs.getString(speedKey, stringResource(R.string.mousepad_default_sensitivity))
    SettingsSection(stringResource(R.string.sg_control_phone, desk.name), Modifier.overCard())
    // Glide is a computer's: with a phone or tablet the row stays, greyed, and says why.
    val glideHere = desk.kind == org.desklink.mobile.plugins.permissions.PeerKind.DESKTOP
    SettingsGroup {
        // The feature has a name people look for ("Glide"); the row below says what it does to this phone.
        GlideNote(desk.name)
        GroupRow(
            stringResource(R.string.settings_glide, desk.name),
            icon = R.drawable.sym_touch_app,
            subtitle = when {
                !glideHere -> stringResource(R.string.settings_not_available_on, desk.name)
                !desk.glideOn -> stringResource(R.string.settings_glide_off, desk.name)
                !desk.accessibilityOn -> stringResource(R.string.settings_glide_accessibility, desk.name)
                else -> stringResource(R.string.settings_glide_on, desk.name)
            },
            // One coherent state: on only when Glide is allowed AND the service can act; otherwise a tap fixes it.
            checked = glideHere && desk.glideOn && desk.accessibilityOn,
            enabled = glideHere,
            onDisabledClick = if (glideHere) null else ({ actions.onMessage(res.getString(R.string.settings_not_available_on, desk.name)) }),
            onClick = {
                if (desk.glideOn && !desk.accessibilityOn) AccessibilitySetupActivity.open(context)
                else {
                    actions.onGlide(!desk.glideOn)
                    // The accessibility service is asked for only now, with the steps past "Restricted setting".
                    if (!desk.glideOn && !desk.accessibilityOn) AccessibilitySetupActivity.open(context)
                }
            },
        )
        // The computer has not allowed it: the toggle above stays (it is this device's own), the ask is its own row beneath.
        if (glideHere && desk.glideOn && deskAskable(desk, "glide")) AskRow(desk, "glide", stringResource(R.string.settings_desk_allows, desk.name), R.drawable.sym_desktop_windows, stringResource(R.string.settings_turn_on_at, desk.name))
    }
    // Below the row, so the row itself stays where people look for it; the card goes when the service runs (this page re-reads every second).
    if (glideHere && desk.glideOn && !desk.accessibilityOn) {
        org.desklink.mobile.ui.compose.screen.home.GlideSetupCardLive(desk.name)
    }
    AccessibilityFootprint(desk.accessibilityOn, prefs, changed)
    SettingsSection(stringResource(R.string.sg_control_desk_screen, desk.name), Modifier.overCard())
    SettingsGroup {
        // Control of the computer's screen from this phone needs the computer's approval (its portal): asked from here.
        if (deskAskable(desk, "control")) AskRow(desk, "control", stringResource(R.string.settings_control_desk, desk.name), R.drawable.sym_desktop_windows, stringResource(R.string.settings_turn_on_at, desk.name))
        GroupRow(
            stringResource(R.string.mousepad_sensitivity_settings_title),
            icon = R.drawable.sym_mouse,
            subtitle = speedNames.getOrNull(speedValues.indexOf(speed)),
            onClick = { choosingSpeed = true },
        ) { Chevron() }
        GroupRow(
            stringResource(R.string.mousepad_scroll_direction_title),
            icon = R.drawable.sym_swap_vert,
            subtitle = stringResource(R.string.settings_scroll_reverse_summary),
            checked = prefs.getBoolean(scrollKey, false),
            onClick = { prefs.edit { putBoolean(scrollKey, !prefs.getBoolean(scrollKey, false)) }; changed() },
        )
    }
    if (choosingSpeed) {
        ChoiceDialog(
            title = stringResource(R.string.mousepad_sensitivity_settings_title),
            options = speedNames.toList(),
            selected = speedValues.indexOf(speed),
            onDismiss = { choosingSpeed = false },
        ) { index ->
            choosingSpeed = false
            prefs.edit { putString(speedKey, speedValues[index]) }
            changed()
        }
    }
}

/**
 * Payment and banking apps may refuse to run while an accessibility service is listed. Where DeskLink may switch the service
 * itself (WRITE_SECURE_SETTINGS granted over adb) the person can turn "keep it off when not in use" off; elsewhere one row says
 * how to switch it off. Phone-only and permission-gated, so it is not one of the contract's rows (SettingsParityTest).
 */
@Composable
private fun AccessibilityFootprint(accessibilityOn: Boolean, prefs: android.content.SharedPreferences, changed: () -> Unit) {
    val context = LocalContext.current
    val gate = org.desklink.mobile.plugins.mousereceiver.AccessibilityGate
    if (gate.canSelfToggle(context)) {
        SettingsGroup {
            GroupRow(
                stringResource(R.string.settings_a11y_keep_off),
                icon = R.drawable.sym_accessibility_new,
                subtitle = stringResource(R.string.settings_a11y_keep_off_summary),
                checked = gate.keepOff(context),
                onClick = {
                    val keepOff = !gate.keepOff(context)
                    prefs.edit { putBoolean(gate.KEY_KEEP_OFF, keepOff) }
                    if (keepOff) gate.keepOffNow(context)
                    changed()
                },
            )
        }
    } else if (accessibilityOn) {
        SettingsGroup {
            AllowRow(stringResource(R.string.settings_a11y_payment_title), stringResource(R.string.settings_a11y_payment_note), label = stringResource(R.string.perm_open_settings)) {
                org.desklink.mobile.helpers.SystemSettingsOpener.open(context, android.content.Intent(android.provider.Settings.ACTION_ACCESSIBILITY_SETTINGS))
            }
        }
    }
}

/** What "control this phone" is called, and what it is. */
@Composable
private fun GlideNote(deskName: String) = GroupRow(
    stringResource(R.string.settings_glide_title), Modifier.semantics(mergeDescendants = true) {}, icon = R.drawable.sym_mouse, subtitle = stringResource(R.string.settings_glide_explain, deskName),
)

/** W12: "Send new screenshots and photos to <computer>", disabled until the computer accepts them, and the two folders it watches. */
@Composable
private fun GalleryRows(desk: DeskSettings, changed: () -> Unit) {
    val context = LocalContext.current
    val accepted = desk.ready && desk.remote?.galleryAccepted == true
    val on = org.desklink.mobile.plugins.gallery.GalleryWatcher.isOn(context, desk.id)
    val shots = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null && !org.desklink.mobile.plugins.gallery.GalleryWatcher.setFolder(context, desk.id, true, uri)) DeskToast.show(context, R.string.bucket_folder_failed)
        changed()
    }
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null && !org.desklink.mobile.plugins.gallery.GalleryWatcher.setFolder(context, desk.id, false, uri)) DeskToast.show(context, R.string.bucket_folder_failed)
        changed()
    }
    if (!on && !accepted && deskAskable(desk, "galleryAccepted")) AskRow(desk, "galleryAccepted", stringResource(R.string.settings_gallery_send, desk.name), R.drawable.sym_photo_library, stringResource(R.string.settings_turn_on_at, desk.name)) else GroupRow(
        stringResource(R.string.settings_gallery_send, desk.name),
        icon = R.drawable.sym_photo_library,
        subtitle = when {
            !desk.ready || desk.remote == null -> stringResource(R.string.settings_waiting_for, desk.name)
            !accepted -> stringResource(R.string.settings_turn_on_at, desk.name)
            else -> stringResource(R.string.settings_gallery_send_summary)
        },
        checked = on,
        enabled = accepted || on, // turning it off is always possible
        onClick = { org.desklink.mobile.plugins.gallery.GalleryWatcher.setOn(context, desk.id, !on); changed() },
    )
    if (on) {
        val prefs = androidx.preference.PreferenceManager.getDefaultSharedPreferences(context)
        val none = stringResource(R.string.settings_gallery_folder_none)
        val lost = stringResource(R.string.settings_gallery_folder_lost)
        fun shown(key: String, isShots: Boolean) =
            if (org.desklink.mobile.plugins.gallery.GalleryWatcher.isLost(context, desk.id, isShots)) lost
            else prefs.getString(key, null)?.let { Uri.parse(it).lastPathSegment?.substringAfterLast(':') } ?: none
        GroupRow(
            stringResource(R.string.settings_gallery_screenshots), icon = R.drawable.sym_folder_zip,
            subtitle = shown(org.desklink.mobile.plugins.gallery.GalleryWatcher.shotsKey(desk.id), true),
            onClick = { runCatching { shots.launch(org.desklink.mobile.plugins.gallery.GalleryWatcher.pickerStart("Pictures/Screenshots")) } },
        ) { Chevron() }
        GroupRow(
            stringResource(R.string.settings_gallery_camera), icon = R.drawable.sym_folder_zip,
            subtitle = shown(org.desklink.mobile.plugins.gallery.GalleryWatcher.cameraKey(desk.id), false),
            onClick = { runCatching { camera.launch(org.desklink.mobile.plugins.gallery.GalleryWatcher.pickerStart("DCIM/Camera")) } },
        ) { Chevron() }
    }
}

@Composable
private fun FilesGroup(desk: DeskSettings?, actions: SettingsActions, prefs: android.content.SharedPreferences, changed: () -> Unit) {
    val context = LocalContext.current
    val folder = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
        if (uri != null) {
            org.desklink.mobile.plugins.share.ShareDestination.saveStorageLocationPreference(context, uri)
            changed()
        }
    }
    val custom = org.desklink.mobile.plugins.share.ShareDestination.isCustomDestinationEnabled(context)
    val where = if (custom) prefs.getString("share_destination_folder_uri", null)?.let { Uri.parse(it).path } else null
    SettingsGroup {
        if (desk != null) {
            GroupRow(stringResource(R.string.settings_bucket_with, desk.name), icon = R.drawable.sym_inventory, subtitle = stringResource(R.string.more_bucket_summary), onClick = actions.onOpenBucket) { Chevron() }
        }
        GroupRow(
            stringResource(R.string.settings_downloads_folder),
            icon = R.drawable.sym_folder_zip,
            subtitle = where ?: org.desklink.mobile.plugins.share.ShareDestination.getDefaultDestinationDirectory().absolutePath,
            monoSubtitle = true,
            onClick = { runCatching { folder.launch(null) } },
        ) { Chevron() }
        if (custom) {
            GroupRow(stringResource(R.string.sg_files_default_folder), icon = R.drawable.sym_restart_alt, subtitle = stringResource(R.string.sum_sg_files_default_folder), onClick = {
                prefs.edit { putBoolean("share_destination_custom", false) }
                changed()
            })
        }
        if (desk != null) GalleryRows(desk, changed)
        if (desk != null) {
            GroupRow(
                stringResource(R.string.settings_contacts_share, desk.name),
                icon = R.drawable.sym_badge,
                subtitle = when {
                    !desk.contactsOn -> stringResource(R.string.settings_contacts_share_off, desk.name)
                    !desk.contactsReadable -> stringResource(R.string.settings_contacts_share_permission, desk.name)
                    org.desklink.mobile.plugins.contacts.ContactsPlugin.readFailed(desk.id) -> stringResource(R.string.settings_contacts_share_failed, desk.name)
                    else -> stringResource(R.string.settings_contacts_share_on, desk.name)
                },
                checked = desk.contactsOn,
                onClick = { actions.onContacts(!desk.contactsOn) },
            )
            if (desk.contactsOn && !desk.contactsReadable) {
                AllowRow(stringResource(R.string.sg_contacts_permission), stringResource(R.string.settings_contacts_share_permission, desk.name), listOf(Manifest.permission.READ_CONTACTS)) { actions.onContacts(true) }
            }
        }
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R && !granted(context, Manifest.permission.WRITE_EXTERNAL_STORAGE)) {
            val request = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
                org.desklink.mobile.helpers.PermissionRecovery.onResult(context, granted)
                changed()
            }
            AllowRow(stringResource(R.string.settings_perm_files), stringResource(R.string.settings_perm_files_summary, desk?.name ?: stringResource(R.string.settings_your_computer))) {
                org.desklink.mobile.helpers.PermissionRecovery.requestOrExplain(context, arrayOf(Manifest.permission.WRITE_EXTERNAL_STORAGE)) { request.launch(Manifest.permission.WRITE_EXTERNAL_STORAGE) }
            }
        }
    }
}

@Composable
private fun PrivacyGroup(desk: DeskSettings?, actions: SettingsActions, prefs: android.content.SharedPreferences, changed: () -> Unit) {
    val context = LocalContext.current
    val waiting = if (desk == null) "" else stringResource(R.string.settings_waiting_for, desk.name)
    val remote = desk?.remote
    val live = desk != null && desk.ready && remote != null
    SettingsGroup {
        // First, as on the computer (read-only here: the password is set there).
        if (desk != null) {
            remote?.sessionPasswordSet?.let { set ->
                GroupRow(
                    stringResource(R.string.settings_session_password),
                    icon = R.drawable.sym_shield,
                    subtitle = if (!live) waiting else stringResource(if (set) R.string.settings_session_password_set else R.string.settings_session_password_unset, desk.name),
                    enabled = live,
                )
            }
        }
        // Phone-only: a fingerprint or screen-lock check before Terminals and the desk screen.
        val back = rememberResumeTick()
        val canCheck = remember(back) { org.desklink.mobile.ui.Biometrics.available(context, org.desklink.mobile.ui.Biometrics.WEAK_OR_CREDENTIAL) }
        GroupRow(
            stringResource(R.string.settings_session_gate),
            icon = R.drawable.sym_fingerprint,
            subtitle = stringResource(if (canCheck) R.string.settings_session_gate_summary else R.string.settings_session_gate_no_lock),
            checked = canCheck && prefs.getBoolean(org.desklink.mobile.ui.SessionGate.KEY_PHONE_GATE, false),
            enabled = canCheck,
            onClick = {
                prefs.edit { putBoolean(org.desklink.mobile.ui.SessionGate.KEY_PHONE_GATE, !prefs.getBoolean(org.desklink.mobile.ui.SessionGate.KEY_PHONE_GATE, false)) }
                changed()
            },
        )
        if (desk != null) {
            // Read-only: set at the desk. Off there and askable: one row with an Ask button.
            if (live && remote?.unlockNearby != true && deskAskable(desk, "unlockNearby")) {
                AskRow(desk, "unlockNearby", stringResource(R.string.settings_unlock_nearby), R.drawable.sym_lock_open, stringResource(R.string.settings_unlock_nearby_off, desk.name))
            } else GroupRow(
                stringResource(R.string.settings_unlock_nearby),
                icon = R.drawable.sym_lock_open,
                subtitle = when {
                    Caps.UNLOCK_NONE in desk.lacks -> stringResource(R.string.cant_unlock)
                    !live -> waiting
                    remote?.unlockNearby == true -> stringResource(R.string.settings_unlock_nearby_on, desk.name)
                    else -> stringResource(R.string.settings_unlock_nearby_off, desk.name)
                },
                enabled = live && Caps.UNLOCK_NONE !in desk.lacks,
            )
            GroupRow(
                stringResource(R.string.device_encryption),
                icon = R.drawable.sym_lock,
                subtitle = stringResource(R.string.settings_paired_key, desk.key),
                onClick = actions.onEncryptionInfo,
            ) { Chevron() }
        }
        val privacyUrl = stringResource(R.string.privacy_policy_url)
        GroupRow(stringResource(R.string.privacy_policy), icon = R.drawable.sym_encrypted, subtitle = stringResource(R.string.privacy_policy_summary), onClick = {
            org.desklink.mobile.helpers.SystemSettingsOpener.openInBrowser(context, privacyUrl)
        })
    }
    // Unpair is the last row of Privacy & security, as on the computer, set apart in a group of its own.
    if (desk != null) UnpairRow(desk, actions)
}

@Composable
private fun UnpairRow(desk: DeskSettings?, actions: SettingsActions) {
    val t = tokens
    var confirmUnpair by rememberSaveable { mutableStateOf(false) }
    if (desk == null) return
    DangerPill(stringResource(R.string.settings_unpair_row, desk.name)) { confirmUnpair = true }
    if (confirmUnpair) {
        org.desklink.mobile.ui.compose.components.UnpairDialog(desk.name, onUnpair = { confirmUnpair = false; actions.onUnpair() }, onDismiss = { confirmUnpair = false })
    }
}

@Composable
private fun AppearanceGroup(actions: SettingsActions, prefs: android.content.SharedPreferences, onOpen: (String) -> Unit, changed: () -> Unit) {
    val themeValues = stringArrayResource(R.array.theme_list_values)
    val themeNames = stringArrayResource(if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) R.array.theme_list_v28 else R.array.theme_list)
    val theme = prefs.getString(KEY_APP_THEME, ThemeUtil.DEFAULT_MODE) ?: ThemeUtil.DEFAULT_MODE
    val accent = org.desklink.mobile.ui.compose.rememberAccentChoice(LocalContext.current)
    SettingsGroup {
        // Style opens the Appearance page: theme, accent colour, wallpaper colours and reduce motion, with the choice said in the row.
        GroupRow(
            stringResource(R.string.settings_theme), icon = R.drawable.sym_dark_mode,
            subtitle = stringResource(R.string.settings_style_summary, themeNames.getOrNull(themeValues.indexOf(theme)) ?: "", accent.name()),
            onClick = { onOpen(SettingsPage.APPEARANCE) },
        ) { Chevron() }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            GroupRow(
                stringResource(R.string.setting_dynamic_colors),
                icon = R.drawable.sym_palette,
                subtitle = stringResource(R.string.settings_dynamic_colors_summary),
                checked = prefs.getBoolean(ThemeUtil.KEY_DYNAMIC_COLORS, false),
                onClick = {
                    prefs.edit { putBoolean(ThemeUtil.KEY_DYNAMIC_COLORS, !prefs.getBoolean(ThemeUtil.KEY_DYNAMIC_COLORS, false)) }
                    actions.onRecreate()
                },
            )
        }
    }
}

@Composable
private fun AdvancedGroup(desk: DeskSettings?, actions: SettingsActions, prefs: android.content.SharedPreferences, onOpen: (String) -> Unit, changed: () -> Unit) {
    val context = LocalContext.current
    val failed = stringResource(R.string.export_logs_failed)
    val exportLogs = rememberLauncherForActivityResult(CreateFileResultContract()) { uri: Uri? ->
        uri ?: return@rememberLauncherForActivityResult
        CoroutineScope(Dispatchers.IO + org.desklink.mobile.helpers.Guarded.handler("background")).launch {
            // Opened here, inside the catch: a provider that refuses the file was a crash on the main thread, and a
            // failed exec left the stream open.
            val ok = runCatching {
                val output = context.contentResolver.openOutputStream(uri) ?: error("no stream")
                output.use {
                    val process = Runtime.getRuntime().exec(org.desklink.mobile.helpers.LogExport.command())
                    try {
                        org.desklink.mobile.helpers.LogExport.export(
                            "DeskLink ${BuildConfig.VERSION_NAME}\nAndroid ${Build.VERSION.RELEASE} (${Build.MANUFACTURER} ${Build.MODEL})",
                            InputStreamReader(process.inputStream, Charsets.UTF_8).buffered().lineSequence(), it,
                        )
                    } finally {
                        process.destroy() // closes its pipes; otherwise they wait for the GC
                    }
                }
            }.isSuccess
            if (!ok) withContext(Dispatchers.Main) { DeskToast.show(context, failed, true) }
        }
    }
    // Back from the trusted networks: discovery re-reads them at once.
    val trustedNetworks = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        BackgroundService.instance?.onNetworkChange(null)
    }
    val customDevices = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { changed() }
    // Read when the person comes back (a permission or a custom device changes while they are away), not on every recomposition.
    val back = rememberResumeTick()
    val yourComputer = stringResource(R.string.settings_your_computer)
    val waiting = remember(back, desk?.name) { waitingPermissions(context, desk?.name ?: yourComputer) }
    val customCount = remember(back) { CustomDevicesActivity.getCustomDeviceList(context).size }
    val stopped by org.desklink.mobile.helpers.Guarded.stopped.collectAsState()
    if (stopped.isNotEmpty()) {
        // A feature threw and was caught (its report is kept): one tap reloads what is turned on.
        SettingsGroup {
            GroupRow(
                stringResource(R.string.feature_stopped_title),
                icon = R.drawable.sym_refresh,
                subtitle = stringResource(R.string.feature_stopped_summary, stopped.sorted().joinToString(", ")),
                onClick = { org.desklink.mobile.helpers.Guarded.restartStopped() },
            ) { Chevron() }
        }
    }
    // No relay rows, ever: BuildConfig.RELAY_ENABLED is the only control for the relay and TURN.
    SettingsSection(stringResource(R.string.settings_category_connection), Modifier.overCard())
    SettingsGroup {
        if (org.desklink.mobile.BuildConfig.RELAY_ENABLED) GroupRow(stringResource(R.string.setting_advanced_network), icon = R.drawable.sym_tune, subtitle = stringResource(R.string.setting_advanced_network_summary), onClick = { onOpen(SettingsPage.NETWORK) }) { Chevron() }
        GroupRow(stringResource(R.string.trusted_networks), icon = R.drawable.sym_public, subtitle = stringResource(R.string.trusted_networks_desc), onClick = { trustedNetworks.launch(Intent(context, TrustedNetworksActivity::class.java)) }) { Chevron() }
        GroupRow(
            stringResource(R.string.custom_device_list),
            icon = R.drawable.sym_add,
            subtitle = stringResource(R.string.custom_devices_settings_summary, customCount),
            onClick = { customDevices.launch(Intent(context, CustomDevicesActivity::class.java)) },
        ) { Chevron() }
    }
    // No heading: it would only repeat the row's own title.
    SettingsGroup {
        GroupRow(
            stringResource(R.string.settings_permissions),
            icon = R.drawable.sym_accessibility_new,
            // Named, as on the list: "Notification access needs your OK", not a bare count.
            subtitle = if (waiting > 0) {
                val names = remember(back, desk?.name) { missingPermissionTitles(context, desk?.name ?: yourComputer) }
                org.desklink.mobile.ui.compose.isolatedRun(
                    when {
                        names.size == 1 -> stringResource(R.string.settings_permission_named, names[0])
                        names.size > 1 -> androidx.compose.ui.res.pluralStringResource(R.plurals.settings_permission_named_more, names.size - 1, names[0], names.size - 1)
                        else -> androidx.compose.ui.res.pluralStringResource(R.plurals.settings_permissions_waiting, waiting, waiting)
                    },
                )
            } else stringResource(R.string.sg_permissions_all_set),
            onClick = { onOpen(SettingsPage.PERMISSIONS) },
        ) { Chevron() }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            GroupRow(stringResource(R.string.surfaces_add_tiles), icon = R.drawable.sym_tune, subtitle = stringResource(R.string.surfaces_add_tiles_summary), onClick = actions.onAddTiles) { Chevron() }
        }
    }
    SettingsSection(stringResource(R.string.settings_category_help), Modifier.overCard())
    SettingsGroup {
        GroupRow(stringResource(R.string.settings_export_logs), icon = R.drawable.sym_upload_file, subtitle = stringResource(R.string.settings_export_logs_text), onClick = {
            runCatching { exportLogs.launch(CreateFileParams("text/plain", "desklink-log.txt")) }.onFailure { org.desklink.mobile.ui.compose.components.DeskToast.show(context, failed) }
        })
        GroupRow(stringResource(R.string.about), icon = R.drawable.sym_info, subtitle = stringResource(R.string.sum_about), onClick = { onOpen(SettingsPage.ABOUT) }) { Chevron() }
    }
}
