package org.desklink.mobile.plugins.notes.editor

import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.sp
import org.desklink.mobile.plugins.notes.*
import org.junit.Assert.*
import org.junit.Test

/** Notes 2K page options: every look field is a valid `meta.f.*` value, survives merge with an older peer's meta, and styles text. */
class PageLookTest {
    private fun note(meta: NoteMeta) = Note("n1", "T", "b", created = 1, modified = 1, meta = meta)

    @Test fun everyChoiceTheSheetOffersIsAValidMetaValue() {
        var m = NoteMeta.EMPTY
        var ts = 1L
        for (e in PageLook.ICONS) assertNotNull("icon $e", NoteMeta.EMPTY.with("icon", e, ts))
        for (c in PageLook.COVERS) assertNotNull("cover $c", NoteMeta.EMPTY.with("cover", c, ts))
        for (f in PageLook.FONTS) assertNotNull("font $f", NoteMeta.EMPTY.with("font", f, ts))
        assertNotNull(NoteMeta.EMPTY.with("width", PageLook.FULL, ts))
        assertNotNull(NoteMeta.EMPTY.with("small", true, ts))
        for ((k, v) in PageLook().with("icon", "🔥").with("cover", "sky").with("font", "serif").with("width", "full").with("small", true).changes()) { m = m.with(k, v, ts++)!! }
        assertTrue(m.canonical().length < 4096)
    }

    @Test fun theLookReadsBackFromTheNote() {
        var m = NoteMeta.EMPTY
        m = m.with("icon", "🔥", 1)!!.with("cover", "violet", 2)!!.with("font", "mono", 3)!!.with("width", "full", 4)!!.with("small", true, 5)!!
        val n = note(m)
        val look = PageLook.of(n.icon, n.cover, n.font, n.width, n.small)
        assertEquals(PageLook("🔥", "violet", "mono", "full", true), look)
        assertTrue(look.full)
        assertEquals(PageLook(), PageLook.of(null, null, null, null, false))
        assertTrue(PageLook().changes().isEmpty())
    }

    @Test fun anIconCleansBackToNoIconAndALaterWriteWins() {
        val a = NoteMeta.EMPTY.with("icon", "🔥", 10)!!
        val cleared = a.with("icon", "", 11)!!
        assertNull(note(cleared).icon)
        // the same field written on another device at a later time wins the merge, either way round
        val other = NoteMeta.EMPTY.with("icon", "⭐", 12)!!
        assertEquals(NoteMeta.merge(cleared, other).canonical(), NoteMeta.merge(other, cleared).canonical())
        assertEquals("⭐", note(NoteMeta.merge(cleared, other)).icon)
    }

    @Test fun anUnknownCoverOrFontFromAnotherPeerIsKeptAndDrawsAsTheDefault() {
        val m = NoteMeta.EMPTY.with("cover", "peach", 1)!!.with("font", "comic", 2)!!
        assertEquals("peach", note(m).cover)
        val look = PageLook.of(note(m).icon, note(m).cover, note(m).font, note(m).width, note(m).small)
        assertNull(PageLook.coverColour(look.cover, org.desklink.mobile.ui.compose.LightTokens))
        assertSame("an unknown font keeps the base face", FontFamily.Default, look.style(TextStyle(fontFamily = FontFamily.Default, fontSize = 16.sp, lineHeight = 24.sp)).fontFamily)
    }

    @Test fun unknownMetaKeysAndFieldsSurviveALookEdit() {
        val theirs = NoteMeta.EMPTY.with("futureField", 7L, 5)!!.copy(x = mapOf("k" to "v"))
        val merged = NoteMeta.merge(theirs, NoteMeta.EMPTY.with("icon", "🔥", 6)!!)
        assertEquals(7L, merged.f["futureField"]?.first)
        assertEquals("v", merged.x["k"])
        assertEquals("🔥", merged.f["icon"]?.first)
    }

    @Test fun styleChangesFontAndSizeButNotCode() {
        val base = TextStyle(fontSize = 16.sp, lineHeight = 24.sp)
        assertEquals(FontFamily.Serif, PageLook(font = "serif").style(base).fontFamily)
        assertNotEquals(FontFamily.Serif, PageLook(font = "serif").style(base, code = true).fontFamily)
        assertEquals(14.sp, PageLook(small = true).style(base).fontSize)
        assertEquals(28.sp, PageLook(small = true).style(TextStyle(fontSize = 28.sp, lineHeight = 36.sp)).fontSize)
        assertEquals(base, PageLook().style(base))
    }
}
