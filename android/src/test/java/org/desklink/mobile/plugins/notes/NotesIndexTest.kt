/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class NotesIndexTest {
    private val now = 10_000_000_000L
    private fun note(id: String, body: String = "", title: String = "", modified: Long = now, created: Long = 1, pinned: Boolean = false, meta: NoteMeta = NoteMeta.EMPTY) =
        Note(id, title, body, pinned, created, modified, meta = meta)

    private fun withMeta(field: String, v: Any) = NoteMeta.EMPTY.with(field, v, 1)!!
    private fun tags(body: String) = DefaultTagExtractor.tags(body)

    @Test fun tagsFollowTheDeskRule() {
        assertEquals(listOf("todo", "a/b", "x_y-z"), tags("see #ToDo and (#a/b) #x_y-z"))
        assertEquals("trailing - and / dropped", listOf("a"), tags("#a- #a/"))
        assertEquals("all digits is not a tag", emptyList<String>(), tags("#123 issue #1"))
        assertEquals(listOf("1a"), tags("#1a"))
        assertEquals("needs a boundary", emptyList<String>(), tags("word#no a#b url.com/#frag"))
        assertEquals("heading marks are not tags", emptyList<String>(), tags("# Title\n## Sub"))
        assertEquals(emptyList<String>(), tags("#" + "a".repeat(51)))
        assertEquals(listOf("a".repeat(50)), tags("#" + "a".repeat(50)))
        assertEquals("code carries none", listOf("real"), tags("`#no` #real\n```\n#fenced\n```"))
        assertEquals("unicode letters", listOf("café", "日本"), tags("#Café #日本"))
        assertEquals(listOf("dup"), tags("#dup #DUP"))
    }

    @Test fun summariesCountTasksAttachmentsWordsAndLinks() {
        val n = note("a", "one two\n- [ ] x\n- [x] y\n![f](desklink-attachment:abc) [[Plan B]] [[Plan B]] [[C|alias]] 😀")
        val s = NotesIndex().update(listOf(n)).summaries.getValue("a")
        assertEquals(1, s.openTasks); assertEquals(1, s.doneTasks)
        assertTrue(s.hasAttachment)
        assertEquals(listOf("Plan B", "C"), s.links)
        assertEquals(n.body.codePointCount(0, n.body.length), s.chars)
        assertTrue(s.words >= 9)
    }

    @Test fun summariesAreCachedUntilModifiedOrMetaMoves() {
        val idx = NotesIndex()
        val n = note("a", "#t")
        val first = idx.update(listOf(n)).summaries["a"]
        assertSame(first, idx.update(listOf(n)).summaries["a"])
        val metaed = n.copy(meta = withMeta("archived", true))
        assertTrue(idx.update(listOf(metaed)).summaries["a"]!!.archived)
        assertEquals(listOf("u"), idx.update(listOf(n.copy(body = "#u", modified = now + 1))).summaries["a"]!!.tags)
        assertTrue("gone notes leave the cache", idx.update(emptyList()).summaries.isEmpty())
    }

    private fun snap(vararg n: Note) = NotesIndex().update(n.toList())
    private fun ids(l: List<NoteSummary>) = l.map { it.id }

    @Test fun viewsAndTheirExclusions() {
        val s = snap(
            note("all", "plain", modified = now - 30 * 86_400_000L),
            note("pin", "#t", pinned = true),
            note("task", "- [ ] do"),
            note("att", "desklink-attachment:00"),
            note("arch", "#t - [ ] x", pinned = true, meta = withMeta("archived", true)),
            note("trash", "#t", pinned = true, meta = withMeta("trashed", 5L)),
            note("gone", "x").copy(deleted = true),
        )
        assertEquals(setOf("all", "pin", "task", "att"), ids(s.list(NoteView.All, now = now)).toSet())
        assertEquals(listOf("pin"), ids(s.list(NoteView.Pinned, now = now)))
        assertEquals(listOf("task"), ids(s.list(NoteView.Tasks, now = now)))
        assertEquals(listOf("att"), ids(s.list(NoteView.HasAttachment, now = now)))
        assertFalse("all" in ids(s.list(NoteView.Recent, now = now)))
        assertEquals(listOf("arch"), ids(s.list(NoteView.Archive, now = now)))
        assertEquals(listOf("trash"), ids(s.list(NoteView.Trash, now = now)))
        assertEquals(listOf("pin"), ids(s.list(NoteView.Tag("T"), now = now)))
        assertEquals(listOf("t" to 1), s.tags())
        assertEquals(1, s.count(NoteView.Trash, now))
    }

    @Test fun tagListOrdersByCountThenName() {
        val s = snap(note("1", "#b #a"), note("2", "#b"), note("3", "#c #c"))
        assertEquals(listOf("b" to 2, "a" to 1, "c" to 1), s.tags())
    }

    @Test fun sortIsStablePinnedFirstAndTieBrokenById() {
        val s = snap(note("c", title = "beta", modified = 5), note("a", title = "Árbol", modified = 5), note("b", title = "alpha", modified = 5, pinned = true), note("d", title = "zed", modified = 9))
        assertEquals(listOf("b", "d", "a", "c"), ids(s.list(NoteView.All, NoteSort(SortKey.MODIFIED, false), now)))
        assertEquals(listOf("b", "a", "c", "d"), ids(s.list(NoteView.All, NoteSort(SortKey.MODIFIED, true), now)))
        assertEquals("title sort ignores case and accents", listOf("b", "a", "c", "d"), ids(s.list(NoteView.All, NoteSort(SortKey.TITLE, true), now)))
        assertEquals(listOf("b", "d", "c", "a"), ids(s.list(NoteView.All, NoteSort(SortKey.TITLE, false), now)))
        assertEquals(ids(s.list(NoteView.All, NoteSort(SortKey.CREATED), now)), ids(s.list(NoteView.All, NoteSort(SortKey.CREATED), now)))
    }

    @Test fun backlinksResolveToTheMostRecentTitleAndListUnresolved() {
        val s = snap(note("old", title = "Plan B", modified = 1), note("new", title = "plan b", modified = 2), note("src", "see [[Plan B]] and [[Nope]]"))
        assertEquals("new", s.resolve("PLAN B"))
        assertEquals(listOf("src"), s.backlinks("new"))
        assertTrue(s.backlinks("old").isEmpty())
        assertEquals(mapOf("Nope" to listOf("src")), s.unresolved())
    }

    private fun search(s: NotesIndex.Snapshot, q: String, view: NoteView = NoteView.All) = runBlocking { s.search(q, view, now = now) }

    @Test fun searchIsMultiWordAndCaseAndDiacriticInsensitive() {
        val s = snap(note("a", "Crème brûlée recipe", title = "Dessert"), note("b", "creme only"), note("c", "brulee only"))
        val r = search(s, "CREME  Brulee")
        assertEquals(listOf("a"), r.map { it.first.id })
        val hit = r.single().second!!
        assertEquals(listOf("Crème", "brûlée"), hit.snippetRanges.map { hit.snippet.substring(it.start, it.end) })
        assertEquals(2, search(s, "creme").size)
        assertEquals("blank query lists", 3, search(s, " ").size)
        assertNull(search(s, " ")[0].second)
    }

    @Test fun highlightsSurviveDecomposedMarksEmojiAndRtl() {
        val decomposed = "café au lait" // e + combining acute
        val r = search(snap(note("a", decomposed)), "cafe").single().second!!
        assertEquals("cafe\u0301", r.snippet.substring(r.snippetRanges[0].start, r.snippetRanges[0].end))
        val emoji = search(snap(note("e", "start 😀 smile 😀 end")), "smile").single().second!!
        assertEquals("smile", emoji.snippet.substring(emoji.snippetRanges[0].start, emoji.snippetRanges[0].end))
        val rtl = "שלום עולם مرحبا بالعالم"
        val h = search(snap(note("r", rtl, title = "שלום")), "עולם").single().second!!
        assertEquals("עולם", h.snippet.substring(h.snippetRanges[0].start, h.snippetRanges[0].end))
        assertEquals(1, search(snap(note("r", rtl, title = "שלום")), "שלום").single().second!!.titleRanges.size)
        // Arabic harakat do not block a plain match.
        assertEquals(1, search(snap(note("x", "مَرْحَبًا")), "مرحبا").size)
    }

    @Test fun snippetWindowsLongBodiesAtCharacterBoundaries() {
        val body = "x".repeat(300) + " 😀needle😀 " + "y".repeat(300)
        val h = search(snap(note("a", body)), "needle").single().second!!
        assertTrue(h.snippetStartsMidText && h.snippetEndsMidText)
        assertEquals("needle", h.snippet.substring(h.snippetRanges[0].start, h.snippetRanges[0].end))
        assertTrue(h.snippet.length < 200)
        assertFalse(Character.isLowSurrogate(h.snippet.first()))
    }

    @Test fun searchRespectsTheViewAndFindsTitleOnlyHits() {
        val s = snap(note("t", "x", meta = withMeta("trashed", 5L), title = "needle"), note("a", "body", title = "Needle title"))
        assertEquals(listOf("a"), search(s, "needle").map { it.first.id })
        assertEquals(listOf("t"), search(s, "needle", NoteView.Trash).map { it.first.id })
        assertEquals(1, search(s, "needle").single().second!!.titleRanges.size)
    }

    @Test fun searchCanBeCancelled() = runBlocking {
        val s = NotesIndex().update((0 until 2000).map { note("n$it", "z".repeat(2000) + " word$it") })
        val job: Job = launch(kotlinx.coroutines.Dispatchers.Default) { s.search("zzz word") }
        job.cancel()
        job.join()
        assertTrue(job.isCancelled)
    }

    @Test fun twoThousandTwentyKibNotesSearchUnderTheCeiling() {
        val filler = "lorem ipsum dolor sit amet consectetur adipiscing elit ".repeat(20 * 1024 / 55)
        val s = NotesIndex().update((0 until 2000).map { note("n$it", filler + " tail$it", title = "t$it") })
        search(s, "warm up") // JIT
        var best = Long.MAX_VALUE
        repeat(3) {
            val t = System.nanoTime()
            val r = search(s, "ipsum tail1999")
            best = minOf(best, (System.nanoTime() - t) / 1_000_000)
            assertEquals(1, r.size)
        }
        // What one plain pass over the same text costs on this machine now (a busy or throttled one is slow at both).
        val bodies = (0 until 2000).map { StringBuilder(filler).append(" tail$it").toString() }
        var plain = Long.MAX_VALUE
        repeat(4) {
            val t = System.nanoTime()
            assertEquals(1, bodies.count { "tail1999" in it })
            plain = minOf(plain, (System.nanoTime() - t) / 1_000)
        }
        println("search 2000 x 20 KiB: best $best ms, one plain pass $plain us")
        // 98 ms and 17 plain passes on this suite's laptop; the second bound holds when a build has slowed the machine down.
        assertTrue("took $best ms, a plain pass $plain us", best < 150 || best * 1000 < plain * 34)
    }
}
