/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.ui.shots

import org.desklink.mobile.QrShow
import org.desklink.mobile.QrShower
import org.desklink.mobile.plugins.permissions.PeerKind
import org.desklink.mobile.ui.compose.model.device.DeviceConnection
import org.desklink.mobile.ui.compose.screen.devices.YourDevice
import org.desklink.mobile.ui.compose.screen.devices.YourDevicesScreen
import org.desklink.mobile.ui.compose.screen.pairing.ConnectOfferDialog
import org.desklink.mobile.ui.compose.screen.pairing.ShowCodeScreen
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** Phase 4: the screen that shows a pairing code, the "Connect to <name>?" prompt and "Your devices". Images in `~/.cache/android-ui/shots/`. */
abstract class PairingEqualsShots : ShotTest() {
    private val code = QrShower.matrix(QrShow("0123456789abcdef0123456789abcdef", ByteArray(32) { 3 }).uri(listOf("192.168.1.9"), 1716))

    @Test fun showCode() = shoot("pe-show-code") { ShowCodeScreen(code, "Pixel 9", onNewCode = {}, onClose = {}) }

    @Test fun showCodeAsking() = shoot("pe-show-code-asking") { ShowCodeScreen(code, "Pixel 9", onNewCode = {}, onClose = {}, asking = "arch-desk") }

    @Test fun connectOffer() = shoot("pe-connect-offer") {
        ShowCodeScreen(null, "Pixel 9", onNewCode = {}, onClose = {})
        ConnectOfferDialog("Pixel 8", "arch-desk", onConnect = {}, onDecline = {})
    }

    private val devices = listOf(
        YourDevice("a", "arch-desk", PeerKind.DESKTOP, DeviceConnection.LOCAL, 8, 9, 14, emptyList(), introducible = true),
        YourDevice("b", "Pixel 8", PeerKind.PHONE, DeviceConnection.AWAY, 41, 6, 14, listOf("keepAwake", "unlock", "terminals"), introducible = true),
        YourDevice("c", "Galaxy Tab", PeerKind.PHONE, DeviceConnection.OFFLINE, null, 0, 14, listOf("keepAwake", "unlock", "terminals"), introducible = false),
    )

    @Test fun yourDevices() = shoot("pe-your-devices") { YourDevicesScreen(devices, onBack = {}, onOffer = {}) }

    @Test fun yourDevicesEmpty() = shoot("pe-your-devices-empty") { YourDevicesScreen(emptyList(), onBack = {}, onOffer = {}) }
}

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w360dp-h780dp-xhdpi")
class PhonePairingEqualsShots : PairingEqualsShots() { override val form = "phone" }

@RunWith(RobolectricTestRunner::class) @GraphicsMode(GraphicsMode.Mode.NATIVE) @Config(sdk = [34], qualifiers = "w840dp-h1100dp-xhdpi")
class TabletPairingEqualsShots : PairingEqualsShots() { override val form = "tablet" }
