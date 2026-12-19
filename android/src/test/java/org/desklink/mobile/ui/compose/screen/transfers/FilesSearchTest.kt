/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.compose.screen.transfers

import org.desklink.mobile.plugins.share.TransferRecord
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class FilesSearchTest {
    private fun file(id: String, name: String, time: Long = 1000L) =
        TransferRecord(id, "d1", "desk", name, 10L, false, time, "file:///$id", null)

    private val files = listOf(
        file("1", "Report-final.pdf"), file("2", "holiday.JPG"), file("3", "report notes.txt"), file("4", "backup.zip"),
    )

    @Test fun aBlankQueryKeepsEveryFile() {
        assertEquals(4, FilesView.of(files, FileFilter.ALL, 99, "").matching)
        assertEquals(4, FilesView.of(files, FileFilter.ALL, 99, "   ").matching)
    }

    @Test fun caseDoesNotMatter() {
        assertTrue(nameMatches("holiday.JPG", "HOLIDAY"))
        assertTrue(nameMatches("holiday.JPG", "jpg"))
    }

    @Test fun everyWordMustAppearInAnyOrder() {
        assertTrue(nameMatches("Report-final.pdf", "pdf report"))
        assertFalse(nameMatches("Report-final.pdf", "report zip"))
    }

    @Test fun theChipAndTheSearchNarrowTogether() {
        // "report" alone finds two; under Documents (PDF and text) both stay, under Images none do.
        assertEquals(2, FilesView.of(files, FileFilter.ALL, 99, "report").matching)
        assertEquals(2, FilesView.of(files, FileFilter.DOCUMENTS, 99, "report").matching)
        assertEquals(0, FilesView.of(files, FileFilter.IMAGES, 99, "report").matching)
        assertEquals(1, FilesView.of(files, FileFilter.IMAGES, 99, "holiday").matching)
    }

    @Test fun theLimitCountsOnlyMatches() {
        val view = FilesView.of(files, FileFilter.ALL, 1, "report")
        assertEquals(2, view.matching) // "Show all 2" stays right
        assertEquals(1, view.groups.sumOf { it.second.size })
    }
}
