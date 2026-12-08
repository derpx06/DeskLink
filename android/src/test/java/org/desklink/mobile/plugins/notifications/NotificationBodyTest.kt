/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notifications

import org.junit.Assert.assertFalse
import org.junit.Test

class NotificationBodyTest {
    /** The desk reads neither (state.rs): they only spent the packet's budget. Group chats still go as title "group", text "sender: message". */
    @Test
    fun theNotificationCarriesNoConversationOrGroupName() {
        val plugin = java.io.File("src/main/java/org/desklink/mobile/plugins/notifications/NotificationsPlugin.kt").readText()
        assertFalse(plugin.contains("np[\"conversation\"]"))
        assertFalse(plugin.contains("np[\"groupName\"]"))
    }
}
