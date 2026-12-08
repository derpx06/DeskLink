/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import java.util.UUID

/** 30 days + 1 h grace (notes-meta-v1 section 8): a note trashed longer ago than this is tombstoned by any device. */
const val TRASH_KEEP_MS = 30L * 24 * 3600 * 1000 + 3600 * 1000

private fun Note.field(name: String): Any? = meta.f[name]?.first

val Note.isArchived: Boolean get() = field("archived") == true

/** When the note went to the trash (ms), or null when it is not there. */
val Note.trashedAt: Long? get() = (field("trashed") as? Long)?.takeIf { it > 0 }

val Note.isTrashed: Boolean get() = trashedAt != null

/** The per-note look tokens, null when unset. */
val Note.icon: String? get() = (field("icon") as? String)?.takeIf { it.isNotEmpty() }
val Note.cover: String? get() = field("cover") as? String
val Note.font: String? get() = field("font") as? String
val Note.width: String? get() = field("width") as? String
val Note.small: Boolean get() = field("small") == true

private val LOOK_FIELDS = listOf("icon", "cover", "font", "width", "small")

// Shelf-level (pure, `now` injected) so every rule is testable without the Keystore; NotesStore wraps each in `with`.

fun Shelf.setArchived(id: String, archived: Boolean, now: Long) = applyMeta(id, "archived", archived, now)

fun Shelf.moveToTrash(id: String, now: Long) = applyMeta(id, "trashed", now, now)

/** Writes `[0, ts]`; false (nothing written) when the note is not in the trash. */
fun Shelf.restore(id: String, now: Long) = notes[id]?.isTrashed == true && applyMeta(id, "trashed", 0L, now)

/** An immediate tombstone through the ordinary delete path (so it syncs and drops the meta). False when it was already gone. */
fun Shelf.deleteForever(id: String, now: Long): Boolean = applyEdit(id, null, now) { it.copy(deleted = true) }.second != null

/** Tombstones notes trashed more than [TRASH_KEEP_MS] before [now]; the ids to push. */
fun Shelf.purgeExpired(now: Long): List<String> =
    notes.values.filter { n -> !n.deleted && n.trashedAt?.let { now - maxOf(it, n.created) > TRASH_KEEP_MS } == true }.map { it.id }.filter { deleteForever(it, now) }

/** A copy with the body, "<title> (copy)" and the look fields and the attachments (the blobs are shared, named by hash): not pinned, not archived or trashed, no reminder. New id, or null at the cap. */
fun Shelf.duplicate(id: String, now: Long, copySuffix: String, newId: String = UUID.randomUUID().toString()): String? {
    val src = notes[id]?.takeIf { !it.deleted } ?: return null
    if (notes.values.count { !it.deleted } >= Shelf.MAX_NOTES) return null
    val base = trimNote(src.title).ifEmpty { src.label }
    var meta = NoteMeta.EMPTY
    for (k in LOOK_FIELDS) src.meta.f[k]?.let { (v, _) -> meta = meta.with(k, v, now) ?: meta }
    meta = org.desklink.mobile.plugins.notes.att.AttManifest.carry(src.meta, meta)
    notes[newId] = Note(newId, "$base $copySuffix".takeCodePoints(Shelf.MAX_NOTE_TITLE_CHARS), src.body, created = now, modified = now, meta = meta)
    return newId
}
