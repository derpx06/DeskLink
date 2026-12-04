/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.home.AllActionsScreen
import org.desklink.mobile.ui.compose.screen.home.ComputerRow
import org.desklink.mobile.ui.compose.screen.home.HomeActions
import org.desklink.mobile.ui.compose.screen.home.HomeState
import org.desklink.mobile.ui.compose.screen.home.PaletteScreen
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** "All actions" in a floating 420x640 window (the list scrolls, the last row clears the edge), plus a search with results and with none. */
abstract class AllActionsShots : ShotTest() {
    private val noop = HomeActions({}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {}, {})
    private fun home() = HomeState("d1", "manas-82xf", DeviceConnection.LOCAL, listOf(ComputerRow("d1", "manas-82xf", DeviceConnection.LOCAL))).copy(rttMs = 9)

    @Test fun list() = shoot("aa-list") { AllActionsScreen(home(), noop, onBack = {}) }
    @Test fun results() = shoot("aa-results") { PaletteScreen(home(), noop, onClose = {}, onSendLink = {}, initialQuery = "send", all = true, focusSearch = false) }
    @Test fun empty() = shoot("aa-empty") { PaletteScreen(home(), noop, onClose = {}, onSendLink = {}, initialQuery = "zzzqq", all = true, focusSearch = false) }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w420dp-h640dp-xxhdpi")
class Floating420AllActionsShots : AllActionsShots() { override val form = "f420" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w840dp-h1000dp-mdpi")
class Sw840AllActionsShots : AllActionsShots() { override val form = "sw840" }
