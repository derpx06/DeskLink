/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile

import org.desklink.mobile.PairingReplacement.Entry
import org.junit.Assert.assertEquals
import org.junit.Test

class PairingReplacementTest {
    private val fresh = Entry("new", "Work Laptop", "laptop", paired = true, reachable = true, addresses = setOf("192.168.1.20"))
    private fun old(id: String = "old", name: String = "Work Laptop", type: String = "laptop", paired: Boolean = true, reachable: Boolean = false, vararg hosts: String = arrayOf("192.168.1.20")) =
        Entry(id, name, type, paired, reachable, hosts.toSet())

    @Test
    fun anOfflinePairedRecordWithTheSameNameAndModelIsReplaced() {
        val old = old(name = " work laptop ")
        assertEquals(listOf("old"), PairingReplacement.superseded(fresh, listOf(old, fresh)))
    }

    @Test
    fun aReachableTwinIsAnotherMachineAndStays() {
        assertEquals(emptyList<String>(), PairingReplacement.superseded(fresh, listOf(old(id = "twin", reachable = true))))
    }

    @Test
    fun otherNamesModelsAndUnpairedRecordsAreLeftAlone() {
        val others = listOf(
            old(id = "a", name = "Home Laptop"),
            old(id = "b", type = "desktop"),
            old(id = "c", paired = false),
        )
        assertEquals(emptyList<String>(), PairingReplacement.superseded(fresh, others))
    }

    @Test
    fun severalStaleTwinsAreAllReplaced() {
        val others = listOf(
            old(id = "o1"),
            old(id = "o2"),
        )
        assertEquals(listOf("o1", "o2"), PairingReplacement.superseded(fresh, others))
    }

    /** Two laptops that both use the default hostname are not the same machine without a shared address. */
    @Test
    fun twoMachinesWithTheSameDefaultNameAtDifferentAddressesAreBothKept() {
        assertEquals(emptyList<String>(), PairingReplacement.superseded(fresh, listOf(old(hosts = arrayOf("192.168.1.99")))))
        assertEquals(emptyList<String>(), PairingReplacement.superseded(fresh, listOf(old(hosts = emptyArray()))))
        assertEquals(emptyList<String>(), PairingReplacement.superseded(fresh.copy(addresses = emptySet()), listOf(old())))
    }

    @Test
    fun oneSharedAddressAmongSeveralIsEnough() {
        assertEquals(listOf("old"), PairingReplacement.superseded(fresh, listOf(old(hosts = arrayOf("10.0.0.5", "192.168.1.20")))))
    }

    /** A tablet recorded as a phone (it first started in a floating window) and paired again as a tablet is the same device. */
    @Test
    fun aPhoneAndATabletOfOneNameAreOneKindButAComputerIsNot() {
        val tablet = Entry("new", "Pad 7", "tablet", paired = true, reachable = true, addresses = setOf("192.168.1.11"))
        val asPhone = Entry("old", "Pad 7", "phone", paired = true, reachable = false, addresses = setOf("192.168.1.11"))
        assertEquals(listOf("old"), PairingReplacement.superseded(tablet, listOf(asPhone)))
        assertEquals(emptyList<String>(), PairingReplacement.superseded(tablet, listOf(asPhone.copy(type = "laptop"))))
    }

    /** A computer marked reset or reinstalled is told once, not dialled, and cleared by its own identity. */
    @Test
    fun aReinstalledDeskIsToldOnceNotDialledAndClearedByItsOwnLink() {
        org.junit.Assert.assertTrue(ReinstalledDesks.mark(listOf("old-desk"), "new-desk"))
        org.junit.Assert.assertFalse("told once", ReinstalledDesks.mark(listOf("old-desk"), "new-desk"))
        org.junit.Assert.assertTrue("old-desk" in ReinstalledDesks.ids())
        ReinstalledDesks.clear("old-desk")
        org.junit.Assert.assertFalse(ReinstalledDesks.isMarked("old-desk"))
    }
}
