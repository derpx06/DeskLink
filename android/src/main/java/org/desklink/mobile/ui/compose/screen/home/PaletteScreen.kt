/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.home

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.exclude
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.ui.input.pointer.pointerInput
import org.desklink.mobile.ui.compose.shell.TabBarHeight
import org.desklink.mobile.ui.compose.shell.isWide
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.material3.Icon
import androidx.compose.ui.res.painterResource
import org.desklink.mobile.ui.compose.components.ScreenHeader
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.desklink.mobile.R
import org.desklink.mobile.plugins.notes.NotesStore
import org.desklink.mobile.ui.compose.DeskIconButton
import org.desklink.mobile.ui.compose.components.DeskSearchField
import org.desklink.mobile.ui.compose.components.SectionHeader
import org.desklink.mobile.ui.compose.screen.home.PaletteModel.Action
import org.desklink.mobile.ui.compose.screen.settings.SettingsPage
import org.desklink.mobile.ui.compose.tokens

/**
 * What an action or Settings id ("action:ring", "settings:calls") opens: the palette's actions and Home's "Everything DeskLink does"
 * both go through here, so a feature opens the same place from either. Any other id does nothing.
 */
internal fun openAction(id: String, actions: HomeActions, onSendLink: () -> Unit) {
    when {
        id == Action.SEND_FILES -> actions.onSendFiles()
        id == Action.SEND_CLIPBOARD -> actions.onSendClipboard()
        id == Action.SEND_LINK -> onSendLink()
        id == Action.DESK_SCREEN -> actions.onDeskScreen()
        id == Action.RING -> actions.onRing()
        id == Action.PING -> actions.onPing()
        id == Action.LOCK -> actions.onLock()
        id == Action.UNLOCK -> actions.onUnlockDesk()
        id == Action.SHARE_SCREEN -> actions.onShareScreen()
        id == Action.NEW_TERMINAL -> actions.onNewTerminal()
        id == Action.OPEN_TERMINALS -> actions.onTerminals()
        id == Action.NEW_NOTE -> actions.onNewNote()
        id == Action.OPEN_NOTES -> actions.onNotes()
        id == Action.OPEN_BUCKET -> actions.onBucket()
        id == Action.PAIR_ANOTHER -> actions.onPairAnother()
        id == Action.GUIDE -> actions.onGuide()
        id == Everything.ADD_TILES -> actions.onAddTiles()
        id.startsWith("settings:") -> actions.onOpenSettings(id.removePrefix("settings:"))
    }
}

/**
 * "Find anything": one search over what the app really has. Actions the connected computer offers, recent files, notes,
 * snippets, settings pages and computers, grouped. Ranking is [PaletteModel]; this file only turns the app's data into
 * items and an item's id back into a call. It covers the Home page (the tab bar stays).
 */
@Composable
fun PaletteScreen(
    state: HomeState,
    actions: HomeActions,
    onClose: () -> Unit,
    onSendLink: () -> Unit,
    initialQuery: String = "",
    /** A row of "Everything DeskLink does": Home does what its own row there does (its one step, or opens it). */
    onFeature: (Feature) -> Unit = {},
    /** The "All actions" screen: until something is typed it lists every feature, in six groups; a pushed screen, so no tab bar under it. */
    all: Boolean = false,
    /** Whether the search field takes the keyboard on opening. */
    focusSearch: Boolean = true,
) {
    val t = tokens
    val context = LocalContext.current
    val clipboard = LocalClipboardManager.current
    var query by remember { mutableStateOf(initialQuery) }
    val focus = remember { FocusRequester() }
    val focusManager = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(Unit) { if (focusSearch) runCatching { focus.requestFocus() } }
    // Closing puts the keyboard away too, so it is not left up over Home.
    val close = { focusManager.clearFocus(); keyboard?.hide(); onClose() }
    BackHandler(onBack = close)

    val revision by NotesStore.revision.collectAsState()
    val notes = remember(revision) { runCatching { NotesStore.notes(context) }.getOrDefault(emptyList()) }
    val snippets = remember(revision) { runCatching { NotesStore.snippets(context) }.getOrDefault(emptyList()) }

    // Rebuilt only when what it is made of changes (Home's state is rebuilt every second, equal most of the time).
    val configuration = androidx.compose.ui.platform.LocalConfiguration.current
    val built = remember(state, notes, snippets, configuration) { buildItems(context, state, notes, snippets) }
    val sections = remember(built, query) { PaletteModel.search(built.items, query) }

    val copied = stringResource(R.string.snippets_copied)
    fun run(id: String) {
        // A pushed "All actions" stays up for what only sends something or asks for something here (its message comes over it).
        if (!(all && id in AllActions.STAYS)) close()
        if (id.startsWith("feature:")) return Everything.features.firstOrNull { "feature:" + it.id == id }?.let(onFeature) ?: Unit
        // A dimmed action says why and how to fix it; it never sends anything.
        built.items.firstOrNull { it.id == id }?.blocked?.let { b -> return actions.onBlocked(id, built.items.first { it.id == id }.title, b) }
        when {
            id.startsWith("file:") -> built.files[id]?.let(actions.onOpenRecent)
            id.startsWith("note:") -> actions.onNote(id.removePrefix("note:"))
            id.startsWith("snippet:") -> built.snippets[id]?.let { clipboard.setText(AnnotatedString(it)); actions.onMessage(copied) }
            id.startsWith("computer:") -> id.removePrefix("computer:").let { if (it != state.deviceId) actions.onSelectComputer(it) }
            else -> openAction(id, actions, onSendLink)
        }
    }

    // The keyboard only needs room for what the tab bar does not already take (a phone has the bar; a tablet's rail is on the side).
    val bar = if (all || isWide()) 0.dp else TabBarHeight
    Column(
        Modifier
            .fillMaxSize()
            .background(t.bg)
            // Covers Home: taps and sideways drags (which would swipe the tabs) stop here.
            .pointerInput(Unit) { detectTapGestures { } }
            .draggable(rememberDraggableState { }, Orientation.Horizontal)
            .statusBarsPadding()
            .then(if (all) Modifier.navigationBarsPadding() else Modifier)
            .windowInsetsPadding(WindowInsets.ime.exclude(WindowInsets(bottom = bar))),
    ) {
        val search: @Composable (Modifier) -> Unit = { m ->
            DeskSearchField(
                query, { query = it }, stringResource(if (all) R.string.all_search_hint else R.string.palette_hint), stringResource(R.string.palette_clear), m, focus,
                // The Search key: the list is already filtered as you type, so it only puts the keyboard away.
                onSearch = { focusManager.clearFocus(); keyboard?.hide() },
            )
        }
        if (all) {
            ScreenHeader(onBack = close, title = stringResource(R.string.home_all_actions))
            Text(
                stringResource(R.string.all_subtitle, state.name),
                fontSize = 14.sp, lineHeight = 20.sp, color = t.textDim, modifier = Modifier.padding(start = 20.dp, end = 20.dp, bottom = 12.dp),
            )
            search(Modifier.padding(horizontal = 16.dp, vertical = 4.dp))
        } else {
            Row(Modifier.padding(start = 8.dp, end = 16.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                DeskIconButton(R.drawable.sym_arrow_back, stringResource(R.string.palette_close), close)
                search(Modifier.weight(1f))
            }
        }
        Column(
            Modifier.weight(1f).verticalScroll(rememberScrollState()).padding(top = 4.dp, bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            if (all && query.isBlank()) {
                AllActions.grouped.forEach { (group, entries) ->
                    SectionHeader(stringResource(group.title))
                    entries.forEachIndexed { i, entry ->
                        val last = i == entries.lastIndex
                        entry.feature?.let { f -> FeatureActionRow(f, state, divider = !last) { _, _ -> onFeature(f) } }
                        entry.extra?.let { e -> ExtraActionRow(e, state, divider = !last) { run(e.action) } }
                    }
                }
            } else sections.forEach { section ->
                SectionHeader(groupTitle(section.group))
                section.items.forEach { item -> PaletteRow(item) { run(item.id) } }
            }
            if (sections.isEmpty()) {
                Text(
                    stringResource(R.string.palette_nothing, query.trim()),
                    fontSize = 14.sp, lineHeight = 20.sp, color = t.textDim,
                    modifier = Modifier.padding(horizontal = 20.dp, vertical = 24.dp).semantics { liveRegion = LiveRegionMode.Polite },
                )
            }
        }
    }
}

@Composable
private fun groupTitle(group: PaletteGroup): String = stringResource(
    when (group) {
        PaletteGroup.ACTIONS -> R.string.palette_group_actions
        PaletteGroup.FEATURES -> R.string.everything_title
        PaletteGroup.FILES -> R.string.palette_group_files
        PaletteGroup.NOTES -> R.string.palette_group_notes
        PaletteGroup.SNIPPETS -> R.string.palette_group_snippets
        PaletteGroup.SETTINGS -> R.string.palette_group_settings
        PaletteGroup.COMPUTERS -> R.string.palette_group_computers
    },
)

@Composable
private fun PaletteRow(item: PaletteItem, onClick: () -> Unit) {
    val t = tokens
    // A sentence (why it is dimmed, or a feature's state and its step) goes whole under the name; a short word stays at
    // the end while it fits beside the name, else it goes under it too (measured: never "Make it ri…", never "Notificat…").
    val below = item.blocked != null || item.group == PaletteGroup.FEATURES
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(role = Role.Button, onClick = onClick)
            .semantics(mergeDescendants = true) {}
            .heightIn(min = 56.dp)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Icon(painterResource(item.icon), contentDescription = null, tint = if (item.blocked == null) t.textDim else t.textFaint, modifier = Modifier.size(24.dp))
        org.desklink.mobile.ui.compose.components.TextAndTrailing(
            Modifier.weight(1f),
            text = {
                Column {
                    Text(item.title, fontSize = 15.sp, lineHeight = 20.sp, maxLines = org.desklink.mobile.ui.compose.screen.transfers.nameLines(item.title), overflow = TextOverflow.MiddleEllipsis, color = if (item.blocked == null) t.text else t.textDim)
                    // What a dimmed action needs is said whole, under its name.
                    if (below && item.hint.isNotEmpty()) Text(item.hint, fontSize = 12.sp, lineHeight = 16.sp, color = t.textDim)
                }
            },
            trailing = { if (!below && item.hint.isNotEmpty()) Text(item.hint, fontSize = 12.sp, lineHeight = 16.sp, color = t.textDim) },
        )
    }
}

/** "New terminal" and "New note": palette actions no feature row stands for, as a flat row like the others. */
@Composable
private fun ExtraActionRow(e: ExtraAction, state: HomeState, divider: Boolean, onClick: () -> Unit) {
    val title = stringResource(e.title)
    val blocked = HomeDerive.blocker(state, e.action)
    val line = if (blocked != null) stringResource(HomeDerive.needs(blocked), state.name) else stringResource(e.line, state.name)
    ActionRow(e.icon, title, line, spoken = "$title. $line", label = stringResource(R.string.settings_open), onClick = onClick, dimmed = blocked != null, divider = divider)
}

internal class Built(val items: List<PaletteItem>, val files: Map<String, org.desklink.mobile.plugins.share.TransferRecord>, val snippets: Map<String, String>)

internal fun buildItems(context: android.content.Context, state: HomeState, notes: List<org.desklink.mobile.plugins.notes.Note>, snippets: List<org.desklink.mobile.plugins.notes.Snippet>): Built {
    val items = mutableListOf<PaletteItem>()
    val name = state.name
    // An action is also found by the name and the everyday words of the features it stands for ("Second screen", "photos").
    fun featureWords(f: Feature) = context.getString(f.name, name) + " " + (if (f.words != 0) context.getString(f.words) else "")
    fun action(id: String, icon: Int, title: String, hint: String = "", keywords: String = "") {
        val blocked = HomeDerive.blocker(state, id)
        val words = (listOf(keywords) + Everything.features.filter { id in it.palette || (it.palette.isEmpty() && it.open == id) }.map(::featureWords)).joinToString(" ")
        items.add(PaletteItem(id, PaletteGroup.ACTIONS, title, icon, blocked?.let { context.getString(HomeDerive.needs(it), name) } ?: hint, words, blocked))
    }
    val kwClipboard = context.getString(R.string.palette_keywords_clipboard)
    val kwFiles = context.getString(R.string.palette_keywords_files)
    val kwScreen = context.getString(R.string.palette_keywords_screen)
    val kwRing = context.getString(R.string.palette_keywords_ring)
    val kwTerminal = context.getString(R.string.palette_keywords_terminal)
    val kwPair = context.getString(R.string.palette_keywords_pair)
    val hintScreen = context.getString(R.string.home_tile_screen_hint)
    val hintRing = context.getString(R.string.home_tile_ring_hint)
    val hintLock = context.getString(R.string.home_tile_lock_hint)
    PaletteModel.offeredActions(state).forEach { id ->
        when (id) {
            Action.SEND_FILES -> action(id, R.drawable.sym_upload_file, context.getString(R.string.home_send_files), keywords = kwFiles)
            Action.SEND_CLIPBOARD -> action(id, R.drawable.sym_content_paste, context.getString(R.string.home_send_clipboard_short), keywords = kwClipboard)
            Action.SEND_LINK -> action(id, R.drawable.sym_link, context.getString(R.string.home_send_link))
            Action.DESK_SCREEN -> action(id, R.drawable.sym_desktop_windows, context.getString(R.string.home_desk_screen), hintScreen, kwScreen)
            Action.RING -> action(id, R.drawable.sym_vibration, context.getString(R.string.home_ring_desk), hintRing, kwRing)
            Action.PING -> action(id, R.drawable.sym_waving_hand, context.getString(R.string.home_ping_desk))
            Action.LOCK -> action(id, R.drawable.sym_lock, context.getString(R.string.home_lock_desk), hintLock)
            Action.UNLOCK -> action(id, R.drawable.sym_lock_open, context.getString(R.string.home_unlock_desk, name))
            Action.SHARE_SCREEN -> action(id, R.drawable.sym_mobile_screen_share, context.getString(if (state.live.phoneScreen) R.string.home_stop_sharing else R.string.home_share_screen))
            Action.NEW_TERMINAL -> action(id, R.drawable.sym_terminal, context.getString(R.string.tab_quick_new_terminal), keywords = kwTerminal)
            Action.OPEN_TERMINALS -> action(id, R.drawable.sym_terminal, context.getString(R.string.palette_open_terminals), keywords = kwTerminal)
            Action.NEW_NOTE -> action(id, R.drawable.sym_edit_note, context.getString(R.string.tab_quick_new_note))
            Action.OPEN_BUCKET -> action(id, R.drawable.sym_folder, context.getString(R.string.palette_open_bucket))
            Action.PAIR_ANOTHER -> action(id, R.drawable.sym_add, context.getString(R.string.home_pair_another), keywords = kwPair)
            Action.GUIDE -> action(id, R.drawable.sym_info, context.getString(R.string.guide_open), keywords = context.getString(R.string.guide_keywords))
        }
    }
    // Features no action stands for (Glide, Calls, Music…): each opens as its row on Home does, with its state as the hint.
    val offered = items.map { it.id }.toSet()
    Everything.features.filter { f -> f.palette.isEmpty() && f.open !in offered }.forEach { f ->
        val status = Everything.status(f, state)
        val hint = runCatching { context.getString(Everything.line(f, status), name) }.getOrDefault("")
        items.add(PaletteItem("feature:" + f.id, PaletteGroup.FEATURES, context.getString(f.name, name), f.icon, hint, featureWords(f), (status as? FeatureStatus.Off)?.blocker))
    }
    val sent = context.getString(R.string.home_transfer_sent)
    val received = context.getString(R.string.home_transfer_received)
    val files = state.history.associateBy { "file:" + it.id }
    state.history.forEach { r ->
        items.add(PaletteItem("file:" + r.id, PaletteGroup.FILES, r.name, org.desklink.mobile.ui.compose.screen.transfers.iconFor(org.desklink.mobile.plugins.share.previewKind(r.mime, r.name)), if (r.sent) sent else received))
    }
    notes.forEach { n ->
        val preview = n.body.lineSequence().map(String::trim).filter(String::isNotEmpty).drop(if (n.title.isBlank()) 1 else 0).firstOrNull().orEmpty()
        items.add(PaletteItem("note:" + n.id, PaletteGroup.NOTES, n.label, R.drawable.sym_edit_note, "", preview))
    }
    val copy = context.getString(R.string.palette_copy_snippet)
    snippets.forEach { s ->
        items.add(PaletteItem("snippet:" + s.id, PaletteGroup.SNIPPETS, s.label, R.drawable.sym_content_paste, copy, s.text.take(200)))
    }
    SettingsPage.entries.forEach { page ->
        items.add(PaletteItem("settings:" + page.route, PaletteGroup.SETTINGS, context.getString(page.title), page.icon, "", context.getString(page.summary) + (org.desklink.mobile.ui.compose.screen.settings.SettingsIndex.pageWords(page)?.let { " " + context.getString(it) }.orEmpty())))
    }
    // Each setting on its own, found by its name or a word for it; it opens its page. (Home always has a computer.)
    fun text(id: Int) = runCatching { context.getString(id, name) }.getOrDefault("")
    org.desklink.mobile.ui.compose.screen.settings.SettingsIndex.rows.forEach { row ->
        val words = listOfNotNull(row.summary, row.keywords).joinToString(" ") { text(it) }
        val route = when (row.title) {
            R.string.settings_permissions -> SettingsPage.PERMISSIONS
            R.string.about -> SettingsPage.ABOUT
            else -> row.route
        }
        items.add(PaletteItem("settings:$route", PaletteGroup.SETTINGS, text(row.title), row.page.icon, context.getString(row.page.title), words))
    }
    val here = context.getString(R.string.palette_computer_here)
    state.computers.forEach { c ->
        items.add(PaletteItem("computer:" + c.id, PaletteGroup.COMPUTERS, c.name, R.drawable.sym_desktop_windows, if (c.id == state.deviceId) here else context.getString(connectionShortRes(c.connection, c.path))))
    }
    return Built(items, files, snippets.associate { "snippet:" + it.id to it.text })
}
