/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import androidx.test.core.app.ApplicationProvider
import androidx.preference.PreferenceManager
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class NotesViewsTest {
    private val context get() = ApplicationProvider.getApplicationContext<android.content.Context>()

    @Test fun keysRoundTripForEverySmartViewAndTags() {
        for (v in NotesViews.smart + NoteView.Tag("work/x")) assertEquals(v, NotesViews.parse(NotesViews.key(v)))
        assertEquals("damaged values read as All", NoteView.All, NotesViews.parse("bogus"))
        assertEquals(NoteView.All, NotesViews.parse("tag:"))
        assertEquals(NoteView.All, NotesViews.parse(null))
    }

    @Test fun viewAndSortAreRememberedPerDeviceButNotTheQuery() {
        assertEquals(NotesViewState(), NotesViewState.load(context))
        NotesViewState(NoteView.Tag("a"), NoteSort(SortKey.TITLE, true), "secret").save(context)
        val back = NotesViewState.load(context)
        assertEquals(NotesViewState(NoteView.Tag("a"), NoteSort(SortKey.TITLE, true)), back)
        assertEquals("", back.query)
        assertFalse("the search text is never written", PreferenceManager.getDefaultSharedPreferences(context).all.values.any { it == "secret" })
    }

    @Test fun anUnknownStoredSortFallsBackToModified() {
        PreferenceManager.getDefaultSharedPreferences(context).edit().putString("notes_sort", "nonsense").commit()
        assertEquals(SortKey.MODIFIED, NotesViewState.load(context).sort.key)
    }
}
