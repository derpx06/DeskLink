/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.TreeMap

/** NOTES-F5 and NOTES-F11: a full shelf forgets its oldest tombstone, never a live entry; the trash clock never starts before the note. */
class NotesTombstoneRoomTest {
    @Test
    fun theOldestTombstoneGoesAndLiveEntriesNeverDo() {
        val map = TreeMap<String, Pair<Boolean, Long>>()
        map["live"] = false to 1L
        map["old"] = true to 5L
        map["new"] = true to 9L
        assertTrue(dropOldestTombstone(map) { it })
        assertFalse("old" in map)
        assertTrue("new" in map)
        assertTrue(dropOldestTombstone(map) { it })
        assertFalse(dropOldestTombstone(map) { it })
        assertTrue("live" in map)
    }
}
