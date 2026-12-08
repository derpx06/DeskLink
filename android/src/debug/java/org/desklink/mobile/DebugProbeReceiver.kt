/* SPDX-License-Identifier: GPL-3.0-or-later */
package org.desklink.mobile

import android.content.BroadcastReceiver
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.util.Log
import org.desklink.mobile.plugins.clipboard.ClipboardPlugin
import org.desklink.mobile.plugins.share.SharePlugin
import java.security.MessageDigest
import java.util.Random

/**
 * Debug builds only: lets `.tools/soak/featsoak.py` start what otherwise needs a tap ("Send to computer", a share). Guarded by
 * the DUMP permission, which `adb shell` holds and no installed app does. Every result goes to logcat tag `DeskLink/Probe`
 * as `[DL-PROBE] ...`. Ops (extra `op`):
 *  - `clip`  `--es text T`: send T as a clipboard packet to every ready computer (what "Send to computer" does).
 *  - `file`  `--es name N --el size S [--el seed X]`: write S deterministic bytes to Download/N (MediaStore), share it with every
 *    ready computer, log its SHA-256. `file-rm --es name N` deletes it.
 */
class DebugProbeReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val op = intent.getStringExtra("op") ?: return
        val pending = goAsync()
        Thread({
            try { run(context, op, intent) } catch (e: Throwable) { Log.w(TAG, "[DL-PROBE] $op failed ${e.javaClass.simpleName}: ${e.message}") } finally { pending.finish() }
        }, "desklink-probe").start()
    }

    private fun ready() = org.desklink.mobile.DeskLinkApplication.getInstance().devices.values
        .filter { it.isPaired && it.hasActiveWebRtcFeatureTransport }

    private fun run(context: Context, op: String, intent: Intent) {
        when (op) {
            "clip" -> {
                val text = intent.getStringExtra("text") ?: return
                val sent = ready().mapNotNull { it.getPlugin(ClipboardPlugin::class.java) }.count { it.sendSelected(text) }
                Log.i(TAG, "[DL-PROBE] clip sent=$sent len=${text.length} h=${text.hashCode()}")
            }
            "file" -> {
                if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
                    Log.w(TAG, "[DL-PROBE] $op needs Android 10+ (MediaStore.Downloads); not run"); return
                }
                val name = intent.getStringExtra("name") ?: return
                val size = intent.getLongExtra("size", 0)
                val seed = intent.getLongExtra("seed", 1)
                val values = ContentValues().apply {
                    put(MediaStore.Downloads.DISPLAY_NAME, name)
                    put(MediaStore.Downloads.MIME_TYPE, "application/octet-stream")
                    put(MediaStore.Downloads.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
                }
                val uri = context.contentResolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: error("no MediaStore row")
                val digest = MessageDigest.getInstance("SHA-256")
                val rnd = Random(seed)
                context.contentResolver.openOutputStream(uri)!!.use { out ->
                    val buf = ByteArray(64 * 1024)
                    var left = size
                    while (left > 0) {
                        rnd.nextBytes(buf)
                        val n = minOf(left, buf.size.toLong()).toInt()
                        out.write(buf, 0, n); digest.update(buf, 0, n); left -= n
                    }
                }
                val hex = digest.digest().joinToString("") { "%02x".format(it) }
                Log.i(TAG, "[DL-PROBE] file written name=$name size=$size sha256=$hex")
                val share = Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_STREAM, uri).setType("application/octet-stream")
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                val shared = ready().mapNotNull { it.getPlugin(SharePlugin::class.java) }.count { it.share(share) }
                Log.i(TAG, "[DL-PROBE] file shared=$shared name=$name")
            }
            "file-rm" -> {
                if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) {
                    Log.w(TAG, "[DL-PROBE] $op needs Android 10+ (MediaStore.Downloads); not run"); return
                }
                val name = intent.getStringExtra("name") ?: return
                val n = context.contentResolver.delete(MediaStore.Downloads.EXTERNAL_CONTENT_URI, "${MediaStore.Downloads.DISPLAY_NAME} = ?", arrayOf(name))
                Log.i(TAG, "[DL-PROBE] file-rm name=$name rows=$n")
            }
            else -> Log.w(TAG, "[DL-PROBE] unknown op $op")
        }
    }

    private companion object { const val TAG = "DeskLink/Probe" }
}
