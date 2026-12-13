/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.webrtc.terminal

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class TerminalPublicTest {
    @Test
    fun sharingIsAskedForAndReadBack() {
        val ask = TerminalControl(TerminalAction.PUBLISH, "phone", 1, 2, terminalId = "7", public = true)
        val json = String(ask.toJson())
        assertTrue(json, json.contains("\"action\":\"publish\"") && json.endsWith("\"public\":true}"))

        val listed = ask.copy(
            action = TerminalAction.SESSIONS,
            public = null,
            sessions = listOf(TerminalSessionInfo("7", "bash", 24, 80, public = true, mine = true)),
        )
        val back = TerminalControl.fromJson(listed.toJson()).sessions!!.single()
        assertEquals(true to true, back.public to back.mine)
    }
}
