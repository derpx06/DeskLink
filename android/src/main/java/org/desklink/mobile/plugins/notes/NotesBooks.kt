/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */
package org.desklink.mobile.plugins.notes

import org.json.JSONObject

/**
 * One notebook per computer (the desk keeps one per phone, `notes/books.rs`): a computer is sent, and can change,
 * only its own. [LOCAL] is "This phone", which syncs with nobody; with exactly one paired computer that computer
 * takes it, so a phone with one computer behaves as it always did.
 *
 * [computers] below is always the paired computers, id to name, in the order to offer them.
 */
class NotesBooks {
    val books = LinkedHashMap<String, Shelf>()

    /** The computers' names as last seen paired, so an unpaired computer's notebook keeps its name. */
    val names = LinkedHashMap<String, String>()

    /** The notebook the person picked, if they ever did: never picked means a computer's, not "This phone". */
    var selected: String? = null

    fun book(id: String): Shelf = books.getOrPut(id) { Shelf() }

    /** The notebooks to offer: every paired computer, then any other notebook that still holds something. */
    fun listing(computers: Map<String, String>): List<String> {
        val others = books.keys.filter { it !in computers && books.getValue(it).hasContent() }
        return (computers.keys + others).toList().ifEmpty { listOf(LOCAL) }
    }

    fun current(computers: Map<String, String>): String =
        selected?.takeIf { it in listing(computers) } ?: computers.keys.firstOrNull() ?: listing(computers).first()

    /** The notebook holding note [id]: the current one if it does, else whichever does. */
    fun bookOf(id: String, computers: Map<String, String>): String {
        val current = current(computers)
        if (books[current]?.notes?.containsKey(id) == true) return current
        return books.entries.firstOrNull { it.value.notes.containsKey(id) }?.key ?: current
    }

    /**
     * [new] is the computer that was [old], paired again under a new identity ([org.desklink.mobile.PairingReplacement]): it gets
     * its notebook back, unless its new one already holds something. A shared name alone is not enough: two people's laptops are
     * both called "ubuntu", and the second would have been sent the first one's notes.
     */
    fun adopt(old: String, new: String): Boolean {
        if (old == new || books[new]?.hasContent() == true) return false
        val shelf = books.remove(old) ?: return false
        shelf.forgetPeer(old)
        books[new] = shelf
        if (selected == old) selected = new
        names.remove(old)
        return true
    }

    /**
     * Brings the notebooks in line with [computers]: names are remembered and a sole computer takes "This phone".
     * True when anything changed.
     */
    fun resolve(computers: Map<String, String>): Boolean {
        var changed = false
        for ((id, name) in computers) if (names.put(id, name) != name) changed = true
        val only = computers.keys.singleOrNull()
        val local = books[LOCAL]
        if (only != null && local != null && local.hasAnything()) {
            val target = book(only)
            local.notes.forEach { (id, note) -> if ((target.notes[id]?.modified ?: -1) < note.modified) target.notes[id] = note }
            local.snippets.forEach { (id, snippet) -> if ((target.snippets[id]?.modified ?: -1) < snippet.modified) target.snippets[id] = snippet }
            books.remove(LOCAL)
            changed = true
        }
        return changed
    }

    fun toStored(): JSONObject = JSONObject()
        .put("version", VERSION)
        .put("selected", selected)
        .put("names", JSONObject().apply { names.forEach { (id, name) -> put(id, name) } })
        .put("books", JSONObject().apply { books.forEach { (id, shelf) -> put(id, shelf.toStored()) } })

    private fun Shelf.hasContent() = notes.values.any { !it.deleted } || snippets.values.any { !it.deleted }

    private fun Shelf.hasAnything() = notes.isNotEmpty() || snippets.isNotEmpty()

    companion object {
        const val LOCAL = ""
        const val VERSION = 3

        /** A version 3 file as it is; an older one (one shelf for every computer) split per computer. */
        fun fromStored(json: JSONObject): NotesBooks {
            val version = json.optInt("version", 1)
            require(version <= VERSION) { "written by a newer DeskLink" }
            if (version < VERSION) return split(Shelf.fromStored(json))
            return NotesBooks().apply {
                selected = if (json.has("selected")) json.optString("selected") else null
                json.optJSONObject("names")?.let { o -> o.keys().forEach { names[it] = o.optString(it) } }
                json.optJSONObject("books")?.let { o -> o.keys().forEach { id -> books[id] = Shelf.fromStored(o.getJSONObject(id)) } }
            }
        }

        /**
         * A note goes to the notebook of every computer known to hold it, with that computer's marks, so none is sent
         * anything it does not already have; a note no computer holds, and the snippets (which carry no marks), go to
         * "This phone".
         */
        fun split(shelf: Shelf): NotesBooks = NotesBooks().apply {
            if (shelf.snippets.isNotEmpty()) book(LOCAL).snippets.putAll(shelf.snippets)
            for ((id, note) in shelf.notes) {
                val holders = (shelf.held[id]?.keys.orEmpty() + shelf.sent[id]?.keys.orEmpty()).filter { it.isNotEmpty() }.toSortedSet()
                if (holders.isEmpty()) {
                    book(LOCAL).notes[id] = note
                    continue
                }
                for (peer in holders) {
                    val book = book(peer)
                    book.notes[id] = note
                    shelf.held[id]?.get(peer)?.let { book.held.getOrPut(id) { java.util.TreeMap() }[peer] = it }
                    shelf.sent[id]?.get(peer)?.let { book.sent.getOrPut(id) { java.util.TreeMap() }[peer] = it }
                    shelf.synced[id]?.let { book.synced[id] = it }
                }
            }
        }
    }
}
