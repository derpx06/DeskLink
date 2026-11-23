/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.helpers

import android.text.format.DateUtils

/** How long ago something happened, in the words the app uses everywhere. */
object TimeWords {
    /**
     * "3 minutes ago", "Yesterday", ...; [justNow] for under a minute (and for a clock a little ahead), where the system's own
     * words say "0 minutes ago".
     */
    fun ago(time: Long, now: Long, justNow: String): String =
        if (now - time < DateUtils.MINUTE_IN_MILLIS) justNow
        else DateUtils.getRelativeTimeSpanString(time, now, DateUtils.MINUTE_IN_MILLIS).toString()
}
