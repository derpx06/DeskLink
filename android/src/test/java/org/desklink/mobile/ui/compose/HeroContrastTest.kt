package org.desklink.mobile.ui.compose

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import androidx.compose.ui.graphics.luminance
import androidx.test.ext.junit.runners.AndroidJUnit4
import org.desklink.mobile.ui.compose.components.heroStops
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/** White text on the hero card's gradient reads at 4.5:1 or better on both stops, for every accent in both themes (green was about 2:1 at a fixed brightness). */
@RunWith(AndroidJUnit4::class)
class HeroContrastTest {
    private fun ratio(fg: Color, bg: Color): Double {
        val a = fg.compositeOver(bg).luminance() + 0.05
        val b = bg.luminance() + 0.05
        return maxOf(a, b) / minOf(a, b)
    }

    @Test
    fun whiteTextOnTheHeroCardReadsForEveryAccent() {
        for (a in AccentTheme.entries) for ((theme, t) in listOf("dark" to DarkTokens.copy(accent = a.dark), "light" to LightTokens.copy(accent = a.light))) {
            val (top, bottom) = t.heroStops()
            for ((stop, c) in listOf("top" to top, "bottom" to bottom)) {
                val r = ratio(Color.White, c)
                assertTrue("${a.key} $theme hero $stop is ${"%.2f".format(r)}:1, needs 4.5", r >= 4.5)
            }
        }
    }
}
