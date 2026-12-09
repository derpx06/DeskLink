/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile

/**
 * Pairing a computer that has the same name and model as one already paired, that one is not
 * reachable now, and was last seen at the very LAN address the new one is on, is a reinstall or a
 * new identity of the same machine: the old record is dropped, so Home shows one entry, not a dead
 * twin. Name and model alone are not enough (two laptops can both be called "ubuntu"): the shared
 * address is the second signal. A twin that is reachable now is another machine and is never
 * touched. (Decision 18: no migration of anything else.)
 */
object PairingReplacement {
    data class Entry(val id: String, val name: String, val type: String, val paired: Boolean, val reachable: Boolean, val addresses: Set<String> = emptySet())

    /** The ids of paired records [fresh] replaces. */
    fun superseded(fresh: Entry, others: Collection<Entry>): List<String> = others
        .filter { it.id != fresh.id && it.paired && !it.reachable && same(it.name, fresh.name) && sameKind(it.type, fresh.type) && it.addresses.any { a -> a in fresh.addresses } }
        .map { it.id }

    private fun same(a: String, b: String) = a.trim().equals(b.trim(), ignoreCase = true)

    /** Equal, or both handhelds: a tablet once announced itself as a phone (first started in a floating window), so its re-pairing was not matched. */
    fun sameKind(a: String, b: String): Boolean {
        val handheld = setOf("phone", "tablet", "smartphone")
        return a.equals(b, ignoreCase = true) || (a.lowercase() in handheld && b.lowercase() in handheld)
    }
}

/**
 * Computers that were reset or reinstalled: a new identity of the same name and kind proved itself (its own TLS) at an address
 * the paired one was last seen at, while that one was away. Such a computer is not dialled (its old identity is gone and every
 * dial is refused) and says so; any link from its own identity clears it; pairing the new one replaces it
 * ([PairingReplacement.superseded]). Memory only.
 */
object ReinstalledDesks {
    private val marks = java.util.concurrent.ConcurrentHashMap<String, String>()

    /** Marks each of [old] as replaced by [newId]; true when any is new (to be told once). */
    fun mark(old: Collection<String>, newId: String): Boolean = old.map { marks.put(it, newId) != newId }.any { it }

    fun clear(id: String) { marks.remove(id) }

    fun isMarked(id: String) = marks.containsKey(id)

    /** The ids not to dial. */
    fun ids(): Set<String> = marks.keys.toSet()
}
