/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import org.desklink.mobile.plugins.notes.Note

/** Blob GC (notes-att-v1 section 7): device-local; a blob goes [GRACE_MS] after the last live reference vanished. */
object AttGc {
    const val FRESH_MS = 10L * 60 * 1000
    const val GRACE_MS = 7L * 24 * 3600 * 1000

    /** Hashes a live note (trashed included, tombstones excluded) holds as live manifest entries. */
    fun referenced(notes: Collection<Note>): Set<String> = notes.filter { !it.deleted }.flatMapTo(HashSet()) { AttManifest.live(it.meta).keys }

    /**
     * [delete]: unreferenced for [GRACE_MS] and not [busy]. [orphanedAt]: the new record (a hash that is still unreferenced
     * keeps its time, a new orphan is stamped [now], a referenced or gone one is dropped).
     */
    class Plan(val delete: List<String>, val orphanedAt: Map<String, Long>)

    fun plan(referenced: Set<String>, held: Collection<String>, orphanedAt: Map<String, Long>, busy: Set<String>, now: Long, immediate: Boolean = false): Plan {
        val delete = mutableListOf<String>()
        val record = HashMap<String, Long>()
        for (h in held) {
            if (h in referenced) continue
            val since = orphanedAt[h] ?: now
            if (h !in busy && (immediate || now - since >= GRACE_MS)) delete += h else record[h] = since
        }
        return Plan(delete, record)
    }
}
