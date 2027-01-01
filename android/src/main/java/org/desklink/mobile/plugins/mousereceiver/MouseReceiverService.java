/*
 * SPDX-FileCopyrightText: 2021 SohnyBohny <sohny.bean@streber24.de>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.mousereceiver;

import android.accessibilityservice.AccessibilityService;
import android.accessibilityservice.GestureDescription;
import android.graphics.Path;
import android.graphics.PixelFormat;
import android.os.Build;
import android.os.Handler;
import android.util.DisplayMetrics;
import android.view.Choreographer;
import android.util.Log;
import android.view.Gravity;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.WindowManager;
import android.view.WindowManager.LayoutParams;
import android.view.accessibility.AccessibilityEvent;
import android.view.accessibility.AccessibilityNodeInfo;
import android.widget.ImageView;

import androidx.annotation.RequiresApi;
import androidx.core.content.ContextCompat;

import org.desklink.mobile.R;
import org.desklink.mobile.plugins.inputdevicesreceiver.InputDevicesReceiverPlugin.Cursor;

import java.util.ArrayDeque;
import java.util.Deque;

public class MouseReceiverService extends AccessibilityService {
    /** Read from the binder and main threads and from every packet: never cached across a call (see the local copies in the statics). */
    public static volatile MouseReceiverService instance;

    private View cursorView;
    private LayoutParams cursorLayout;
    private WindowManager windowManager;
    private Handler runHandler;
    private Runnable hideRunnable;
    /** Guards the finger on the screen: a drag's or a scroll's stroke, moved from the input thread and the main one. */
    private final Object finger = new Object();
    private GestureDescription.StrokeDescription swipeStoke;
    /** Where the dragging finger was last sent, and when: a mouse says a thousand times a second where it is. */
    private int dragX;
    private int dragY;
    private long dragAt;
    private boolean dragDue;
    private final ScrollFinger scrollFinger = new ScrollFinger();
    private GestureDescription.StrokeDescription scrollStroke;
    private boolean scrolling;
    /** Android 7.0/7.1: where a held button went down ({x, y}), played back at release ({@link LegacyDrag}); null when none. */
    private int[] legacyHeldAt;
    private long legacyHeldSince;
    /** The main thread's, taken when the overlay is made: frames are asked for from any thread (it is thread-safe). */
    private volatile Choreographer choreographer;
    /** The pointer should be on screen (a move since the last hide). A frame never shows a pointer that was hidden. */
    private volatile boolean shown;
    /** The position (the truth) and one overlay update per frame from it. */
    private final PointerFrames pointer = new PointerFrames(this::requestFrame);
    private final Choreographer.FrameCallback drawFrame = frameTimeNanos -> drawPointer();
    /** The pointer hides after this long without a move. */
    private static final int IDLE_HIDE_MS = 5000;

    @Override
    public void onCreate() {
        MouseReceiverService.instance = this;
        Log.i("MouseReceiverService", "created");
        org.desklink.mobile.plugins.inputdevicesreceiver.InputDevicesReceiverPlugin.reportAllowedToAll();
        // Ask on device for control (asks.json toPhone "control"): the desks hear it is on or off now.
        org.desklink.mobile.plugins.desksettings.Asks.INSTANCE.reportAll();
    }

    @Override
    protected void onServiceConnected() {
        AccessibilitySetupActivity.Companion.markRunning(this);
        AccessibilityGate.serviceConnected();
        // Bound and usable now: every desk hears Glide is allowed (the report at onCreate came before the bind finished).
        org.desklink.mobile.helpers.ThreadHelper.execute(() ->
            org.desklink.mobile.plugins.inputdevicesreceiver.InputDevicesReceiverPlugin.reportAllowedToAll());
        // Create an overlay and display the cursor
        windowManager = ContextCompat.getSystemService(this, WindowManager.class);
        DisplayMetrics displayMetrics = new DisplayMetrics();
        windowManager.getDefaultDisplay().getMetrics(displayMetrics);

        cursorView = View.inflate(getBaseContext(), R.layout.mouse_receiver_cursor, null);
        cursorLayout = new LayoutParams(
                LayoutParams.WRAP_CONTENT,
                LayoutParams.WRAP_CONTENT,
                LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
                LayoutParams.FLAG_DISMISS_KEYGUARD | LayoutParams.FLAG_NOT_FOCUSABLE
                        | LayoutParams.FLAG_NOT_TOUCHABLE | LayoutParams.FLAG_FULLSCREEN
                        | LayoutParams.FLAG_LAYOUT_NO_LIMITS,
                PixelFormat.TRANSLUCENT);

        // allow cursor to move over status bar on devices having a display cutout
        // https://developer.android.com/guide/topics/display-cutout/#render_content_in_short_edge_cutout_areas
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            cursorLayout.layoutInDisplayCutoutMode = LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
        }

        cursorLayout.gravity = Gravity.START | Gravity.TOP;
        cursorLayout.x = displayMetrics.widthPixels / 2;
        cursorLayout.y = displayMetrics.heightPixels / 2;
        DisplayMetrics real = new DisplayMetrics();
        windowManager.getDefaultDisplay().getRealMetrics(real);
        pointer.setBounds(real.widthPixels, real.heightPixels);
        pointer.moveTo(real.widthPixels / 2.0, real.heightPixels / 2.0);

        // https://developer.android.com/training/system-ui/navigation.html#behind
        cursorView.setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                | View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);

        cursorView.setVisibility(View.GONE);
        try {
            windowManager.addView(cursorView, cursorLayout);
        } catch (RuntimeException e) {
            // Android restarted the service before this ran and its window token is gone (BadTokenException): no pointer
            // is drawn, taps still work, and the connection that follows adds it. Uncaught, it took the whole app down.
            Log.w("MouseReceiverService", "pointer not shown", e);
            cursorView = null;
        }

        hideRunnable = () -> {
            shown = false;
            if (cursorView == null) return;
            cursorView.setVisibility(View.GONE);
            Log.i("MouseReceiverService", "Hiding pointer due to inactivity");
        };
        runHandler = new Handler();
        choreographer = Choreographer.getInstance();
    }

    private View edgeCue;

    /**
     * A thin accent line on the edge the desk's pointer came in by, while a desk glides here: a cue that something
     * outside the phone is in control. [edge] is Glide's edge constant. Not touchable, so it never steals a tap.
     */
    public void showEdgeCue(int edge) {
        // Packets arrive off the main thread, where a window cannot be added. Show and hide are both posted, so they keep their order.
        if (runHandler != null) runHandler.post(() -> addEdgeCue(edge));
    }

    private void addEdgeCue(int edge) {
        removeEdgeCue();
        if (windowManager == null) return;
        final float dp = getResources().getDisplayMetrics().density;
        final int line = Math.max(2, Math.round(3 * dp));
        final boolean horizontal = edge == 0x8 || edge == 0x1; // top, bottom
        LayoutParams lp = new LayoutParams(
                horizontal ? LayoutParams.MATCH_PARENT : line,
                horizontal ? line : LayoutParams.MATCH_PARENT,
                LayoutParams.TYPE_ACCESSIBILITY_OVERLAY,
                LayoutParams.FLAG_NOT_FOCUSABLE | LayoutParams.FLAG_NOT_TOUCHABLE | LayoutParams.FLAG_LAYOUT_NO_LIMITS,
                PixelFormat.TRANSLUCENT);
        lp.gravity = edge == 0x8 ? Gravity.TOP : edge == 0x1 ? Gravity.BOTTOM : edge == 0x4 ? Gravity.START : Gravity.END;
        View v = new View(this);
        v.setBackgroundColor(ContextCompat.getColor(this, R.color.session_live));
        v.setAlpha(0f);
        try {
            windowManager.addView(v, lp);
            v.animate().alpha(0.9f).setDuration(220).start();
            edgeCue = v;
        } catch (RuntimeException e) {
            Log.w("MouseReceiverService", "edge cue not shown", e);
        }
    }

    public void hideEdgeCue() {
        if (runHandler != null) runHandler.post(this::removeEdgeCue);
    }

    private void removeEdgeCue() {
        final View v = edgeCue;
        edgeCue = null;
        if (v == null || windowManager == null) return;
        try { windowManager.removeView(v); } catch (RuntimeException ignored) { }
    }

    /** Hides the pointer after [delayMillis]; 0 hides it for good, so a frame already asked for does not show it again. */
    public void hide(int delayMillis) {
        if (delayMillis == 0) shown = false;
        scheduleHide(delayMillis);
    }

    private void scheduleHide(int delayMillis) {
        final Handler handler = runHandler;
        final Runnable hider = hideRunnable;
        if (handler == null || hider == null) return; // not connected yet, or already torn down
        handler.removeCallbacks(hider);
        handler.postDelayed(hider, delayMillis);
    }

    /** Where the pointer's hot spot is (real pixels): the position, not the overlay, which may be a frame behind. */
    public int getX() {
        return pointer.x();
    }

    public int getY() {
        return pointer.y();
    }

    private boolean requestFrame() {
        final Choreographer c = choreographer;
        if (c == null) return false;
        c.postFrameCallback(drawFrame);
        return true;
    }

    /** One frame: the overlay goes where the pointer is now, whatever number of moves came since the last frame. */
    private void drawPointer() {
        final int[] at = pointer.frame();
        final WindowManager manager = windowManager;
        final View view = cursorView;
        final LayoutParams layout = cursorLayout;
        if (manager == null || view == null || layout == null) return; // switched off since the frame was asked for
        layout.x = at[0] - view.getWidth() / 2;
        layout.y = at[1] - view.getHeight() / 2;
        try {
            manager.updateViewLayout(view, layout);
            if (shown) {
                view.setVisibility(View.VISIBLE);
                scheduleHide(IDLE_HIDE_MS);
            }
        } catch (RuntimeException e) {
            // The window went with the service (IllegalArgumentException), or the token did (BadTokenException).
            Log.w("MouseReceiverService", "pointer update dropped: " + e.getClass().getSimpleName());
        }
    }

    private void moveBy(double dx, double dy) {
        final WindowManager manager = windowManager;
        if (manager != null) {
            // The real size, read each move: a rotation changes it.
            DisplayMetrics displayMetrics = new DisplayMetrics();
            manager.getDefaultDisplay().getRealMetrics(displayMetrics);
            pointer.setBounds(displayMetrics.widthPixels, displayMetrics.heightPixels);
        }
        shown = true;
        pointer.moveBy(dx, dy);
        Cursor.INSTANCE.setX(pointer.x());
        Cursor.INSTANCE.setY(pointer.y());
    }

    /** Moves the pointer by a delta in desk pixels; fractions are kept, not rounded up per packet. */
    public static boolean move(double dx, double dy) {
        final MouseReceiverService s = instance;
        if (s == null) return false;

        int fromX = s.getX();
        int fromY = s.getY();

        s.moveBy(dx, dy);

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && s.isSwiping()
                && (fromX != s.getX() || fromY != s.getY())) {
            return s.dragToPointer();
        }

        return true;
    }

    public static boolean move(int dx, int dy) {
        return move((double) dx, (double) dy);
    }

    public static boolean setPos(int x, int y) {
        final MouseReceiverService s = instance;
        if (s == null) return false;

        return move((double) (x - s.getX()), (double) (y - s.getY()));
    }

    @RequiresApi(api = Build.VERSION_CODES.N)
    private static GestureDescription createClick(int x, int y, int duration) {
        Path clickPath = new Path();
        clickPath.moveTo(x, y);
        GestureDescription.StrokeDescription clickStroke =
                new GestureDescription.StrokeDescription(clickPath, 0, duration);
        GestureDescription.Builder clickBuilder = new GestureDescription.Builder();
        clickBuilder.addStroke(clickStroke);
        return clickBuilder.build();
    }

    @RequiresApi(api = Build.VERSION_CODES.N)
    public static boolean click() {
        final MouseReceiverService s = instance;
        if (s == null) return false;
        // Log.i("MouseReceiverService", "x: " + s.getX() + " y:" + s.getY());

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && s.isSwiping()) {
            return s.stopSwipe();
        }

        return click(s.getX(), s.getY());
    }

    @RequiresApi(api = Build.VERSION_CODES.N)
    public static boolean click(int x, int y) {
        final MouseReceiverService s = instance;
        if (s == null) return false;
        s.endScroll();
        return s.dispatchGesture(createClick(x, y, 1 /*ms*/), null, null);
    }

    /** Two taps 60 ms apart in one gesture: what a desk double-click means on a touch screen. */
    @RequiresApi(api = Build.VERSION_CODES.N)
    public static boolean doubleClick(int x, int y) {
        final MouseReceiverService s = instance;
        if (s == null) return false;
        s.endScroll();
        Path p = new Path();
        p.moveTo(x, y);
        GestureDescription.Builder b = new GestureDescription.Builder();
        b.addStroke(new GestureDescription.StrokeDescription(p, 0, 1));
        b.addStroke(new GestureDescription.StrokeDescription(p, 61, 1));
        return s.dispatchGesture(b.build(), null, null);
    }

    @RequiresApi(api = Build.VERSION_CODES.N)
    public static boolean doubleClick() {
        final MouseReceiverService s = instance;
        if (s == null) return false;
        return doubleClick(s.getX(), s.getY());
    }

    @RequiresApi(api = Build.VERSION_CODES.N)
    public static boolean longClick() {
        final MouseReceiverService s = instance;
        if (s == null) return false;
        s.endScroll();
        return s.dispatchGesture(createClick(s.getX(), s.getY(),
                ViewConfiguration.getLongPressTimeout()), null, null);
    }

    /**
     * Executes a long press at the exact coordinate supplied by the remote
     * screen viewer.  A screen-mode action must not depend on the position of
     * a stale accessibility cursor from an earlier pointer packet.
     */
    @RequiresApi(api = Build.VERSION_CODES.N)
    public static boolean longClick(int x, int y) {
        final MouseReceiverService s = instance;
        if (s == null) return false;
        s.endScroll();
        return s.dispatchGesture(createClick(x, y,
                ViewConfiguration.getLongPressTimeout()), null, null);
    }

    @RequiresApi(api = Build.VERSION_CODES.O)
    public static boolean longClickSwipe() {
        final MouseReceiverService s = instance;
        if (s == null) return false;

        if (s.isSwiping()) {
            return s.stopSwipe();
        } else {
            return s.startSwipe();
        }
    }

    /** Starts a drag at an absolute remote-screen coordinate.  Unlike the
     * legacy toggle helper above, this never interprets a repeated start as a
     * request to release the current drag. */
    @RequiresApi(api = Build.VERSION_CODES.O)
    public static boolean longClickSwipe(int x, int y) {
        final MouseReceiverService s = instance;
        if (s == null || s.isSwiping()) return false;
        if (!setPos(x, y)) return false;
        return s.startSwipe();
    }

    /**
     * Lets go of anything a remote user was holding: a drag in progress is released at its last point. Called whenever a
     * session ends, pauses or drops, so a finger is never left down on the screen for the next pointer move to drag.
     */
    public static void releaseHeld() {
        final MouseReceiverService s = instance;
        if (s == null) return;
        s.endScroll();
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && s.isSwiping()) {
            s.stopSwipe();
        }
        if (s.legacyHeldAt != null) { // Android 7: the session ended mid-hold; nothing was pressed yet, so nothing is played
            s.legacyHeldAt = null;
            s.showPointer(R.drawable.mouse_pointer);
        }
    }

    /** Android 7.0/7.1: a button goes down; nothing is touched until it comes up ({@link #legacyRelease}). */
    public static boolean legacyHold() {
        final MouseReceiverService s = instance;
        if (s == null) return false;
        s.legacyHeldAt = new int[] {s.getX(), s.getY()};
        s.legacyHeldSince = android.os.SystemClock.uptimeMillis();
        s.showPointer(R.drawable.mouse_pointer_clicked);
        return true;
    }

    /** Android 7.0/7.1: the button comes up: a long press where it went down, or one swipe from there to here. */
    @RequiresApi(api = Build.VERSION_CODES.N)
    public static boolean legacyRelease() {
        final MouseReceiverService s = instance;
        if (s == null) return false;
        final int[] from = s.legacyHeldAt;
        if (from == null) return true;
        s.legacyHeldAt = null;
        s.showPointer(R.drawable.mouse_pointer);
        final Long ms = LegacyDrag.swipeMillis(from[0], from[1], s.getX(), s.getY(),
                android.os.SystemClock.uptimeMillis() - s.legacyHeldSince, ViewConfiguration.get(s).getScaledTouchSlop());
        if (ms == null) {
            return s.dispatchGesture(createClick(from[0], from[1], ViewConfiguration.getLongPressTimeout()), null, null);
        }
        final Path path = new Path();
        path.moveTo(from[0], from[1]);
        path.lineTo(s.getX(), s.getY());
        return s.dispatchGesture(new GestureDescription.Builder()
                .addStroke(new GestureDescription.StrokeDescription(path, 0, ms)).build(), null, null);
    }

    private boolean isSwiping() {
        synchronized (finger) { return swipeStoke != null; }
    }

    private boolean sendStroke(GestureDescription.StrokeDescription stroke) {
        return dispatchGesture(new GestureDescription.Builder().addStroke(stroke).build(), null, null);
    }

    @RequiresApi(api = Build.VERSION_CODES.O)
    private boolean startSwipe() {
        endScroll();
        synchronized (finger) {
            if (swipeStoke != null) return true;
            dragX = getX();
            dragY = getY();
            swipeStoke = new GestureDescription.StrokeDescription(line(dragX, dragY, dragX, dragY), 0, 1, true);
            showPointer(R.drawable.mouse_pointer_clicked);
            return sendStroke(swipeStoke);
        }
    }

    /** How often the dragging finger moves. Each move takes its time on the phone: one per report of a quick mouse fell behind it. */
    private static final long DRAG_MS = 8;

    /** The dragging finger goes to the pointer: now, or with whatever moves come until its next turn. */
    @RequiresApi(api = Build.VERSION_CODES.O)
    private boolean dragToPointer() {
        synchronized (finger) {
            if (swipeStoke == null || dragDue) return true;
            final long wait = dragAt + DRAG_MS - android.os.SystemClock.uptimeMillis();
            final Handler handler = runHandler;
            if (wait > 0 && handler != null) {
                dragDue = true;
                handler.postDelayed(() -> {
                    synchronized (finger) {
                        dragDue = false;
                        sendDrag();
                    }
                }, wait);
                return true;
            }
            return sendDrag();
        }
    }

    @RequiresApi(api = Build.VERSION_CODES.O)
    private boolean sendDrag() {
        final int x = getX();
        final int y = getY();
        if (swipeStoke == null || (x == dragX && y == dragY)) return true;
        swipeStoke = swipeStoke.continueStroke(line(dragX, dragY, x, y), 0, 5, true);
        dragX = x;
        dragY = y;
        dragAt = android.os.SystemClock.uptimeMillis();
        return sendStroke(swipeStoke);
    }

    @RequiresApi(api = Build.VERSION_CODES.O)
    public boolean stopSwipe() {
        synchronized (finger) {
            if (swipeStoke == null) return true;
            // First to where the pointer is, then up: let go on the way there, an item was dropped short of its place.
            sendDrag();
            final GestureDescription.StrokeDescription up = swipeStoke.continueStroke(line(dragX, dragY, dragX, dragY), 0, 1, false);
            swipeStoke = null;
            showPointer(R.drawable.mouse_pointer);
            return sendStroke(up);
        }
    }

    private static Path line(int fromX, int fromY, int x, int y) {
        final Path path = new Path();
        path.moveTo(fromX, fromY);
        if (x != fromX || y != fromY) path.lineTo(x, y);
        return path;
    }

    /** The pointer's picture (pressed or not), changed on the main thread: drags start from the input thread. */
    private void showPointer(int drawable) {
        final View view = cursorView;
        final Handler handler = runHandler;
        if (view == null || handler == null) return;
        handler.post(() -> ((ImageView) view.findViewById(R.id.mouse_cursor)).setImageResource(drawable));
    }


    /** Phone pixels a scroll unit moves the content: the desktop sends 3
     * units per wheel notch, and a notch should move about a line of text. */
    private static final float SCROLL_PIXELS_PER_UNIT = 30f;
    /** Wheel events arriving within this window become one swipe: each new
     * gesture cancels the one in progress, so a swipe per event stuttered. */
    private static final long SCROLL_BATCH_MS = 50;
    private float pendingScrollX;
    private float pendingScrollY;
    private boolean scrollFlushScheduled;

    /**
     * Scrolls where the pointer is, by a finger swipe as long as the wheel
     * moved. It used to wait for 500 units (some 170 wheel notches) and then
     * jump a whole page in whichever scrollable node a tree walk found first —
     * on a phone being controlled from the desktop, scrolling barely worked.
     */
    public static boolean scroll(double dx, double dy) {
        final MouseReceiverService service = instance;
        if (service == null) return false;
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            service.scrollBy((float) dx * SCROLL_PIXELS_PER_UNIT, (float) dy * SCROLL_PIXELS_PER_UNIT);
            return true;
        }
        service.pendingScrollX += (float) dx;
        service.pendingScrollY += (float) dy;
        if (!service.scrollFlushScheduled) {
            service.scrollFlushScheduled = true;
            new Handler(service.getMainLooper()).postDelayed(service::flushScroll, SCROLL_BATCH_MS);
        }
        return true;
    }

    /** Wheel up (positive dy) shows earlier content: the finger moves down. */
    @RequiresApi(api = Build.VERSION_CODES.O)
    private void scrollBy(float dx, float dy) {
        final Handler handler = runHandler;
        if (handler == null) return; // not connected yet
        synchronized (finger) {
            if (swipeStoke != null) return; // a drag has the finger
            scrollFinger.add(dx, dy);
            if (scrolling) return;
            scrolling = true;
        }
        handler.post(this::scrollFrame);
    }

    @RequiresApi(api = Build.VERSION_CODES.O)
    private void scrollFrame() {
        final WindowManager manager = windowManager;
        final Handler handler = runHandler;
        synchronized (finger) {
            if (manager == null || handler == null || !scrollFinger.getBusy()) {
                scrolling = false;
                return;
            }
            final DisplayMetrics screen = new DisplayMetrics();
            manager.getDefaultDisplay().getRealMetrics(screen);
            moveScroll(scrollFinger.step(getX(), getY(), screen.widthPixels, screen.heightPixels, Math.round(SYSTEM_EDGE_DP * screen.density),
                    ViewConfiguration.get(this).getScaledTouchSlop()));
            handler.postDelayed(this::scrollFrame, ScrollFinger.FRAME_MS);
        }
    }

    /** The strip along each side that belongs to Android's own gestures. */
    private static final int SYSTEM_EDGE_DP = 40;

    @RequiresApi(api = Build.VERSION_CODES.O)
    private void moveScroll(ScrollFinger.Move move) {
        if (move == null) return;
        final Path path = line(move.getFromX(), move.getFromY(), move.getX(), move.getY());
        final long ms = move.getLift() ? 1 : ScrollFinger.FRAME_MS - 2;
        final GestureDescription.StrokeDescription stroke = move.getDown() || scrollStroke == null
                ? new GestureDescription.StrokeDescription(path, 0, ms, !move.getLift())
                : scrollStroke.continueStroke(path, 0, ms, !move.getLift());
        scrollStroke = move.getLift() ? null : stroke;
        if (!sendStroke(stroke)) {
            scrollStroke = null;
            scrollFinger.end();
        }
    }

    /** Before anything else touches the screen, and when the session ends. */
    private void endScroll() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return;
        synchronized (finger) { moveScroll(scrollFinger.end()); }
    }

    /** Android 7 cannot keep a finger down from one gesture to the next: a swipe for each batch. */
    private void flushScroll() {
        scrollFlushScheduled = false;
        float dx = pendingScrollX * SCROLL_PIXELS_PER_UNIT;
        float dy = pendingScrollY * SCROLL_PIXELS_PER_UNIT;
        pendingScrollX = 0;
        pendingScrollY = 0;
        // A wheel event between onCreate (instance) and onServiceConnected (windowManager) is dropped, not an NPE.
        if ((dx == 0 && dy == 0) || windowManager == null) return;
        DisplayMetrics metrics = new DisplayMetrics();
        windowManager.getDefaultDisplay().getRealMetrics(metrics);
        float startX = clamp(getX(), 1, metrics.widthPixels - 2);
        float startY = clamp(getY(), 1, metrics.heightPixels - 2);
        // Wheel up (positive dy) shows earlier content: the finger moves down.
        float endX = clamp(startX + dx, 1, metrics.widthPixels - 2);
        float endY = clamp(startY + dy, 1, metrics.heightPixels - 2);
        Path path = new Path();
        path.moveTo(startX, startY);
        path.lineTo(endX, endY);
        float distance = (float) Math.hypot(endX - startX, endY - startY);
        if (distance < 1) return;
        // Slow enough not to fling: the content moves by the swipe, not more.
        long duration = Math.max(60, (long) (distance / 1.5f));
        dispatchGesture(new GestureDescription.Builder()
                .addStroke(new GestureDescription.StrokeDescription(path, 0, duration))
                .build(), null, null);
    }

    private static float clamp(float value, float low, float high) {
        return Math.max(low, Math.min(high, value));
    }

    // https://codelabs.developers.google.com/codelabs/developing-android-a11y-service/#6
    private AccessibilityNodeInfo findNodeByAciton(AccessibilityNodeInfo root, AccessibilityNodeInfo.AccessibilityAction action) {
        Deque<AccessibilityNodeInfo> deque = new ArrayDeque<>();
        deque.add(root);
        while (!deque.isEmpty()) {
            AccessibilityNodeInfo node = deque.removeFirst();
            if (node.getActionList().contains(action)) {
                return node;
            }
            for (int i = 0; i < node.getChildCount(); i++) {
                deque.addLast(node.getChild(i));
            }
        }
        return null;
    }

    public static boolean backButton() {
        final MouseReceiverService s = instance;
        if (s == null) return false;
        return s.performGlobalAction(GLOBAL_ACTION_BACK);
    }

    public static boolean homeButton() {
        final MouseReceiverService s = instance;
        if (s == null) return false;
        return s.performGlobalAction(GLOBAL_ACTION_HOME);
    }

    public static boolean recentButton() {
        final MouseReceiverService s = instance;
        if (s == null) return false;
        return s.performGlobalAction(GLOBAL_ACTION_RECENTS);
    }

    public static boolean powerButton() {
        final MouseReceiverService s = instance;
        if (s == null) return false;

        return s.performGlobalAction(GLOBAL_ACTION_LOCK_SCREEN);
    }

    @Override
    public void onDestroy() {
        super.onDestroy();
        // Switched off or killed while the desk's pointer is here: it is handed back before this goes.
        org.desklink.mobile.plugins.inputdevicesreceiver.InputDevicesReceiverPlugin.endActive(true);
        if (instance == this) instance = null;
        org.desklink.mobile.plugins.inputdevicesreceiver.InputDevicesReceiverPlugin.reportAllowedToAll();
        // Ask on device for control (asks.json toPhone "control"): the desks hear it is on or off now.
        org.desklink.mobile.plugins.desksettings.Asks.INSTANCE.reportAll();
        if (windowManager != null && cursorView != null) {
            try {
                hideEdgeCue();
                windowManager.removeView(cursorView);
            } catch (IllegalArgumentException ignored) {
                // already gone with its window
            }
        }
        cursorView = null;
    }

    @Override
    public boolean onUnbind(android.content.Intent intent) {
        // Unbound while the app runs: switched off in Settings by the person (a force stop or an update kills the
        // process instead, and that stop is told once: AccessibilitySetupActivity.tellIfStopped).
        AccessibilitySetupActivity.Companion.markSwitchedOff(this);
        org.desklink.mobile.plugins.inputdevicesreceiver.InputDevicesReceiverPlugin.endActive(true);
        if (instance == this) instance = null;
        org.desklink.mobile.plugins.inputdevicesreceiver.InputDevicesReceiverPlugin.reportAllowedToAll();
        // Ask on device for control (asks.json toPhone "control"): the desks hear it is on or off now.
        org.desklink.mobile.plugins.desksettings.Asks.INSTANCE.reportAll();
        return super.onUnbind(intent);
    }

    @Override
    public void onAccessibilityEvent(AccessibilityEvent event) {
    }

    @Override
    public void onInterrupt() {

    }
}
