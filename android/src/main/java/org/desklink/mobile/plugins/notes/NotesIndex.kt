/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import java.text.Normalizer
import kotlin.coroutines.coroutineContext

/** Pulls the #tags out of a body (a seam so tests can count calls). */
fun interface TagExtractor {
    fun tags(body: String): List<String>
}

/** The default: the editor's canonical extractor, the same rule as the desk. */
object DefaultTagExtractor : TagExtractor {
    override fun tags(body: String) = org.desklink.mobile.plugins.notes.editor.Tags.extract(body)
}

/** What lists need to know about one note, derived from it and never stored. */
data class NoteSummary(
    val id: String,
    val modified: Long,
    val created: Long,
    val pinned: Boolean,
    val archived: Boolean,
    val trashedAt: Long?,
    val tags: List<String>,
    val openTasks: Int,
    val doneTasks: Int,
    val hasAttachment: Boolean,
    val words: Int,
    val chars: Int,
    /** `[[Title]]` targets, as written. */
    val links: List<String>,
    /** Title for sorting: folded (no case, no diacritics). */
    val sortKey: String,
)

sealed interface NoteView {
    data object All : NoteView
    data object Pinned : NoteView
    data object Tasks : NoteView
    data object Recent : NoteView
    data object Archive : NoteView
    data object Trash : NoteView
    data class Tag(val name: String) : NoteView
    data object HasAttachment : NoteView
}

enum class SortKey { MODIFIED, CREATED, TITLE }

data class NoteSort(val key: SortKey = SortKey.MODIFIED, val ascending: Boolean = false)

/** `[start, end)` offsets (UTF-16) into the original text. */
data class Span(val start: Int, val end: Int)

data class NoteHit(
    val id: String,
    val titleRanges: List<Span>,
    /** A window of the body around the first match (newlines as spaces), with [snippetRanges] relative to it. */
    val snippet: String,
    val snippetRanges: List<Span>,
    val snippetStartsMidText: Boolean,
    val snippetEndsMidText: Boolean,
)

/**
 * Derived, in-memory only (never written to disk). One instance per screen owner: [update] with the current notes (cheap when
 * nothing changed: a summary is recomputed only when `modified` or the meta hash moved) and read the views from the result.
 */
class NotesIndex(private val tagExtractor: TagExtractor = DefaultTagExtractor) {
    private class Entry(val modified: Long, val mh: String?, val summary: NoteSummary)

    private val cache = HashMap<String, Entry>()

    /** What the views, tag list and backlinks read. */
    inner class Snapshot internal constructor(val notes: Map<String, Note>, val summaries: Map<String, NoteSummary>) {
        fun inView(s: NoteSummary, view: NoteView, now: Long): Boolean = when {
            s.trashedAt != null -> view == NoteView.Trash
            s.archived -> view == NoteView.Archive
            else -> when (view) {
                NoteView.All -> true
                NoteView.Pinned -> s.pinned
                NoteView.Tasks -> s.openTasks > 0
                NoteView.Recent -> now - s.modified <= RECENT_MS
                NoteView.HasAttachment -> s.hasAttachment
                is NoteView.Tag -> view.name.lowercase() in s.tags
                NoteView.Archive, NoteView.Trash -> false
            }
        }

        fun count(view: NoteView, now: Long = System.currentTimeMillis()) = summaries.values.count { inView(it, view, now) }

        /** Tags over the notes that show in All, with how many notes carry each: most used first, then by name. */
        fun tags(): List<Pair<String, Int>> =
            summaries.values.filter { it.trashedAt == null && !it.archived }.flatMap { it.tags }.groupingBy { it }.eachCount()
                .toList().sortedWith(compareByDescending<Pair<String, Int>> { it.second }.thenBy { it.first })

        /** Backlinks: `[[Title]]` resolves to the most recently modified live note with that title (folded); null titles stay unresolved. */
        private val byTitle: Map<String, String> by lazy {
            notes.values.filter { !it.deleted && it.trashedAt == null && trimNote(it.title).isNotEmpty() }
                .sortedBy { it.modified }.associate { fold(trimNote(it.title)).text to it.id }
        }

        fun resolve(title: String): String? = byTitle[fold(trimNote(title)).text]

        /** Notes that link to [id] by its title. */
        fun backlinks(id: String): List<String> {
            val title = notes[id]?.title?.let(::trimNote)?.takeIf { it.isNotEmpty() } ?: return emptyList()
            return summaries.values.filter { s -> s.id != id && s.trashedAt == null && s.links.any { resolve(it) == id && fold(trimNote(it)).text == fold(title).text } }.map { it.id }
        }

        /** `[[Title]]`s that match no note: (title, notes that use it). */
        fun unresolved(): Map<String, List<String>> = buildMap<String, MutableList<String>> {
            summaries.values.filter { it.trashedAt == null }.forEach { s -> s.links.filter { resolve(it) == null }.forEach { getOrPut(it) { mutableListOf() } += s.id } }
        }

        /** Notes of [view] ordered by [sort] (pinned first, then stable on id). */
        fun list(view: NoteView, sort: NoteSort = NoteSort(), now: Long = System.currentTimeMillis()): List<NoteSummary> =
            order(summaries.values.filter { inView(it, view, now) }, sort)

        internal fun order(items: Collection<NoteSummary>, sort: NoteSort): List<NoteSummary> {
            val key: Comparator<NoteSummary> = when (sort.key) {
                SortKey.MODIFIED -> compareBy { it.modified }
                SortKey.CREATED -> compareBy { it.created }
                SortKey.TITLE -> compareBy { it.sortKey }
            }
            val dir = if (sort.ascending) key else key.reversed()
            return items.sortedWith(compareByDescending<NoteSummary> { it.pinned }.then(dir).thenBy { it.id })
        }

        /**
         * Case- and diacritic-insensitive, every word must match (title or body). Runs on [Dispatchers.Default] and checks for
         * cancellation per note; the caller debounces (150 ms). A blank [query] is the plain [list] without highlights.
         */
        suspend fun search(query: String, view: NoteView = NoteView.All, sort: NoteSort = NoteSort(), now: Long = System.currentTimeMillis()): List<Pair<NoteSummary, NoteHit?>> =
            withContext(Dispatchers.Default) {
                val terms = fold(query).text.split(' ', '\n', '\t').filter { it.isNotEmpty() }.distinct()
                val scope = summaries.values.filter { inView(it, view, now) }
                if (terms.isEmpty()) return@withContext order(scope, sort).map { it to null }
                val hits = HashMap<String, NoteHit>()
                for (s in scope) {
                    coroutineContext.ensureActive()
                    val n = notes[s.id] ?: continue
                    hit(n, terms)?.let { hits[s.id] = it }
                }
                order(scope.filter { it.id in hits }, sort).map { it to hits[it.id] }
            }
    }

    /** The index for [notes] (deleted ones are skipped). */
    fun update(notes: Collection<Note>): Snapshot {
        val live = notes.filter { !it.deleted }
        val seen = HashSet<String>()
        val out = HashMap<String, NoteSummary>(live.size * 2)
        for (n in live) {
            seen += n.id
            val mh = n.meta.mh()
            val e = cache[n.id]?.takeIf { it.modified == n.modified && it.mh == mh }
                ?: Entry(n.modified, mh, summarize(n)).also { cache[n.id] = it }
            out[n.id] = e.summary
        }
        cache.keys.retainAll(seen)
        return Snapshot(live.associateBy { it.id }, out)
    }

    private fun summarize(n: Note): NoteSummary {
        val tasks = NotesModel.checklist(n.body)
        val body = n.body
        return NoteSummary(
            id = n.id, modified = n.modified, created = n.created, pinned = n.pinned, archived = n.isArchived, trashedAt = n.trashedAt,
            tags = tagExtractor.tags(body), openTasks = tasks.count { !it.done }, doneTasks = tasks.count { it.done },
            hasAttachment = ATTACHMENT in body || org.desklink.mobile.plugins.notes.att.AttManifest.live(n.meta).isNotEmpty(),
            words = countWords(body), chars = body.codePointCount(0, body.length),
            links = WIKI.findAll(body).map { it.groupValues[1].trim() }.filter { it.isNotEmpty() }.distinct().toList(),
            sortKey = fold(n.label).text,
        )
    }

    companion object {
        const val RECENT_MS = 7L * 24 * 3600 * 1000
        private const val ATTACHMENT = "desklink-attachment:"
        private val WIKI = Regex("""\[\[([^\[\]\n|]{1,200})(?:\|[^\[\]\n]*)?]]""")
        private const val WINDOW = 60

        private fun countWords(body: String): Int {
            var n = 0
            var inWord = false
            for (c in body) {
                val w = !c.isWhitespace()
                if (w && !inWord) n++
                inWord = w
            }
            return n
        }

        /** [text] folded for matching; [map] (folded index -> original index, plus the end) is null when both have the same length. */
        class Folded(val text: String, val map: IntArray?) {
            fun orig(i: Int) = map?.get(i) ?: i
        }

        fun fold(s: String): Folded {
            if (s.all { it.code < 0x80 }) return Folded(s.lowercase(), null)
            val sb = StringBuilder(s.length)
            var map: IntArray? = null
            for (i in s.indices) {
                val c = s[i]
                val piece = if (c.code < 0x80 || Character.isSurrogate(c)) null else
                    Normalizer.normalize(c.toString(), Normalizer.Form.NFD).filter { Character.getType(it) != Character.NON_SPACING_MARK.toInt() }.lowercase()
                if (piece == null || piece.length == 1) {
                    val out = piece?.get(0) ?: if (c.code < 0x80) c.lowercaseChar() else c
                    map?.let { m -> map = grow(m, sb.length + 1).also { it[sb.length] = i } }
                    sb.append(out)
                } else {
                    // Rare: this character folds to none or several (a combining mark, a ligature): from here on offsets need a map.
                    if (map == null) map = IntArray(s.length + 2).also { for (k in 0 until sb.length) it[k] = k }
                    for (ch in piece) {
                        map = grow(map!!, sb.length + 1).also { it[sb.length] = i }
                        sb.append(ch)
                    }
                }
            }
            map?.let { map = grow(it, sb.length + 1).also { m -> m[sb.length] = s.length } }
            return Folded(sb.toString(), map)
        }

        private fun grow(m: IntArray, need: Int) = if (need <= m.size) m else m.copyOf(maxOf(need, m.size * 2))

        private fun spans(f: Folded, terms: List<String>): List<Span> {
            val found = ArrayList<Span>()
            for (t in terms) {
                var at = f.text.indexOf(t)
                while (at >= 0) {
                    found += Span(f.orig(at), f.orig(at + t.length))
                    at = f.text.indexOf(t, at + t.length)
                }
            }
            found.sortBy { it.start }
            val merged = ArrayList<Span>()
            for (r in found) {
                val last = merged.lastOrNull()
                if (last != null && r.start <= last.end) merged[merged.size - 1] = Span(last.start, maxOf(last.end, r.end)) else merged += r
            }
            return merged
        }

        private fun hit(n: Note, terms: List<String>): NoteHit? {
            val title = fold(n.title)
            val body = fold(n.body)
            if (!terms.all { it in title.text || it in body.text }) return null
            val bodySpans = spans(body, terms)
            val first = bodySpans.firstOrNull()
            var start = if (first == null) 0 else maxOf(0, first.start - WINDOW)
            if (start > 0 && Character.isLowSurrogate(n.body[start])) start--
            var end = minOf(n.body.length, maxOf(first?.end ?: 0, start) + WINDOW * 2)
            if (end < n.body.length && Character.isLowSurrogate(n.body[end])) end++
            val snippet = n.body.substring(start, end).replace('\n', ' ').replace('\r', ' ')
            val inWindow = bodySpans.filter { it.start >= start && it.end <= end }.map { Span(it.start - start, it.end - start) }
            return NoteHit(n.id, spans(title, terms), snippet, inWindow, start > 0, end < n.body.length)
        }
    }
}
