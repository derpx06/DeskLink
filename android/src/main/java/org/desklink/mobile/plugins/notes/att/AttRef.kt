/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes.att

import org.desklink.mobile.plugins.notes.AttLimits
import org.desklink.mobile.plugins.notes.NoteMeta

/**
 * A body line that points at an attachment (notes-att-v1 section 2): `![name](desklink-attachment:<sha256>)` for an image,
 * `[name](desklink-attachment:<sha256>)` for anything else. Strict, so [line] gives back exactly what [parse] read: a line
 * that does not match (uppercase hex, extra text, an unknown escape) is not a reference and stays an ordinary paragraph.
 */
data class AttRef(val image: Boolean, val name: String, val hash: String) {
    fun line(): String = (if (image) "!" else "") + "[" + escape(name) + "](" + SCHEME + hash + ")"

    companion object {
        const val SCHEME = "desklink-attachment:"
        private val LINE = Regex("^(!?)\\[((?:[^\\\\\\[\\]\\n]|\\\\[\\\\\\[\\]])*)]\\(desklink-attachment:([0-9a-f]{64})\\)$")

        fun parse(line: String): AttRef? {
            val m = LINE.matchEntire(line) ?: return null
            return AttRef(m.groupValues[1] == "!", unescape(m.groupValues[2]), m.groupValues[3])
        }

        /** [body] with [lines] at its end; with [replacing], the first of them stands where that attachment was. */
        fun placed(body: String, lines: List<String>, replacing: String? = null): String {
            val old = body.split('\n')
            val at = if (replacing == null || lines.isEmpty()) -1 else old.indexOfFirst { parse(it)?.hash == replacing }
            if (at < 0) return (listOf(body).filter { it.isNotEmpty() } + lines).joinToString("\n")
            return (old.take(at) + lines + old.drop(at + 1)).joinToString("\n")
        }

        /** Every reference line of [body], in order. */
        fun all(body: String): List<AttRef> = body.split('\n').mapNotNull(::parse)

        fun escape(name: String): String = name.replace('\n', ' ').replace("\r", "").replace("\\", "\\\\").replace("[", "\\[").replace("]", "\\]")

        private fun unescape(s: String): String {
            val sb = StringBuilder()
            var i = 0
            while (i < s.length) {
                if (s[i] == '\\' && i + 1 < s.length) { sb.append(s[i + 1]); i += 2 } else { sb.append(s[i]); i++ }
            }
            return sb.toString()
        }

        /** The line for a manifest [entry] of [hash]: an image when its MIME says so. */
        fun forEntry(hash: String, entry: Map<String, Any?>, name: String = entry["n"] as? String ?: ""): AttRef =
            AttRef(AttLimits.kind(entry["m"] as? String ?: "") == AttLimits.Kind.IMAGE, name, hash)
    }
}

/** The manifest of notes-att-v1 section 3: entries are never removed on the wire; a removal is the `rm_<29 hex>` field. */
object AttManifest {
    fun tombField(hash: String) = "rm_" + hash.take(29)

    fun isLive(meta: NoteMeta, hash: String) = hash in meta.att && (meta.f[tombField(hash)]?.first ?: 0L) == 0L

    /** The live entries, in hash order. */
    fun live(meta: NoteMeta): Map<String, Map<String, Any?>> = meta.att.filterKeys { isLive(meta, it) }

    fun liveSizes(meta: NoteMeta): List<Long> = live(meta).values.map { (it["s"] as? Long) ?: 0L }

    /** Why [add] would be refused: `full` (20 live, 300 MiB, or the 4096 byte meta cap), or null when it fits. */
    fun refusal(meta: NoteMeta, hash: String, entry: Map<String, Any?>, now: Long = 0): String? {
        if (isLive(meta, hash)) return null
        return if (add(meta, hash, entry, now) == null) "full" else null
    }

    /** [meta] with the entry added (or brought back); null when it does not fit the note's limits. */
    fun add(meta: NoteMeta, hash: String, entry: Map<String, Any?>, now: Long): NoteMeta? {
        if (isLive(meta, hash)) return meta
        val sizes = liveSizes(meta) + ((entry["s"] as? Long) ?: return null)
        if (!AttLimits.noteFits(sizes)) return null
        var m = meta.withAttachment(hash, entry) ?: return null
        if (meta.f[tombField(hash)]?.first == 1L) m = m.with(tombField(hash), 0L, now) ?: return null
        return m
    }

    /** [meta] with [hash] removed; null when it was not live or the field does not fit. */
    fun remove(meta: NoteMeta, hash: String, now: Long): NoteMeta? = if (!isLive(meta, hash)) null else meta.with(tombField(hash), 1L, now)

    /** [to] with every live entry of [from] added (a copy of a note shares the blobs: they are named by their hash). Stops at the note's limits. */
    fun carry(from: NoteMeta, to: NoteMeta): NoteMeta {
        var m = to
        for ((h, e) in live(from)) m = m.withAttachment(h, e) ?: break
        return m
    }
}
