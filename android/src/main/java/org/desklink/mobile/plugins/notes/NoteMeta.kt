/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.notes

import org.json.JSONArray
import org.json.JSONObject
import java.security.MessageDigest
import java.util.TreeMap

/**
 * JSON values as the notes meta handles them: null never, Boolean, Long, String, List and a byte-ordered Map. Wire form
 * and canonical form: docs/protocol/notes-meta-v1.md section 4 (not `JSONObject.toString`: Android escapes `/`).
 */
internal object Jv {
    private val BYTE_ORDER = Comparator<String> { a, b -> Shelf.compareBytes(a, b) }
    private const val MAX_INT = 1L shl 53

    fun map(): TreeMap<String, Any?> = TreeMap(BYTE_ORDER)

    /** [v] normalised (ints become Long, objects byte-ordered maps), or throws when it holds null, or a float unless [floats]. */
    fun norm(v: Any?, floats: Boolean = false): Any = when (v) {
        is Boolean, is String -> v
        is Int, is Long, is Short, is Byte -> (v as Number).toLong().also { require(floats || kotlin.math.abs(it) <= MAX_INT) }
        is Double, is Float -> { require(floats); v }
        is JSONObject -> map().also { m -> v.keys().forEach { k -> m[k] = norm(v.opt(k), floats) } }
        is Map<*, *> -> map().also { m -> v.forEach { (k, x) -> m[k as String] = norm(x, floats) } }
        is JSONArray -> (0 until v.length()).map { norm(v.opt(it), floats) }
        is List<*> -> v.map { norm(it, floats) }
        else -> throw IllegalArgumentException("not a JSON value")
    }

    /** Like [norm], or null. */
    fun normOrNull(v: Any?, floats: Boolean = false): Any? = try { norm(v, floats) } catch (_: IllegalArgumentException) { null }

    fun canonical(v: Any?): String = StringBuilder().also { write(v, it) }.toString()

    private fun write(v: Any?, sb: StringBuilder) {
        when (v) {
            is Map<*, *> -> {
                sb.append('{')
                v.entries.sortedWith { a, b -> BYTE_ORDER.compare(a.key as String, b.key as String) }.forEachIndexed { i, e ->
                    if (i > 0) sb.append(',')
                    quote(e.key as String, sb)
                    sb.append(':')
                    write(e.value, sb)
                }
                sb.append('}')
            }
            is List<*> -> {
                sb.append('[')
                v.forEachIndexed { i, x -> if (i > 0) sb.append(','); write(x, sb) }
                sb.append(']')
            }
            is String -> quote(v, sb)
            else -> sb.append(v.toString())
        }
    }

    private fun quote(s: String, sb: StringBuilder) {
        sb.append('"')
        for (c in s) when {
            c == '"' -> sb.append("\\\"")
            c == '\\' -> sb.append("\\\\")
            c == '\b' -> sb.append("\\b")
            c == '\t' -> sb.append("\\t")
            c == '\n' -> sb.append("\\n")
            c == '\u000C' -> sb.append("\\f")
            c == '\r' -> sb.append("\\r")
            c < ' ' -> sb.append("\\u00").append("0123456789abcdef"[c.code shr 4]).append("0123456789abcdef"[c.code and 15])
            else -> sb.append(c)
        }
        sb.append('"')
    }

    /** A normalised value as org.json (for the wire and the stored form). */
    fun toJ(v: Any?): Any? = when (v) {
        is Map<*, *> -> JSONObject().also { o -> v.forEach { (k, x) -> o.put(k as String, toJ(x) ?: JSONObject.NULL) } }
        is List<*> -> JSONArray().also { a -> v.forEach { a.put(toJ(it) ?: JSONObject.NULL) } }
        else -> v
    }

    fun bytes(s: String) = s.toByteArray().size
}

/**
 * N1 meta (notes-meta-v1): per-field last-writer-wins values, the attachment manifest and unknown keys, separate from the
 * content chain. Immutable; [merge] is commutative and idempotent.
 */
data class NoteMeta(
    val f: Map<String, Pair<Any, Long>> = emptyMap(),
    val att: Map<String, Map<String, Any?>> = emptyMap(),
    val x: Map<String, Any?> = emptyMap(),
) {
    val isEmpty get() = f.isEmpty() && att.isEmpty() && x.isEmpty()

    private fun asMap(): Map<String, Any?> = Jv.map().also { m ->
        m["v"] = 1L
        if (f.isNotEmpty()) m["f"] = f.mapValues { (_, p) -> listOf(p.first, p.second) }
        if (att.isNotEmpty()) m["att"] = att
        if (x.isNotEmpty()) m["x"] = x
    }

    fun canonical(): String = Jv.canonical(asMap())

    /** First 8 bytes of SHA-256 of [canonical], 16 lowercase hex; null for empty meta. */
    fun mh(): String? = if (isEmpty) null else
        MessageDigest.getInstance("SHA-256").digest(canonical().toByteArray()).take(8).joinToString("") { "%02x".format(it) }

    fun toJson(): JSONObject = Jv.toJ(asMap()) as JSONObject

    /** This with [field] = [value] stamped [now] (never earlier than the field's last ts + 1); null when invalid, unchanged or too big. */
    fun with(field: String, value: Any, now: Long): NoteMeta? {
        val v = Jv.normOrNull(value) ?: return null
        if (!FIELD_NAME.matches(field) || !validField(field, v) || f[field]?.first == v) return null
        val ts = maxOf(now, (f[field]?.second ?: -1L) + 1)
        if (f[field] == null && f.size >= MAX_FIELDS) return null
        return copy(f = Jv.map().also { m -> m.putAll(f); m[field] = v to ts }.mapValues { it.value as Pair<Any, Long> })
            .takeIf { Jv.bytes(it.canonical()) <= MAX_BYTES }
    }

    /** The same attachment manifest entry added; null when invalid or beyond [MAX_ATTACHMENTS]. */
    fun withAttachment(hash: String, entry: Map<String, Any?>): NoteMeta? {
        val e = validAtt(hash, entry) ?: return null
        if (hash !in att && att.size >= MAX_ATTACHMENTS) return null
        return copy(att = Jv.map().also { m -> m.putAll(att); m[hash] = e }.mapValues { @Suppress("UNCHECKED_CAST") (it.value as Map<String, Any?>) })
            .takeIf { Jv.bytes(it.canonical()) <= MAX_BYTES }
    }

    companion object {
        val EMPTY = NoteMeta()
        const val MAX_BYTES = 4096
        const val MAX_ATTACHMENTS = AttLimits.NOTE_MAX_ATTACHMENTS
        const val MAX_FIELDS = 32
        private val FIELD_NAME = Regex("[A-Za-z0-9_]{1,32}")
        private val HASH = Regex("[0-9a-f]{64}")
        private val B64 = Regex("[A-Za-z0-9+/=]{0,64}")
        private fun token(max: Int) = Regex("[a-z0-9_-]{1,$max}")
        private val COVER = token(32)
        private val SHORT = token(16)
        private val REP = Regex("[a-z]{1,16}")

        fun validHash(h: Any?) = h is String && HASH.matches(h)

        private fun nonNeg(v: Any?) = v is Long && v >= 0

        /** Whether [v] (normalised) is a good value of [field]; an unknown field takes any value. */
        fun validField(field: String, v: Any): Boolean = when (field) {
            "archived", "small", "template", "locked" -> v is Boolean
            "trashed", "remindDone" -> nonNeg(v)
            "icon" -> v is String && v.codePointCount(0, v.length) <= 8
            "cover" -> v is String && COVER.matches(v)
            "font", "width" -> v is String && SHORT.matches(v)
            "remind" -> v is Map<*, *> && nonNeg(v["at"]) && (v["rep"]?.let { it is String && REP.matches(it) } ?: true)
            else -> true
        }

        /** The manifest entry normalised, or null when invalid. Unknown sub-keys stay. */
        fun validAtt(hash: Any?, entry: Any?): Map<String, Any?>? {
            if (!validHash(hash)) return null
            val e = Jv.normOrNull(entry) as? Map<*, *> ?: return null
            val n = e["n"] as? String ?: return null
            val m = e["m"] as? String ?: return null
            val s = e["s"]
            val d = e["d"]
            val w = e["w"]
            val kind = AttLimits.kind(m)
            val ok = n.codePointCount(0, n.length) in 1..80 && m.length in 1..100 && s is Long && s in 0..AttLimits.maxBytes(kind) &&
                (d == null || (d is Long && d >= 0 && d <= AttLimits.maxMs(kind))) && (w == null || (w is String && B64.matches(w)))
            @Suppress("UNCHECKED_CAST")
            return if (ok) e as Map<String, Any?> else null
        }

        /** [raw] as received (JSONObject or Map): null when the whole meta is ignored (not an object, `v` != 1, over [MAX_BYTES]). */
        fun parse(raw: Any?): NoteMeta? {
            val o = (Jv.normOrNull(raw, floats = true) as? Map<*, *>) ?: return null
            if (o["v"] != 1L) return null
            val f = Jv.map()
            (o["f"] as? Map<*, *>)?.forEach { (k, pair) ->
                val name = k as String
                val list = pair as? List<*> ?: return@forEach
                val value = list.getOrNull(0)
                val ts = list.getOrNull(1)
                if (list.size == 2 && value != null && nonNeg(ts) && FIELD_NAME.matches(name) && f.size < MAX_FIELDS &&
                    Jv.normOrNull(value) != null && validField(name, value)
                ) f[name] = value to ts
            }
            val att = Jv.map()
            (o["att"] as? Map<*, *>)?.forEach { (k, e) -> validAtt(k, e)?.let { att[k as String] = it } }
            val x = Jv.map()
            (o["x"] as? Map<*, *>)?.forEach { (k, v) -> if (v != null && Jv.normOrNull(v) != null) x[k as String] = v }
            @Suppress("UNCHECKED_CAST")
            val meta = NoteMeta(f.mapValues { it.value as Pair<Any, Long> }, trim(att.mapValues { it.value as Map<String, Any?> }), x)
            return meta.takeIf { Jv.bytes(it.canonical()) <= MAX_BYTES }
        }

        /** The [MAX_ATTACHMENTS] smallest hashes. */
        private fun trim(att: Map<String, Map<String, Any?>>): Map<String, Map<String, Any?>> =
            if (att.size <= MAX_ATTACHMENTS) att else Jv.map().also { m -> att.keys.sorted().take(MAX_ATTACHMENTS).forEach { m[it] = att.getValue(it) } }
                .mapValues { @Suppress("UNCHECKED_CAST") (it.value as Map<String, Any?>) }

        private fun larger(a: Any?, b: Any?) = Shelf.compareBytes(Jv.canonical(a), Jv.canonical(b)) >= 0

        fun merge(a: NoteMeta, b: NoteMeta): NoteMeta {
            if (a == b || b.isEmpty) return a
            if (a.isEmpty) return b
            val f = Jv.map()
            for (k in a.f.keys + b.f.keys) {
                val p = a.f[k]
                val q = b.f[k]
                f[k] = when {
                    p == null -> q
                    q == null -> p
                    p.second != q.second -> if (p.second > q.second) p else q
                    else -> if (larger(p.first, q.first)) p else q
                }
            }
            val att = Jv.map()
            for (k in a.att.keys + b.att.keys) att[k] = listOfNotNull(a.att[k], b.att[k]).reduce { p, q -> if (larger(p, q)) p else q }
            val x = Jv.map()
            for (k in a.x.keys + b.x.keys) x[k] = if (k !in b.x) a.x[k] else if (k !in a.x) b.x[k] else if (larger(a.x[k], b.x[k])) a.x[k] else b.x[k]
            @Suppress("UNCHECKED_CAST")
            val merged = NoteMeta(f.mapValues { it.value as Pair<Any, Long> }, trim(att.mapValues { it.value as Map<String, Any?> }), x)
            if (Jv.bytes(merged.canonical()) <= MAX_BYTES) return merged
            val fits = listOf(a, b).filter { Jv.bytes(it.canonical()) <= MAX_BYTES }.ifEmpty { listOf(a, b) }
            return fits.reduce { p, q -> if (larger(p.canonical(), q.canonical())) p else q }
        }
    }
}

/** Unknown top-level note keys, kept and sent back only to capable peers (at most [MAX_BYTES] together). */
internal object NoteExtra {
    const val MAX_BYTES = 256
    val KNOWN = setOf("id", "title", "body", "pinned", "created", "modified", "parent", "deleted", "ancestors", "meta")

    fun parse(o: JSONObject): Map<String, Any?> {
        val out = Jv.map()
        var size = 2
        o.keys().asSequence().filter { it !in KNOWN }.sortedWith { a, b -> Shelf.compareBytes(a, b) }.forEach { k ->
            val v = Jv.normOrNull(o.opt(k), floats = true) ?: return@forEach
            val add = Jv.bytes(Jv.canonical(mapOf(k to v)))
            if (size + add <= MAX_BYTES) {
                out[k] = v
                size += add
            }
        }
        return out
    }

    /** Union; the incoming key wins; ours when the union would not fit. */
    fun merge(ours: Map<String, Any?>, incoming: Map<String, Any?>): Map<String, Any?> {
        if (incoming.isEmpty() || incoming == ours) return ours
        val m = Jv.map().also { it.putAll(ours); it.putAll(incoming) }
        return if (Jv.bytes(Jv.canonical(m)) <= MAX_BYTES) m else ours
    }
}

/** notes-meta-v1 section 9 "Limits": the named attachment limits, mirrored in `notes_att.json`. */
object AttLimits {
    private const val MIB = 1024L * 1024
    const val PHOTO_PICK_MAX_BYTES = 30 * MIB
    const val PHOTO_MAX_EDGE_PX = 2560
    const val IMAGE_MAX_BYTES = 10 * MIB

    /** The drawing tool's own limit when it makes a PNG; on the wire a drawing is an image like any other. */
    const val DRAWING_MAX_BYTES = 6 * MIB
    const val VIDEO_MAX_BYTES = 50 * MIB
    const val AUDIO_MAX_BYTES = 25 * MIB
    const val AUDIO_MAX_MS = 1_200_000L
    const val FILE_MAX_BYTES = 50 * MIB
    const val NOTE_MAX_ATTACHMENTS = 20
    const val NOTE_MAX_BYTES = 300 * MIB
    const val STORE_CAP_BYTES = 2048 * MIB

    enum class Kind { IMAGE, VIDEO, AUDIO, FILE }

    /** Transfer order: images and drawings, then voice, then files, then video; two at a time. */
    val TRANSFER_ORDER = listOf(Kind.IMAGE, Kind.AUDIO, Kind.FILE, Kind.VIDEO)
    const val CONCURRENT_TRANSFERS = 2

    fun kind(mime: String) = when {
        mime.startsWith("image/") -> Kind.IMAGE
        mime.startsWith("video/") -> Kind.VIDEO
        mime.startsWith("audio/") -> Kind.AUDIO
        else -> Kind.FILE
    }

    fun maxBytes(kind: Kind) = when (kind) {
        Kind.IMAGE -> IMAGE_MAX_BYTES
        Kind.VIDEO -> VIDEO_MAX_BYTES
        Kind.AUDIO -> AUDIO_MAX_BYTES
        Kind.FILE -> FILE_MAX_BYTES
    }

    /** The longest duration of [kind] (voice only; video is capped by size alone). */
    fun maxMs(kind: Kind) = when (kind) {
        Kind.AUDIO -> AUDIO_MAX_MS
        else -> Long.MAX_VALUE
    }

    /** Whether a note may hold attachments of these sizes. */
    fun noteFits(sizes: List<Long>) = sizes.size <= NOTE_MAX_ATTACHMENTS && sizes.sum() <= NOTE_MAX_BYTES

    /** "ok", "warn" (80 % of the store reached) or "refuse" (over 100 %) for adding [add] bytes to [used]. */
    fun storeVerdict(used: Long, add: Long): String = when {
        used + add > STORE_CAP_BYTES -> "refuse"
        (used + add) * 5 >= STORE_CAP_BYTES * 4 -> "warn"
        else -> "ok"
    }
}

/** The attachment ops of notes-meta-v1 section 9 (Phase 3 handles them; the shapes are fixed now). */
object NotesAtt {
    const val MAX_ITEMS = 100

    /** The hashes of an `attneed`/`attack` body, or null when it is malformed. */
    fun hashes(body: JSONObject): List<String>? {
        val a = body.optJSONArray("items") ?: return null
        if (a.length() > MAX_ITEMS) return null
        return (0 until a.length()).map { (a.opt(it) as? String)?.takeIf(NoteMeta::validHash) ?: return null }
    }

    /** The reason of an `attnone`, or null when malformed. */
    fun none(body: JSONObject): Pair<String, String>? {
        val h = (body.opt("h") as? String)?.takeIf(NoteMeta::validHash) ?: return null
        val reason = (body.opt("reason") as? String)?.takeIf { it == "gone" || it == "full" || it == "toolarge" } ?: return null
        return h to reason
    }
}
