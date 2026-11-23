/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile.plugins.notes

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.print.PrintAttributes
import android.print.PrintManager
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.core.content.FileProvider
import org.desklink.mobile.plugins.notes.editor.NoteExport
import java.io.File

/** Getting a note out of the app: share as Markdown file or plain text, copy as Markdown, print or save as PDF. */
internal object NoteShare {
    private const val DIR = "note-export"
    private var printing: WebView? = null

    /** The system share sheet with the note as a `.md` file (read-only grant) and its text, so a chat app takes it too. */
    fun shareMarkdown(context: Context, title: String, body: String) {
        val md = NoteExport.markdown(title, body)
        val dir = File(context.cacheDir, DIR).apply { deleteRecursively(); mkdirs() }
        val file = File(dir, NoteExport.fileName(title, "md")).apply { writeText(md) }
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
        val send = Intent(Intent.ACTION_SEND).setType("text/markdown")
            .putExtra(Intent.EXTRA_STREAM, uri).putExtra(Intent.EXTRA_SUBJECT, title).putExtra(Intent.EXTRA_TEXT, md)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        send.clipData = ClipData.newRawUri(file.name, uri)
        context.startActivity(Intent.createChooser(send, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    fun sharePlain(context: Context, title: String, body: String) {
        val send = Intent(Intent.ACTION_SEND).setType("text/plain")
            .putExtra(Intent.EXTRA_SUBJECT, title).putExtra(Intent.EXTRA_TEXT, NoteExport.plain(title, body))
        context.startActivity(Intent.createChooser(send, null).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    /** The Markdown on the clipboard, flagged sensitive so Android 13+ does not preview a private note on screen. */
    fun copyMarkdown(context: Context, title: String, body: String) {
        val clip = ClipData.newPlainText(title.ifBlank { "note" }, NoteExport.markdown(title, body))
        clip.description.extras = android.os.PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }
        context.getSystemService(ClipboardManager::class.java)?.setPrimaryClip(clip)
    }

    /** The print dialog (which also saves a PDF) for the note rendered as a page in a script-free WebView. */
    fun print(context: Context, title: String, body: String, look: org.desklink.mobile.plugins.notes.editor.PageLook) {
        val manager = context.getSystemService(Context.PRINT_SERVICE) as? PrintManager ?: return
        val job = NoteExport.fileName(title, "pdf").removeSuffix(".pdf")
        val web = WebView(context)
        web.settings.javaScriptEnabled = false
        web.settings.allowFileAccess = false
        web.settings.blockNetworkLoads = true
        web.webViewClient = object : WebViewClient() {
            override fun onPageFinished(view: WebView, url: String?) {
                manager.print(job, view.createPrintDocumentAdapter(job), PrintAttributes.Builder().build())
                printing = null
            }
        }
        printing = web   // a WebView that is not held is collected before it has loaded
        web.loadDataWithBaseURL(null, NoteExport.html(title, body, look.font, look.small), "text/html", "utf-8", null)
    }
}
