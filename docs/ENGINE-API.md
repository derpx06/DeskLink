# The engine's interface

DeskLink on Windows is two parts: the **engine** (`engine/`, Rust, the same code the Linux app runs) and a **native window**
(`windows/DeskLink`, C#). They meet in `engine/src/api.rs`: six C functions, and everything else is JSON. A Mac app is another
window on the same six functions (see "A new window" below).

The rule behind it: **a window never makes its own words and never decides.** What a page says, what is greyed and why, and what a
press does come from the engine (`src/present/`), so every system says the same thing.

## The functions

| Function | What it does |
|---|---|
| `desklink_version() -> u32` | The interface's version. A window refuses an engine of another version. |
| `desklink_start(say) -> bool` | Starts the engine, once per process. False: it could not, and `say` has had the reason. |
| `desklink_call(text, length) -> char*` | One call, answered at once: `{"ok": …}` or `{"error": "…"}`. |
| `desklink_free(answer)` | Frees an answer. Once each. |
| `desklink_stop()` | Puts back what DeskLink changed and saves. Before the process ends. |
| `desklink_console() -> i32` | The console program (`desklink-terminal`). -1: not one of its commands. |

`say(text, length)` is the engine speaking. It comes on the engine's own thread, the text is valid only during the call, and it must
return at once: copy, then go to the window's thread. Nothing may be thrown out of it.

Text is UTF-8 everywhere. Calls may come from any thread. A call marked *slow* reads files or a long list: not for the window's thread.
Nothing a window sends can end the process: a bad call is answered with `error`.

## What the engine says

Each message is an object with one key.

| Key | Meaning |
|---|---|
| `state` | Everything the window shows, whenever any of it changed. The same as the call `state`. |
| `error` | `{words, lasting}`: something failed. Lasting ones stay until closed. |
| `say` | One line for the window's message bar. |
| `tell` | A system notification, always shown. Its buttons are answered with `press`. |
| `aside` | The same, but shown in the window itself when that is in front. |
| `ring` | A call: heard as well as shown. |
| `question` | Something to ask in a dialog (join this Wi-Fi?). |
| `screen` | Open the window on this device's screen: it offered to show it. |
| `picture` | The picture of this device's screen came or went (`viewer_look`). |
| `terminal` | This open terminal has something new to draw (`terminal_frame`). |
| `update` | The update popup, as `Offer`. |
| `paired` | This device was just paired: go to it. |

Some calls (`press`, `fix`, `find_choose`, `guide_press`, `press_setting`…) answer with what is left for the window to do: `page` with
`thing` and `device`, `open` (a file, a folder or a system page), `screen`, `dialog`, `window`, `say`, `tell`. One place on the window's side reads
them all (`windows/DeskLink/Shell/After.cs`).

## The calls

`{"call": "<name>", "with": <what is in the second column>}`. "device" is a device's id; `device?` may be null.

**The app**

| Call | With | |
|---|---|---|
| `state` | | The state now |
| `look` | | Look for news now, not at the next tick |
| `visible` | bool | A window is shown: news comes faster |
| `watched` | bool | The open window was minimised (false) or is back: news comes slower, and it still counts as open |
| `closed` | | The window was closed and DeskLink goes on |
| `started_with` | its command line | DeskLink was started once more (Windows). True: that was files to send |
| `send_files` | Mac only: the paths of files chosen in Finder | sends them as the right-click menus of the other systems do, and says in a message what became of it; refused while the switch for it is off |
| `permissions` | Mac only: nothing | `[{id, title, line, allowed}]`: what macOS lets DeskLink do. `allowed` is null when macOS has not said. `fix` with the id asks for one |
| `messages_allowed` | Mac only: whether macOS lets the app show messages | nothing; the needs in the state follow |
| `appearance`, `set_appearance` | – / the change | Theme, accent, text size. Works before `desklink_start` |
| `command` | a `DaemonCommand` | Anything the engine can do, by name: `{"SendPing": device}` |
| `quick` | [device, command] | The same, pressed by a person: answers with what to say meanwhile |
| `hand_off` | device | Lock this computer and carry on in its terminal on the device; refused before anything is locked |
| `answer_ask` | [device, key, allow] | Allow or Not now on one of the state's `asks` |
| `press` | a message's button | What a button of a `tell` does |
| `fix` | [device?, need] | The fix of one of the state's needs |
| `settle_failure` | [id, again] | A failed thing: try again, or forget it |
| `mend_unsaved` | [key, fresh] | One of the state's `unsaved` |
| `check` | | System check |
| `about` | | About |
| `show_update`, `check_update` | | The update popup; look for one now |
| `update` | ["skip" or "later", version] | The popup was closed |

**Find, guide, pairing, sending**

| Call | With | |
|---|---|---|
| `find_open`, `find_close` | device? / – | "Find anything" was opened, left |
| `find` | words | Its rows |
| `find_choose` | [opening, row] | One chosen |
| `guide` | device? | "Get started" |
| `guide_press` | [device?, card, words] | A card's button |
| `qr` | text | It as a QR code: the side, and each module as 1 or 0 |
| `this_computer` | | This computer's name and DeskLink's version |
| `link_words`, `send_link` | [device, typed] | What is wrong with a link; send it |

**Files, photos, the Bucket**

| Call | With | |
|---|---|---|
| `files` | [device, its name, filter] | What came and went (slow) |
| `unlist_file` | [device, time, path] | Out of the list; the file stays |
| `transfers` | | What moves now |
| `downloads` | | Where received files go |
| `bucket` | [device, what] | The shared folder: on, off, open… |
| `photos` | device | Photos the device sent by itself |
| `save_photo` | [path, name] | Keep one |
| `remove_photo`, `forget_photos` | path / device | Remove one, or all of a device's |

**Settings**

| Call | With | |
|---|---|---|
| `settings` | [device?, search] | Every row of every page |
| `set` | [device?, key, on] | A switch |
| `press_setting` | [device?, key] | A button in a row |
| `place` | [device, edge] | Where the device sits (Glide) |
| `password_words`, `set_password` | [first, again] | What is wrong with a session password; set it |
| `connections` | what is asked for | Past connections (slow) |

**Notes and the clipboard**

| Call | With | |
|---|---|---|
| `notes` | what is asked for | The list |
| `note` | id | One note |
| `note_do` | the change | Save, pin, move, delete… |
| `note_called` | title | The note a `[[title]]` leads to |
| `note_words` | [title, body] | The note as words to copy |
| `note_reminder` | id | The reminder form |
| `note_blocks` | | The kinds of block |
| `note_look` | text | How the text is drawn. Positions are UTF-16 units |
| `note_change` | [text, from, to, change] | What a key or a button does to the text |
| `note_link` | [text, from, to] | [address, is a link]: what the question for a link starts with |
| `note_complete` | [text, caret, note] | Suggestions at the caret |
| `note_picked` | [text, from, to] | That part as plain words to copy |
| `note_picture` | the file's hash | A picture in a note, base64 (slow) |
| `clips` | device | The clipboard's history |
| `snippets`, `add_snippet`, `remove_snippet` | – / text / id | Snippets |
| `app_icon` | its hash | The icon of the app a notification is from: a PNG, base64 |

**Contacts and calls**

| Call | With | |
|---|---|---|
| `contacts` | [device, search] | (slow) |
| `contact`, `contact_photo` | [device, uid] | One, and its photo |
| `pretend_contacts` | [device, cards] | Test builds only |
| `call_press` | [device, action] | A button of the call bar |
| `dial`, `write_to` | [device, number] | Answers with the question to put to the person; nothing is placed before their yes |
| `dial_link` | link | A `tel:` link from another program |
| `dial_typed`, `dial_pad` | [device, typed] | The dial pad |
| `dial_forget` | device | Forget the recent numbers |

**Terminals and screens**

| Call | With | |
|---|---|---|
| `terminals` | device | The page (slow) |
| `terminal_new` | folder? | Starts one; answers its id (slow) |
| `terminal_open`, `terminal_size` | [id, rows, columns] | Shown in this window; its size changed |
| `terminal_close` | id | No longer shown here. It lives on |
| `terminal_end` | id | Ends it |
| `terminal_frame` | [id, everything] | What to draw: all of it, or what changed |
| `terminal_type` | [id, text] | Typed words |
| `terminal_key`, `terminal_mouse` | [id, the key / the mouse] | True: the terminal took it |
| `terminal_paste` | [id, text, sure] | Paste; several lines are asked about first |
| `terminal_scroll` | [id, lines] | Look back |
| `terminal_words` | [id, from, to] | The words between two places |
| `terminal_text` | id | All its text |
| `terminal_take_size` | id | This window sets the size again |
| `terminal_window` | id | Opened in a window of the system's own terminal |
| `terminal_public` | [id, on] | Whether the devices with terminal access see it |
| `terminal_detach` | device | The device no longer watches any terminal here; they run on |
| `viewer_open`, `viewer_close` | device | A window on the device's screen |
| `viewer_look` | device | What it shows now: a picture or words |
| `viewer_ask_again` | device | Ask once more |
| `viewer_press` | [device, action] | A button of the window |
| `viewer_point`, `viewer_type` | [device, body] | The mouse, in the device's own pixels; what is typed |
| `picture` | device | What shows the picture, as a number: its swap chain (Windows), or a layer the caller has to release (Mac) |
| `picture_size` | [device, width, height] | The size it is shown at |

## Adding a call

One arm in `answer` (`engine/src/api.rs`) and one row here: the test `every_call_is_in_the_guide` fails without the row. If a call or
a message changes shape, raise `VERSION` on both sides.

## A new window (a Mac, for example)

1. `engine/src/os/<system>/`: the system's own parts (notifications off, power, clipboard, sound, screen capture, input), behind the
   same names as `engine/src/os/windows/`. What must exist is listed in `docs/ADDING-A-PLATFORM.md`.
2. `src/sys/`: sockets and files, where the system differs from `unix.rs`.
3. The window: the six functions, one place that reads `state`, and pages that draw it. Start from `windows/DeskLink/Engine/` (175
   lines) and `windows/DeskLink/Model/Device.cs`, the shapes of everything above.
