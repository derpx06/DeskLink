/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.folders

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** P6 (docs/ANY-TO-ANY.md section 9): the desk's `bucket_vv.json` cases, old/new interop, and convergence through the hub. */
class BucketVvTest {
    private val f = JSONObject(javaClass.getResourceAsStream("/shared/bucket_vv.json")!!.bufferedReader().readText())
    private val ids = Ids(f.getString("desk"), f.getString("peer"))
    private fun cases(key: String) = f.getJSONArray(key).let { a -> (0 until a.length()).map { a.getJSONObject(it) } }
    private fun vv(o: JSONObject) = BucketVvWire.parseMap(o)!!

    @Test fun read() = cases("read").forEach { c ->
        val got = BucketVvWire.read(c.getJSONObject("wire"), vv(c.getJSONObject("known")), ids)
        assertEquals(c.getString("name"), vv(c.getJSONObject("vv2")), got)
    }

    @Test fun write() = cases("write").forEach { c ->
        val got = BucketVvWire.put(JSONObject(), vv(c.getJSONObject("vv2")), ids, c.getBoolean("modern"))
        val want = c.getJSONObject("wire")
        assertEquals(want.has("vv"), got.has("vv"))
        want.optJSONObject("vv")?.let { assertEquals(it.getLong("desk"), got.getJSONObject("vv").getLong("desk")); assertEquals(it.getLong("phone"), got.getJSONObject("vv").getLong("phone")) }
        assertEquals(c.getString("name"), vv(want.getJSONObject("vv2")), vv(got.getJSONObject("vv2")))
    }

    @Test fun migrate() = cases("migrate").forEach { c ->
        val once = Vv.migrated(vv(c.getJSONObject("input")), ids)
        assertEquals(c.getString("name"), vv(c.getJSONObject("output")), once)
        assertEquals("idempotent", once, Vv.migrated(once, ids))
    }

    @Test fun compare() = cases("compare").forEach { c ->
        val a = vv(c.getJSONObject("a")); val b = vv(c.getJSONObject("b"))
        val r = when { a == b -> "equal"; a.dominates(b) -> "dominates"; b.dominates(a) -> "dominated"; else -> "concurrent" }
        assertEquals(c.getString("name"), c.getString("result"), r)
    }

    @Test fun winner() = cases("winner").forEach { c ->
        // The phone's plan for a concurrent edit by both: it takes the desk's version under max(a, b) with the desk id bumped.
        val ours = Entry(1, 1, "mine", false, vv(c.getJSONObject("ours")))
        val theirs = Entry(1, 1, "desk's", false, vv(c.getJSONObject("theirs")))
        val steps = FolderSync.plan(Side.PHONE, mapOf("a" to ours), mapOf("a" to theirs), "Phone", ids)
        assertTrue(steps.any { it is Step.Rename })
        val taken = steps.filterIsInstance<Step.Download>().single()
        assertEquals(vv(c.getJSONObject("taken_vv")), taken.entry.vv)
    }

    @Test fun theIdentityCapsCarryTheCapAndTheDeskDerivedSet() {
        val caps = org.desklink.mobile.protocol.desklinkv9.Caps.local(setOf("desklink.notes", "desklink.screen.request"), setOf("desklink.notes"))
        assertTrue(caps.containsAll(setOf("bucket.vv2", "notes", "screen.share", "screen.view", "terminal.client")))
        assertFalse("a phone never has the desktop's halves", caps.any { it == "terminal.host" || it == "glide.send" })
    }

    @Test fun boundsIgnoreAnEntry() {
        val many = JSONObject().also { j -> (0..16).forEach { j.put("d$it", 1) } }
        assertNull(BucketVvWire.parseMap(many))
        assertNull(BucketVvWire.parseMap(JSONObject().put("x".repeat(65), 1)))
        assertNull(BucketVvWire.parseMap(JSONObject().put("", 1)))
        assertNull(BucketVvWire.parseMap(JSONObject().put("a", -1)))
        assertEquals(Vv(mapOf("a" to 1L)), BucketVvWire.parseMap(JSONObject().put("a", 1).put("b", 0)))
    }

    @Test fun anOldDeskRoundTripIsNoConflict() {
        // The phone sends both forms to a peer with no caps; an old desk returns the legacy form of what it was sent.
        val ours = Vv(mapOf("desk-1" to 2L, "phone-1" to 3L))
        val sent = BucketVvWire.put(JSONObject(), ours, ids, modern = false)
        val back = JSONObject().put("vv", sent.getJSONObject("vv"))
        assertEquals(ours, BucketVvWire.read(back, ours, ids))
        // A new desk that sends only vv2.
        assertFalse(BucketVvWire.put(JSONObject(), ours, ids, modern = true).has("vv"))
    }

    @Test fun aStoredBookMigratesOnceAndNeverTwice() {
        val stored = JSONObject().put("desk", 3).put("phone", 2)
        val once = BucketVvWire.parseLegacyStored(stored, ids)!!
        assertEquals(Vv(mapOf("desk-1" to 3L, "phone-1" to 2L)), once)
        assertEquals(once, Vv.migrated(once, ids))
        // Other keys are left alone.
        val other = JSONObject().put("tablet-1", 4)
        assertEquals(Vv(mapOf("tablet-1" to 4L)), BucketVvWire.parseLegacyStored(other, ids))
    }

    // ---- convergence through the hub ------------------------------------------------------------------------

    private class Dev(val id: String, val side: Side) {
        val files = sortedMapOf<String, String>()
        val book = HashMap<String, Entry>()
        var clock = 1L
        var online = true
        fun scan() = FolderSync.applyScan(side, book, files.mapValues { Stat(it.value.length.toLong(), clock++) }, { files[it] }, 1_000_000L, ids = if (side == Side.DESK) Ids(id, "-") else Ids("hub", id))
        fun edit(path: String, text: String) { files[path] = text; scan() }
        fun delete(path: String) { files.remove(path); scan() }
    }

    /** One hub/spoke pair sync, both sides planning on the other's manifest, as the apps do. */
    private fun sync(hub: Dev, spoke: Dev) {
        val ids = Ids(hub.id, spoke.id)
        fun apply(me: Dev, other: Dev, steps: List<Step>) {
            for (s in steps) when (s) {
                is Step.Take -> me.book[s.path] = s.entry
                is Step.Bump -> me.book[s.path] = me.book[s.path]!!.copy(vv = s.vv)
                is Step.Delete -> { me.files.remove(s.path); me.book[s.path] = s.entry }
                is Step.Download -> { me.files[s.path] = other.files[s.path] ?: ""; me.book[s.path] = s.entry }
                is Step.Move -> { me.files.remove(s.from); me.book[s.from] = s.tombstone; me.files[s.to] = other.files[s.to] ?: ""; me.book[s.to] = s.entry }
                is Step.Copy -> { me.files[s.to] = other.files[s.to] ?: ""; me.book[s.to] = s.entry }
                is Step.Rename -> { me.files[s.to] = me.files.remove(s.from)!! }
                is Step.Conflict -> Unit
            }
        }
        val spokeSteps = FolderSync.plan(Side.PHONE, spoke.book, hub.book, "Spoke ${spoke.id}", ids)
        // The renamed copy is a new file of the spoke's: scan it in before anything else reads it.
        val renamed = spokeSteps.filterIsInstance<Step.Rename>()
        apply(spoke, hub, spokeSteps)
        if (renamed.isNotEmpty()) spoke.scan()
        // Downloads in `apply` read the other side's files by path; a moved path is read from the hub as it is now.
        val hubSteps = FolderSync.plan(Side.DESK, hub.book, spoke.book, "x", ids)
        apply(hub, spoke, hubSteps)
        hub.scan()
        spoke.scan()
    }

    private fun converge(hub: Dev, spokes: List<Dev>) = repeat(4) { spokes.filter { it.online }.forEach { sync(hub, it) } }

    private fun assertConverged(devs: List<Dev>) {
        val live = devs.map { d -> d.book.filterValues { !it.deleted }.keys.toSortedSet() }
        devs.forEach { assertEquals(it.id, devs[0].files, it.files) }
        live.forEach { assertEquals(live[0], it) }
    }

    @Test fun threeDevicesConcurrentEditsConverge() {
        val hub = Dev("hub", Side.DESK); val a = Dev("phone-1", Side.PHONE); val b = Dev("tablet-1", Side.PHONE)
        a.edit("f.txt", "one"); converge(hub, listOf(a, b))
        assertEquals("one", b.files["f.txt"])
        a.edit("f.txt", "from a"); b.edit("f.txt", "from b")
        converge(hub, listOf(a, b))
        assertConverged(listOf(hub, a, b))
        val texts = hub.files.values.toSet()
        assertTrue(texts.containsAll(setOf("from a", "from b")))
        // Quiet afterwards: another round changes nothing.
        val before = hub.files.toMap(); converge(hub, listOf(a, b)); assertEquals(before, hub.files)
    }

    @Test fun fourDevicesOneOfflineAndATombstone() {
        val hub = Dev("hub", Side.DESK); val a = Dev("phone-1", Side.PHONE); val b = Dev("tablet-1", Side.PHONE); val c = Dev("laptop-1", Side.PHONE)
        a.edit("keep.txt", "k"); a.edit("gone.txt", "g"); converge(hub, listOf(a, b, c))
        assertConverged(listOf(hub, a, b, c))
        c.online = false
        b.delete("gone.txt"); a.edit("keep.txt", "k from a"); hub.edit("new.txt", "n")
        converge(hub, listOf(a, b, c))
        c.online = true
        c.edit("keep.txt", "k from c")   // concurrent with a's edit, made while offline
        converge(hub, listOf(a, b, c))
        assertConverged(listOf(hub, a, b, c))
        assertFalse("tombstone reached everyone", hub.files.containsKey("gone.txt"))
        assertTrue(hub.files.values.containsAll(listOf("k from a", "k from c", "n")))
    }
}
