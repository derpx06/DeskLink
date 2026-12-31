/*
 * SPDX-FileCopyrightText: 2026 DeskLink contributors
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.ui.surfaces.widgets

import android.app.KeyguardManager
import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import android.os.Bundle
import android.text.format.DateUtils
import android.util.SizeF
import android.view.View
import android.widget.RemoteViews
import androidx.annotation.IdRes
import androidx.annotation.LayoutRes
import androidx.annotation.StringRes
import androidx.core.net.toUri
import org.desklink.mobile.R
import org.desklink.mobile.ui.MainActivity
import org.desklink.mobile.ui.surfaces.DeskSurfaces
import org.desklink.mobile.ui.surfaces.DeskWidgetActionReceiver
import java.util.concurrent.Executors

/**
 * The home-screen widget family, built from the same facts as the Home tiles ([WidgetFacts] and [WidgetRules]).
 * Nothing polls: [DeskSurfaces.refresh] redraws on a change, the system redraws on `updatePeriodMillis`
 * (30 minutes, which also corrects a picture left behind by a killed process), and each draw reads the live state.
 */
object DeskWidgets {
    private val family: List<FamilyWidget> = listOf(ComputerStatusWidget(), QuickActionsWidget(), NotesWidget(), TransfersWidget(), TerminalsWidget())

    /** The phone's screen went off and no one has unlocked it since: notes stay hidden even before the keyguard says so. */
    @Volatile
    internal var screenOff = false

    /** The facts of the last good read: a transient failure keeps the picture (or the last facts), it never says "No computer paired". */
    @Volatile
    private var lastFacts: Result? = null

    /** The computer's facts now, or the last good ones; null (skip this redraw) when there are none and the read failed. */
    internal fun facts(context: Context): Result? {
        runCatching { WidgetFacts.current(context) }.onSuccess { return Result(it).also { r -> lastFacts = r } }
        return lastFacts
    }

    /** [facts] is null when no computer is paired. */
    internal class Result(val facts: ComputerFacts?)

    /** Redraws every placed widget of the family. Cheap when there are none. */
    fun updateAll(context: Context) {
        val manager = AppWidgetManager.getInstance(context) ?: return
        val placed = family.map { it to manager.getAppWidgetIds(ComponentName(context, it.javaClass)) }.filter { it.second.isNotEmpty() }
        if (placed.isEmpty()) return
        val facts = facts(context) ?: return
        placed.forEach { (widget, ids) -> widget.update(context, manager, ids, facts.facts) }
    }

    /** Hides the notes at once when the screen goes off and shows them again when the phone is unlocked. */
    fun watchLock(app: Context) {
        val filter = IntentFilter().apply { addAction(Intent.ACTION_SCREEN_OFF); addAction(Intent.ACTION_USER_PRESENT) }
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                screenOff = intent.action == Intent.ACTION_SCREEN_OFF
                runCatching { NotesWidget.redraw(context) }
            }
        }
        runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) app.registerReceiver(receiver, filter, Context.RECEIVER_NOT_EXPORTED) else app.registerReceiver(receiver, filter)
        }
    }

    private const val WORKER = "desklink-widgets"
    private val worker = Executors.newSingleThreadExecutor { Thread(it, WORKER).apply { isDaemon = true } }

    internal fun onWorker() = Thread.currentThread().name == WORKER

    internal fun background(job: () -> Unit) = worker.execute { runCatching(job) }

    internal fun locked(context: Context): Boolean =
        screenOff || context.getSystemService(KeyguardManager::class.java)?.isKeyguardLocked == true

    // ---- taps ---------------------------------------------------------------------------------

    private const val FLAGS = PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE

    /** One PendingIntent per (kind, computer, extra): they differ in their data, which is what Android tells them apart by. */
    private fun key(kind: String, id: String?, extra: String = "") = "desklink-widget:///$kind/${id.orEmpty()}/$extra".toUri()

    private fun activity(context: Context, intent: Intent, kind: String, id: String?, extra: String = ""): PendingIntent =
        PendingIntent.getActivity(context, 0, intent.setData(key(kind, id, extra)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK), FLAGS)

    /** Opens the app on the computer's Home. */
    fun openApp(context: Context, id: String?): PendingIntent =
        activity(context, Intent(context, MainActivity::class.java).apply { if (id != null) putExtra(MainActivity.EXTRA_DEVICE_ID, id) }, "app", id)

    fun openFiles(context: Context, id: String?): PendingIntent =
        activity(context, Intent(context, MainActivity::class.java).putExtra(MainActivity.EXTRA_OPEN_FILES, true).apply { if (id != null) putExtra(MainActivity.EXTRA_DEVICE_ID, id) }, "files", id)

    fun newNote(context: Context): PendingIntent = activity(context, Intent(context, MainActivity::class.java).setAction(MainActivity.ACTION_NEW_NOTE), "note-new", null)

    /** "" opens the Notes list; an id opens that note. */
    fun openNote(context: Context, noteId: String): PendingIntent =
        activity(context, Intent(context, MainActivity::class.java).putExtra(MainActivity.EXTRA_NOTE_ID, noteId), "note", null, noteId)

    /** A button that checks the live state first, then opens the screen, the file picker, the clipboard or a terminal. */
    fun act(context: Context, action: WidgetAction, id: String?): PendingIntent =
        activity(
            context,
            Intent(context, WidgetActionActivity::class.java).putExtra(WidgetActionActivity.EXTRA_ACTION, action.name).apply { if (id != null) putExtra(WidgetActionActivity.EXTRA_DEVICE_ID, id) },
            "act-${action.name}", id,
        )

    /** Ring and Lock go out at once, through the existing non-exported receiver and its checks. */
    fun send(context: Context, action: DeskSurfaces.Action, id: String?): PendingIntent =
        PendingIntent.getBroadcast(
            context,
            200 + action.ordinal,
            Intent(context, DeskWidgetActionReceiver::class.java)
                .setAction(DeskWidgetActionReceiver.ACTION)
                .setData(key("send-${action.name}", id))
                .putExtra(DeskWidgetActionReceiver.EXTRA_ACTION, action.name)
                .apply { if (id != null) putExtra(DeskWidgetActionReceiver.EXTRA_DEVICE_ID, id) },
            FLAGS,
        )

    // ---- shared drawing -----------------------------------------------------------------------

    internal fun dot(tone: Tone): Int = when (tone) {
        Tone.OK -> R.drawable.widget_dot_mint
        Tone.WAIT -> R.drawable.widget_dot_amber
        Tone.OFF -> R.drawable.widget_dot_faint
    }

    internal fun clock(context: Context, at: Long): String = DateUtils.formatDateTime(context, at, DateUtils.FORMAT_SHOW_TIME)

    internal fun batteryText(context: Context, f: ComputerFacts): String? = f.batteryPercent?.let {
        context.getString(if (f.charging) R.string.widget_pc_battery_charging else R.string.widget_pc_battery, it)
    }

    /**
     * The look of "not now": the icon at 38 % and its label at 70 % (still 6:1 or better, so it can be read), with the reason in the
     * spoken name. The button stays and still answers a tap, with the reason. `View.setAlpha` can be called through RemoteViews
     * only from Android 12; before it that call broke the whole widget ("Can't load widget"), so there the icon's own image
     * is dimmed instead (`ImageView.setImageAlpha`) and the label keeps its colour.
     */
    internal fun setEnabledLook(views: RemoteViews, @IdRes icon: Int, @IdRes label: Int?, enabled: Boolean) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
            views.setFloat(icon, "setAlpha", if (enabled) 1f else 0.38f)
            if (label != null) views.setFloat(label, "setAlpha", if (enabled) 1f else 0.7f)
        } else {
            views.setInt(icon, "setImageAlpha", if (enabled) 255 else 97)
        }
    }

    /** A widget cell cannot grow with the font: past 130 % these texts (id to its sp) stop scaling, so no line is cut in half. */
    internal fun capText(context: Context, v: RemoteViews, vararg sizes: Pair<Int, Float>) {
        if (fontScale(context) > 1.3f) sizes.forEach { (id, sp) -> v.setTextViewTextSize(id, android.util.TypedValue.COMPLEX_UNIT_DIP, sp * 1.3f) }
    }

    internal fun fontScale(context: Context): Float = context.resources.configuration.fontScale

    /** "Lock arch-desk", or plain "Lock desk" when there is no computer to name. */
    internal fun named(context: Context, @StringRes withName: Int, @StringRes plain: Int, name: String?): String =
        if (name.isNullOrBlank()) context.getString(plain) else context.getString(withName, name)

    /** An action's spoken name: what it does, and when it is off, that it is off and why. */
    internal fun spokenAction(context: Context, label: String, enabled: Boolean, reason: String?): String =
        if (enabled) label else context.getString(R.string.widget_action_off, label, reason.orEmpty()).trim()

    /**
     * The header every computer widget shares (layout `widget_part_header`): the computer's name, its state as a dot and
     * words, and a tap ([tap]; none when the whole widget is the target) that opens the app on it. Not paired: "DeskLink",
     * "No computer paired", and the tap opens the app to pair one.
     */
    internal fun header(context: Context, v: RemoteViews, name: String?, tone: Tone, words: String, tap: PendingIntent?, detail: String? = null) {
        // What a button just did, for 3 s, in the place the state is read (never silent; the state is back after).
        val fresh = activeResult()
        val shownTone = if (fresh != null) (if (fresh.ok) Tone.OK else Tone.OFF) else tone
        val shownWords = fresh?.text ?: words
        val shownDetail = if (fresh != null) null else detail
        // Home's status line: the state in its colour, the rest ("· Wi-Fi · 33 ms") dim.
        val line = android.text.SpannableStringBuilder()
        val cut = shownWords.indexOf(" · ").takeIf { it > 0 } ?: shownWords.length
        val dim = context.getColor(R.color.widget_text_dim)
        line.append(shownWords.substring(0, cut))
        line.setSpan(android.text.style.ForegroundColorSpan(context.getColor(when (shownTone) { Tone.OK -> R.color.widget_mint; Tone.WAIT -> R.color.widget_amber; Tone.OFF -> R.color.widget_text_dim })), 0, cut, 0)
        val rest = listOfNotNull(shownWords.substring(cut).removePrefix(" · ").takeIf { it.isNotEmpty() }, shownDetail).joinToString(" · ")
        if (rest.isNotEmpty()) { val at = line.length; line.append(" · ").append(rest); line.setSpan(android.text.style.ForegroundColorSpan(dim), at, line.length, 0) }
        v.setTextViewText(R.id.w_status, line)
        v.setImageViewResource(R.id.w_dot, dot(shownTone))
        // The name as Home sets it: the display serif, a short suffix in italic and the accent ("manas-" + "82xf").
        val shown = name ?: context.getString(R.string.app_name)
        val (plain, suffix) = org.desklink.mobile.ui.compose.components.splitDeviceName(shown)
        val title = android.text.SpannableStringBuilder(plain)
        if (suffix.isNotEmpty()) {
            title.append(suffix)
            title.setSpan(android.text.style.StyleSpan(android.graphics.Typeface.ITALIC), plain.length, title.length, 0)
            title.setSpan(android.text.style.ForegroundColorSpan(context.getColor(R.color.widget_glyph)), plain.length, title.length, 0)
        }
        v.setTextViewText(R.id.w_name, title)
        capText(context, v, R.id.w_name to 26f, R.id.w_status to 11f)
        if (tap != null) {
            v.setOnClickPendingIntent(R.id.w_header, tap)
            val hint = if (name == null) context.getString(R.string.widget_not_paired_hint) else null
            v.setContentDescription(R.id.w_header, listOfNotNull(named(context, R.string.widget_cd_open, R.string.widget_cd_open_app, name), shownWords, shownDetail, hint).joinToString(". "))
        }
    }

    // ---- what a button just did ---------------------------------------------------------------

    /** The last button's outcome: shown in the header (and on its own button) for [RESULT_MS], then the state is back. */
    class ButtonResult(val text: String, val ok: Boolean, val action: WidgetAction?, val at: Long)

    @Volatile
    private var result: ButtonResult? = null

    const val RESULT_MS = 3_000L

    /** Whether a result made at [at] is still on show at [now]. */
    internal fun resultFresh(at: Long, now: Long) = now - at in 0 until RESULT_MS

    internal fun activeResult(now: Long = System.currentTimeMillis()): ButtonResult? = result?.takeIf { resultFresh(it.at, now) }

    /** "Sent" or "Didn't send · why": drawn at once and taken back after [RESULT_MS] by one redraw (no polling). */
    fun showResult(context: Context, text: String, ok: Boolean, action: WidgetAction? = null) {
        val app = context.applicationContext
        result = ButtonResult(text, ok, action, System.currentTimeMillis())
        val main = android.os.Handler(android.os.Looper.getMainLooper())
        main.post { runCatching { updateAll(app) } }
        main.postDelayed({ runCatching { updateAll(app) } }, RESULT_MS + 150)
    }
}

/** A widget of the family: one layout, or one per size band, rebuilt from the live facts each time. */
abstract class FamilyWidget : AppWidgetProvider() {
    /** The widths and heights (dp) it has a layout for, smallest first. */
    protected abstract val sizes: List<SizeF>

    abstract fun render(context: Context, facts: ComputerFacts?, size: SizeF): RemoteViews

    /** Reads the keystore or the disk: drawn off the main thread. */
    protected open val background = false

    /** A widget that draws off the main thread keeps the broadcast open until it has: a cold process is not killed mid-draw. */
    override fun onReceive(context: Context, intent: Intent) {
        if (!background) return super.onReceive(context, intent)
        val pending = goAsync()
        DeskWidgets.background { try { super.onReceive(context, intent) } finally { pending.finish() } }
    }

    override fun onUpdate(context: Context, manager: AppWidgetManager, ids: IntArray) = refresh(context, manager, ids)

    override fun onAppWidgetOptionsChanged(context: Context, manager: AppWidgetManager, id: Int, options: Bundle) = refresh(context, manager, intArrayOf(id))

    private fun refresh(context: Context, manager: AppWidgetManager, ids: IntArray) {
        val facts = DeskWidgets.facts(context) ?: return
        update(context, manager, ids, facts.facts)
    }

    fun update(context: Context, manager: AppWidgetManager, ids: IntArray, facts: ComputerFacts?) {
        val app = context.applicationContext
        val job = {
            ids.forEach { id ->
                val views = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                    RemoteViews(sizes.associateWith { render(app, facts, it) })
                } else {
                    val (w, h) = widgetBoundsDp(manager.getAppWidgetOptions(id), app.resources.configuration.orientation == android.content.res.Configuration.ORIENTATION_LANDSCAPE)
                    render(app, facts, sizes.lastOrNull { it.width <= w && it.height <= h } ?: sizes.first())
                }
                runCatching { manager.updateAppWidget(id, views) }
            }
        }
        if (background && !DeskWidgets.onWorker()) DeskWidgets.background(job) else job()
    }

    protected fun views(context: Context, @LayoutRes layout: Int) = RemoteViews(context.packageName, layout)

    protected fun RemoteViews.show(@IdRes id: Int, visible: Boolean) = setViewVisibility(id, if (visible) View.VISIBLE else View.GONE)
}

/**
 * The space (dp) a widget has before Android 12's SizeF lists: the options give the narrowest and widest, shortest and tallest it
 * can be, and which pair applies depends on the way the phone is held (portrait: narrow and tall; landscape: wide and short).
 * One rule for every widget, so the same widget never picks two layouts.
 */
internal fun widgetBoundsDp(options: Bundle, landscape: Boolean): Pair<Int, Int> =
    if (landscape) options.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_WIDTH) to options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_HEIGHT)
    else options.getInt(AppWidgetManager.OPTION_APPWIDGET_MIN_WIDTH) to options.getInt(AppWidgetManager.OPTION_APPWIDGET_MAX_HEIGHT)
