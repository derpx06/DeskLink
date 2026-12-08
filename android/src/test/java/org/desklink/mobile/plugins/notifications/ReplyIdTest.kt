/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notifications

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class ReplyIdTest {
    /** The id the desk holds for a card must survive a re-post and a new plugin instance (NOTIF-3a). */
    @Test
    fun aKeyAlwaysHasTheSameReplyId() {
        assertEquals(RepliableNotification.idFor("0|com.chat|1|null|10"), RepliableNotification.idFor("0|com.chat|1|null|10"))
        assertNotEquals(RepliableNotification.idFor("a"), RepliableNotification.idFor("b"))
    }
}
