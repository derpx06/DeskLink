# Feature health and "Ask the device"

One model says why a feature cannot work and what fixes it. The pure part is
`core/src/permissions/health.rs` (desk) and
`android/.../plugins/permissions/Health.kt` (phone); both are pinned by the
shared fixture `testdata/health.json` (identical copies in
`protocol/testdata/desklink_v9/`, `DeskLink/testdata/`,
`android/src/test/resources/shared/`). `effective()` stays as the summary the
screens bind to; `evaluate()` is what explains it.

Everything here is a **report or a request, never a command**: a receiver
dispatches on packet type, stores the report, and picks rows of the closed
tables below. No field is an intent, command, URL or component name.

## 1. The `req` report

An additive field of `desklink.permissions` (same `rev`, no new state packet),
beside `health: 1` (`SCHEMA`):

```
"health": 1,
"req": [ { "f": "notifications", "id": "os.listener", "r": "service_off", "fix": "open:listener" } ]
```

- `f`: a neutral key (`screen control notifications clipboard files terminals glide unlock photos contacts calls media dnd keepAwake`) or `"*"` for the whole device.
- `id`: a requirement id (section 2). `r`: a reason word. `fix`: a fix name (optional).
- Bounds: at most 32 entries (`MAX_REQ`); `id`, `r`, `fix` are tokens of 1-48 chars of `[A-Za-z0-9._:-]`.
- Malformed entries are dropped: not an object, `f` neither a key nor `*`, `id` missing or not a token. An unknown `r` reads `other`; an unknown or missing `fix` reads no fix; an unknown `id` is kept (shown as "needs attention", no button). A field that is not an array reads as no entries.
- An old peer has no `health`/`req`: its blockers cannot be seen, and an unreported grant reads `unknown.peer` ("Can't tell yet"), never "fine".

## 2. Closed lists

Reason words (`r`): `accessibility_off os_permission_missing locked not_supported needs_user_present` (the older `blocked` words) and `battery_optimised autostart_off notifications_off service_off portal_denied portal_missing extension_off password_needed consent_pending terminal_access_off switch_off link_down connecting cant_tell other`.

Fix names (`fix`): `open:accessibility open:listener open:notifications open:battery open:autostart open:dnd open:privacy grant:contacts grant:calls grant:camera grant:audio grant:media consent:screen portal:restart extension:enable password:set terminal:access install:gstreamer install:sound install:portal` and `switch:<key>` for each of the 14 keys. `open:*`, `grant:*` and `consent:*` open an OS page or prompt; `install:*` shows a command and never runs it. Sensitive (confirm in the app, never from the shade): `terminal:access password:set switch:terminals switch:unlock switch:control`. Each fix has a words line ("allow notification access") in the fixture.

Requirement ids: the table `REQUIREMENTS` (id, kind, reason, fix), pinned row by row in the fixture: `link.connecting link.reach cap.negotiated cap.matrix switch.<key> terminal.access os.contacts os.calls os.camera os.audio os.media os.dnd os.notifications consent.screen os.listener service.accessibility power.battery power.autostart portal.input_capture portal.screencast portal.missing media.gstreamer sound.capture extension.top_bar password.session locked.device present.user unknown.peer privacy.settings`. The older `blocked` map reads as `blocked.<reason>`.

## 3. `evaluate(key, negotiated, here, peer)`

First unmet wins, in this order: a link requirement in `here`; the handover (`link.connecting`, `cap.negotiated`, `cap.matrix`); the rest of `here` by kind (`link capability switch os_permission service power portal extension password locked unsupported unknown`); the peer's `blocked` entry; the peer's `req` for the feature or `*`, by the same kind order; the peer's grant (`off` is `switch.<key>`, never reported is `unknown.peer`).

The blocker carries `side` (`here`/`peer`) and `action` for the viewer: `open` (own OS page), `local` (a button here), `ask` (only the peer's person can: the "Ask <device>" button), `none` (words only: no fix, or the peer is locked, since asking a locked device cannot succeed).

## 4. `desklink.fix.request`

`{ "f": "<key>", "id": "<requirement id>", "fix": "<fix name>", "n": <nonce> }`, capability `fixrequest.v1`. The constants exist on both sides (`PACKET_TYPE_FIX_REQUEST`, `FIXREQUEST_V1`) but **nothing advertises or handles them yet**: the step that adds the handlers also adds the packet to `WEBRTC_PROFILE` / `WebRtcFeatureProfile.enabled`, the registry and the plugin lists, and `fixrequest.v1` to the sent caps, together (a capability is advertised only when both apps handle it).

Answer shape: `desklink.permissions` carries an optional `"ans": [ { "f": "<key or *>", "id": "<requirement id>", "a": "declined" | "unsupported" | "limited", "n": <request nonce> } ]` beside `req`. At most 8 entries (`MAX_ANS`); `f` is a neutral key or `*`, `id` a token, `n` the nonce of the request answered and **required** (an entry without it is dropped); sent only with `health: 1`. The answering side repeats an answer in every report for 10 minutes, and it is part of the report's `rev`. `declined` is Not now, `unsupported` is a name this device cannot show, `limited` is a request over the 6 prompts per hour cap (never dropped silently; it is logged, and the asker shows "<device> has had too many asks; try again in a few minutes"). The asker settles a pending `(f, id, n)` from the next report: an `ans` entry with its `n` is declined/unsupported/limited; the requirement no longer in `req` (with `health: 1`) is done. A peer without `health` settles nothing (the wait ends by itself).

Answer path: the peer shows a notification "<device> asks to <fix words>" with **Fix** and **Not now**. Fix opens the exact page or prompt; Not now is reported as `declined` in the peer's next report. The asker shows "Waiting for <device>" until a report clears the requirement, an answer arrives, or the wait ends. An unknown fix name, unknown feature, or a fix this device cannot show is dropped, logged and answered `unsupported` in the report, never silently.

### The answer: `ans`

A receiver says how it answered in its next `desklink.permissions` report, beside `req` (only with `health: 1`; part of `rev`):

```
"ans": [ { "f": "notifications", "id": "os.listener", "a": "declined", "n": 123456 } ]
```

- `f`: the request's feature key, or `"*"`. `id`: the requirement id. `n`: the request's nonce (required). `a`: `declined` (Not now, a locked session for a sensitive fix), `unsupported` (unknown fix/feature, or one this device cannot show) or `limited` (more than 6 prompts an hour from the asker; never dropped silently).
- At most 8 entries (`MAX_ANS`), each repeated for 10 minutes. Malformed entries are dropped.
- The asker settles a pending `(f, id, n)` from the next report: an `ans` entry with that nonce is the answer (`limited` reads "<device> has had too many asks; try again in a few minutes"); the requirement no longer in `req` means done. An answer with another nonce belongs to an older ask and is ignored.

## 5. Rate limits and security

- One pending ask per `(device, f, id)`. 60 s wait; 300 s before a manual re-ask; an automatic re-ask never follows Not now (a button press does). The receiver drops a repeat within 5 s and replaces, never stacks, the prompt. At most 6 prompts per hour per peer; beyond that a request is answered `limited` (section 4).
- A request changes nothing: it only produces a notification or banner; a person's tap opens a settings page or system prompt where the person flips the switch.
- Only from a paired, pinned, feature-ready peer, over the WebRTC control channel; refused on LAN (`FeatureOnLan`) and never carried by the relay.
- The prompt text is built locally from the closed names; no peer-supplied string reaches a notification.
- Sensitive fixes are refused while the session is locked and need the in-app confirm.

## 6. Notifications (owner decision, 2026-12-08)

- An incoming fix request is a system notification on both apps (Android on the asks channel; the desk a desktop notification with **Fix** and **Not now**). A tap on the body opens the feature's sheet. A locked peer still queues it as a notification.
- A problem on this device that blocks a feature the person is using or just tried raises "<Feature> can't work: <reason>" with **Fix here** (action `open`/`local`) or **Ask <device>** (action `ask`). Once per `(feature, requirement)`, again only after the state changes or after 300 s; cleared when the blocker clears.
- The answer returns as a notification ("<device> allowed notification access" / "said not now"), replacing "Waiting".
- If a notification cannot be shown (POST_NOTIFICATIONS off, desk notifications off), that is itself a blocker (`os.notifications`) with its own fix.
