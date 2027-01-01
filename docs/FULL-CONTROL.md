# Full control on Windows

An ordinary program cannot see or press anything in a window that runs as administrator, on a permission prompt (UAC) or on
the lock screen. Full control is a small helper, `desklink-control.exe`, that can. It is **off** until the person at the
computer turns it on for one phone, which needs one administrator approval.

## Who trusts whom

The app runs as the person, from a folder the person may write to: any program they start could take its place. So the helper
does not trust the app. It trusts the **phone**: at turning on, the administrator-approved step stores the phone's pairing
certificate where only an administrator can write, and from then on the helper obeys only input sealed by that phone. The app
carries bytes it cannot make.

The question of the approved step shows the beginning of the phone's security code (its certificate's SHA-256), which the phone
shows too: that is how a person can tell their phone from another one under its name.

What this does not stop, on a computer where a hostile program already runs as the person:

- It can replace DeskLink's own files, which are in a folder the person may write to, *before* full control is turned on, and be
  what the administrator approves. The files are held from the moment the approved step starts, so not after that. Only a signed
  helper, whose maker Windows names in its question, closes the rest.
- It can show the phone a false picture, for pictures come through the app, or keep full control from working. So the phone marks
  Windows' own screens itself ("Real Windows security screen"), on the helper's sealed word: one without the mark is a drawing.
  An administrator's window on the ordinary desktop has no such mark.

## The parts

| Part | Runs as | Does |
|---|---|---|
| `desklink-control.exe service` | SYSTEM, session 0 | Keeps one helper running in the session at the screen. Listens to nothing. |
| `desklink-control.exe helper` | SYSTEM, that session | The pipe, the sealed link, `SendInput` on whichever desktop has the keyboard, pictures of the lock and permission screens, the lid. |
| `desklink-control.exe on DEVICE NAME CERT` | administrator, once | Asks, copies itself to `%ProgramFiles%\DeskLink Control`, stores the certificate, installs and starts the service. |

The normal desktop is still captured by the app, as before.

## Phone and helper: `desklink.control`

A paired feature packet (WebRTC only, `events` channel). Bodies, by `k`:

```text
desk  -> phone  {"k":"ready"}                                    a share began and full control is on for you
phone -> helper {"k":"h1","eph":B64,"nonce":B64}
helper -> phone {"k":"h2","eph":B64,"nonce":B64,"cert":B64 DER,"sig":B64}
phone -> helper {"k":"fin","sig":B64}
helper -> phone {"k":"on","ct":B64}                              seal(helper->phone key, 1, "on")
helper -> phone {"k":"front","n":2…,"ct":B64}                    seal(helper->phone key, n, {"front":F,"secure":BOOL})
desk  -> phone  {"k":"off"}                                      the helper is gone: back to ordinary input
```

The bytes are those of the relay link (`relay_link/crypto.rs`, `RelayLinkCrypto.kt`): the phone is always the initiator, `I` its
pairing certificate's fingerprint, `R` the helper certificate's; both identities in the transcript are the text
`desklink-control-v1`, which keeps these signatures apart from the relay's. The phone remembers the first helper certificate
it meets on a computer and asks the person before it takes another.

## Sealed input

While the link is on, every `desklink.mousepad.request` to that computer carries, beside its lease fields, only:

```text
"sealed": N (1, 2, …)   "ct": seal(phone->helper key, N, body)   "motion": true when it may go on the realtime channel
```

`body` is the JSON object an ordinary packet would have carried, plus `"at"`: the phone's milliseconds since the link came on, and
`"front"`: the F of the helper's last word, while that said `secure`.

The helper refuses:

- a number it has seen, or one more than 1024 behind the newest (the realtime channel may lose and reorder);
- anything but a release that comes more than 1.5 s later than the quickest packet so far: held back on the way;
- a press within 0.6 s after another desktop (a prompt, the lock screen) took the keyboard: it was meant for what was there;
- a press on one of Windows' own screens without that screen's number in `front`, a press while the helper has not looked at what is
  in front for 250 ms;
- more than 1000 packets a second, releases excepted.

Keys and buttons it holds are let go when the link ends, the app leaves or the device is forgotten; what Windows does not take
at once is tried for two seconds. Only what DeskLink pressed is ever let go: a key the person at the computer holds stays down, and
a release without a press does nothing.

A press that was left out is not kept quiet: the helper names the reason to the app (`refused`), at most once a minute for each, and
the app tells the phone in plain words. The log beside the helper gets the same line, never what was typed. Input that is not sealed
by the phone, or comes twice, is only logged.

What Windows does with it (measured on Windows 11 24H2, 2026-12-25):

- The lock screen's first page, the clock, lies on the person's *own* desktop; only the page with the password is on Windows' own.
  The helper therefore also asks whether the session is locked, and counts the clock as one of Windows' screens (`CLOCK`).
- Win+L from a program is ignored and leaves an "l" behind: `input.rs` calls `LockWorkStation` for it, with or without the helper.
- Ctrl+Alt+Del is taken from a *service* only, not from a program a service started: the helper sets an unnamed event only the two
  of them hold, and the service sends it (`SendSAS`, with `SoftwareSASGeneration` set for that moment and put back). Without full
  control the phone is told what to turn on.

## App and helper: the pipe

`\\.\pipe\desklink-control-<session>`, interactive users only, no remote clients. Frames: `u32` length (little endian), a kind
byte, then JSON (kind 0) or a picture (kind 1: `u32` width, `u32` height, BGRA rows, top first).

```text
app -> helper  {"open":DEVICE}  {"peer":BODY}  {"input":{"sealed":N,"ct":B64}}  {"screen":INDEX}  {"awake":BOOL}
               {"release":true}  {"forget":DEVICE}  {"remove":true}
helper -> app  {"allowed":BOOL}  {"peer":BODY}  {"on":BOOL}  {"secure":BOOL}
               {"refused":"late"|"many"|"changed"|"windows"}  {"picture":false}
```

Each side ignores a message it does not know, so either may be the older one.

`picture: false`: for a second no picture could be taken of the screen in front. The app shows the last one no longer, and the share
says that it stopped instead of standing still. The next picture ends it. A screen on which nothing happens is looked at five times
a second, and thirty times as soon as something changes or input comes.

An end that leaves a megabyte unread for two seconds is hung up on: it would hold the other for ever.

The app has the rights to read and write the pipe and no other: with those of `GENERIC_WRITE` it could make one of that name.

`allowed` answers `open`. `secure` is said only to an app that opened an allowed device, and pictures come only once its phone has
proved itself: any program of the person at the computer can connect, and none may see Windows' own screens that way. `release` lets
go of every key and button: the device does not control any more.

`forget` ends every connection that has the device open. The app keeps a list of what it still owes (`control-forget.txt`) until the
helper has heard of it, and treats those devices as not allowed.

`release`, `forget` and `remove` need no proof: they only take power away. While `awake` is true and the app is connected, closing the lid
does nothing; the person's own choice is written down first and put back afterwards, also after a crash.

## Versions

`HELPER` in `control/src/wire.rs` is raised whenever the helper changes. Turning full control on writes it to the registry; an app that
came with another says on its switch that it must be turned off and on again. Nothing replaces the helper without an administrator.
A test (`a_changed_helper_has_a_new_number`) pins the sources it is made of, some of which are the app's own, to that number.

An older helper goes on working with a newer app until it is renewed. With helper 2, input that is left out is not told to the phone,
and a Windows screen that can no longer be read stands still.

## Trying it by hand

`control/src/standin.rs` is a stand-in for the phone: with the certificate it makes turned on (`desklink-control.exe on standin …`), it
links, presses, takes pictures, replays and forges by a script, on a real Windows. Tried with it: a permission prompt answered, an
administrator window used, lock, wrong and right password, Ctrl+Alt+Del, vanishing in the middle of a drag, replayed and forged input,
helper and service killed, turning off (nothing stays: files, service, registry, lid setting).
