/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.introduce

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class IntroductionExpiryTest {
    private fun offer(at: Long) = Offer("i", "to", "n", "fp", "nonce$at", at)

    @Test fun noOffersNoTimer() = assertNull(Introduce.nextExpiryInMs(emptyList(), 0))

    @Test fun theTimerIsForTheOldestOffer() {
        // received at 0 and 60 s; now 30 s: the first is due in 90 s, not the second's 150 s
        assertEquals(90_001L, Introduce.nextExpiryInMs(listOf(offer(60_000), offer(0)), 30_000))
    }

    @Test fun anOverdueOfferIsDueAtOnce() = assertEquals(1L, Introduce.nextExpiryInMs(listOf(offer(0)), 500_000))
}
