//! The receiving half: offers, frames, blocks, checkpoints, pauses.

use std::fs::File;
use std::sync::atomic::Ordering;
use std::time::Instant;

use openssl::sha::Sha256;

use super::super::file_protocol::{
    blocks_for, code, hash_of_hashes, hex, id_bytes, next_pass, parse_frame, reason, unhex32,
    FileAction, FileControl, FolderRef, Frame, ACTIVE_PER_DIRECTION, BLOCK_BYTES,
    BUCKET_SLOTS_PER_DIRECTION, FRAME_BYTES_PROVEN, MAX_REWINDS, MAX_TRANSFER_BYTES,
};
use super::store::{is_storage_full, HeldPart, ReceiveCheckpoint, Store};
use super::{
    board, is_clipboard_offer, row_for, words, Completed, Ending, Engine, Faults, Net, Outcome,
    Stall, Tunables,
};

/// Why a receiver holds a transfer still, on its own account.
pub(super) enum Pause {
    /// The disk is full: look again at `retry_at`.
    Storage { retry_at: Instant },
    /// Whole and verified, but not placed yet (the Downloads folder refused it):
    /// placed again at `retry_at`, and only then is the sender told it is done.
    Placing { retry_at: Instant },
    /// The file thread is behind: resumes when the queue drains.
    Backlog,
}

/// What a receiver needs from the engine to handle one message.
pub(super) struct Ctx<'a> {
    pub net: Option<&'a Net>,
    pub store: &'a Store,
    pub tun: &'a Tunables,
    pub faults: &'a Faults,
    pub now: Instant,
}

/// One incoming file.
pub(super) struct Incoming {
    pub id: String,
    pub token: String,
    pub(super) device_id: String,
    filename: String,
    destination_name: String,
    total: u64,
    blocks_total: u64,
    mtime: i64,
    folder: Option<FolderRef>,
    content_sha256: Option<String>,
    clipboard: bool,
    gallery: bool,
    /// The sender offered a lane and this side can take one (W18): every
    /// accept carries a fresh token.
    pub(super) lane_wanted: bool,
    /// A lane connection delivers this transfer's frames now.
    pub(super) on_lane: bool,
    /// Which lane connection that is (0: none). A late word about an older
    /// one is not about this one.
    lane_serial: u64,
    capture_id: Option<String>,
    file: File,
    /// Keeps the sweep and the partial cap off `file` while this lives.
    _held: HeldPart,
    /// The pass frames must carry (see `file_protocol`).
    pass: u8,
    /// After an `accept`: the first frame, whatever its pass, sets it.
    adopt_any: bool,
    /// The transfer was offered again while a stream may be in flight: until
    /// the sender's new start, frames ahead of us are that stream's.
    old_stream_possible: bool,
    /// Where the next frame must start.
    next_offset: u64,
    /// Hashes of the verified blocks.
    hashes: Vec<[u8; 32]>,
    /// The block being received.
    hasher: Option<Sha256>,
    rewinds: u32,
    whole_resends: u32,
    paused: Option<Pause>,
    last_checkpoint: Instant,
    checkpointed_blocks: u64,
    pub stall: Stall,
    last_report: Instant,
    reported: u64,
}

impl Incoming {
    fn verified(&self) -> u64 {
        self.hashes.len() as u64
    }

    /// Verified blocks, for tests.
    #[cfg(test)]
    pub(super) fn verified_blocks(&self) -> u64 {
        self.verified()
    }

    pub fn is_paused(&self) -> bool {
        self.paused.is_some()
    }

    /// Bytes of the file held, verified or not.
    fn progress_bytes(&self) -> u64 {
        self.next_offset.min(self.total)
    }

    fn prefix_hex(&self, blocks: u64) -> String {
        hex(&hash_of_hashes(&self.hashes[..blocks as usize]))
    }

    fn record(&self) -> ReceiveCheckpoint {
        ReceiveCheckpoint {
            transfer_id: self.id.clone(),
            device_id: self.device_id.clone(),
            token: self.token.clone(),
            filename: self.filename.clone(),
            destination_name: self.destination_name.clone(),
            total_size: self.total,
            mtime: self.mtime,
            blocks_done: self.verified(),
            clipboard: self.clipboard,
            gallery: self.gallery,
            capture_id: self.capture_id.clone(),
            folder: self.folder.clone(),
            content_sha256: self.content_sha256.clone(),
        }
    }

    /// Syncs the partial file, then records the verified blocks.
    pub fn checkpoint_now(&mut self, store: &Store) {
        let saved = self
            .file
            .sync_data()
            .map_err(|error| format!("Could not persist DeskLink partial file: {error}"))
            .and_then(|()| store.save_receive(&self.record(), &self.hashes));
        match saved {
            Ok(()) => {
                self.checkpointed_blocks = self.verified();
                self.last_checkpoint = Instant::now();
            }
            Err(error) => crate::device_links::limits::log_limited(
                "file-checkpoint",
                &format!("Could not checkpoint a transfer: {error}"),
            ),
        }
    }

    /// A notes attachment that ended without its file: asked for again later.
    pub(super) fn notes_att_ended(&self) {
        if let Some(folder) = self.folder.as_ref().filter(|folder| folder.is_notes_att()) {
            crate::device_links::notes::att_receive_ended(&self.device_id, &folder.relpath);
        }
    }

    /// Forgets the transfer: partial file, sidecar, checkpoint.
    pub fn discard(&self, store: &Store) {
        if let Err(error) = store.remove_receive(&self.id) {
            debug_log!("[DeskLink] Could not remove a transfer's files: {error}");
        }
    }

    /// Goes back to the end of block `blocks` (all before it verified) and
    /// expects `pass` from now on: the partial file past it is dropped.
    fn restart_at(&mut self, blocks: u64, pass: u8) -> Result<(), String> {
        let blocks = blocks.min(self.verified());
        let keep = (blocks * BLOCK_BYTES).min(self.total);
        self.file
            .set_len(keep)
            .map_err(|error| format!("Could not repair DeskLink partial file: {error}"))?;
        self.hashes.truncate(blocks as usize);
        self.hasher = None;
        self.next_offset = keep;
        self.pass = pass;
        self.adopt_any = false;
        self.old_stream_possible = false;
        // The checkpoint never claims more than the file holds.
        self.checkpointed_blocks = self.checkpointed_blocks.min(blocks);
        Ok(())
    }

    /// Tells the sender to begin again at the last verified block with a new
    /// pass (after a pause, a backlog, a dropped frame).
    fn restart_and_resume(&mut self, ctx: &Ctx<'_>) -> Result<(), Ending> {
        let blocks = self.verified();
        self.restart_at(blocks, next_pass(self.pass))
            .map_err(Ending::internal)?;
        self.paused = None;
        self.stall.moved(ctx.now);
        board::set_note(&self.id, None);
        if let Some(net) = ctx.net {
            let mut message = net.msg(FileAction::Resume, &self.id, &self.token);
            message.resume_block = Some(blocks);
            message.prefix_sha256 = Some(self.prefix_hex(blocks));
            message.pass = Some(self.pass);
            net.send(message);
        }
        Ok(())
    }

    /// The sender's reply to our `accept` / a re-offer: where we are.
    fn accept_message(&mut self, net: &Net) -> FileControl {
        let blocks = self.verified();
        let mut accept = net.msg(FileAction::Accept, &self.id, &self.token);
        accept.resume_block = Some(blocks);
        accept.prefix_sha256 = Some(self.prefix_hex(blocks));
        accept.max_frame_bytes = Some(FRAME_BYTES_PROVEN);
        // The fast lane (W18): a token for this transfer, while the LAN path
        // still holds. A lane that was up is not any more: a new accept is a
        // new start.
        self.on_lane = false;
        self.lane_serial = 0;
        if self.lane_wanted {
            let token = net.link.lane_target().and_then(|target| {
                (super::super::file_lane::listen_port() != 0)
                    .then(|| super::super::file_lane::issue_token(&self.id, &target.peer_id))
                    .flatten()
            });
            if let Some(token) = token {
                accept.lane = Some(super::super::file_protocol::LaneField {
                    v: Some(1),
                    port: Some(super::super::file_lane::listen_port()),
                    token: Some(token),
                    ttl_ms: Some(super::super::file_lane::TOKEN_TTL.as_millis() as u64),
                    kind: None,
                    start_block: None,
                    pass: None,
                });
            }
        }
        if accept.lane.is_none() {
            board::set_lane(
                &self.id,
                words::data_channel(
                    // Only a transfer a lane could have served says; the rest
                    // never ask the link for its path.
                    self.total >= super::super::file_lane::MIN_FILE_BYTES && net.link.relayed(),
                    self.lane_wanted,
                ),
            );
        }
        accept
    }

    pub fn report(&mut self, now: Instant, every: std::time::Duration) {
        let done = self.progress_bytes();
        if done != self.reported && now.saturating_duration_since(self.last_report) >= every {
            board::progress(&self.id, done);
            self.reported = done;
            self.last_report = now;
        }
    }

    /// Whether a frame of another pass starts a new one: from a block
    /// boundary at or before the verified end, either right after an `accept`
    /// (any pass) or with the pass after ours (a sender's own rewind).
    fn adopts(&self, frame: &Frame<'_>) -> Option<u64> {
        let header = &frame.header;
        let aligned = header.offset % BLOCK_BYTES == 0;
        let block = header.offset / BLOCK_BYTES;
        if !aligned || block > self.verified() {
            return None;
        }
        (self.adopt_any || header.pass == next_pass(self.pass)).then_some(block)
    }

    /// One frame of this transfer.
    pub fn on_frame(&mut self, ctx: &Ctx<'_>, frame: &Frame<'_>) -> Result<(), Ending> {
        let header = &frame.header;
        // Past the end of the file, or not a frame of this one: dropped, and
        // nothing changes.
        if header.check(self.total).is_err() {
            super::note_dropped("out of range");
            return Ok(());
        }
        if matches!(self.paused, Some(Pause::Storage { .. })) {
            return Ok(());
        }
        if self.adopt_any {
            // The first frame after an `accept`, whatever its pass: from a
            // block boundary at or before the verified end it is the stream
            // beginning, and the sender's word on where it begins. A phone
            // that cannot reproduce the prefix restarts at block 0 under the
            // SAME pass (older builds), so an earlier offset of this pass is
            // not a duplicate here.
            match self.adopts(frame) {
                Some(block) => self
                    .restart_at(block, header.pass)
                    .map_err(Ending::internal)?,
                None if header.pass != self.pass => {
                    super::note_dropped("another pass");
                    return Ok(());
                }
                // Still the old stream, in flight when we asked the sender to
                // start again (a re-offer, a lane promotion): its frames are
                // ahead of where we now are, and are not the new start.
                None if self.old_stream_possible && header.offset > self.next_offset => {
                    super::note_dropped("the old stream, after a restart");
                    return Ok(());
                }
                None => {
                    self.adopt_any = false;
                    self.old_stream_possible = false;
                }
            }
        } else if header.pass != self.pass {
            let Some(block) = self.adopts(frame) else {
                super::note_dropped("another pass");
                return Ok(());
            };
            self.restart_at(block, header.pass)
                .map_err(Ending::internal)?;
        }
        if header.offset < self.next_offset {
            // A sender that fell back to its last acknowledged block sends again
            // what is verified here: said again, or a file whose last blocks
            // these are never ends.
            let known = self.hashes.get(header.block_index as usize);
            if let (true, Some(hash)) = (header.last_of_block, known) {
                self.acknowledge(ctx, u64::from(header.block_index), hash);
            }
            super::note_dropped("duplicate");
            return Ok(());
        }
        if header.offset > self.next_offset {
            return Err(Ending {
                code: code::BAD_FRAME,
                words: "The transfer went out of order and was stopped.".to_string(),
                tell_peer: true,
            });
        }
        let written = if ctx.faults.disk_full {
            Err(std::io::Error::from(std::io::ErrorKind::StorageFull))
        } else {
            crate::sys::write_all_at(&self.file, frame.payload, header.offset)
        };
        if let Err(error) = written {
            if is_storage_full(&error) {
                self.pause_for_storage(ctx);
                return Ok(());
            }
            return Err(Ending::internal(format!(
                "Could not save the file: {error}"
            )));
        }
        if self.hasher.is_none() {
            if header.offset % BLOCK_BYTES != 0 {
                return Err(Ending::internal("A file block began in the middle"));
            }
            self.hasher = Some(Sha256::new());
        }
        if let Some(hasher) = self.hasher.as_mut() {
            hasher.update(frame.payload);
        }
        self.next_offset += u64::from(header.length);
        self.stall.moved(ctx.now);
        if header.last_of_block {
            self.finish_block(ctx, frame)?;
        }
        Ok(())
    }

    /// Tells the sender that block `index` is verified.
    fn acknowledge(&self, ctx: &Ctx<'_>, index: u64, hash: &[u8; 32]) {
        if let Some(net) = ctx.net {
            let mut ack = net.msg(FileAction::BlockAck, &self.id, &self.token);
            ack.block_index = Some(index);
            ack.sha256 = Some(hex(hash));
            net.send(ack);
        }
    }

    /// The last frame of a block landed: compare, acknowledge or refuse.
    fn finish_block(&mut self, ctx: &Ctx<'_>, frame: &Frame<'_>) -> Result<(), Ending> {
        let index = u64::from(frame.header.block_index);
        let computed = self
            .hasher
            .take()
            .map(Sha256::finish)
            .ok_or_else(|| Ending::internal("A file block had no hash"))?;
        if frame.trailer == Some(computed) {
            self.hashes.push(computed);
            self.acknowledge(ctx, index, &computed);
            return Ok(());
        }
        // The block arrived damaged: dropped and asked for again, under a new
        // pass so the frames still in flight are ignored.
        self.rewinds += 1;
        if self.rewinds > MAX_REWINDS {
            return Err(Ending {
                code: code::HASH_MISMATCH,
                words: words::damaged(),
                tell_peer: true,
            });
        }
        let blocks = self.verified();
        let pass = next_pass(self.pass);
        self.restart_at(blocks, pass).map_err(Ending::internal)?;
        if let Some(net) = ctx.net {
            let mut nack = net.msg(FileAction::BlockNack, &self.id, &self.token);
            nack.block_index = Some(index);
            nack.pass = Some(pass);
            nack.reason = Some(code::HASH_MISMATCH.to_string());
            net.send(nack);
        }
        Ok(())
    }

    /// The disk is full: what is verified stays, the block in progress goes,
    /// and the sender is asked to wait. Looked at again every few seconds.
    fn pause_for_storage(&mut self, ctx: &Ctx<'_>) {
        let blocks = self.verified();
        let keep = (blocks * BLOCK_BYTES).min(self.total);
        let _ = self.file.set_len(keep);
        self.hasher = None;
        self.next_offset = keep;
        self.paused = Some(Pause::Storage {
            retry_at: ctx.now + ctx.tun.storage_retry,
        });
        self.checkpoint_now(ctx.store);
        board::set_note(&self.id, Some(&words::storage_full()));
        if let Some(net) = ctx.net {
            let mut pause = net.msg(FileAction::Pause, &self.id, &self.token);
            pause.reason = Some(reason::STORAGE_FULL.to_string());
            net.send(pause);
        }
    }
}

/// Disk left free beyond a file being received.
pub(super) const FREE_MARGIN_BYTES: u64 = 1 << 30;

/// Why an offer of a `total`-byte file (`already` of it on disk) is refused,
/// in words: the disk (`free`; unknown is not a refusal) would keep less than
/// [`FREE_MARGIN_BYTES`], or the phone's other unfinished downloads (`held`,
/// at their full sizes) and this one would pass `store::MAX_PARTIAL_BYTES`.
pub(super) fn room_refusal(
    total: u64,
    already: u64,
    free: Option<u64>,
    held: u64,
) -> Option<String> {
    use crate::present::files::size_words;
    let needed = total
        .saturating_sub(already)
        .saturating_add(FREE_MARGIN_BYTES);
    if let Some(short) = free
        .and_then(|free| needed.checked_sub(free))
        .filter(|short| *short > 0)
    {
        return Some(format!(
            "Not enough free space on this computer for that file. Free up at least {} (DeskLink keeps {} spare).",
            size_words(short),
            size_words(FREE_MARGIN_BYTES)
        ));
    }
    if held.saturating_add(total) > super::store::MAX_PARTIAL_BYTES {
        return Some(
            "Too many unfinished files from this device are waiting here. Finish or cancel them first."
                .to_string(),
        );
    }
    None
}

impl Engine {
    /// An offer: a new file to receive, a transfer we hold again, or a no.
    pub(super) fn on_offer(&mut self, net: &Net, message: FileControl) {
        let id = message.transfer_id.clone();
        let token = message.transfer_token.clone();
        let refuse = |code: &'static str, text: Option<&str>| {
            let mut error = net.msg(FileAction::Error, &id, &token);
            error.code = Some(code.to_string());
            error.message = text.map(str::to_string);
            net.send(error);
        };
        let (Some(filename), Some(total)) = (message.filename.clone(), message.total_size) else {
            self.refused(
                &message,
                "the offer is incomplete",
                Some("The device's offer was incomplete."),
            );
            return refuse(code::INTERNAL, Some("The offer is incomplete"));
        };
        if total > MAX_TRANSFER_BYTES {
            self.refused(
                &message,
                "over 12 GiB",
                Some(concat!(
                    "That file is over 12 ",
                    crate::present::files::gib!(),
                    ", which DeskLink does not receive."
                )),
            );
            return refuse(code::TOO_LARGE, None);
        }
        let Some(key) = id_bytes(&id) else {
            return;
        };
        // Cancelled here while the phone was away: the phone is told now.
        if super::store::cancelled_while_away(&net.wire.peer_device_id, &id) {
            let mut cancel = net.msg(FileAction::Cancel, &id, &token);
            cancel.code = Some(code::USER.to_string());
            net.send(cancel);
            return;
        }
        // Placed already, and its sender never heard (a link lost between):
        // accepted as whole, from the last block, so it only has to say
        // `done` and hear `complete`; nothing is opened and no second copy
        // is placed. Before the Bucket and gallery gates: once a Bucket file is
        // placed its wanted entry is gone, and a re-offer after a lost `complete`
        // must be answered from this record, not refused.
        if let Some(done) = self
            .store
            .find_done(&id, &net.wire.peer_device_id)
            .filter(|done| {
                done.token == token && done.total_size == total && done.filename == filename
            })
        {
            let mut accept = net.msg(FileAction::Accept, &id, &token);
            accept.resume_block = Some(done.blocks);
            accept.prefix_sha256 = Some(done.file_hash);
            accept.max_frame_bytes = Some(FRAME_BYTES_PROVEN);
            net.send(accept);
            return;
        }
        let folder = message.folder_ref();
        // F8: only a file folder sync asked for, for this phone's pair.
        if let Some(reference) = folder.as_ref().filter(|reference| reference.is_notes_att()) {
            // Notes attachments (notes-att-v1 section 5): only a hash this desk
            // asked for with `attneed`, at the manifest's size.
            let content = message.content_sha256.clone().unwrap_or_default();
            let verdict = crate::device_links::notes::att_offer_verdict(
                &net.wire.peer_device_id,
                &reference.relpath,
                &content,
                total,
            );
            match verdict {
                crate::device_links::notes::AttVerdict::Accept => {}
                crate::device_links::notes::AttVerdict::Full => {
                    self.refused(&message, "the notes attachment store is full", None);
                    return refuse(reason::STORAGE_FULL, Some("storage-full"));
                }
                crate::device_links::notes::AttVerdict::Refused => {
                    self.refused(&message, "a notes attachment that was not asked for", None);
                    return refuse(code::REFUSED, Some("folder-refused"));
                }
            }
        } else if let Some(reference) = &folder {
            let content = message.content_sha256.clone().unwrap_or_default();
            if !crate::device_links::folders::accepts(
                &net.wire.peer_device_id,
                reference,
                &content,
                total,
            ) {
                // The Bucket asks again by itself: logged, not listed.
                self.refused(&message, "the Bucket did not ask for it", None);
                return refuse(code::REFUSED, Some("folder-refused"));
            }
        }
        // W12: a photo or screenshot the phone sends on its own. Refused at
        // the door unless the person turned it on for this phone, and held to
        // an image type, a size and an hourly count.
        if message.gallery == Some(true) {
            if let Err(why) = crate::device_links::gallery::check_offer(
                &crate::device_links::config::app_settings(),
                &net.wire.peer_device_id,
                message.mime_type.as_deref(),
                total,
            ) {
                self.refused(&message, "a gallery offer that was not allowed", None);
                return refuse(code::REFUSED, Some(why));
            }
        }
        // The same transfer offered again: answered from where we are.
        if let Some(existing) = self.incoming.get_mut(&key) {
            if existing.token != token || existing.total != total || existing.filename != filename {
                self.refused(
                    &message,
                    "it does not match the transfer already open under that id",
                    Some("That file does not match a transfer already open."),
                );
                return refuse(code::REFUSED, Some("That transfer does not match"));
            }
            let blocks = existing.verified();
            if let Err(error) = existing.restart_at(blocks, existing.pass) {
                debug_log!("[DeskLink] {error}");
            }
            existing.adopt_any = true;
            existing.old_stream_possible = true;
            existing.paused = None;
            // This offer decides, not the first one: an offer without a lane
            // (the sender gave up on them) gets no token.
            existing.lane_wanted = message.lane.is_some()
                && total >= super::super::file_lane::MIN_FILE_BYTES
                && net.link.lane_target().is_some();
            net.send(existing.accept_message(net));
            return;
        }
        // A Bucket file asked for again under a new id while the old one is
        // still open here (the cut was not noticed, or the link is down):
        // checkpoint the old one and let the new offer adopt what it holds.
        if let (Some(reference), Some(sha)) = (&folder, message.content_sha256.as_deref()) {
            let same_file = |incoming: &Incoming| {
                incoming.device_id == net.wire.peer_device_id
                    && incoming.folder.as_ref().is_some_and(|known| {
                        known.folder == reference.folder && known.relpath == reference.relpath
                    })
                    && incoming
                        .content_sha256
                        .as_deref()
                        .is_some_and(|known| known.eq_ignore_ascii_case(sha))
                    && incoming.total == total
            };
            let stale: Vec<[u8; 16]> = self
                .incoming
                .iter()
                .filter(|(old, incoming)| **old != key && same_file(incoming))
                .map(|(old, _)| *old)
                .collect();
            for old in stale {
                if let Some(mut incoming) = self.incoming.remove(&old) {
                    incoming.checkpoint_now(&self.store);
                    board::discard(&incoming.id);
                    self.note_closed(old, "replaced by a new request for the same file");
                }
            }
        }
        // Two at once; the sender waits and offers again.
        let bucket_active = self
            .incoming
            .values()
            .filter(|incoming| {
                // Another file of the Bucket; an older copy of this very path
                // is being replaced by this offer, not competing with it.
                incoming.folder.as_ref().is_some_and(|known| {
                    !known.is_notes_att()
                        && folder
                            .as_ref()
                            .is_none_or(|reference| known.relpath != reference.relpath)
                })
            })
            .count();
        // A board with no room refuses (the sender waits and offers again)
        // rather than run a transfer nobody can see or cancel.
        let unlisted = folder.is_none()
            && !is_clipboard_offer(&message)
            && message.gallery != Some(true)
            && !board::has_room();
        if self.incoming.len() >= ACTIVE_PER_DIRECTION
            || (folder
                .as_ref()
                .is_some_and(|reference| !reference.is_notes_att())
                && bucket_active >= BUCKET_SLOTS_PER_DIRECTION)
            || unlisted
        {
            // Not a failure: the sender waits and offers again.
            self.refused(&message, "two files are already arriving (busy)", None);
            return refuse(code::BUSY, None);
        }
        // Room for it: on the disk, and within what one phone's unfinished
        // downloads may hold (a phone offering, cutting and offering again
        // grew them past the cap between the hourly sweeps).
        if let Err(words) = self.room_for(&net.wire.peer_device_id, &id, total) {
            self.refused(&message, "no room for it", Some(&words));
            return refuse(code::REFUSED, Some(&words));
        }
        let now = Instant::now();
        // A transfer held from before (a restart, a cut link) is not new.
        let resumed = matches!(self.store.load_receive(&id), Ok(Some(_)));
        let incoming = match self.begin_incoming(net, &message, filename, total, folder, now) {
            Ok(incoming) => incoming,
            Err(error) => {
                debug_log!("[DeskLink] Refusing offer {id}: {error}");
                board::record(board::Finished {
                    id: id.clone(),
                    device_id: net.wire.peer_device_id.clone(),
                    name: message.filename.clone().unwrap_or_default(),
                    incoming: true,
                    outcome: Outcome::Failed(error.chars().take(256).collect()),
                    retry: None,
                });
                self.note_closed(key, "refused");
                return refuse(code::INTERNAL, Some(&error));
            }
        };
        // Only a transfer that is really begun counts against the hour (a
        // busy refusal and a re-offer of an open transfer returned above).
        if message.gallery == Some(true) && !resumed {
            crate::device_links::gallery::commit_offer(&net.wire.peer_device_id, total);
        }
        self.incoming.insert(key, incoming);
        if let Some(incoming) = self.incoming.get_mut(&key) {
            // A lane (W18) is taken for a big file when the sender offered one
            // and this side sees the LAN path too.
            incoming.lane_wanted = message.lane.is_some()
                && total >= super::super::file_lane::MIN_FILE_BYTES
                && net.link.lane_target().is_some();
            net.send(incoming.accept_message(net));
        }
    }

    /// Whether `total` bytes more from `device_id` (transfer `id`) fit: see
    /// [`room_refusal`].
    fn room_for(&self, device_id: &str, id: &str, total: u64) -> Result<(), String> {
        let already = self
            .store
            .part_path(id)
            .ok()
            .and_then(|path| std::fs::symlink_metadata(path).ok())
            .filter(std::fs::Metadata::is_file)
            .map_or(0, |metadata| metadata.len());
        let mut held = self.store.held_for(device_id);
        for incoming in self.incoming.values() {
            if incoming.device_id == device_id
                && !held.iter().any(|(known, _)| *known == incoming.id)
            {
                held.push((incoming.id.clone(), incoming.total));
            }
        }
        let held: u64 = held
            .iter()
            .filter(|(known, _)| known != id)
            .map(|(_, size)| *size)
            .sum();
        let free = self.faults.free_bytes.or_else(|| self.store.free_bytes());
        room_refusal(total, already, free, held).map_or(Ok(()), Err)
    }

    /// A lane connection asks to deliver `body.transfer_id` from a block (the
    /// token was checked by the listener): the transfer must be here, wanting
    /// a lane, and be exactly at that block under that pass.
    pub(super) fn lane_check(
        &mut self,
        body: &super::super::file_lane::TokenBody,
    ) -> Result<(), super::super::file_lane::Refusal> {
        use super::super::file_lane::Refusal;
        let key = id_bytes(&body.transfer_id).ok_or(Refusal::Transfer)?;
        let incoming = self.incoming.get_mut(&key).ok_or(Refusal::Transfer)?;
        if !incoming.lane_wanted {
            return Err(Refusal::Transfer);
        }
        if body.start_block > incoming.verified() {
            return Err(Refusal::Range);
        }
        if !(incoming.adopt_any
            || body.pass == incoming.pass
            || body.pass == next_pass(incoming.pass))
        {
            return Err(Refusal::Range);
        }
        // Only a look: the answer may not reach the dialler (or the lane may
        // never open), so nothing here changes the transfer.
        Ok(())
    }

    /// The lane connection `serial` is open and its frames follow: from here
    /// the transfer is on it, starting where the sender says.
    pub(super) fn lane_opened(&mut self, body: &super::super::file_lane::TokenBody, serial: u64) {
        let Some(key) = id_bytes(&body.transfer_id) else {
            return;
        };
        let Some(incoming) = self.incoming.get_mut(&key) else {
            return;
        };
        let start = body.start_block.min(incoming.verified());
        if incoming.restart_at(start, body.pass).is_err() {
            return;
        }
        incoming.on_lane = true;
        incoming.lane_serial = serial;
        incoming.stall.moved(Instant::now());
        board::set_lane(&incoming.id, Some(words::fast_lane()));
    }

    /// The lane under a transfer ended: if it did not finish, the receiver
    /// asks the sender to carry on over the data channel from the last
    /// verified block.
    pub(super) fn lane_lost(&mut self, id: &str, serial: u64) {
        let Some(key) = id_bytes(id) else {
            return;
        };
        let now = Instant::now();
        let ctx = Ctx {
            net: self.net.as_deref(),
            store: &self.store,
            tun: &self.tun,
            faults: &self.faults,
            now,
        };
        // The sender is told, and answers with a `lane` action naming the
        // block it carries on from over the data channel.
        if let (Some(incoming), Some(net)) = (self.incoming.get_mut(&key), ctx.net) {
            // Only the lane that is up now can end it; a late word from an
            // older one (or from one the sender already left) is nothing.
            if incoming.on_lane && incoming.lane_serial == serial {
                incoming.on_lane = false;
                incoming.lane_serial = 0;
                let mut nack = net.msg(FileAction::BlockNack, &incoming.id, &incoming.token);
                nack.block_index = Some(incoming.verified());
                nack.pass = Some(incoming.pass);
                nack.reason = Some(super::super::file_protocol::reason::LANE.to_string());
                net.send(nack);
                board::set_lane(&incoming.id, Some(words::over_webrtc()));
            }
        }
    }

    /// The sender changed lane: it sends from `start_block` at `pass` now.
    /// What the receiver holds of a block beyond that is dropped.
    pub(super) fn on_lane_switch(&mut self, net: &Net, message: &FileControl) {
        let Some(lane) = message.lane.as_ref() else {
            return;
        };
        let (Some(kind), Some(start), Some(pass)) =
            (lane.kind.as_deref(), lane.start_block, lane.pass)
        else {
            return;
        };
        let Some(key) = id_bytes(&message.transfer_id) else {
            return;
        };
        let Some(incoming) = self.incoming.get_mut(&key) else {
            return;
        };
        if incoming.token != message.transfer_token || start > incoming.verified() {
            return;
        }
        // `tcp`: the lane's own connection puts the transfer on it when it
        // opens (the two arrive by different roads, in either order).
        if kind == "tcp" {
            return;
        }
        // What was verified stays verified, whatever the sender saw acknowledged
        // (the acknowledgements may be on their way): the restart is at our own
        // count, and the sender is told it so that nothing verified is sent
        // again and nothing unverified is skipped.
        // Unless the data channel's frames overtook this message: the stream is
        // in place under that pass, and starting again would break it off.
        if incoming.pass != pass || incoming.adopt_any {
            let from = incoming.verified();
            if incoming.restart_at(from, pass).is_err() {
                return;
            }
            if start < from {
                let mut position = net.msg(FileAction::BlockNack, &incoming.id, &incoming.token);
                position.block_index = Some(from);
                position.pass = Some(pass);
                position.reason = Some(super::super::file_protocol::reason::LANE.to_string());
                net.send(position);
            }
        }
        incoming.on_lane = false;
        incoming.lane_serial = 0;
        incoming.stall.moved(Instant::now());
        board::set_lane(&incoming.id, Some(words::over_webrtc()));
    }

    /// Opens the files of a new incoming transfer, resuming a checkpoint of
    /// the same transfer if there is one.
    fn begin_incoming(
        &mut self,
        net: &Net,
        message: &FileControl,
        filename: String,
        total: u64,
        folder: Option<FolderRef>,
        now: Instant,
    ) -> Result<Incoming, String> {
        let id = &message.transfer_id;
        let mtime = message.mtime.unwrap_or_default();
        let mut held = self.store.load_receive(id)?;
        // A Bucket file asked for again under a new id carries on from what
        // is held for the same content (see "Bucket resume" in WEBRTC.md).
        if let (None, Some(folder_ref), Some(sha)) =
            (&held, &folder, message.content_sha256.as_deref())
        {
            if self.store.adopt_bucket_partial(
                id,
                &message.transfer_token,
                &net.wire.peer_device_id,
                folder_ref,
                sha,
                total,
                mtime,
            )? {
                held = self.store.load_receive(id)?;
            }
        }
        let resumed = held
            .filter(|(checkpoint, _)| {
                let same_file = checkpoint.device_id == net.wire.peer_device_id
                    && checkpoint.filename == filename
                    && checkpoint.total_size == total;
                match (&folder, &checkpoint.folder) {
                    // A Bucket file is its content at its path: not the token or
                    // the time of the request ("Bucket resume", WEBRTC.md).
                    (Some(new), Some(old)) => {
                        same_file
                            && new.folder == old.folder
                            && new.relpath == old.relpath
                            && checkpoint.content_sha256.as_deref().is_some_and(|known| {
                                message
                                    .content_sha256
                                    .as_deref()
                                    .is_some_and(|asked| known.eq_ignore_ascii_case(asked))
                            })
                    }
                    (None, None) => {
                        same_file
                            && checkpoint.token == message.transfer_token
                            && checkpoint.mtime == mtime
                    }
                    _ => false,
                }
            })
            .map(|(mut checkpoint, hashes)| {
                if folder.is_some() {
                    // Carried on under this request.
                    checkpoint.token = message.transfer_token.clone();
                    checkpoint.mtime = mtime;
                    checkpoint.folder = folder.clone();
                }
                (checkpoint, hashes)
            });
        let (checkpoint, hashes, file) = match resumed {
            Some((checkpoint, hashes)) => {
                let file = self.store.open_part(id)?;
                // What the checkpoint proves, no more.
                file.set_len((checkpoint.blocks_done * BLOCK_BYTES).min(total))
                    .and_then(|()| file.sync_all())
                    .map_err(|error| format!("Could not repair DeskLink partial file: {error}"))?;
                (checkpoint, hashes, file)
            }
            None => {
                // Whatever else is under this id is nobody's now.
                self.store.remove_receive(id)?;
                let file = self.store.create_part(id)?;
                let checkpoint = ReceiveCheckpoint {
                    transfer_id: id.clone(),
                    device_id: net.wire.peer_device_id.clone(),
                    token: message.transfer_token.clone(),
                    destination_name: self.store.available_destination_name(&filename)?,
                    filename,
                    total_size: total,
                    mtime,
                    blocks_done: 0,
                    clipboard: is_clipboard_offer(message),
                    gallery: message.gallery == Some(true),
                    capture_id: message
                        .capture_id
                        .clone()
                        .filter(|id| uuid::Uuid::parse_str(id).is_ok()),
                    folder: folder.clone(),
                    content_sha256: message.content_sha256.clone(),
                };
                (checkpoint, Vec::new(), file)
            }
        };
        let blocks = checkpoint.blocks_done;
        let mut incoming = Incoming {
            id: id.clone(),
            token: checkpoint.token.clone(),
            device_id: checkpoint.device_id.clone(),
            filename: checkpoint.filename.clone(),
            destination_name: checkpoint.destination_name.clone(),
            total,
            blocks_total: blocks_for(total),
            mtime,
            folder: checkpoint.folder.clone(),
            content_sha256: checkpoint.content_sha256.clone(),
            clipboard: checkpoint.clipboard,
            gallery: checkpoint.gallery,
            lane_wanted: false,
            on_lane: false,
            lane_serial: 0,
            capture_id: checkpoint.capture_id.clone(),
            file,
            _held: HeldPart::hold(self.store.part_path(id)?),
            pass: 0,
            adopt_any: true,
            old_stream_possible: false,
            next_offset: (blocks * BLOCK_BYTES).min(total),
            hashes,
            hasher: None,
            rewinds: 0,
            whole_resends: 0,
            paused: None,
            last_checkpoint: now,
            checkpointed_blocks: blocks,
            stall: Stall::new(now),
            last_report: now,
            reported: 0,
        };
        // A file of one block has nothing to resume from: no record of it is
        // written (four flushes) until there is something to record.
        if blocks > 0 || incoming.blocks_total > 1 {
            incoming.checkpoint_now(&self.store);
        }
        // A clipboard image or a synced file is not a download: no row on the
        // Transfers page (a synced file has the Bucket's own).
        let row = row_for(
            &net.wire,
            id,
            &incoming.filename,
            true,
            total,
            incoming.progress_bytes(),
        );
        match &incoming.folder {
            // A notes attachment has no row anywhere (its name is a hash).
            Some(folder) if folder.is_notes_att() => {}
            Some(folder) => board::begin_synced(super::TransferRow {
                name: folder.relpath.clone(),
                ..row
            }),
            None if !incoming.clipboard && !incoming.gallery => {
                board::begin(row);
            }
            None => {}
        }
        Ok(incoming)
    }

    /// One data-channel message.
    pub(super) fn on_frame(&mut self, bytes: &[u8]) {
        let Ok(frame) = parse_frame(bytes) else {
            super::note_dropped("malformed");
            return;
        };
        if !super::super::file_protocol::message_fits(bytes.len()) {
            super::note_dropped("over the frame size");
            return;
        }
        let key = frame.header.transfer;
        let ctx = Ctx {
            net: self.net.as_deref(),
            store: &self.store,
            tun: &self.tun,
            faults: &self.faults,
            now: Instant::now(),
        };
        if !self.incoming.contains_key(&key) {
            // Unknown, finished or cancelled: nothing changes, but the log
            // says which transfer and why it is not known.
            let why = self.why_unknown(&key);
            super::note_dropped(&format!(
                "unknown transfer {}: {why}",
                super::super::file_protocol::id_string(&key)
            ));
            return;
        }
        let Some(incoming) = self.incoming.get_mut(&key) else {
            return;
        };
        if let Err(ending) = incoming.on_frame(&ctx, &frame) {
            self.end_incoming(key, ending);
        }
    }

    /// The sender says every block was acknowledged: verify the whole file
    /// from the block hashes (never from the file) and publish it.
    pub(super) fn on_done(&mut self, net: &Net, message: &FileControl) {
        let Some(key) = id_bytes(&message.transfer_id) else {
            return;
        };
        let Some(incoming) = self.incoming.get_mut(&key) else {
            // Placed already: the sender did not hear the `complete`, so it
            // is said again (a different file under that id is an error, as
            // on the phone).
            if let Some(done) = self
                .store
                .find_done(&message.transfer_id, &net.wire.peer_device_id)
                .filter(|done| done.token == message.transfer_token)
            {
                let same = message.file_hash.as_deref().map(str::to_lowercase)
                    == Some(done.file_hash.clone())
                    && message.total_size == Some(done.total_size);
                if same {
                    let mut complete =
                        net.msg(FileAction::Complete, &message.transfer_id, &done.token);
                    complete.file_hash = Some(done.file_hash);
                    net.send(complete);
                } else {
                    let mut error = net.msg(FileAction::Error, &message.transfer_id, &done.token);
                    error.code = Some(code::HASH_MISMATCH.to_string());
                    error.message = Some("That is not the file received.".to_string());
                    net.send(error);
                }
            }
            return;
        };
        if incoming.token != message.transfer_token {
            return;
        }
        let expected = hex(&hash_of_hashes(&incoming.hashes));
        let consistent = message.blocks == Some(incoming.blocks_total)
            && message.total_size == Some(incoming.total)
            && incoming.verified() == incoming.blocks_total;
        if !consistent {
            return self.end_incoming(
                key,
                Ending {
                    code: code::BAD_FRAME,
                    words: "The transfer ended before all of the file arrived.".to_string(),
                    tell_peer: true,
                },
            );
        }
        let matches = message
            .file_hash
            .as_deref()
            .and_then(unhex32)
            .zip(unhex32(&expected))
            .is_some_and(|(theirs, ours)| theirs == ours);
        if matches {
            return self.finish_incoming(net, key);
        }
        // The sender's list and ours disagree although every block matched:
        // the whole file is sent once more, then it is a clear failure.
        if incoming.whole_resends >= 1 {
            return self.end_incoming(
                key,
                Ending {
                    code: code::HASH_MISMATCH,
                    words: words::damaged(),
                    tell_peer: true,
                },
            );
        }
        incoming.whole_resends += 1;
        let restarted = incoming
            .restart_at(0, next_pass(incoming.pass))
            .map_err(Ending::internal)
            .map(|()| {
                let mut resume = net.msg(FileAction::Resume, &incoming.id, &incoming.token);
                resume.resume_block = Some(0);
                resume.prefix_sha256 = Some(hex(&hash_of_hashes(&[])));
                resume.pass = Some(incoming.pass);
                net.send(resume);
            });
        if let Err(ending) = restarted {
            self.end_incoming(key, ending);
        }
    }

    /// Places a fully verified file where it belongs and tells the sender.
    fn finish_incoming(&mut self, net: &Net, key: [u8; 16]) {
        let Some(incoming) = self.incoming.remove(&key) else {
            return;
        };
        self.note_closed(key, "already finished");
        if let Err(error) = incoming.file.sync_all() {
            return self.fail_incoming_keeping_part(
                incoming,
                Ending::internal(format!("Could not persist DeskLink download: {error}")),
            );
        }
        let id = incoming.id.clone();
        let placed = self.place(&incoming);
        let path = match placed {
            Ok(path) => path,
            // The file is whole and verified: the sender is told it was not
            // placed (never "complete"), and the part and its checkpoint stay,
            // so the same transfer offered again only has to be placed.
            Err(error) => {
                // A plain download whose part is still here waits and is
                // placed again (a full or busy disk heals); the sender is not
                // told it failed, or it would forget the transfer.
                let plain = incoming.folder.is_none() && !incoming.gallery && !incoming.clipboard;
                let kept = self.store.part_path(&id).is_ok_and(|part| part.exists());
                if plain && kept {
                    return self.hold_for_placing(net, key, incoming, &error);
                }
                return self.fail_incoming_keeping_part(incoming, Ending::internal(error));
            }
        };
        let mut complete = net.msg(FileAction::Complete, &id, &incoming.token);
        let file_hash = hex(&hash_of_hashes(&incoming.hashes));
        // Remembered before the `complete` goes out (on this file thread, with
        // fsync): a reconnect or a restart after it must find the record.
        if let Err(error) = self.store.save_done(&super::store::DoneRecord {
            transfer_id: id.clone(),
            device_id: net.wire.peer_device_id.clone(),
            token: incoming.token.clone(),
            filename: incoming.filename.clone(),
            total_size: incoming.total,
            blocks: incoming.blocks_total,
            file_hash: file_hash.clone(),
            at_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| since.as_millis() as u64),
        }) {
            debug_log!("[DeskLink] Could not remember a finished transfer: {error}");
        }
        complete.file_hash = Some(file_hash);
        net.send(complete);
        if let Err(error) = self.store.remove_receive(&id) {
            debug_log!("[DeskLink] Could not remove a finished transfer's files: {error}");
        }
        board::finish(&id, Outcome::Received(path.clone()));
        self.announce(Completed {
            transfer_id: id,
            path,
            capture_id: incoming.capture_id.clone(),
            incoming: true,
        });
    }

    /// A verified file that could not be placed waits (the board says why, the
    /// sender is asked to wait) and is placed again on the storage tick.
    fn hold_for_placing(&mut self, net: &Net, key: [u8; 16], mut incoming: Incoming, error: &str) {
        debug_log!(
            "[DeskLink] Could not place {}, will retry: {error}",
            incoming.id
        );
        incoming.paused = Some(Pause::Placing {
            retry_at: Instant::now() + self.tun.storage_retry,
        });
        incoming.checkpoint_now(&self.store);
        board::set_note(
            &incoming.id,
            Some(&format!(
                "Could not save it yet ({error}). DeskLink tries again."
            )),
        );
        let mut pause = net.msg(FileAction::Pause, &incoming.id, &incoming.token);
        pause.reason = Some(reason::STORAGE_FULL.to_string());
        net.send(pause);
        self.incoming.insert(key, incoming);
    }

    /// Files waiting to be placed try again when their time has come.
    pub(super) fn retry_placing(&mut self, now: Instant) {
        let due: Vec<[u8; 16]> = self
            .incoming
            .iter()
            .filter(|(_, incoming)| {
                matches!(incoming.paused, Some(Pause::Placing { retry_at }) if now >= retry_at)
            })
            .map(|(key, _)| *key)
            .collect();
        let Some(net) = self.net.clone() else {
            return;
        };
        for key in due {
            if let Some(incoming) = self.incoming.get_mut(&key) {
                board::set_note(&incoming.id, None);
                incoming.paused = None;
            }
            self.finish_incoming(&net, key);
        }
    }

    /// Hands the finished partial file to whoever wanted it: folder sync, the
    /// clipboard, or the downloads directory.
    fn place(&self, incoming: &Incoming) -> Result<std::path::PathBuf, String> {
        let id = &incoming.id;
        if let Some(folder) = &incoming.folder {
            // F8: stashed beside the state (one rename), then folder sync
            // puts it in place on its own thread.
            let stash = self.store.stash_path(id)?;
            std::fs::rename(self.store.part_path(id)?, &stash)
                .map_err(|error| format!("Could not stash a synced file: {error}"))?;
            if folder.is_notes_att() {
                // Checked against its hash and size and sealed into the notes
                // attachment store on a thread of its own; a bad copy is asked for again.
                crate::device_links::notes::att_arrived(
                    &incoming.device_id,
                    &folder.relpath,
                    incoming.total,
                    stash.clone(),
                );
                return Ok(stash);
            }
            crate::device_links::folders::arrived(
                &incoming.device_id,
                folder.clone(),
                stash.clone(),
                incoming.content_sha256.clone().unwrap_or_default(),
                incoming.total,
            );
            return Ok(stash);
        }
        if incoming.gallery {
            // W12: kept under the gallery folder (never Downloads), where the
            // Files page lists it.
            let part = self.store.part_path(id)?;
            // Turned off (or unpaired) while it was on its way: not kept.
            if !crate::device_links::config::app_settings()
                .accepts_gallery_from(&incoming.device_id)
            {
                let _ = std::fs::remove_file(&part);
                return Err("Photos from this device were turned off".to_string());
            }
            // Not a picture, whatever the name and the type said: not kept.
            if crate::device_links::gallery::sniff(&part).is_none() {
                let _ = std::fs::remove_file(&part);
                return Err("That file is not a picture".to_string());
            }
            let kept = crate::device_links::gallery::store_in(
                &crate::device_links::gallery::root()
                    .ok_or_else(|| "Could not find the photos folder".to_string())?,
                &incoming.device_id,
                &incoming.filename,
                &self.store.part_path(id)?,
                crate::device_links::gallery::unix_now(),
            )?;
            crate::device_links::gallery::announce(&incoming.device_id, &kept);
            return Ok(kept);
        }
        if incoming.clipboard {
            // Placed on the clipboard from memory; the file goes at once.
            let bytes = std::fs::read(self.store.part_path(id)?)
                .map_err(|error| format!("Could not read DeskLink clipboard image: {error}"))?;
            // A picture the person asked for is placed whatever the switch
            // says; one a phone pushed only if it is shared with that phone.
            if incoming.capture_id.is_some()
                || crate::device_links::config::app_settings()
                    .shares_clipboard_with(&incoming.device_id)
            {
                crate::platform::Platform::current()
                    .clipboard
                    .set_image_from_peer(&bytes, incoming.capture_id.is_some());
            }
            return Ok(std::path::PathBuf::from(&incoming.filename));
        }
        let placed = self
            .store
            .publish(id, &incoming.destination_name, &incoming.filename)?;
        // The file keeps its own time: a photo taken last year is not "new".
        apply_sender_mtime(&placed, incoming.mtime);
        Ok(placed)
    }

    /// An incoming transfer ends badly: the sender is told, the files go and
    /// the person is shown why.
    pub(super) fn end_incoming(&mut self, key: [u8; 16], ending: Ending) {
        if let Some(incoming) = self.incoming.remove(&key) {
            self.note_closed(key, "ended with an error");
            self.fail_incoming(incoming, ending);
        }
    }

    /// Like [`fail_incoming`](Self::fail_incoming) for a file that arrived
    /// whole but could not be placed: the sender is told, the person is shown
    /// why, and the verified partial file and its checkpoint are kept.
    fn fail_incoming_keeping_part(&mut self, mut incoming: Incoming, ending: Ending) {
        debug_log!(
            "[DeskLink] Could not place incoming transfer {}: {}",
            incoming.id,
            ending.words
        );
        if let Some(net) = &self.net {
            let mut error = net.msg(FileAction::Error, &incoming.id, &incoming.token);
            error.code = Some(ending.code.to_string());
            error.message = Some(ending.words.chars().take(256).collect());
            net.send(error);
        }
        incoming.checkpoint_now(&self.store);
        board::finish(&incoming.id, Outcome::Failed(ending.words));
    }

    fn fail_incoming(&mut self, incoming: Incoming, ending: Ending) {
        debug_log!(
            "[DeskLink] Ending incoming transfer {}: {}",
            incoming.id,
            ending.words
        );
        if ending.tell_peer {
            if let Some(net) = &self.net {
                let mut error = net.msg(FileAction::Error, &incoming.id, &incoming.token);
                error.code = Some(ending.code.to_string());
                error.message = Some(ending.words.chars().take(256).collect());
                net.send(error);
            }
        }
        let id = incoming.id.clone();
        incoming.notes_att_ended();
        incoming.discard(&self.store);
        board::finish(&id, Outcome::Failed(ending.words));
    }

    /// Frames were dropped because the queue was full: every receiver goes
    /// back to its last verified block, under a new pass.
    pub(super) fn restart_after_overflow(&mut self) {
        if !self.shared.overflow.swap(false, Ordering::AcqRel) {
            return;
        }
        let now = Instant::now();
        let ctx = Ctx {
            net: self.net.as_deref(),
            store: &self.store,
            tun: &self.tun,
            faults: &self.faults,
            now,
        };
        let mut failed = Vec::new();
        for (key, incoming) in &mut self.incoming {
            if matches!(
                incoming.paused,
                Some(Pause::Storage { .. } | Pause::Placing { .. })
            ) {
                continue;
            }
            if let Err(ending) = incoming.restart_and_resume(&ctx) {
                failed.push((*key, ending));
            }
        }
        for (key, ending) in failed {
            self.end_incoming(key, ending);
        }
    }

    /// The queue of unhandled frames is long: ask the senders to wait; when it
    /// has drained, restart them at the last verified block.
    pub(super) fn apply_backlog(&mut self) {
        let queued = self.shared.queued.load(Ordering::Acquire);
        let now = Instant::now();
        let ctx = Ctx {
            net: self.net.as_deref(),
            store: &self.store,
            tun: &self.tun,
            faults: &self.faults,
            now,
        };
        let mut failed = Vec::new();
        for (key, incoming) in &mut self.incoming {
            match incoming.paused {
                None if queued >= ctx.tun.queue_pause => {
                    incoming.paused = Some(Pause::Backlog);
                    if let Some(net) = ctx.net {
                        let mut pause = net.msg(FileAction::Pause, &incoming.id, &incoming.token);
                        pause.reason = Some(reason::BACKLOG.to_string());
                        net.send(pause);
                    }
                }
                Some(Pause::Backlog) if queued <= ctx.tun.queue_resume => {
                    if let Err(ending) = incoming.restart_and_resume(&ctx) {
                        failed.push((*key, ending));
                    }
                }
                _ => {}
            }
        }
        for (key, ending) in failed {
            self.end_incoming(key, ending);
        }
    }

    /// A transfer paused for lack of space looks at the disk again.
    pub(super) fn retry_after_storage_full(&mut self, now: Instant) {
        // `statvfs` only when a paused transfer is due to look (it used to run
        // on every pass of the loop, whatever was going on).
        let due = self.incoming.values().any(|incoming| {
            matches!(incoming.paused, Some(Pause::Storage { retry_at }) if now >= retry_at)
        });
        if !due {
            return;
        }
        let free = self.faults.free_bytes.or_else(|| self.store.free_bytes());
        let wanted = BLOCK_BYTES + self.tun.storage_slack;
        let ctx = Ctx {
            net: self.net.as_deref(),
            store: &self.store,
            tun: &self.tun,
            faults: &self.faults,
            now,
        };
        let mut failed = Vec::new();
        for (key, incoming) in &mut self.incoming {
            let Some(Pause::Storage { retry_at }) = incoming.paused else {
                continue;
            };
            if now < retry_at {
                continue;
            }
            if free.is_some_and(|free| free >= wanted) && !ctx.faults.disk_full {
                if let Err(ending) = incoming.restart_and_resume(&ctx) {
                    failed.push((*key, ending));
                }
            } else {
                incoming.paused = Some(Pause::Storage {
                    retry_at: now + ctx.tun.storage_retry,
                });
            }
        }
        for (key, ending) in failed {
            self.end_incoming(key, ending);
        }
    }

    /// Checkpoints whoever has verified enough blocks or waited long enough.
    pub(super) fn checkpoint_due(&mut self, now: Instant) {
        let (blocks, after) = (self.tun.checkpoint_blocks, self.tun.checkpoint_after);
        for incoming in self.incoming.values_mut() {
            let new = incoming
                .verified()
                .saturating_sub(incoming.checkpointed_blocks);
            if new > 0
                && (new >= blocks
                    || now.saturating_duration_since(incoming.last_checkpoint) >= after)
            {
                incoming.checkpoint_now(&self.store);
            }
        }
    }

    /// Transfers being received, for tests and diagnostics.
    #[cfg(test)]
    pub(super) fn incoming_ids(&self) -> Vec<String> {
        self.incoming
            .keys()
            .map(super::super::file_protocol::id_string)
            .collect()
    }
}

/// Sets `path`'s modification time to the sender's (`ms` since the epoch),
/// when it is a plausible one: not zero, not more than a day ahead. Best
/// effort; the download is already in place.
fn apply_sender_mtime(path: &std::path::Path, ms: i64) {
    let Ok(ms) = u64::try_from(ms) else {
        return;
    };
    if ms == 0 {
        return;
    }
    let time = std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms);
    if time > std::time::SystemTime::now() + std::time::Duration::from_secs(24 * 3600) {
        return;
    }
    if let Ok(file) = std::fs::OpenOptions::new().write(true).open(path) {
        let _ = file.set_modified(time);
    }
}
