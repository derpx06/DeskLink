/*
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
package org.desklink.mobile.plugins.terminal

import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.Typeface
import android.os.SystemClock
import android.text.InputType
import android.util.TypedValue
import android.view.ActionMode
import android.view.GestureDetector
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import android.view.Menu
import android.view.MenuItem
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.widget.OverScroller
import androidx.core.content.edit
import com.termux.terminal.TerminalEmulator
import com.termux.terminal.TextStyle
import org.desklink.mobile.R
import org.desklink.mobile.plugins.mousepad.HardwareKeys
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.max
import kotlin.math.min

/**
 * Draws a [TerminalScreen] with Termux's [TerminalRenderer] and turns touch, IME and hardware
 * keys into bytes for the desktop. Deliberately thin: everything testable lives in
 * [TerminalScreen] and [TerminalKeys].
 */
@SuppressLint("ViewConstructor")
class TerminalView(context: Context, private val host: Host) : View(context), TerminalScreen.Listener {
    /** Sticky modifiers as they apply to the next key. */
    data class Modifiers(val ctrl: Boolean, val alt: Boolean)

    interface Host {
        fun send(bytes: ByteArray)

        /** The key bar's Ctrl/Alt for the key being typed; one-shots are disarmed by this call. */
        fun takeModifiers(): Modifiers

        /**
         * The grid this view could show changed (first layout, rotation, keyboard, font size), debounced.
         * A request: the screen has the size the desktop reports, which may be another. UI thread.
         */
        fun onGridChanged(rows: Int, cols: Int)

        /** The person tapped the terminal and probably wants the keyboard. */
        fun onTap()

        fun onFontSizeChanged(sizePx: Int)

        /** A link in the output was tapped: the screen asks before opening it ([TerminalLinkDialog]). UI thread. */
        fun onLinkTapped(url: String)
    }

    private var screen: TerminalScreen? = null
    private var textSizePx = 0

    /** Geist Mono (bundled, OFL-1.1; medium is its bold); the system monospace if it cannot be loaded. */
    private val painter = TerminalPainter(
        androidx.core.content.res.ResourcesCompat.getFont(context, R.font.geist_mono_regular) ?: Typeface.MONOSPACE,
        androidx.core.content.res.ResourcesCompat.getFont(context, R.font.geist_mono_medium) ?: Typeface.create(Typeface.MONOSPACE, Typeface.BOLD),
    )

    // Cell size in whole pixels (the painter's), and the viewport onto the screen's grid.
    private var fontWidth = 1
    private var lineSpacing = 1
    private var panX = 0
    private var pannedByHand = false // until the next key: then the view follows the cursor again
    private var panY = 0

    /**
     * Draw a grid wider than the view in a smaller font (the largest whole-pixel size that fits its
     * columns) instead of panning over it. A smaller real font, never a scaled bitmap.
     */
    var fitWidth = false
        set(value) {
            if (field == value) return
            field = value
            context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit { putBoolean(KEY_FIT, value) }
            applyMetrics()
            invalidate()
        }

    private val gridRunnable = Runnable { host.onGridChanged(lastRows, lastCols) }

    /** The grid this view's size and font could show, and so what it asks the desktop for. */
    private var lastRows = 0
    private var lastCols = 0

    /** Top visible row in the emulator's coordinates: 0 is the live screen, negative is scrollback. */
    private var topRow = 0
    private var scrollRemainder = 0f
    private var scaleAccumulator = 1f
    private val scroller = OverScroller(context)

    /** Pixels the content is shifted down by below [topRow] (pixel-smooth history scrolling); 0 at the live screen. */
    private var scrollRem = 0

    private val density = resources.displayMetrics.density
    private val padX = (PAD_X_DP * density).toInt()
    private val padY = (PAD_Y_DP * density).toInt()
    private val handleRadius = HANDLE_DP * density
    private val handlePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = HANDLE_COLOR }
    private var draggingHandle = 0

    /** The area the grid is laid out in: the view less its padding. */
    private fun areaW() = width - paddingLeft - paddingRight
    private fun areaH() = height - paddingTop - paddingBottom

    private fun toLive() {
        topRow = 0
        scrollRem = 0
        pannedByHand = false
    }

    // Selection, in emulator coordinates (rows are relative to the live screen, negative = scrollback).
    private var selecting = false
    private var dragSelecting = false
    private var anchorX = 0
    private var anchorY = 0
    private var cursorX = 0
    private var cursorY = 0
    private var selectionMode: ActionMode? = null

    private val updatePending = AtomicBoolean(false)
    private val pacer = TerminalFramePacer()

    private val scaling = ScaleGestureDetector(
        context,
        object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
            override fun onScale(detector: ScaleGestureDetector): Boolean {
                if (selecting) return true
                scaleAccumulator *= detector.scaleFactor
                // One point of font size per 10 % of pinch, so it tracks the fingers without thrashing the grid.
                if (scaleAccumulator > 1.1f) {
                    scaleAccumulator = 1f
                    setTextSizePx(textSizePx + 1)
                } else if (scaleAccumulator < 0.9f) {
                    scaleAccumulator = 1f
                    setTextSizePx(textSizePx - 1)
                }
                return true
            }
        },
    )

    private val gestures = GestureDetector(
        context,
        object : GestureDetector.SimpleOnGestureListener() {
            override fun onDown(e: MotionEvent): Boolean {
                scroller.forceFinished(true)
                return true
            }

            override fun onSingleTapUp(e: MotionEvent): Boolean {
                if (selecting) {
                    stopSelection()
                    return true
                }
                val s = screen ?: return true
                if (s.withEmulator { !it.isMouseTrackingActive }) linkAt(e)?.let { host.onLinkTapped(it); return true }
                if (s.withEmulator { it.isMouseTrackingActive }) {
                    // A tap is a click for programs that track the mouse (tmux, vim with mouse=a).
                    val (col, row) = screenCell(e)
                    host.send(s.input {
                        it.sendMouseEvent(TerminalEmulator.MOUSE_LEFT_BUTTON, col + 1, row + 1, true)
                        it.sendMouseEvent(TerminalEmulator.MOUSE_LEFT_BUTTON, col + 1, row + 1, false)
                    })
                }
                // ...and still the way to the keyboard: those programs take
                // typing too, and skipping this left no way to type into them.
                requestFocus()
                host.onTap()
                return true
            }

            override fun onScroll(e1: MotionEvent?, e2: MotionEvent, distanceX: Float, distanceY: Float): Boolean {
                if (screen == null || scaling.isInProgress) return true
                // A screen bigger than the view is panned over; only a vertical drag over one that
                // fits in height scrolls (history, wheel, arrows).
                if (maxPanX() > 0) {
                    panX = (panX + distanceX.toInt()).coerceIn(0, maxPanX())
                    pannedByHand = true
                    invalidate()
                }
                if (maxPanY() > 0) {
                    panY = (panY + distanceY.toInt()).coerceIn(0, maxPanY())
                    invalidate()
                    return true
                }
                if (!relativeScroll()) {
                    scrollByPixels(-distanceY.toInt())
                    return true
                }
                val distance = distanceY + scrollRemainder
                val rows = (distance / lineSpacing).toInt()
                scrollRemainder = distance - rows * lineSpacing
                scrollRows(rows, e2.x, e2.y)
                return true
            }

            override fun onFling(e1: MotionEvent?, e2: MotionEvent, velocityX: Float, velocityY: Float): Boolean {
                val s = screen ?: return true
                if (maxPanY() > 0) return true
                val relative = relativeScroll()
                val x = e2.x
                val y0 = e2.y
                if (relative) {
                    scroller.fling(0, 0, 0, -(velocityY * FLING_SCALE).toInt(), 0, 0, -rows() / 2, rows() / 2)
                } else {
                    val history = s.withEmulator { it.screen.activeTranscriptRows }
                    scroller.fling(0, TerminalScroll.offset(topRow, scrollRem, lineSpacing), 0, velocityY.toInt(), 0, 0, 0, history * lineSpacing)
                }
                postOnAnimation(object : Runnable {
                    private var lastY = 0

                    override fun run() {
                        if (scroller.isFinished) return
                        val more = scroller.computeScrollOffset()
                        val y = scroller.currY
                        if (relative) scrollRows(y - lastY, x, y0) else setScrollOffset(y)
                        lastY = y
                        if (more) postOnAnimation(this)
                    }
                })
                return true
            }

            override fun onLongPress(e: MotionEvent) {
                if (screen == null || scaling.isInProgress) return
                performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
                val (col, row) = screenCell(e)
                // The word under the finger, as everywhere on Android; dragging on takes more.
                word = screen?.wordAt(col, row + topRow) ?: col..col
                wordRow = row + topRow
                selectFromWord(col, wordRow)
                selecting = true
                dragSelecting = true
                invalidate()
            }
        },
    )

    init {
        setPadding(padX, padY, padX, padY)
        isFocusable = true
        isFocusableInTouchMode = true
        importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_YES
        contentDescription = context.getString(R.string.terminal_view_description)
        val stored = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getInt(KEY_FONT_PX, 0)
        textSizePx = if (stored > 0) {
            stored
        } else {
            TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_SP, DEFAULT_FONT_SP, resources.displayMetrics).toInt()
        }
        fitWidth = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).getBoolean(KEY_FIT, false)
        applyMetrics()
    }

    /** Shows [screen]. The screen outlives this view; only its listener is ours. */
    fun attach(screen: TerminalScreen) {
        this.screen?.takeIf { it.listener === this }?.listener = null
        this.screen = screen
        screen.listener = this
        lastRows = 0
        lastCols = 0
        toLive()
        stopSelection()
        applyMetrics()
        updateGrid(immediately = true)
        invalidate()
    }

    /** Whether the screen is bigger than the view, so dragging pans over it. */
    fun isPannable(): Boolean = maxPanX() > 0 || maxPanY() > 0

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        screen?.listener = this
        updateBlink()
    }

    /** Shown again after another screen: that one drew the same terminal at its own size and had its updates. */
    override fun onWindowVisibilityChanged(visibility: Int) {
        super.onWindowVisibilityChanged(visibility)
        val s = screen ?: return
        if (visibility != VISIBLE || s.listener === this) return
        s.listener = this
        lastRows = 0
        lastCols = 0
        updateGrid(immediately = true)
        invalidate()
    }

    override fun onDetachedFromWindow() {
        removeCallbacks(gridRunnable)
        removeCallbacks(blink)
        removeCallbacks(relaxRefresh)
        if (highRefresh) relaxRefresh.run()
        stopSelection()
        screen?.takeIf { it.listener === this }?.listener = null
        super.onDetachedFromWindow()
    }

    // ---- TerminalScreen.Listener (client thread) ----------------------------------------------

    override fun onScreenChanged(settled: Boolean) {
        synchronized(pacer) { pacer.changed(SystemClock.uptimeMillis(), settled) }
        // Coalesced: a flood of output costs one UI pass per frame, not one per chunk.
        if (updatePending.compareAndSet(false, true)) postOnAnimation(::frame)
    }

    /**
     * A vsync with output waiting: draw if the output has settled (see [TerminalFramePacer]), else look
     * again at the next one. A repaint that reached us in two chunks is never shown with half of it.
     */
    private fun frame() {
        updatePending.set(false)
        requestHighRefresh()
        val (due, waiting) = synchronized(pacer) { pacer.due(SystemClock.uptimeMillis()) to pacer.pending }
        if (due) {
            screenUpdated()
        } else if (waiting && updatePending.compareAndSet(false, true)) {
            postOnAnimation(::frame)
        }
    }

    private var highRefresh = false
    private val relaxRefresh = Runnable {
        highRefresh = false
        setPreferredRefreshRate(0f)
    }

    /** While output flows, ask the display for its fastest mode (120 Hz panels), and let go 1.5 s after the last frame. */
    private fun requestHighRefresh() {
        removeCallbacks(relaxRefresh)
        postDelayed(relaxRefresh, REFRESH_RELAX_MS)
        if (highRefresh) return
        highRefresh = true
        val best = display?.supportedModes?.maxOfOrNull { it.refreshRate } ?: return
        setPreferredRefreshRate(best)
    }

    private fun setPreferredRefreshRate(rate: Float) {
        var c = context
        while (c is android.content.ContextWrapper && c !is android.app.Activity) c = c.baseContext
        val w = (c as? android.app.Activity)?.window ?: return
        val attrs = w.attributes
        if (attrs.preferredRefreshRate == rate) return
        attrs.preferredRefreshRate = rate
        w.attributes = attrs
    }

    override fun onSnapshot() {
        post {
            toLive()
            stopSelection()
        }
    }

    override fun onBell() {
        post { performHapticFeedback(HapticFeedbackConstants.CONTEXT_CLICK) }
    }

    private fun screenUpdated() {
        val s = screen ?: return
        val (shift, history) = s.withEmulator {
            val shift = it.scrollCounter
            it.clearScrollCounter()
            shift to it.screen.activeTranscriptRows
        }
        val scrolledBack = topRow < 0
        // Output must not throw a reader back to the bottom: while scrolled back (or selecting) the view stays on the same text,
        // new lines only push it further into history. It returns to the live screen by scrolling down to it, or by typing.
        topRow = nextTopRow(topRow, shift, history, keepPlace = selecting || scrolledBack)
        if (topRow == 0 || topRow == -history) scrollRem = 0
        if (selecting) {
            anchorY -= shift
            cursorY -= shift
            wordRow -= shift
        }
        if (!selecting && !scrolledBack) followCursor()
        applyMetricsIfFit()
        invalidate()
    }

    // ---- metrics and layout ------------------------------------------------------------------------

    private fun gridSize(): Pair<Int, Int> = screen?.withEmulator { it.mColumns to it.mRows } ?: (lastCols to lastRows)

    /** Sets the painter's font: the chosen size, or the largest that fits the screen's columns in [fitWidth]. */
    private fun applyMetrics() {
        var px = textSizePx
        val (cols, _) = gridSize()
        if (fitWidth && width > 0 && cols > 0 && painter.metrics(px).first * cols > areaW()) {
            px = painter.fontSizeForColumns(cols, areaW(), MIN_FIT_PX, px)
        }
        painter.setTextSize(px)
        fontWidth = painter.cellWidth
        lineSpacing = painter.cellHeight
        clampPan()
    }

    private fun applyMetricsIfFit() {
        if (fitWidth) applyMetrics() else clampPan()
    }

    private fun setTextSizePx(size: Int) {
        val clamped = size.coerceIn(MIN_FONT_PX, MAX_FONT_PX)
        if (clamped == textSizePx) return
        textSizePx = clamped
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit { putInt(KEY_FONT_PX, clamped) }
        applyMetrics()
        updateGrid()
        host.onFontSizeChanged(clamped)
        invalidate()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        applyMetrics()
        updateGrid()
    }

    private fun rows(): Int = lastRows

    /**
     * Works out what the view could show at the chosen font and asks for it, a moment after the last
     * change (the keyboard animating in is one change per frame). The screen itself keeps the size
     * the desktop reports; see [TerminalScreen].
     */
    private fun updateGrid(immediately: Boolean = false) {
        if (screen == null || width == 0 || height == 0) return
        val (cellW, cellH) = painter.metrics(textSizePx)
        val cols = max(MIN_COLS, areaW() / cellW)
        val rows = max(MIN_CELLS, areaH() / cellH)
        if (cols == lastCols && rows == lastRows) return
        val first = lastCols == 0
        lastCols = cols
        lastRows = rows
        context.getSharedPreferences(PREFS, Context.MODE_PRIVATE).edit { putInt(KEY_ROWS, rows).putInt(KEY_COLS, cols) }
        removeCallbacks(gridRunnable)
        if (immediately || first) gridRunnable.run() else postDelayed(gridRunnable, GRID_DEBOUNCE_MS)
    }

    // ---- viewport ----------------------------------------------------------------------------------

    private fun maxPanX(): Int = max(0, gridSize().first * fontWidth - areaW())

    private fun maxPanY(): Int = max(0, gridSize().second * lineSpacing - areaH())

    private fun clampPan() {
        panX = panX.coerceIn(0, maxPanX())
        panY = panY.coerceIn(0, maxPanY())
    }

    /** Keeps the cursor inside the view when the screen is bigger than it. */
    private fun followCursor() {
        if (maxPanX() == 0 && maxPanY() == 0) return
        val (cx, cy) = screen?.withEmulator { it.cursorCol to it.cursorRow } ?: return
        val left = cx * fontWidth
        val top = cy * lineSpacing
        // The start of the lines stays in sight whenever the cursor fits beside it.
        if (!pannedByHand && left + fontWidth <= areaW()) panX = 0
        else if (left < panX) panX = left else if (left + fontWidth > panX + areaW()) panX = left + fontWidth - areaW()
        if (top < panY) panY = top else if (top + lineSpacing > panY + areaH()) panY = top + lineSpacing - areaH()
        clampPan()
    }

    override fun onDraw(canvas: Canvas) {
        val s = screen
        if (s == null) {
            canvas.drawColor(0xFF000000.toInt())
            return
        }
        val selection = if (selecting) selectionBounds().let { (y1, y2, x1, x2) -> TerminalPainter.Selection(y1, y2, x1, x2) } else null
        // Copy what the frame needs under the emulator lock, draw outside it: a flood on the client thread is never blocked by a draw.
        val (snap, background) = s.withEmulator { emulator ->
            painter.snapshot(emulator, topRow, extraAbove = scrollRem > 0) to emulator.mColors.mCurrentColors[TextStyle.COLOR_INDEX_BACKGROUND]
        }
        canvas.drawColor(background)
        canvas.save()
        canvas.clipRect(paddingLeft, paddingTop, width - paddingRight, height - paddingBottom)
        canvas.translate((paddingLeft - panX).toFloat(), (paddingTop - panY + scrollRem).toFloat())
        painter.cursorHollow = !hasFocus()
        painter.draw(canvas, snap, selection, cursorOn = cursorPhase)
        canvas.restore()
        if (selecting && !dragSelecting) drawHandles(canvas)
    }

    /** Teardrop handles under the selection's two ends. */
    private fun drawHandles(canvas: Canvas) {
        val (startX, startY, endX, endY) = handlePoints()
        for ((x, y, left) in listOf(Triple(startX, startY, true), Triple(endX, endY, false))) {
            canvas.drawCircle(x, y + handleRadius, handleRadius, handlePaint)
            // The pointed corner towards the text, like the system's handles.
            canvas.drawRect(if (left) x else x - handleRadius, y, if (left) x + handleRadius else x, y + handleRadius, handlePaint)
        }
    }

    /** View coordinates of the start handle's and end handle's tips (bottom-left of the first cell, bottom-right of the last). */
    private fun handlePoints(): List<Float> {
        val (y1, y2, x1, x2) = selectionBounds()
        val sx = (paddingLeft + x1 * fontWidth - panX).toFloat()
        val sy = (paddingTop + (y1 - topRow + 1) * lineSpacing - panY + scrollRem).toFloat()
        val ex = (paddingLeft + (x2 + 1) * fontWidth - panX).toFloat()
        val ey = (paddingTop + (y2 - topRow + 1) * lineSpacing - panY + scrollRem).toFloat()
        return listOf(sx, sy, ex, ey)
    }

    /** 1 = start, 2 = end handle if [x],[y] is on one, else 0. */
    private fun handleAt(x: Float, y: Float): Int {
        val (sx, sy, ex, ey) = handlePoints()
        val reach = handleRadius * 2.2f
        fun hit(hx: Float, hy: Float) = abs(x - hx) < reach && y > hy - reach / 2 && y < hy + reach * 1.5f
        return when {
            hit(ex, ey) -> 2
            hit(sx, sy) -> 1
            else -> 0
        }
    }

    private fun selectionBounds(): IntArray {
        if (!selecting) return intArrayOf(Int.MAX_VALUE, Int.MIN_VALUE, 0, 0)
        val forward = anchorY < cursorY || (anchorY == cursorY && anchorX <= cursorX)
        return if (forward) intArrayOf(anchorY, cursorY, anchorX, cursorX) else intArrayOf(cursorY, anchorY, cursorX, anchorX)
    }

    // ---- touch --------------------------------------------------------------------------------------

    private fun screenCell(e: MotionEvent): Pair<Int, Int> = screenCell(e.x, e.y)

    private fun screenCell(x: Float, y: Float): Pair<Int, Int> {
        val (cols, rows) = gridSize()
        val col = Math.floorDiv((x - paddingLeft + panX).toInt(), fontWidth).coerceIn(0, max(0, cols - 1))
        // One row above the first while the view is part-way between two rows (pixel scrolling).
        val row = Math.floorDiv((y - paddingTop + panY - scrollRem).toInt(), lineSpacing).coerceIn(if (scrollRem > 0) -1 else 0, max(0, rows - 1))
        return col to row
    }

    /** Whether a drag goes to the program (mouse wheel, arrow keys) instead of the history. */
    private fun relativeScroll(): Boolean = screen?.withEmulator { it.isMouseTrackingActive || it.isAlternateBufferActive } == true

    /** Scrolls history by [dy] pixels back (positive) or towards the live screen (negative). */
    private fun scrollByPixels(dy: Int) = setScrollOffset(TerminalScroll.offset(topRow, scrollRem, lineSpacing) + dy)

    private fun setScrollOffset(offset: Int) {
        val history = screen?.withEmulator { it.screen.activeTranscriptRows } ?: return
        val (row, rem) = TerminalScroll.split(offset, lineSpacing, history)
        if (row == topRow && rem == scrollRem) return
        topRow = row
        scrollRem = rem
        invalidate()
    }

    /** The web link under the tap, if any. */
    private fun linkAt(e: MotionEvent): String? {
        val s = screen ?: return null
        val (col, row) = screenCell(e)
        val y = row + topRow
        val line = s.withEmulator { it.getSelectedText(0, y, it.mColumns - 1, y) }
        return TerminalLinks.at(line, col)
    }

    private fun scrollRows(rowsDown: Int, x: Float, y: Float) {
        val s = screen ?: return
        val up = rowsDown < 0
        val (col, row) = screenCell(x, y)
        repeat(abs(rowsDown)) {
            val (mouse, alt, cursorApp) = s.withEmulator {
                Triple(it.isMouseTrackingActive, it.isAlternateBufferActive, it.isCursorKeysApplicationMode)
            }
            when {
                // The program handles the mouse: give it wheel events.
                mouse -> host.send(s.input {
                    it.sendMouseEvent(
                        if (up) TerminalEmulator.MOUSE_WHEELUP_BUTTON else TerminalEmulator.MOUSE_WHEELDOWN_BUTTON,
                        col + 1,
                        row + 1,
                        true,
                    )
                })
                // less, man, vim without a mouse: there is no scrollback to move, so page with the arrows.
                alt -> TerminalKeys.key(
                    if (up) KeyEvent.KEYCODE_DPAD_UP else KeyEvent.KEYCODE_DPAD_DOWN,
                    cursorApp = cursorApp,
                )?.let(host::send)
                else -> {
                    val history = s.withEmulator { it.screen.activeTranscriptRows }
                    topRow = (topRow + if (up) -1 else 1).coerceIn(-history, 0)
                }
            }
        }
        invalidate()
    }

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (dragSelecting) {
            when (event.actionMasked) {
                MotionEvent.ACTION_MOVE -> {
                    val (col, row) = screenCell(event)
                    selectFromWord(col, row + topRow)
                    invalidate()
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    dragSelecting = false
                    showSelectionMenu()
                }
            }
            return true
        }
        if (selecting) {
            if (event.actionMasked == MotionEvent.ACTION_DOWN) draggingHandle = handleAt(event.x, event.y)
            if (draggingHandle != 0) {
                if (event.actionMasked == MotionEvent.ACTION_MOVE) {
                    // Hold the other end where it is; the dragged one follows the finger (a little above it, so it is not hidden).
                    val (y1, y2, x1, x2) = selectionBounds()
                    val (col, row) = screenCell(event.x, event.y - handleRadius * 2)
                    if (draggingHandle == 1) {
                        anchorX = col; anchorY = row + topRow; cursorX = x2; cursorY = y2
                    } else {
                        anchorX = x1; anchorY = y1; cursorX = col; cursorY = row + topRow
                    }
                    invalidate()
                } else if (event.actionMasked == MotionEvent.ACTION_UP || event.actionMasked == MotionEvent.ACTION_CANCEL) {
                    draggingHandle = 0
                    selectionMode?.invalidateContentRect()
                }
                return true
            }
        }
        scaling.onTouchEvent(event)
        if (!scaling.isInProgress) gestures.onTouchEvent(event)
        if (event.actionMasked == MotionEvent.ACTION_UP || event.actionMasked == MotionEvent.ACTION_CANCEL) {
            scrollRemainder = 0f
        }
        return true
    }

    // ---- selection ----------------------------------------------------------------------------------

    /** The word a long press took, on [wordRow]: a drag extends it and never cuts into it. */
    private var word = 0..0
    private var wordRow = 0

    private fun selectFromWord(col: Int, row: Int) {
        val before = row < wordRow || row == wordRow && col < word.first
        val after = row > wordRow || row == wordRow && col > word.last
        anchorX = if (before) word.last else word.first
        anchorY = wordRow
        cursorX = if (before || after) col else word.last
        cursorY = if (before || after) row else wordRow
    }

    private fun showSelectionMenu() {
        selectionMode?.finish()
        selectionMode = startActionMode(
            object : ActionMode.Callback2() {
                override fun onCreateActionMode(mode: ActionMode, menu: Menu): Boolean {
                    menu.add(Menu.NONE, MENU_COPY, 0, R.string.terminal_copy)
                    menu.add(Menu.NONE, MENU_SELECT_ALL, 1, R.string.terminal_select_all)
                    return true
                }

                override fun onPrepareActionMode(mode: ActionMode, menu: Menu) = false

                override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean {
                    when (item.itemId) {
                        MENU_COPY -> {
                            copySelection()
                            mode.finish()
                        }
                        MENU_SELECT_ALL -> selectAll()
                    }
                    return true
                }

                override fun onDestroyActionMode(mode: ActionMode) {
                    selectionMode = null
                    stopSelection()
                }

                override fun onGetContentRect(mode: ActionMode, view: View, outRect: Rect) {
                    val (y1, _, x1, _) = selectionBounds()
                    val top = (paddingTop + (y1 - topRow) * lineSpacing - panY + scrollRem).coerceIn(0, height)
                    val left = (paddingLeft + x1 * fontWidth - panX).coerceIn(0, width)
                    outRect.set(left, top, left + 1, top + lineSpacing)
                }
            },
            ActionMode.TYPE_FLOATING,
        )
    }

    private fun selectAll() {
        val s = screen ?: return
        val history = s.withEmulator { it.screen.activeTranscriptRows }
        anchorX = 0
        anchorY = -history
        val (cols, rows) = gridSize()
        cursorX = cols - 1
        cursorY = rows - 1
        invalidate()
    }

    private fun copySelection() {
        val s = screen ?: return
        val (y1, y2, x1, x2) = selectionBounds()
        // "Select all" takes the empty rows under the last line too: nobody means to paste those.
        val text = s.withEmulator { it.getSelectedText(x1, y1, x2, y2) }.trimEnd('\n')
        if (text.isNotEmpty()) {
            val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            clipboard.setPrimaryClip(ClipData.newPlainText(context.getString(R.string.terminal_clip_label), text))
        }
    }

    fun stopSelection() {
        selectionMode?.finish()
        selectionMode = null
        if (selecting) {
            selecting = false
            dragSelecting = false
            invalidate()
        }
    }

    // ---- keyboard ---------------------------------------------------------------------------------

    /** The cursor blinks (about 1 Hz) only while this view has the keys; an unfocused terminal shows it steady. */
    private var cursorPhase = true
    private val blink = object : Runnable {
        override fun run() {
            cursorPhase = !cursorPhase
            invalidateCursor()
            postDelayed(this, BLINK_MS)
        }
    }

    /** Only the cursor's cell changes between blink phases: dirty that rect, not the view. */
    private fun invalidateCursor() {
        val s = screen
        if (s == null || selecting) return invalidate()
        val (cx, cy) = s.withEmulator { it.cursorCol to it.cursorRow }
        val left = paddingLeft + cx * fontWidth - panX
        val top = paddingTop + (cy - topRow) * lineSpacing - panY + scrollRem
        invalidate(left, top, left + 2 * fontWidth, top + lineSpacing)
    }

    private fun updateBlink() {
        removeCallbacks(blink)
        cursorPhase = true
        if (hasFocus() && isAttachedToWindow) postDelayed(blink, BLINK_MS)
        invalidate()
    }

    override fun onFocusChanged(gainFocus: Boolean, direction: Int, previouslyFocusedRect: Rect?) {
        super.onFocusChanged(gainFocus, direction, previouslyFocusedRect)
        updateBlink()
    }

    fun showKeyboard() {
        requestFocus()
        // Compose may have moved focus around: start the IME's connection afresh, then ask for it both ways.
        (context.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager).restartInput(this)
        // An explicit request: SHOW_IMPLICIT may be refused, and was.
        androidx.core.view.ViewCompat.getWindowInsetsController(this)
            ?.show(androidx.core.view.WindowInsetsCompat.Type.ime())
            ?: (context.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager)
                .showSoftInput(this, 0)
    }

    fun hideKeyboard() {
        (context.getSystemService(Context.INPUT_METHOD_SERVICE) as InputMethodManager)
            .hideSoftInputFromWindow(windowToken, 0)
    }

    override fun onCheckIsTextEditor(): Boolean = true

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
        // No suggestions, so keyboards send characters at once instead of composing and
        // autocorrecting. TYPE_CLASS_TEXT is required: without a class this reads as TYPE_NULL, and some
        // keyboards then refuse to open. Never a password variation: ColorOS blacks out every screen
        // capture (screenshots and screen sharing) while a password field has the keyboard.
        outAttrs.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_FULLSCREEN or EditorInfo.IME_FLAG_NO_EXTRACT_UI
        return object : BaseInputConnection(this, true) {
            // What the keyboard is still composing has already gone to the session: a terminal has no "pending" text, and
            // keyboards that keep the last word composing until the next key (the tablet's did) left the last letters of
            // everything typed unsent ("ech" of "echo"). So every change is sent as what changed, against a mirror of what
            // this keyboard has typed since the last Enter or key: a word it finishes, declares composing again or re-sends
            // (Gboard after a Backspace, resynchronising keyboards) is the same text and sends nothing twice.
            private val mirror = StringBuilder()
            private var compStart = -1
            private var epoch = keyEpoch

            private fun fresh() {
                if (epoch != keyEpoch) { mirror.setLength(0); compStart = -1; epoch = keyEpoch }
            }

            override fun setComposingText(text: CharSequence, newCursorPosition: Int): Boolean {
                fresh()
                val start = if (compStart in 0..mirror.length) compStart else mirror.length
                replace(start, text.toString())
                compStart = start
                return true
            }

            override fun commitText(text: CharSequence, newCursorPosition: Int): Boolean {
                fresh()
                replace(if (compStart in 0..mirror.length) compStart else mirror.length, text.toString())
                compStart = -1
                return true
            }

            override fun finishComposingText(): Boolean {
                compStart = -1
                return true
            }

            override fun setComposingRegion(start: Int, end: Int): Boolean {
                fresh()
                // Only a region ending at the cursor is text this mirror knows; anything else starts over.
                compStart = if (end == mirror.length && start in 0..end) start else -1
                return true
            }

            override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
                fresh()
                // Some IMEs (Samsung with spell check) delete several characters at once.
                repeat(beforeLength) { sendKey(KeyEvent.KEYCODE_DEL, null) }
                mirror.setLength(maxOf(0, mirror.length - beforeLength))
                if (compStart > mirror.length) compStart = -1
                return true
            }

            override fun getTextBeforeCursor(n: Int, flags: Int): CharSequence = mirror.takeLast(maxOf(0, n)).toString()
            override fun getTextAfterCursor(n: Int, flags: Int): CharSequence = ""
            override fun getSelectedText(flags: Int): CharSequence? = null

            /** Makes mirror[start..] read [next], sending only the difference (Backspaces, then the new tail). */
            private fun replace(start: Int, next: String) {
                val old = mirror.substring(start)
                var keep = 0
                while (keep < old.length && keep < next.length && old[keep] == next[keep]) keep++
                // Never between the halves of a surrogate pair.
                if (keep in 1 until old.length && Character.isHighSurrogate(old[keep - 1])) keep--
                repeat(old.codePointCount(keep, old.length)) { sendKey(KeyEvent.KEYCODE_DEL, null) }
                val rest = next.substring(keep)
                if (rest.isNotEmpty()) sendText(rest)
                mirror.setLength(start)
                mirror.append(next)
                if ('\n' in next) { mirror.setLength(0); compStart = -1 } // a new line: nothing before it is editable
                if (mirror.length > MIRROR_MAX) { val cut = mirror.length - MIRROR_MAX; mirror.delete(0, cut); compStart = -1 }
            }
        }
    }

    /** IME text, in one send. A bare newline is the Enter key. */
    private fun sendText(text: String) {
        stopSelection()
        toLive()
        val modifiers = host.takeModifiers()
        host.send(TerminalKeys.text(text.replace('\n', '\r'), modifiers.ctrl, modifiers.alt))
    }

    /** Bumped by every key that does not come from the keyboard's text: its mirror then starts over. */
    private var keyEpoch = 0

    private val hardwareKeys = HardwareKeys()

    private fun sendKey(keyCode: Int, event: KeyEvent?): Boolean {
        val s = screen ?: return false
        if (event != null) keyEpoch++
        stopSelection()
        toLive()
        val modifiers = host.takeModifiers()
        // AltGr makes a character (@ on a German keyboard): it is not Alt then.
        val altGr = event?.let { HardwareKeys.altGr(it) } ?: 0
        val ctrl = modifiers.ctrl || event?.isCtrlPressed == true
        val alt = modifiers.alt || (event?.isAltPressed == true && altGr == 0)
        val (cursorApp, keypadApp) = s.withEmulator { it.isCursorKeysApplicationMode to it.isKeypadApplicationMode }
        val bytes = TerminalKeys.key(
            keyCode,
            ctrl = ctrl,
            alt = alt,
            shift = event?.isShiftPressed == true,
            cursorApp = cursorApp,
            keypadApp = keypadApp,
        )
        if (bytes != null) {
            hardwareKeys.clear()
            host.send(bytes)
            return true
        }
        // Ctrl and left Alt are applied by TerminalKeys, so they must not also change the character
        // (Alt+B would otherwise arrive as a composed symbol); right Alt stays for AltGr layouts.
        val meta = (event?.metaState ?: 0) and (KeyEvent.META_CTRL_MASK or KeyEvent.META_ALT_ON or KeyEvent.META_ALT_LEFT_ON).inv()
        val typed = when {
            altGr != 0 -> altGr
            event == null -> 0
            // A right Alt that makes nothing of this key: Alt with the plain character.
            else -> event.getUnicodeChar(meta).takeIf { it != 0 } ?: event.getUnicodeChar(meta and KeyEvent.META_ALT_MASK.inv())
        }
        val codePoint = typed and CODE_POINT_MASK
        if (codePoint == 0 || !Character.isValidCodePoint(codePoint)) return false
        val text = if (ctrl || alt) {
            hardwareKeys.clear()
            String(Character.toChars(codePoint))
        } else {
            hardwareKeys.compose(typed) ?: return true // an accent, waiting for its letter
        }
        host.send(TerminalKeys.text(text, ctrl, alt))
        return true
    }

    /** A mouse wheel scrolls history (or goes to the program that asked for the mouse); with Ctrl it changes the font size. */
    override fun onGenericMotionEvent(event: MotionEvent): Boolean {
        if (event.action == MotionEvent.ACTION_SCROLL && event.isFromSource(android.view.InputDevice.SOURCE_CLASS_POINTER)) {
            val v = event.getAxisValue(MotionEvent.AXIS_VSCROLL)
            if (v == 0f) return false
            if (event.metaState and KeyEvent.META_CTRL_ON != 0) setTextSizePx(textSizePx + if (v > 0) 1 else -1)
            else scrollRows(if (v > 0) -3 else 3, event.x, event.y)
            return true
        }
        return super.onGenericMotionEvent(event)
    }

    /** Ctrl+Shift+C / V copy and paste, Ctrl+Shift+Up leaves the terminal, Ctrl +, - and 0 the font size: what a desktop terminal does, for a tablet with a keyboard. */
    private fun shortcut(keyCode: Int, event: KeyEvent): Boolean {
        if (!event.isCtrlPressed) return false
        if (event.isShiftPressed) {
            when (keyCode) {
                KeyEvent.KEYCODE_C -> { if (selecting) copySelection(); return true }
                KeyEvent.KEYCODE_V -> {
                    val s = screen ?: return true
                    stopSelection()
                    toLive()
                    pasteClipboard(context, s, host::send)?.let { org.desklink.mobile.ui.compose.components.DeskToast.show(context, it) }
                    return true
                }
                // The way out for a keyboard: Tab, the arrows and Esc all belong to the shell.
                KeyEvent.KEYCODE_DPAD_UP -> {
                    val next = focusSearch(FOCUS_UP) ?: parent?.focusSearch(this, FOCUS_BACKWARD)
                    if (next == null || next === this || !next.requestFocus()) clearFocus()
                    return true
                }
            }
        }
        when (keyCode) {
            KeyEvent.KEYCODE_PLUS, KeyEvent.KEYCODE_EQUALS, KeyEvent.KEYCODE_NUMPAD_ADD -> { setTextSizePx(textSizePx + 1); return true }
            KeyEvent.KEYCODE_MINUS, KeyEvent.KEYCODE_NUMPAD_SUBTRACT -> { setTextSizePx(textSizePx - 1); return true }
        }
        return false
    }

    /** TalkBack reads what is on the screen, not just "Terminal": the last lines, capped. */
    override fun onInitializeAccessibilityNodeInfo(info: android.view.accessibility.AccessibilityNodeInfo) {
        super.onInitializeAccessibilityNodeInfo(info)
        val lines = screen?.tailLines(A11Y_LINES).orEmpty()
        if (lines.isNotEmpty()) info.text = lines.joinToString("\n").takeLast(A11Y_CHARS)
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        // Back, volume, home and friends belong to the system and the activity.
        // A modifier on its own is no key yet: Ctrl on the way to Ctrl+Shift+C must not drop the selection or leave the history.
        if (event.isSystem || keyCode == KeyEvent.KEYCODE_BACK || KeyEvent.isModifierKey(keyCode)) return super.onKeyDown(keyCode, event)
        if (shortcut(keyCode, event)) return true
        return sendKey(keyCode, event) || super.onKeyDown(keyCode, event)
    }

    companion object {
        /** Pastes the clipboard into [screen] through [send]; the words to say when there is nothing to paste or too much. */
        internal fun pasteClipboard(context: Context, screen: TerminalScreen, send: (ByteArray) -> Unit): Int? {
            val clip = (context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager).primaryClip
            val text = clip?.takeIf { it.itemCount > 0 }?.getItemAt(0)?.coerceToText(context)?.toString()
            return when {
                text.isNullOrEmpty() -> R.string.terminal_paste_empty
                text.length > TerminalActivity.MAX_PASTE_CHARS -> R.string.terminal_paste_too_large
                // The emulator applies bracketed-paste mode and normalises newlines, exactly as a desktop terminal does.
                else -> { send(screen.pasteBytes(text)); null }
            }
        }

        /**
         * The top row after output of [shift] new lines ([history] rows of scrollback): the live screen (0) when the reader is at
         * the bottom, else the same text ([keepPlace]): the row moves up with the new lines, never past the oldest history.
         */
        internal fun nextTopRow(topRow: Int, shift: Int, history: Int, keepPlace: Boolean): Int =
            if (keepPlace) (topRow - shift).coerceIn(-history, 0) else 0

        private const val BLINK_MS = 530L
        /** The keyboard mirror keeps this much typed text (a terminal line); older text is not editable anyway. */
        private const val MIRROR_MAX = 200
        private const val PAD_X_DP = 6f
        private const val PAD_Y_DP = 4f
        private const val HANDLE_DP = 10f
        private const val HANDLE_COLOR = 0xFF4C8DFF.toInt()
        private const val REFRESH_RELAX_MS = 1500L
        /** The (rows, columns) the terminal screen last asked for, else the fallbacks. */
        fun rememberedGrid(context: Context, fallbackRows: Int, fallbackCols: Int): Pair<Int, Int> {
            val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
            return prefs.getInt(KEY_ROWS, fallbackRows) to prefs.getInt(KEY_COLS, fallbackCols)
        }

        private const val PREFS = "desklink_terminal_view"
        private const val KEY_FONT_PX = "font_px"
        private const val DEFAULT_FONT_SP = 13f
        private const val MIN_FONT_PX = 14
        private const val MAX_FONT_PX = 120
        private const val MIN_CELLS = 4

        /** The fewest columns the view asks for: Claude Code and Codex lay out sensibly from here. */
        private const val MIN_COLS = 40
        private const val MIN_FIT_PX = 6
        private const val KEY_FIT = "fit_width"
        private const val KEY_ROWS = "grid_rows"
        private const val KEY_COLS = "grid_cols"
        private const val GRID_DEBOUNCE_MS = 150L
        private const val FLING_SCALE = 0.25f // alternate-screen / mouse flings only: history scrolls at the finger's own speed
        private const val MENU_COPY = 1
        private const val A11Y_LINES = 24
        private const val A11Y_CHARS = 2000
        private const val MENU_SELECT_ALL = 2

        /** Strips the dead-key flag from `getUnicodeChar`. */
        private const val CODE_POINT_MASK = 0x7FFFFFFF
    }
}
