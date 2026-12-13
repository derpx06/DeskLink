package org.desklink.mobile.ui

import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.File

/** A tablet is never called a phone by its own override strings, and each override still has its original. */
class TabletWordsTest {
    private val res = File("src/main/res")
    private fun strings(dir: String) = File(res, dir).listFiles().orEmpty().filter { it.name.startsWith("strings") }
        .flatMap { Regex("""<string name="([^"]+)"[^>]*>(.*?)</string>""", RegexOption.DOT_MATCHES_ALL).findAll(it.readText()).toList() }
        .associate { it.groupValues[1] to it.groupValues[2] }

    @Test
    fun theTabletWordsReplaceExistingOnesAndKeepTheirArguments() {
        val base = strings("values")
        val tablet = strings("values-sw600dp")
        assertEquals(true, tablet.isNotEmpty())
        val args = Regex("""%\d\$[sd]""")
        for ((name, text) in tablet) {
            assertEquals(name, args.findAll(base.getValue(name)).map { it.value }.toList(), args.findAll(text).map { it.value }.toList())
            assertEquals("$name still says phone", false, Regex("""\b[Pp]hone\b""").containsMatchIn(text))
        }
    }
}
