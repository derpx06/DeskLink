/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import org.desklink.mobile.ui.compose.screen.home.HomeActions
import org.desklink.mobile.ui.compose.screen.home.HomeMedia
import org.desklink.mobile.ui.compose.screen.home.NowPlayingOverlay
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The full "Now playing on <computer>" route at the usual forms, with a cover and without. */
abstract class NowPlayingShots : ShotTest() {
    private val noop = HomeActions({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {})
    private fun cover(): ImageBitmap {
        val b = android.graphics.Bitmap.createBitmap(300, 300, android.graphics.Bitmap.Config.ARGB_8888)
        android.graphics.Canvas(b).drawColor(0xFFC0392B.toInt())
        return b.asImageBitmap()
    }
    private fun media(art: ImageBitmap?, long: Boolean = false) = HomeMedia(
        player = "Chrome", players = listOf("Chrome"), title = if (long) "A very long track title that goes on and on and on" else "Lo-fi beats to code to",
        artist = "Chillhop", playing = true, pending = false, canPlayPause = true, canNext = true, canPrevious = true, canSeek = true,
        lengthMs = 200_000, positionMs = 60_000, positionAt = 0, reportedPlaying = false, volume = 60, art = art, desk = "manas-82xf",
        subtitleFallback = "On manas-82xf", vibrant = 0xFFC0392B.toInt(),
    )

    @Test fun withCover() = shoot("np-cover") { NowPlayingOverlay(media(cover()), noop, remember { mutableStateOf(null) }, true) {} }
    @Test fun noCover() = shoot("np-nocover") { NowPlayingOverlay(media(null, long = true), noop, remember { mutableStateOf(null) }, true) {} }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w320dp-h640dp-xhdpi")
class Sw320NowPlaying : NowPlayingShots() { override val form = "sw320" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w600dp-h960dp-mdpi")
class Sw600NowPlaying : NowPlayingShots() { override val form = "sw600" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w840dp-h900dp-mdpi")
class Sw840NowPlaying : NowPlayingShots() { override val form = "sw840" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w1280dp-h800dp-land-mdpi")
class TabletLandNowPlaying : NowPlayingShots() { override val form = "tabland" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w700dp-h340dp-land-xhdpi")
class LandNowPlaying : NowPlayingShots() { override val form = "land" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h800dp-xhdpi")
class Font2NowPlaying : NowPlayingShots() {
    override val form = "font2"
    @Before fun fontScale() = RuntimeEnvironment.setFontScale(2.0f)
}
