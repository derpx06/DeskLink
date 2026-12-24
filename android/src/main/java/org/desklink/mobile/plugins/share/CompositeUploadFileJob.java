/*
 * SPDX-FileCopyrightText: 2019 Erik Duisters <e.duisters1@gmail.com>
 *
 * SPDX-License-Identifier: GPL-2.0-only OR GPL-3.0-only OR LicenseRef-KDE-Accepted-GPL
 */

package org.desklink.mobile.plugins.share;

import android.content.Context;
import android.os.Handler;
import android.os.Looper;

import androidx.annotation.GuardedBy;
import androidx.annotation.NonNull;

import org.desklink.mobile.Device;
import org.desklink.mobile.NetworkPacket;
import org.desklink.mobile.async.BackgroundJob;
import org.desklink.mobile.R;

import java.util.ArrayList;
import java.util.List;

/**
 * A type of {@link BackgroundJob} that sends Files to another device.
 *
 * <p>
 *     We represent the individual upload requests as {@link NetworkPacket}s.
 * </p>
 * <p>
 *     Each packet should have a 'filename' property and a payload. If the payload is
 *     missing, we'll just send an empty file. You can add new packets anytime via
 *     {@link #addNetworkPacket(NetworkPacket)}.
 * </p>
 * <p>
 *     The I/O-part of this file sending is handled by
 *     {@link Device#sendPacketBlocking(NetworkPacket, Device.SendPacketStatusCallback)}.
 * </p>
 *
 * @see SendPacketStatusCallback
 */
public class CompositeUploadFileJob extends BackgroundJob<Device, Void> {
    private boolean isRunning;
    /** Set (under [lock]) once the job has stopped taking files: an append after that would never be sent. */
    private boolean closed;
    private final Handler handler;
    private String currentFileName;
    private int currentFileNum;
    private long totalSend;
    private int prevProgressPercentage;
    private final UploadNotification uploadNotification;

    private final Object lock;                              //Use to protect concurrent access to the variables below
    @GuardedBy("lock")
    private final List<NetworkPacket> networkPacketList;
    private NetworkPacket currentNetworkPacket;
    private final Device.SendPacketStatusCallback sendPacketStatusCallback;
    @GuardedBy("lock")
    private int totalNumFiles;
    @GuardedBy("lock")
    private long totalPayloadSize;

    CompositeUploadFileJob(@NonNull Device device, @NonNull Callback<Void> callback) {
        super(device, callback);

        isRunning = false;
        handler = new Handler(Looper.getMainLooper());
        currentFileNum = 0;
        currentFileName = "";

        lock = new Object();
        networkPacketList = new ArrayList<>();
        totalNumFiles = 0;
        totalPayloadSize = 0;
        totalSend = 0;
        prevProgressPercentage = 0;
        uploadNotification = new UploadNotification(getDevice(), getId());

        sendPacketStatusCallback = new SendPacketStatusCallback();
    }

    private Device getDevice() { return getRequestInfo(); }

    @Override
    public void run() {
        boolean done;

        isRunning = true;

        synchronized (lock) {
            done = networkPacketList.isEmpty();
            closed = done;
        }
        // None of the files could be read (the person was told which): not "Sent 0 files".
        if (done) {
            isRunning = false;
            uploadNotification.cancel();
            reportResult(null);
            return;
        }

        try {
            while (!done && !isCancelled()) {
                synchronized (lock) {
                    currentNetworkPacket = networkPacketList.remove(0);
                }

                currentFileName = currentNetworkPacket.getString("filename");
                currentFileNum++;

                setProgress(prevProgressPercentage);

                addTotalsToNetworkPacket(currentNetworkPacket);

                // We set sendPayloadFromSameThread to true so this call blocks until the payload
                // has been received by the other end,  so payloads are sent one by one.
                android.net.Uri source = TransferHistory.INSTANCE.peekSource(currentNetworkPacket);
                if (!getDevice().sendPacketBlocking(currentNetworkPacket, sendPacketStatusCallback, true)) {
                    // A file the transfer manager took (it resumes by itself), one that was cancelled and one the computer refused are
                    // no longer ours to queue (shown once, never sent again by themselves). Only a link that was not ready keeps it.
                    failureKind = ShareFailure.classify(lastFailure, isCancelled());
                    if (source != null && !(failureKind == ShareFailure.Kind.NOT_READY)) {
                        ShareQueue.remove(getDevice().getContext(), getDevice().getDeviceId(), source.toString());
                    }
                    throw new RuntimeException("Sending packet failed");
                }
                if (source != null) ShareQueue.remove(getDevice().getContext(), getDevice().getDeviceId(), source.toString());
                ShareQueue.sent(getDevice().getContext(), getDevice().getDeviceId());
                TransferHistory.recordSent(getDevice().getContext(), getDevice().getDeviceId(), currentNetworkPacket);

                synchronized (lock) {
                    done = networkPacketList.isEmpty();
                    closed = done;
                }
            }
            close(); // a cancel leaves the loop with files still listed

            if (isCancelled()) {
                uploadNotification.cancel();
            } else {
                uploadNotification.setFinished(getDevice().getContext().getResources().getQuantityString(R.plurals.sent_files_title, currentFileNum, getDevice().getName(), currentFileNum));
                uploadNotification.show();

                reportResult(null);
            }
        } catch (RuntimeException e) {
            // First: from here on [networkPacketList] is only read (an add after this goes to a new job, it is not
            // accepted and then released below), so the loops need no lock.
            close();
            // Cancelled by the person: nothing failed, and nothing is offered again.
            if (isCancelled()) {
                uploadNotification.cancel();
                return;
            }
            if (lastFailure instanceof org.desklink.mobile.webrtc.TransferResumingException) {
                // Not failed: the file is kept and resumes by itself when the desk is back.
                ShareQueue.waits(getDevice().getDeviceId(), getId(), sourcesLeft());
                org.desklink.mobile.webrtc.WebRtcFileTransferManager.sharePaused(
                        ((org.desklink.mobile.webrtc.TransferResumingException) lastFailure).getTransferId(), getId());
                TransferProgress.resuming(getId());
                uploadNotification.setResuming(getDevice().getContext().getString(R.string.transfer_resuming, currentFileName, getDevice().getName()));
                uploadNotification.show();
                reportError(e);
                return;
            }
            boolean waitingForLink = false;
            if (failureKind == ShareFailure.Kind.NOT_READY) {
                // The link was not ready: every entry stays for the next feature-ready, three tries at most, then one card.
                int attempts = ShareQueue.notReady(getDevice().getContext(), getDevice().getDeviceId());
                waitingForLink = attempts < ShareFailure.MAX_NOT_READY_ATTEMPTS;
                if (attempts >= ShareFailure.MAX_NOT_READY_ATTEMPTS) {
                    int waiting = ShareQueue.pending(getDevice().getContext(), getDevice().getDeviceId()).size();
                    ShareQueue.forgetDevice(getDevice().getContext(), getDevice().getDeviceId());
                    SendAgain.add(getDevice().getContext(), getDevice(), java.util.UUID.randomUUID().toString(), getDevice().getDeviceId(),
                            getDevice().getContext().getResources().getQuantityString(R.plurals.share_queue_gave_up, Math.max(waiting, 1), Math.max(waiting, 1)), false);
                }
            } else {
                // A real failure ends the share: what was still queued would only fail the same way.
                for (NetworkPacket left : networkPacketList) {
                    android.net.Uri source = TransferHistory.INSTANCE.peekSource(left);
                    if (source != null) ShareQueue.remove(getDevice().getContext(), getDevice().getDeviceId(), source.toString());
                }
            }
            int failedFiles;
            synchronized (lock) {
                failedFiles = (totalNumFiles - currentFileNum + 1);
                if (waitingForLink) {
                    java.util.List<String> left = sourcesLeft();
                    android.net.Uri current = TransferHistory.INSTANCE.peekSource(currentNetworkPacket);
                    if (current != null) left.add(current.toString());
                    ShareQueue.waits(getDevice().getDeviceId(), getId(), left);
                    TransferProgress.resuming(getId());
                    // Not failed yet: it goes on by itself when the computer is back, and a red card here would stay after the retry says Sent.
                    uploadNotification.setResuming(getDevice().getContext().getString(R.string.transfer_resuming, currentFileName, getDevice().getName()));
                    uploadNotification.show();
                    reportError(e);
                    return;
                }
                uploadNotification.setFailed(getDevice().getContext().getResources()
                        .getQuantityString(R.plurals.send_files_fail_title, failedFiles, getDevice().getName(),
                                failedFiles, totalNumFiles), failureReason());
                android.util.Log.w("DeskLink/Files", "upload failed (" + (lastFailure == null ? "no reason" : lastFailure.getClass().getSimpleName()) + ")");
            }

            uploadNotification.show();
            reportError(e);
        } finally {
            isRunning = false;
            close();

            for (NetworkPacket networkPacket : networkPacketList) {
                if (isCancelled()) {
                    android.net.Uri source = TransferHistory.INSTANCE.peekSource(networkPacket);
                    if (source != null) ShareQueue.remove(getDevice().getContext(), getDevice().getDeviceId(), source.toString());
                }
                if (networkPacket.getPayload() != null) networkPacket.getPayload().release();
            }
            networkPacketList.clear();
        }
    }

    /** Where the files that had not started came from. */
    private java.util.List<String> sourcesLeft() {
        java.util.List<String> left = new ArrayList<>();
        for (NetworkPacket packet : networkPacketList) {
            android.net.Uri source = TransferHistory.INSTANCE.peekSource(packet);
            if (source != null) left.add(source.toString());
        }
        return left;
    }

    private void addTotalsToNetworkPacket(NetworkPacket networkPacket) {
        synchronized (lock) {
            networkPacket.set(SharePlugin.KEY_NUMBER_OF_FILES, totalNumFiles);
            networkPacket.set(SharePlugin.KEY_TOTAL_PAYLOAD_SIZE, totalPayloadSize);
        }
    }

    /** Why the last send failed, in words the person can read; our own sentences, none carries a file name. */
    private String failureReason() {
        Throwable failure = lastFailure;
        Context context = getDevice().getContext();
        if (failure == null) return context.getString(R.string.send_failed_unknown);
        String text = failure.getMessage();
        if (failure instanceof IllegalStateException || failure instanceof IllegalArgumentException) {
            if (text != null && !text.isEmpty()) return text;
        }
        return context.getString(R.string.send_failed_unknown);
    }

    /** Why the last send failed, as its callback said. */
    private volatile Throwable lastFailure;
    private volatile ShareFailure.Kind failureKind = ShareFailure.Kind.FAILED;

    private void setProgress(int progress) {
        synchronized (lock) {
            TransferProgress.update(getDevice().getDeviceId(), getId(), true, currentFileName, progress, totalPayloadSize);
            uploadNotification.setProgress(progress, getDevice().getContext().getResources()
                    .getQuantityString(R.plurals.outgoing_files_text, totalNumFiles, currentFileName, currentFileNum, totalNumFiles));
        }
        uploadNotification.show();
    }

    private void close() {
        synchronized (lock) {
            closed = true;
        }
    }

    /** False when the job has already stopped taking files (it is finishing): the caller starts a new job. */
    boolean addNetworkPacket(@NonNull NetworkPacket networkPacket) {
        synchronized (lock) {
            if (closed) return false;
            networkPacketList.add(networkPacket);

            totalNumFiles++;

            if (networkPacket.getPayloadSize() >= 0) {
                totalPayloadSize += networkPacket.getPayloadSize();
            }

            uploadNotification.setTitle(getDevice().getContext().getResources()
                    .getQuantityString(R.plurals.outgoing_file_title, totalNumFiles, totalNumFiles, getDevice().getName()));
        }
        return true;
    }

    @Override
    public void cancel() {
        super.cancel();
        NetworkPacket packet;
        synchronized (lock) {
            closed = true;
            packet = currentNetworkPacket;
        }
        if (packet != null) {
            packet.cancel();
        }
    }

    private class SendPacketStatusCallback extends Device.SendPacketStatusCallback {
        @Override
        public void onPayloadProgressChanged(int percent) {
            NetworkPacket packet;
            synchronized (lock) {
                packet = currentNetworkPacket;
            }
            if (packet == null || totalPayloadSize <= 0) return;
            TransferProgress.heard(getId());
            float send = totalSend + (packet.getPayloadSize() * ((float)percent / 100));
            int progress = (int)((send * 100) / totalPayloadSize);

            if (progress != prevProgressPercentage) {
                setProgress(progress);
                prevProgressPercentage = progress;
            }
        }

        @Override
        public void onSuccess() {
            NetworkPacket packet;
            synchronized (lock) {
                packet = currentNetworkPacket;
            }
            if (packet == null) return;
            if (packet.getPayloadSize() == 0) {
                synchronized (lock) {
                    if (networkPacketList.isEmpty()) {
                        setProgress(100);
                    }
                }
            }

            totalSend += packet.getPayloadSize();
        }

        @Override
        public void onFailure(Throwable e) {
            // Handled in the run() function when sendPacketBlocking returns false
            lastFailure = e;
        }
    }
}
