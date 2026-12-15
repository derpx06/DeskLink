package org.desklink.mobile.webrtc

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Phone sound below Android 10 is refused in words, never streamed as silence (promises audit G1). */
class PhoneSoundSupportTest {
    @Test
    fun phoneSoundNeedsAndroid10() {
        assertFalse(PhoneAudioEngine.supportsPhoneSound(24))
        assertFalse(PhoneAudioEngine.supportsPhoneSound(28))
        assertTrue(PhoneAudioEngine.supportsPhoneSound(29))
        assertTrue(PhoneAudioEngine.supportsPhoneSound(36))
    }
}
