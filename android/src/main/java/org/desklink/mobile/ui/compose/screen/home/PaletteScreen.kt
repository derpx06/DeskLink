/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.home

import org.desklink.mobile.ui.compose.itemMotion
import org.desklink.mobile.ui.compose.screenTopPadding
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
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
import androidx.compose.material3.Icon
import androidx.compose.ui.res.painterResource
import org.desklink.mobile.ui.compose.components.ScreenHeader
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.produceState
import androidx.compose.foundation.lazy.items
import kotlinx.coroutines.withContext
import org.desklink.mobile.ui.compose.components.safeContentHorizontal
import androidx.compose.foundation.layout.widthIn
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
import org.desklink.mobile.ui.compose.components.FrostedTop
import org.desklink.mobile.ui.compose.components.LocalPageGlow
import org.desklink.mobile.ui.compose.components.frostSource
import org.desklink.mobile.ui.compose.components.rememberFrostSource
import org.desklink.mobile.plugins.notes.NotesStore
import org.desklink.mobile.plugins.notes.listed
import org.desklink.mobile.ui.compose.components.DeskSearchField
import org.desklink.mobile.ui.compose.enter
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.lazy.itemsIndexed
import org.desklink.mobile.ui.compose.components.SectionHeader
import org.desklink.mobile.ui.compose.screen.home.PaletteModel.Action
import org.desklink.mobile.ui.compose.screen.settings.SettingsPage
import org.desklink.mobile.ui.compose.tokens
import org.desklink.mobile.ui.compose.hueTint
import androidx.compose.animation.animateContentSize
import androidx.compose.ui.draw.clip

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
        id == Action.EXTEND_SCREEN -> actions.onExtendScreen()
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

/** Where the palette reads notes and builds its rows. Off the main thread; a test runs it in place (Robolectric reports its own fingerprint). */
internal object PaletteWork {
    @Volatile var dispatcher: kotlinx.coroutines.CoroutineDispatcher =
        if (android.os.Build.FINGERPRINT == "robolectric") kotlinx.coroutines.Dispatchers.Unconfined else kotlinx.coroutines.Dispatchers.Default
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
    var query by androidx.compose.runtime.saveable.rememberSaveable { mutableStateOf(initialQuery) }
    val scroll = androidx.compose.foundation.lazy.rememberLazyListState()
    // The list holds on to the row at its top while the rows change, so better matches for the new words would come in above it, unseen.
    val search = { words: String -> query = words; scroll.requestScrollToItem(0) }
    val focus = remember { FocusRequester() }
    val focusManager = LocalFocusManager.current
    val keyboard = LocalSoftwareKeyboardController.current
    LaunchedEffect(Unit) { if (focusSearch) runCatching { focus.requestFocus() } }
    // Closing puts the keyboard away too, so it is not left up over Home.
    val close = { focusManager.clearFocus(); keyboard?.hide(); onClose() }
    BackHandler(onBack = close)

    // Notes and snippets are read from disk, and the ~100 rows are built, off the main thread: a big note store must not
    // hold the first frame or a keystroke. Until they arrive the list shows the cheap part (nothing), then fills.
    val revision by NotesStore.revision.collectAsState()
    val configuration = androidx.compose.ui.platform.LocalConfiguration.current
    val stored by produceState<Pair<List<org.desklink.mobile.plugins.notes.Note>, List<org.desklink.mobile.plugins.notes.Snippet>>>(emptyList<org.desklink.mobile.plugins.notes.Note>() to emptyList<org.desklink.mobile.plugins.notes.Snippet>(), revision) {
        value = withContext(PaletteWork.dispatcher) {
            runCatching { NotesStore.listed(context) }.getOrDefault(emptyList()) to runCatching { NotesStore.snippets(context) }.getOrDefault(emptyList())
        }
    }
    // Rebuilt only when what it is made of changes (Home's state is rebuilt every second, equal most of the time).
    val built by produceState(Built(emptyList(), emptyMap(), emptyMap()), state, stored, configuration) {
        value = withContext(PaletteWork.dispatcher) { buildItems(context, state, stored.first, stored.second) }
    }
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
    // A pushed route is one centred column (720 dp at most), never stretched across a tablet; the page colour fills the window.
    Box(Modifier.fillMaxSize().background(t.bg).safeContentHorizontal(), contentAlignment = Alignment.TopCenter) {
        // Recorded, so the blurred top of "All actions" has the page's own ground.
        val glow = rememberFrostSource()
        Box(Modifier.fillMaxSize().frostSource(glow)) { org.desklink.mobile.ui.compose.Atmosphere() }
    Column(
        Modifier
            .widthIn(max = if (all) 640.dp else 720.dp)
            .fillMaxSize()
            // Covers Home: taps and sideways drags (which would swipe the tabs) stop here.
            .pointerInput(Unit) { detectTapGestures { } }
            .draggable(rememberDraggableState { }, Orientation.Horizontal)
            .then(if (all) Modifier.navigationBarsPadding() else Modifier.screenTopPadding())
            .windowInsetsPadding(WindowInsets.ime.exclude(WindowInsets(bottom = bar))),
    ) {
        val field: @Composable (Modifier) -> Unit = { m ->
            DeskSearchField(
                query, search, stringResource(if (all) R.string.all_search_hint else R.string.palette_hint), stringResource(R.string.palette_clear), m, focus,
                // The Search / Enter key runs the best match (the list is already filtered as you type); with none it puts the keyboard away.
                onSearch = {
                    val top = sections.firstOrNull()?.items?.firstOrNull()
                    if (query.isNotBlank() && top != null) run(top.id) else { focusManager.clearFocus(); keyboard?.hide() }
                },
            )
        }
        // Only what is on screen is composed: groups and rows are flattened into one lazy list, each with a stable key.
        // Two tiles side by side (three where the column is wide); at large text the words need the whole width, so it is a list.
        val fontScale = androidx.compose.ui.platform.LocalDensity.current.fontScale
        val columns = when { fontScale > org.desklink.mobile.ui.compose.TextScale.CROWDED || configuration.screenWidthDp < 340 -> 1; configuration.screenWidthDp >= 600 -> 3; else -> 2 }
        val rows = remember(sections, query, all, built, columns) { paletteRows(all && query.isBlank(), sections, columns) }
        val list: @Composable (Modifier, androidx.compose.ui.unit.Dp) -> Unit = { fill, top -> androidx.compose.foundation.lazy.LazyColumn(
            fill, scroll,
            contentPadding = androidx.compose.foundation.layout.PaddingValues(top = top + 4.dp, bottom = if (all) 40.dp else 24.dp),
            verticalArrangement = Arrangement.spacedBy(if (all) 0.dp else 4.dp),
        ) {
            itemsIndexed(rows, key = { _, r -> r.key }) { i, row ->
                // "All actions": staggered entrance for the first rows only (a scroll never replays it), placement animated while searching.
                val m = if (all) itemMotion().then(if (i < 8) Modifier.enter(i) else Modifier).padding(horizontal = 20.dp) else Modifier
                when (row) {
                    is PRow.Header -> if (all) {
                        org.desklink.mobile.ui.compose.components.GroupLabel(row.title(groupTitleOf = { groupTitle(it, state) }), m.padding(start = 4.dp, bottom = 6.dp), top = if (i == 0) 8.dp else 22.dp)
                    } else SectionHeader(row.title(groupTitleOf = { groupTitle(it, state) }))
                    is PRow.Found -> Box(if (all) m.inGroup(row.first, row.last) else m) { PaletteRow(row.item, query, divider = all && !row.last) { run(row.item.id) } }
                    is PRow.Tiles -> Row(m.padding(bottom = 10.dp).fillMaxWidth().height(androidx.compose.foundation.layout.IntrinsicSize.Max), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        // A tile left alone at the end of its group takes the whole row.
                        row.entries.forEach { e ->
                            val each = Modifier.weight(1f).fillMaxHeight()
                            e.feature?.let { f -> FeatureActionRow(f, state, divider = false, hue = AllActions.hue(f.id), modifier = each, tile = true) { _, _ -> onFeature(f) } }
                            e.extra?.let { x -> ExtraActionRow(x, state, divider = false, hue = AllActions.hue(x.action), modifier = each, tile = true) { run(x.action) } }
                        }
                    }
                    is PRow.Entry -> Box(m.inGroup(row.first, row.last)) {
                        row.entry.feature?.let { f -> FeatureActionRow(f, state, divider = !row.last, hue = AllActions.hue(f.id)) { _, _ -> onFeature(f) } }
                        row.entry.extra?.let { e -> ExtraActionRow(e, state, divider = !row.last, hue = AllActions.hue(e.action)) { run(e.action) } }
                    }
                }
            }
            if (sections.isEmpty() && !(all && query.isBlank()) && built.items.isNotEmpty()) {
                item(key = "empty") { NothingFound(query.trim(), onClear = { search("") }) }
            }
        } }
        if (all) androidx.compose.runtime.CompositionLocalProvider(LocalPageGlow provides glow) {
            FrostedTop(header = {
                // While something is typed the line under the title steps aside: the results get the room.
                Column(Modifier.padding(horizontal = 20.dp).animateContentSize(androidx.compose.animation.core.tween(org.desklink.mobile.ui.compose.DeskLinkMotion.BASE))) {
                    org.desklink.mobile.ui.compose.components.CircleIconButton(R.drawable.sym_arrow_back, stringResource(R.string.navigate_up), close, Modifier.offset(x = (-5).dp))
                    org.desklink.mobile.ui.compose.screen.settings.PageTitle(stringResource(R.string.home_all_actions))
                    if (query.isBlank()) Text(stringResource(R.string.all_subtitle, state.name), style = org.desklink.mobile.ui.compose.DeskLinkType.meta, color = tokens.textDim, modifier = Modifier.padding(top = 6.dp))
                    field(Modifier.padding(top = 16.dp, bottom = 8.dp))
                }
            }) { top ->
                org.desklink.mobile.ui.compose.TrackAtmosphere(scroll)
                list(Modifier.fillMaxSize(), top)
            }
        } else {
            Row(Modifier.padding(start = 8.dp, end = 16.dp, top = 8.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                org.desklink.mobile.ui.compose.components.CircleIconButton(R.drawable.sym_arrow_back, stringResource(R.string.palette_close), close)
                field(Modifier.weight(1f))
            }
            list(Modifier.weight(1f), 0.dp)
        }
    }
    }
}

/** What a lazy row is: a group's title, a found item, or an entry of the unfiltered "All actions" list. */
private sealed class PRow(private val base: String) {
    var suffix: String = ""
    val key: String get() = base + suffix
    class Header(val group: ActionGroup?, val palette: PaletteGroup?) : PRow("h:" + (group?.name ?: palette!!.name)) {
        @Composable fun title(groupTitleOf: @Composable (PaletteGroup) -> String): String = if (group != null) stringResource(group.title) else groupTitleOf(palette!!)
    }
    class Found(val item: PaletteItem, val first: Boolean, val last: Boolean) : PRow("i:" + item.id)
    class Tiles(val entries: List<ActionEntry>) : PRow("t:" + entries.first().id)
    class Entry(val entry: ActionEntry, val first: Boolean, val last: Boolean) : PRow("e:" + entry.id)
}

private fun paletteRows(unfiltered: Boolean, sections: List<PaletteSection>, columns: Int): List<PRow> = uniqueKeys(
    if (unfiltered) AllActions.grouped.flatMap { (group, entries) ->
        listOf<PRow>(PRow.Header(group, null)) + if (columns > 1) entries.chunked(columns).map { PRow.Tiles(it) } else entries.mapIndexed { i, e -> PRow.Entry(e, i == 0, i == entries.lastIndex) }
    } else sections.flatMap { s -> listOf<PRow>(PRow.Header(null, s.group)) + s.items.mapIndexed { i, it -> PRow.Found(it, i == 0, i == s.items.lastIndex) } },
)

/** One id can be listed twice (a Settings page and a setting that opens it): a lazy list needs every key once, so a repeat is numbered. */
private fun uniqueKeys(rows: List<PRow>): List<PRow> {
    val seen = HashMap<String, Int>()
    rows.forEach { r -> val n = seen.merge(r.key, 1, Int::plus)!!; r.suffix = if (n > 1) "#$n" else "" }
    return rows
}

/** The empty search: the app's empty state (a soft tile, one sentence, where to look instead) and a way back. TalkBack reads it once. */
@Composable
private fun NothingFound(query: String, onClear: () -> Unit) {
    org.desklink.mobile.ui.compose.components.EmptyState(
        R.drawable.sym_search, stringResource(R.string.palette_nothing, query), stringResource(R.string.palette_nothing_try),
        Modifier.semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
    ) {
        org.desklink.mobile.ui.compose.components.PillButton(stringResource(R.string.all_clear_search), onClear, kind = org.desklink.mobile.ui.compose.components.PillKind.GLASS)
    }
}

@Composable
private fun groupTitle(group: PaletteGroup, state: HomeState): String = stringResource(
    when (group) {
        PaletteGroup.ACTIONS -> R.string.palette_group_actions
        PaletteGroup.FEATURES -> R.string.everything_title
        PaletteGroup.FILES -> R.string.palette_group_files
        PaletteGroup.NOTES -> R.string.palette_group_notes
        PaletteGroup.SNIPPETS -> R.string.palette_group_snippets
        PaletteGroup.SETTINGS -> R.string.palette_group_settings
        PaletteGroup.COMPUTERS -> HomeDerive.deviceGroup(state).title
    },
)

/**
 * A found item, drawn like the rows of "All actions" (a row of its group's card, [divider] under it): a 40 dp tile, the title with what matched in bold
 * accent (underlined, so it reads without colour too), and its hint. A dimmed item says why under its name.
 */
@Composable
private fun PaletteRow(item: PaletteItem, query: String, divider: Boolean, onClick: () -> Unit) {
    val t = tokens
    val dimmed = item.blocked != null
    val tint = t.hueTint(AllActions.hue(item.id))
    val large = androidx.compose.ui.platform.LocalDensity.current.fontScale > org.desklink.mobile.ui.compose.TextScale.LARGE
    val title = remember(item.title, query, t.accentText) {
        org.desklink.mobile.plugins.notes.highlighted(item.title, PaletteModel.matches(item.title, query), t.accentText)
    }
    // A sentence (why it is dimmed, or a feature's state and its step) goes whole under the name; a short word stays at
    // the end while it fits beside the name, else it goes under it too (measured: never "Make it ri…", never "Notificat…").
    // Large text: the hint always goes under, so the name keeps the width and is never cut ("Share this device's…").
    val below = dimmed || item.group == PaletteGroup.FEATURES || large
    Column(Modifier.fillMaxWidth()) {
    Row(
        Modifier
            .fillMaxWidth()
            .clickable(role = Role.Button, onClickLabel = item.title, onClick = onClick)
            .semantics(mergeDescendants = true) {}
            .heightIn(min = 64.dp)
            .padding(horizontal = if (large) 12.dp else 15.dp, vertical = 12.dp),
        verticalAlignment = if (large) Alignment.Top else Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(if (large) 10.dp else 14.dp),
    ) {
        Box(Modifier.size(if (large) 32.dp else 40.dp).background(tint.tile, androidx.compose.foundation.shape.RoundedCornerShape(if (large) 10.dp else 13.dp)), contentAlignment = Alignment.Center) {
            Icon(painterResource(item.icon), contentDescription = null, tint = if (dimmed) t.textFaint else tint.glyph, modifier = Modifier.size(if (large) 16.dp else 20.dp))
        }
        org.desklink.mobile.ui.compose.components.TextAndTrailing(
            Modifier.weight(1f),
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(title, fontSize = 14.5.sp, lineHeight = 20.sp, fontWeight = androidx.compose.ui.text.font.FontWeight.SemiBold, maxLines = if (large) Int.MAX_VALUE else org.desklink.mobile.ui.compose.screen.transfers.nameLines(item.title), overflow = TextOverflow.MiddleEllipsis, color = if (dimmed) t.textDim else t.text)
                    if (below && item.hint.isNotEmpty()) Text(item.hint, fontSize = 12.sp, lineHeight = 16.sp, color = t.textDim)
                }
            },
            trailing = { if (!below && item.hint.isNotEmpty()) Text(item.hint, fontSize = 12.sp, lineHeight = 16.sp, color = t.textDim) },
        )
    }
    if (divider) GroupDivider(if (large) 54.dp else 69.dp)
    }
}

/** "New terminal" and "New note": palette actions no feature row stands for, as a flat row like the others. */
@Composable
private fun ExtraActionRow(e: ExtraAction, state: HomeState, divider: Boolean, hue: androidx.compose.ui.graphics.Color? = null, modifier: Modifier = Modifier, tile: Boolean = false, onClick: () -> Unit) {
    val title = stringResource(e.title)
    val blocked = HomeDerive.blocker(state, e.action)
    val line = if (blocked != null) stringResource(HomeDerive.needs(blocked), state.name) else stringResource(e.line, *HomeDerive.peerArgs(androidx.compose.ui.platform.LocalContext.current.resources, state))
    ActionRow(e.icon, title, line, spoken = "$title. $line", label = stringResource(R.string.settings_open), onClick = onClick, dimmed = blocked != null, divider = divider, hue = hue, modifier = modifier, tile = tile)
}

internal class Built(val items: List<PaletteItem>, val files: Map<String, org.desklink.mobile.plugins.share.TransferRecord>, val snippets: Map<String, String>)

// peer = (name, lower-case kind, Kind): lint cannot count a spread array, so it sees one argument.
@Suppress("StringFormatMatches")
internal fun buildItems(context: android.content.Context, state: HomeState, notes: List<org.desklink.mobile.plugins.notes.Note>, snippets: List<org.desklink.mobile.plugins.notes.Snippet>): Built {
    val items = mutableListOf<PaletteItem>()
    val name = state.name
    val peer = HomeDerive.peerArgs(context.resources, state)
    // An action is also found by the name and the everyday words of the features it stands for ("Second screen", "photos").
    fun featureWords(f: Feature) = context.getString(f.name, *peer) + " " + (if (f.words != 0) context.getString(f.words) else "")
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
            Action.DESK_SCREEN -> action(id, R.drawable.sym_desktop_windows, context.getString(R.string.home_screen_of, *peer), hintScreen, kwScreen)
            Action.RING -> action(id, R.drawable.sym_vibration, context.getString(R.string.home_ring_of, *peer), hintRing, kwRing)
            Action.PING -> action(id, R.drawable.sym_waving_hand, context.getString(R.string.home_ping_desk))
            Action.LOCK -> action(id, R.drawable.sym_lock, context.getString(R.string.home_lock_of, *peer), hintLock)
            Action.UNLOCK -> action(id, R.drawable.ic_key, context.getString(R.string.home_unlock_desk, name))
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
        val hint = runCatching { context.getString(Everything.line(f, status), *peer) }.getOrDefault("")
        items.add(PaletteItem("feature:" + f.id, PaletteGroup.FEATURES, context.getString(f.name, *peer), f.icon, hint, featureWords(f), (status as? FeatureStatus.Off)?.blocker))
    }
    val sent = context.getString(R.string.home_transfer_sent)
    val received = context.getString(R.string.home_transfer_received)
    val files = state.history.associateBy { "file:" + it.id }
    state.history.forEach { r ->
        items.add(PaletteItem("file:" + r.id, PaletteGroup.FILES, r.name, org.desklink.mobile.ui.compose.screen.transfers.iconFor(org.desklink.mobile.plugins.share.previewKind(r.mime, r.name)), if (r.sent) sent else received))
    }
    notes.forEach { n ->
        val preview = org.desklink.mobile.plugins.notes.NotesModel.preview(n)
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
