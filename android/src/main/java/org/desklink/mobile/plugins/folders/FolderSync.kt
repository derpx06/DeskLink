/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.folders

import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone

enum class Side { DESK, PHONE }

/** The two ids of a pair: [desk] is the peer (the hub), [phone] is this device. Tests without real ids use the legacy slot names. */
data class Ids(val desk: String, val phone: String) {
    fun of(side: Side) = if (side == Side.DESK) desk else phone
    companion object { val LEGACY = Ids("desk", "phone") }
}

/**
 * P6 version vector (docs/ANY-TO-ANY.md section 9): a counter per device id, absent = 0, zeros never stored. A device bumps
 * only its own counter. The desk's `Vv` rule for rule.
 */
data class Vv(val m: Map<String, Long> = emptyMap()) {
    /** Test and legacy convenience: the slots keyed by the legacy names `desk` and `phone`. */
    constructor(desk: Long, phone: Long) : this(of("desk" to desk, "phone" to phone))

    operator fun get(id: String) = m[id] ?: 0L
    fun dominates(other: Vv) = this != other && other.m.all { (k, n) -> get(k) >= n }
    fun max(other: Vv) = Vv(of(*(m.keys + other.m.keys).map { it to maxOf(get(it), other.get(it)) }.toTypedArray()))
    /** Legacy slot names, for tests. */
    fun bumped(side: Side) = bumped(Ids.LEGACY.of(side))
    fun bumped(id: String) = Vv(m + (id to get(id) + 1))
    /** What a peer without `bucket.vv2` reads: `phone` is [phone]'s counter, `desk` the sum of every other. */
    fun legacy(phone: String): Pair<Long, Long> = m.filterKeys { it != phone }.values.sum() to get(phone)
    /** At most 16 ids of 1-64 bytes. */
    fun sane() = m.size <= 16 && m.keys.all { it.isNotEmpty() && it.toByteArray().size <= 64 }

    companion object {
        fun of(vararg pairs: Pair<String, Long>) = pairs.filter { it.second > 0 }.toMap()

        /** A legacy `{desk, phone}` read against what is [known] for the path (section 9). */
        fun fromLegacy(desk: Long, phoneN: Long, known: Vv, ids: Ids): Vv {
            val held = known.legacy(ids.phone).first
            val map = known.m.filterKeys { it != ids.phone }.toMutableMap()
            if (desk >= held) map[ids.desk] = (map[ids.desk] ?: 0L) + (desk - held) else { map.clear(); map[ids.desk] = desk }
            map[ids.phone] = phoneN
            return Vv(of(*map.map { it.key to it.value }.toTypedArray()))
        }

        /** A vector stored before P6: only the legacy keys `desk`/`phone` (and at least one) are re-keyed by the pair's ids; anything else is left. */
        fun migrated(v: Vv, ids: Ids): Vv =
            if (v.m.isNotEmpty() && v.m.keys.all { it == "desk" || it == "phone" }) fromLegacy(v["desk"], v["phone"], Vv(), ids) else v
    }
}

/** P2: one path's state. A tombstone has `deleted`, size 0 and no hash; a folder (F8c `dir`) has no size or hash. */
data class Entry(val size: Long, val mtime: Long, val sha256: String, val deleted: Boolean = false, val vv: Vv = Vv(), val dir: Boolean = false)

/** The wire form of a vector (P6): `vv2` always; the legacy `vv` too for a peer without cap `bucket.vv2`. */
object BucketVvWire {
    const val CAP = "bucket.vv2"

    fun put(o: org.json.JSONObject, v: Vv, ids: Ids, modern: Boolean): org.json.JSONObject {
        if (!modern) v.legacy(ids.phone).let { (desk, phone) -> o.put("vv", org.json.JSONObject().put("desk", desk).put("phone", phone)) }
        return o.put("vv2", map(v))
    }

    fun map(v: Vv) = org.json.JSONObject().also { j -> v.m.toSortedMap().forEach { (k, n) -> j.put(k, n) } }

    /** A `{id: n}` object: null when it is not one, or past the bounds (16 ids of 1-64 bytes) or holds a negative or non-integer counter. */
    fun parseMap(o: org.json.JSONObject): Vv? {
        val out = HashMap<String, Long>()
        for (k in o.keys()) {
            val n = (o.opt(k) as? Number)?.takeIf { it.toDouble() == it.toLong().toDouble() }?.toLong()?.takeIf { it >= 0 } ?: return null
            if (n > 0) out[k] = n
        }
        return Vv(out).takeIf { o.length() <= 16 && it.sane() && o.keys().asSequence().all { k -> k.isNotEmpty() && k.toByteArray().size <= 64 } }
    }

    /** A vector in a stored book of version 1 (`vv`): `{desk, phone}` re-keyed by the pair's ids, anything else untouched. */
    fun parseLegacyStored(o: org.json.JSONObject, ids: Ids): Vv? = parseMap(o)?.let { Vv.migrated(it, ids) }

    /** An entry's vector off the wire: `vv2` wins; else the legacy `vv` read against [known]. Null: no usable vector, ignore the entry. */
    fun read(o: org.json.JSONObject, known: Vv, ids: Ids): Vv? {
        o.optJSONObject("vv2")?.let { return parseMap(it) }
        val vv = o.optJSONObject("vv") ?: return null
        return Vv.fromLegacy(vv.optLong("desk").coerceAtLeast(0), vv.optLong("phone").coerceAtLeast(0), known, ids)
    }
}

/** A local file's (or folder's) size and time, from a scan. */
data class Stat(val size: Long, val mtime: Long, val dir: Boolean = false)

/** Why something in the Bucket folder is not synced (listed as "Not synced (N)"). */
enum class Skip { TOO_DEEP, NAME_TOO_LONG, INVALID_NAME, CASE_CLASH, TOO_LARGE, COULDNT_FETCH }

/** One step of a plan, for the side that made it (P3). */
sealed interface Step {
    /** Record the other side's entry (a tombstone, or the same content). */
    data class Take(val path: String, val entry: Entry) : Step
    /** Remove the local file; record [entry] (a tombstone). */
    data class Delete(val path: String, val entry: Entry) : Step
    data class Download(val path: String, val entry: Entry, val restored: Boolean = false) : Step
    /** A local file the plan deletes has the content to fetch. */
    data class Move(val from: String, val to: String, val entry: Entry, val tombstone: Entry) : Step
    /** Another local file has the content to fetch. */
    data class Copy(val from: String, val to: String, val entry: Entry) : Step
    /** Ours wins a concurrent change: our entry gets [vv], so the other side takes it. */
    data class Bump(val path: String, val vv: Vv) : Step
    /** The phone's own version moves aside under the conflict name. */
    data class Rename(val from: String, val to: String) : Step
    /** The desk lists a conflict (the phone acts). */
    data class Conflict(val path: String, val copy: String) : Step
}

/**
 * F8's pure half, the desk's `folders.rs` rule for rule: paths, ignores, scans folded into the
 * manifest, and the plan. Both sides compute the same outcome; in a both-edited conflict only the
 * phone acts (renames its own version, takes the desk's).
 */
object FolderSync {
    /** P2: manifest entries per pair (live items and tombstones). */
    const val MAX_FILES = 20_000
    /** P2: segments any wire path may have (the Bucket itself allows fewer, [MAX_BUCKET_DEPTH]). */
    const val MAX_DEPTH = 32
    const val MAX_SEGMENT_BYTES = 255
    const val MAX_RELPATH_BYTES = 1024
    const val MAX_NAME_CHARS = 80
    /** A conflict copy keeps the original's extension only up to this many bytes (the desk's rule). */
    const val MAX_EXTENSION_BYTES = 16
    /** Characters no name may hold, as [skipReason] refuses them: a conflict copy's name never has them. */
    private const val NAME_REFUSED = "/\\:\u0000"
    /** P2: one manifest packet, and parts per manifest. */
    const val PACKET_BUDGET = org.desklink.mobile.webrtc.WebRtcEnvelope.FEATURE_PACKET_BUDGET
    const val MAX_PARTS = 256
    /** P4. */
    const val REQUEST_PATHS = 64
    const val MAX_OUTSTANDING = 256
    const val TOMBSTONE_DAYS = 30L

    fun validSegment(s: String) =
        s.isNotEmpty() && s != "." && s != ".." && s.toByteArray().size <= MAX_SEGMENT_BYTES && '/' !in s && '\\' !in s && '\u0000' !in s

    /** P2 / file protocol `validate_relpath`. */
    fun validRelpath(relpath: String): Boolean {
        if (relpath.isEmpty() || relpath.toByteArray().size > MAX_RELPATH_BYTES) return false
        val segments = relpath.split('/')
        return segments.size <= MAX_DEPTH && segments.all(::validSegment)
    }

    /** P5. */
    fun ignored(path: String, includeHidden: Boolean): Boolean = path.split('/').any { s ->
        s == ".git" || s == "node_modules" || s.startsWith(".desklink") || s.endsWith(".tmp") || s.endsWith(".part") ||
            s.endsWith("~") || (!includeHidden && s.startsWith("."))
    }

    /** `<stem> (conflict from <phone> <YYYY-MM-DD>)<.ext>` beside [path]; the date is [mtime]'s, UTC. */
    fun conflictName(path: String, phone: String, mtime: Long): String {
        val slash = path.lastIndexOf('/')
        val dir = path.substring(0, slash + 1)
        val name = path.substring(slash + 1)
        val dot = name.lastIndexOf('.')
        // The desk measures the extension in bytes, so a multi-byte one is cut off the same way here.
        val (stem0, ext) = if (dot > 0 && name.substring(dot + 1).toByteArray().size <= MAX_EXTENSION_BYTES) name.substring(0, dot) to name.substring(dot) else name to ""
        val date = SimpleDateFormat("yyyy-MM-dd", Locale.ROOT).apply { timeZone = TimeZone.getTimeZone("UTC") }
            .format(Date(Math.floorDiv(mtime, 1000L) * 1000L))
        val who = phone.filter { it !in NAME_REFUSED && !it.isISOControl() }.takeCodePoints(40)
        val suffix = " (conflict from $who $date)$ext"
        var stem = stem0
        while (stem.isNotEmpty() && (stem + suffix).toByteArray().size > MAX_SEGMENT_BYTES) stem = stem.dropLast(1)
        return dir + stem + suffix
    }

    private fun String.takeCodePoints(n: Int) = if (codePointCount(0, length) <= n) this else substring(0, offsetByCodePoints(0, n))

    /** P3: what [localSide] does with the other side's complete manifest. */
    fun plan(localSide: Side, local: Map<String, Entry>, remote: Map<String, Entry>, phoneName: String, ids: Ids = Ids.LEGACY): List<Step> {
        val steps = mutableListOf<Step>()
        for ((path, theirs) in remote.toSortedMap()) {
            val ours = local[path]
            when {
                ours == null -> steps += if (theirs.deleted) Step.Take(path, theirs) else Step.Download(path, theirs)
                ours.vv == theirs.vv -> Unit
                theirs.vv.dominates(ours.vv) -> {
                    val same = ours.sha256 == theirs.sha256 && ours.deleted == theirs.deleted
                    steps += when {
                        same || (ours.deleted && theirs.deleted) -> Step.Take(path, theirs)
                        theirs.deleted -> Step.Delete(path, theirs)
                        else -> Step.Download(path, theirs)
                    }
                }
                ours.vv.dominates(theirs.vv) -> Unit
                else -> {
                    val merged = ours.vv.max(theirs.vv)
                    when {
                        (ours.deleted && theirs.deleted) || (!ours.deleted && !theirs.deleted && ours.sha256 == theirs.sha256) ->
                            steps += Step.Take(path, theirs.copy(vv = merged))
                        // An edit beats a concurrent deletion.
                        ours.deleted -> steps += Step.Download(path, theirs.copy(vv = merged), restored = true)
                        theirs.deleted -> steps += Step.Bump(path, merged.bumped(ids.of(localSide)))
                        else -> {
                            val phoneMtime = if (localSide == Side.DESK) theirs.mtime else ours.mtime
                            val copy = conflictName(path, phoneName, phoneMtime)
                            if (localSide == Side.DESK) {
                                steps += Step.Conflict(path, copy)
                            } else {
                                steps += Step.Rename(path, copy)
                                steps += Step.Download(path, theirs.copy(vv = merged.bumped(ids.desk)))
                            }
                        }
                    }
                }
            }
        }
        return ordered(renamesByHash(local, steps), local)
    }

    /**
     * F8c order: folders are created first (shallowest first), files move, and a folder's tombstone
     * comes last (deepest first), applied only if the folder ends up empty.
     */
    private fun ordered(steps: List<Step>, local: Map<String, Entry>): List<Step> {
        fun depth(path: String) = path.count { it == '/' }
        val makeDirs = steps.filter { it is Step.Download && it.entry.dir }.sortedBy { depth((it as Step.Download).path) }
        val removeDirs = steps.filter { it is Step.Delete && local[it.path]?.dir == true }.sortedByDescending { depth((it as Step.Delete).path) }
        return makeDirs + steps.filter { it !in makeDirs && it !in removeDirs } + removeDirs
    }

    /** A download whose content a deleted (or kept) local file already has becomes a move (or a copy). */
    private fun renamesByHash(local: Map<String, Entry>, steps: List<Step>): List<Step> {
        val deletes = LinkedHashMap<String, Pair<String, Entry>>()
        // Folders have no hash: they are never matched (a folder rename is its files' moves).
        steps.filterIsInstance<Step.Delete>().forEach { d ->
            local[d.path]?.takeIf { !it.deleted && !it.dir }?.let { deletes.putIfAbsent(it.sha256, d.path to d.entry) }
        }
        val changing = steps.mapNotNull {
            when (it) {
                is Step.Delete -> it.path
                is Step.Download -> it.path
                is Step.Rename -> it.from
                else -> null
            }
        }.toSet()
        val kept = HashMap<String, String>()
        local.toSortedMap().forEach { (path, e) -> if (!e.deleted && !e.dir && path !in changing) kept[e.sha256] = path }
        val moved = HashSet<String>()
        val out = mutableListOf<Step>()
        for (step in steps) {
            if (step is Step.Download && !step.entry.dir) {
                val delete = deletes.remove(step.entry.sha256)
                val from = kept[step.entry.sha256]
                out += when {
                    delete != null -> {
                        moved += delete.first
                        Step.Move(delete.first, step.path, step.entry, delete.second)
                    }
                    from != null -> Step.Copy(from, step.path, step.entry)
                    else -> step
                }
            } else {
                out += step
            }
        }
        return out.filterNot { it is Step.Delete && it.path in moved }
    }

    /**
     * Folds a scan into [manifest] for [side]: new or changed files bump its counter (hashing only
     * what changed), vanished ones become tombstones, except [keep] (downloads on the way). Whether
     * anything changed.
     */
    fun applyScan(side: Side, manifest: MutableMap<String, Entry>, found: Map<String, Stat>, hash: (String) -> String?, now: Long, keep: Set<String> = emptySet(), ids: Ids = Ids.LEGACY): Boolean {
        val own = ids.of(side)
        var changed = false
        for ((path, stat) in found.toSortedMap()) {
            val existing = manifest[path]
            if (stat.dir) {
                // A folder is there or not: its time moves with every child.
                if (existing != null && !existing.deleted && existing.dir) continue
                if (existing == null && manifest.size >= MAX_FILES) continue
                manifest[path] = Entry(0, stat.mtime, "", false, (existing?.vv ?: Vv()).bumped(own), dir = true)
                changed = true
                continue
            }
            if (existing != null && !existing.deleted && !existing.dir && existing.size == stat.size && existing.mtime == stat.mtime) continue
            val sha = hash(path) ?: continue
            when {
                existing != null && !existing.deleted && !existing.dir && existing.sha256 == sha -> manifest[path] = existing.copy(size = stat.size, mtime = stat.mtime)
                existing != null -> manifest[path] = Entry(stat.size, stat.mtime, sha, false, existing.vv.bumped(own))
                manifest.size >= MAX_FILES -> continue
                else -> manifest[path] = Entry(stat.size, stat.mtime, sha, false, Vv().bumped(own))
            }
            changed = true
        }
        for ((path, entry) in manifest.entries.toList()) {
            if (!entry.deleted && path !in found && path !in keep) {
                manifest[path] = Entry(0, now, "", true, entry.vv.bumped(own), dir = entry.dir)
                changed = true
            }
        }
        val cutoff = now - TOMBSTONE_DAYS * 24 * 3600 * 1000
        manifest.entries.removeAll { it.value.deleted && it.value.mtime <= cutoff }
        return changed
    }

    // ---- F8b/F8c the Bucket -----------------------------------------------------------------------------------

    /** F8b: a phone's Bucket is the pair with this id; it is the only pair. */
    const val BUCKET_ID = "bucket"
    /** F8c: folder levels (`A/B/file`; folders `A` and `A/B`). */
    const val MAX_BUCKET_DEPTH = 2
    /**
     * Manifest entries taken from the desk's parts: live items and 30-day tombstones, so as many as
     * the desk sends ([MAX_FILES]). The live-item limit [MAX_BUCKET_ITEMS] still applies to adds.
     */
    const val MAX_MANIFEST_ENTRIES = MAX_FILES

    /** The entries of a complete manifest the phone reads, in order, at most [MAX_MANIFEST_ENTRIES]. */
    fun <T> takeManifest(entries: List<T>): List<T> = entries.take(MAX_MANIFEST_ENTRIES)

    /** F8c: items per Bucket, files and folders together. */
    const val MAX_BUCKET_ITEMS = 10_000
    /** F8c: one file ("Files over 1 GB can't go in the Bucket"). */
    const val MAX_BUCKET_FILE_BYTES = 1L shl 30
    /** 0.3 decision 3: a warning from 8 GB, new additions refused at 10 GB. */
    const val WARN_BUCKET_BYTES = 8L shl 30
    const val MAX_BUCKET_BYTES = 10L shl 30

    /** The limit the desk sent in `pairs.limitBytes` (its own 1-100 GiB choice); an old desk sends none: [MAX_BUCKET_BYTES]. */
    fun deskLimit(raw: Long): Long = if (raw <= 0) MAX_BUCKET_BYTES else raw.coerceIn(1L shl 30, 1L shl 40)

    /** From four fifths of [limit] the Bucket shows a warning. */
    fun warnAt(limit: Long): Long = limit / 5 * 4
    /** F8c: one add (a share, a pick, a folder): at most this many items and bytes; the rest are left out. */
    const val MAX_ADD_ITEMS = 500
    const val MAX_ADD_BYTES = 5L shl 30
    /**
     * Bucket transfers in flight per direction; the rest wait. The transfer manager runs two per direction, so one is always left
     * for a share or an insert-from-phone: a person's send never queues behind a background sync (I16).
     */
    const val MAX_IN_FLIGHT = 1
    /** F8b: a pasted text or link saved as a file. */
    const val MAX_TEXT_BYTES = 1024 * 1024
    /** F8b: free space kept on the phone beyond an incoming file. */
    const val MIN_FREE_BYTES = 500L * 1024 * 1024
    /** W0: a file another app is still writing is sent once its size and time hold this long. */
    const val WRITE_SETTLE_MS = 2_000L

    /**
     * Why [path] cannot be in the Bucket, or null. Depth (at most [MAX_BUCKET_DEPTH] folders), 255-byte
     * names, and names the other side cannot hold (`:`, `\`, control characters, a trailing dot or space).
     */
    fun skipReason(path: String, dir: Boolean): Skip? {
        if (path.isEmpty() || path.toByteArray().size > MAX_RELPATH_BYTES) return Skip.NAME_TOO_LONG
        val segments = path.split('/')
        if (segments.any { it.toByteArray().size > MAX_SEGMENT_BYTES }) return Skip.NAME_TOO_LONG
        if (segments.any { s -> !validSegment(s) || s.any { it == ':' || it == '\\' || it.isISOControl() } || s.endsWith('.') || s.endsWith(' ') }) return Skip.INVALID_NAME
        val folders = if (dir) segments.size else segments.size - 1
        return if (folders > MAX_BUCKET_DEPTH) Skip.TOO_DEEP else null
    }

    /**
     * An entry from the desk's manifest the phone will take: a path the Bucket allows (F8c) that the
     * phone's own ignore rules would not skip (P6).
     */
    fun takesIncoming(path: String, dir: Boolean): Boolean = skipReason(path, dir) == null && !ignored(path, includeHidden = false)

    /** Unicode code point order, which is UTF-8 byte order (not Kotlin's UTF-16 order, which differs above U+E000). */
    internal val utf8Order = Comparator<String> { a, b ->
        var i = 0
        var j = 0
        while (i < a.length && j < b.length) {
            val x = a.codePointAt(i)
            val y = b.codePointAt(j)
            if (x != y) return@Comparator x.compareTo(y)
            i += Character.charCount(x)
            j += Character.charCount(y)
        }
        (a.length - i).compareTo(b.length - j)
    }

    /**
     * "W3 — case clashes" (docs/protocol/stageD-protocol.md; the computer applies the same rule). Among the LIVE items of one
     * directory (files and folders together), names equal after `lowercase(Locale.ROOT)` are one name: the one that sorts first
     * in UTF-8 byte order (so `A.txt` beats `a.txt`, `É` beats `é`) syncs, the others do not, nor does anything below a folder
     * that is left out. Different directories never clash. Returns the paths left out (not what lies below them; see [isLeftOut]).
     * Tombstones are not passed in: they never clash.
     */
    /**
     * The one case-folding rule (contract "W3 - case clashes (folding)"), identical on the desk: per CODE POINT, the lowercase
     * mapping without locale or context (a lone `Σ` is `σ`, there is no final-sigma rule), taken only when it is exactly one code
     * point; a character whose lowercase is longer (`İ`) stays as it is. No normalisation: `é` and `e` + combining acute differ.
     */
    fun foldName(name: String): String = buildString {
        var i = 0
        while (i < name.length) {
            val cp = name.codePointAt(i)
            i += Character.charCount(cp)
            val lower = String(Character.toChars(cp)).lowercase(java.util.Locale.ROOT)
            if (lower.codePointCount(0, lower.length) == 1) append(lower) else appendCodePoint(cp)
        }
    }

    fun caseClashes(livePaths: Collection<String>): Set<String> {
        val first = HashSet<Pair<String, String>>()
        val losers = LinkedHashSet<String>()
        for (path in livePaths.sortedWith(utf8Order)) {
            if (underLoser(path, losers)) continue
            val parent = path.substringBeforeLast('/', "")
            val name = path.substringAfterLast('/')
            if (!first.add(parent to foldName(name))) losers += path
        }
        return losers
    }

    private fun underLoser(path: String, losers: Set<String>): Boolean {
        if (losers.isEmpty()) return false
        var at = path.indexOf('/')
        while (at >= 0) {
            if (path.substring(0, at) in losers) return true
            at = path.indexOf('/', at + 1)
        }
        return false
    }

    /**
     * The manifest guard: of two live paths in [received] that differ only in capitals the later one, and what is below it, is
     * dropped before planning. A tombstone is kept as it is, and so is a path [alreadySynced] here (kept untouched). Returns the
     * manifest to plan with and the paths dropped.
     */
    fun guardManifest(received: Map<String, Entry>, alreadySynced: (String) -> Boolean = { false }): Pair<Map<String, Entry>, Set<String>> {
        val leftOut = caseClashes(received.filterValues { !it.deleted }.keys)
        val dropped = received.filter { (path, entry) -> !entry.deleted && isLeftOut(path, leftOut) && !alreadySynced(path) }.keys
        return (received - dropped) to dropped
    }

    /** [path] is a left-out item or lies below one. */
    fun isLeftOut(path: String, losers: Set<String>): Boolean = path in losers || underLoser(path, losers)

    /**
     * A scan that lost more than a fifth of what the manifest still expects to find (at least ten files) is more likely a
     * partial listing than that many deletions: it is not applied until a second scan agrees on the same missing files.
     */
    fun suspiciousShrink(expected: Set<String>, found: Set<String>): Set<String>? {
        if (expected.size < 10) return null
        val missing = expected - found
        return missing.takeIf { it.size * 5 > expected.size }
    }

    /**
     * A scan that stopped at its item cap did not see everything: a synced path it did not reach is not gone, so it is kept as it is
     * (never tombstoned, and so never deleted on the computer). Nothing when the scan was complete.
     */
    fun unseenWhenTruncated(manifest: Map<String, Entry>, found: Set<String>, truncated: Boolean): Set<String> =
        if (truncated) manifest.filter { (path, entry) -> !entry.deleted && path !in found }.keys else emptySet()

    /** F8b: an incoming file of [size] fits when [free] keeps [MIN_FREE_BYTES] after it. */
    fun enoughSpace(free: Long, size: Long): Boolean = size in 0..MAX_BUCKET_FILE_BYTES && free - size >= MIN_FREE_BYTES

    /** What one add may take: the files in, and how many were left out, by reason. */
    data class Admitted(val accepted: List<Int>, val tooLarge: Int, val bucketFull: Int, val overAddLimit: Int)

    /** F8c limits for one add of files with [sizes] into a Bucket holding [bytes] in [items] items. */
    fun admit(sizes: List<Long>, bytes: Long, items: Int, limit: Long = MAX_BUCKET_BYTES): Admitted {
        val accepted = mutableListOf<Int>()
        var tooLarge = 0
        var full = 0
        var over = 0
        var addBytes = 0L
        var total = bytes
        var count = items
        for ((index, size) in sizes.withIndex()) {
            when {
                size > MAX_BUCKET_FILE_BYTES -> tooLarge++
                accepted.size >= MAX_ADD_ITEMS || addBytes + size > MAX_ADD_BYTES -> over++
                total + size > limit || count >= MAX_BUCKET_ITEMS -> full++
                else -> {
                    accepted += index
                    addBytes += size
                    total += size
                    count++
                }
            }
        }
        return Admitted(accepted, tooLarge, full, over)
    }

    /** W0: a new or changed file is taken once it has held still for [WRITE_SETTLE_MS] (another app may still be writing it). */
    fun settled(previous: Pair<Stat, Long>?, stat: Stat, now: Long): Boolean =
        stat.dir || (previous != null && previous.first == stat && now - previous.second >= WRITE_SETTLE_MS)

    /** The next paths to request: at most [MAX_IN_FLIGHT] outstanding at once. */
    fun nextBatch(waiting: List<String>, outstanding: Int): List<String> = waiting.take((MAX_IN_FLIGHT - outstanding).coerceAtLeast(0))

    /**
     * F8c "Move to folder": [items] (path, is folder, and each folder's descendants) moved into
     * [target] ("" is the top). Each item's new path, or null when it would pass the depth limit.
     */
    fun moveInto(target: String, path: String, dir: Boolean, descendants: List<Pair<String, Boolean>>): String? {
        val name = path.substringAfterLast('/')
        val to = if (target.isEmpty()) name else "$target/$name"
        if (to == path || (dir && (target == path || target.startsWith("$path/")))) return null
        if (skipReason(to, dir) != null) return null
        return to.takeIf { descendants.all { (child, childDir) -> skipReason(to + child.removePrefix(path), childDir) == null } }
    }

    /** P6/W0: a Bucket that had files and suddenly scans empty (grant lost, folder deleted, card removed) is held, never tombstoned. */
    fun holdEmpty(manifest: Map<String, Entry>, found: Map<String, Stat>, confirmed: Boolean): Boolean =
        !confirmed && found.isEmpty() && manifest.values.any { !it.deleted }

    /** F8b: a text or link saved as a file: "Text <date time>.txt", or "<host> <date>.url" (a freedesktop link). */
    fun textItem(text: String, now: Long): Pair<String, ByteArray>? {
        val trimmed = text.trim()
        if (trimmed.isEmpty()) return null
        val link = Regex("^https?://[^\\s]+$").matches(trimmed)
        val stamp = SimpleDateFormat("yyyy-MM-dd HH.mm.ss", Locale.ROOT).format(Date(now))
        val (name, body) = if (link) {
            val host = runCatching { java.net.URI(trimmed).host }.getOrNull()?.removePrefix("www.")?.takeIf { it.isNotBlank() } ?: "Link"
            "${host.filter { it != '/' && it != '\\' && !it.isISOControl() }} ${stamp.substring(0, 10)}.url" to
                "[Desktop Entry]\nEncoding=UTF-8\nName=$host\nType=Link\nURL=$trimmed\n"
        } else {
            "Text $stamp.txt" to trimmed + "\n"
        }
        val bytes = body.toByteArray()
        return if (bytes.size > MAX_TEXT_BYTES || !validSegment(name)) null else name to bytes
    }

    fun validSha(sha: String) = sha.length == 64 && sha.all { it in '0'..'9' || it in 'a'..'f' || it in 'A'..'F' }
}
