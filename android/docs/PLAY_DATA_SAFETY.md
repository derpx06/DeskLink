# Play Console answers

Answers for the Play Console forms for DeskLink 0.3.0 (`org.desklink.mobile`).
They follow `PRIVACY.md`; if the app or the relay changes, update both.

**0.3.0 ships with the relay off** (`RELAY_ENABLED` false in `build.gradle.kts`): no relay
connection and no TURN, so the relay and Cloudflare TURN parts below do not happen in this
release. The owner should decide whether to answer the forms for the LAN-only build before
submitting.

**Before submitting, the owner must confirm one fact:** that the deployed relay keeps
IP addresses and certificate fingerprints only in memory for the life of a
connection (no logs, no database). The answers below assume it does. If the relay
logs them, change "Processed ephemerally" to No.

## Data safety

### Overview

| Question | Answer |
|---|---|
| Does your app collect or share any of the required user data types? | Yes (see below). With the relay off in 0.3 nothing goes through it, so declaring device IDs and the IP address "through the relay" is over-declared today: kept on purpose so the form stays right if the relay is enabled later (ML Kit metrics and an install id apply either way) |
| Is all of the user data collected by your app encrypted in transit? | Yes |
| Do you provide a way for users to request that their data is deleted? | Yes: nothing is stored server-side; uninstalling or unpairing removes everything. Point to PRIVACY.md |
| Independent security review | No |
| UPI / Families | Not applicable; not directed at children |

### Why most data is not declared

Notifications, clipboard, files, screen contents, terminal I/O, battery and
network state go only to the user's own paired computer, over WebRTC with DTLS
between the two devices. Neither the developer nor the relay nor the TURN
provider holds the keys. Play's guidance exempts "data transferred off the device
using end-to-end encryption that is unreadable by anyone other than the sender
and recipient", so these are **not** declared as collected or shared.

The update check requests one static signed file over HTTPS. It sends no user data (the request carries no identifier and no account; the app
version only in the `User-Agent`), so it is not declared as collected or shared. The network address is visible to the
host as in any request, the same as for the model-list download. Answers stay as they are; no new permission is added
(INTERNET is already declared). A random 128-bit install number is generated and kept on the phone only, to compute the staged-rollout bucket on the device; it is never transmitted, so it is not "collected" (checked: the request headers are User-Agent, Accept, Accept-Encoding and If-None-Match only).

Crash reports are written to app storage and leave the device only when the user
shares them through the Android share sheet (user-initiated), so they are not
declared.

Speech for terminal dictation goes to the phone's system speech recognizer, not to
DeskLink; nothing to declare.

### Declared data types

The two ML Kit rows apply only to a build made with `-Pdesklink.ocr=true`; the default build has no ML Kit and does not declare them.

| Data type | Collected | Shared | Ephemeral | Required | Purpose |
|---|---|---|---|---|---|
| Device or other IDs (device certificate fingerprint, IP address) | Yes | No (Cloudflare acts as a service provider for TURN) | Yes | No: only when the relay is used (a build with RELAY_ENABLED on; there is no setting) | App functionality |
| Device or other IDs (ML Kit installation identifier) | Yes (by Google's ML Kit library) | Yes, with Google | No | Yes while text recognition is in the app | Analytics / app functionality |
| App info and performance (ML Kit usage and performance metrics) | Yes (by Google's ML Kit library) | Yes, with Google | No | Yes while text recognition is in the app | Analytics |

Everything else: not collected by the developer or a third party.

- Location: not collected (the Wi-Fi name for trusted networks stays on the phone).
- Contacts, call state and numbers, notifications, clipboard, files, photos, audio (microphone and
  phone sound), screen contents, messages in notifications and terminal text go only to the user's own
  paired computer, end-to-end encrypted, and only for the feature the user turned on, so they are not
  declared as collected or shared (Play's exemption for end-to-end encrypted transfer between the
  user's own devices).
- The ML Kit rows are what the library does on its own; if the telemetry transport is ever removed
  from the app (see `docs/RELEASE.md`, "Third-party facts"), delete them and say "No analytics".

## Permission declarations

### Accessibility API (`MouseReceiverService`)

Play requires a declaration and an in-app prominent disclosure. The disclosure is built in:
`AccessibilitySetupActivity` shows what the service can see and do with an "Agree" and a
"No thanks" before anything sends the user to Accessibility settings. Text for the
declaration form:

> DeskLink is a companion app that connects the user's Android phone to their own
> Linux computer. When the user shares the phone's screen to the computer, the
> accessibility service lets them control the phone from the computer: it performs
> taps, swipes and global actions (back, home, recents, lock screen) and types text
> into the focused field, as instructed by the user's paired computer. It is turned
> on only by the user in system settings, and only acts on input the user sends
> from their own paired computer. The service does not collect, store or share
> any data; window content is read only to find the focused text field for typing.
> It is not an accessibility tool for users with disabilities, so
> `isAccessibilityTool` is false.

Footprint: payment and banking apps may refuse to run while any non-system accessibility service is
enabled, so on a sideloaded install the owner can grant `WRITE_SECURE_SETTINGS` once over adb
(`adb shell pm grant org.desklink.mobile android.permission.WRITE_SECURE_SETTINGS`). DeskLink then lists its
service in the system's enabled list only while a control session, Glide, typing or locking uses it, and removes
it after a minute of no use (setting "Keep accessibility off when not in use", default on, after the in-app
consent). Nothing is hidden: while it is on, every app sees it like any enabled service. The permission is
declared in the manifest only so the grant is possible; the system never grants it at install, Play installs
never have it, and without it nothing changes.

Video: show enabling the service, sharing the phone screen to the computer, and
controlling the phone from the computer.

### Foreground service types

| Service | Type | Declaration text |
|---|---|---|
| `BackgroundService` | `connectedDevice` | Keeps the encrypted connection to the user's paired computer while the app is in the background, so notifications, clipboard, files and remote input keep working. Started when the app starts and shown as a persistent notification the user can turn off. |
| `PhoneScreenCaptureService` | `mediaProjection` | Runs only while the user is sharing the phone's screen to their paired computer, after accepting the system screen-capture prompt; stops when sharing stops. |
| `PhoneAudioService` | `microphone` and `mediaProjection` | Runs only while the user's paired computer is receiving this phone's microphone or sound, started from a visible DeskLink window after the user allows it; stops when that ends. |

Video: for `connectedDevice`, show the computer receiving a notification while the
app is in the background; for `mediaProjection`, start and stop a screen share.

### All files access

Not declared. DeskLink 0.3 has no file browser for the phone's storage; received files go to the Downloads
folder or a folder the user picks, and the Bucket uses a folder the user picks with the Storage
Access Framework. `MANAGE_EXTERNAL_STORAGE` is not in the manifest.

### Other sensitive permissions

- `READ_PHONE_STATE`, `ANSWER_PHONE_CALLS`, `CALL_PHONE`: "Calls on the computer" (off by default):
  the call state, answering and ending calls, and dialling. A call the computer asks for is placed
  only after the user taps Allow on the phone, and numbers are digits only (no USSD/MMI codes).
- `READ_CONTACTS`: "Share contacts" and "Show caller" (both off by default).
- `ACCESS_FINE_LOCATION` (foreground only): reading the Wi-Fi name for trusted
  networks. No background location.
- `CAMERA`: QR pairing, the find-my-phone flashlight and photos or scans the user takes to insert on the computer.
- `RECORD_AUDIO`: streaming the microphone or the phone's sound to the computer when it asks and the user allows it
  (terminal dictation uses the system recognizer).
- `REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`: Play allows it for apps whose core
  function needs a persistent connection to a companion device; be ready to justify
  it with the `connectedDevice` text above.
- `WRITE_SECURE_SETTINGS`: never granted at install (signature level). Used only when the owner grants it over adb,
  to switch DeskLink's own accessibility service on and off (the Accessibility section above). It edits only
  DeskLink's own entry in the enabled-services list.
- `READ_EXTERNAL_STORAGE` / `WRITE_EXTERNAL_STORAGE`: up to Android 10 only (`maxSdkVersion` 29).
- Not in release builds: `READ_LOGS` and `SYSTEM_ALERT_WINDOW` (the "automatic clipboard sync" workaround is
  declared only by hand-installed debug builds), Bluetooth permissions (the Bluetooth link was removed).
- `ACCESS_LOCAL_NETWORK` (the local-network permission on newer Android) and the `FOREGROUND_SERVICE_*` types
  (`connectedDevice`, `mediaProjection`, `microphone`) are declared with their own explanations above and below.
- `ACCESS_COARSE_LOCATION`: declared with `ACCESS_FINE_LOCATION` for the same reason (reading the current Wi-Fi network on
  Android versions that tie it to location); foreground use only, nothing is stored or sent.
- Ordinary permissions (install-time, no Play declaration, no data-safety entry): `INTERNET`, `ACCESS_NETWORK_STATE`,
  `ACCESS_WIFI_STATE`, `CHANGE_NETWORK_STATE`, `CHANGE_WIFI_STATE`, `CHANGE_WIFI_MULTICAST_STATE` (device discovery),
  `WAKE_LOCK`, `RECEIVE_BOOT_COMPLETED` (start after boot, switchable), `VIBRATE`, `MODIFY_AUDIO_SETTINGS`,
  `POST_NOTIFICATIONS` (a runtime prompt on Android 13+, for DeskLink's own notices). Libraries can merge a few more
  ordinary permissions of their own (for example `USE_BIOMETRIC` from the AndroidX biometric library); the Play Console
  lists the merged set, and none of them needs a declaration.
- Removed: SMS, MMS, call log, `QUERY_ALL_PACKAGES`, `REQUEST_INSTALL_PACKAGES`,
  `USE_FULL_SCREEN_INTENT`, background location, all files access. None of the SMS / Call Log
  policy declarations apply.
- No permission was added for the permission primer (an in-app sheet before Android's own prompt) or the call-style ring
  screen. The ring screen opens only while DeskLink is in front; otherwise Find my phone is a heads-up notification in the
  alarm category (not `CATEGORY_CALL` or `CallStyle`, whose Answer and Decline wording is wrong here and a Play review
  risk) with Stop ringing and Found it. It uses no full-screen intent: `USE_FULL_SCREEN_INTENT` stays removed. A sideload-only
  option is not built: it would need a non-Play manifest or flavour (the project has none) declaring the permission there
  (never in `src/main`; `ManifestPermissionsTest` pins that), `setFullScreenIntent` on the notification, and the Android 14
  "Full-screen notifications" special-access hint (`Settings.ACTION_MANAGE_APP_USE_FULL_SCREEN_INTENT`) shown only when
  `InstallSource` is not Google Play.

## App content

- Privacy policy: https://github.com/derpx06/DeskLink/blob/master/android/PRIVACY.md
- Ads: no. Target audience: 18+ (developer tool). Content rating: utility, no
  user-generated content shared with others.
- App access: the reviewer needs the DeskLink desktop app; provide instructions or
  a demo video of pairing.

## Do Not Disturb access (ACCESS_NOTIFICATION_POLICY)

Declared as a marker so DeskLink appears in Android's Do Not Disturb access list. It is used only after the person turns on "Share Do Not Disturb" at their computer and then allows access in Android's settings; DeskLink then reports whether Do Not Disturb is on and, when the computer's value changes, sets it. The filter the phone had before is put back when the switch turns off, the computer is unpaired, or the link stays gone for a minute. Nothing about it leaves the paired computer.
