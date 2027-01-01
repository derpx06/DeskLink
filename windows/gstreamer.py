#!/usr/bin/env python3
"""gstreamer.py GSTREAMER OUT [CRT] : copies what DeskLink needs of a GStreamer for Windows beside the app.

The plugins go to OUT/gstreamer and OUT/gio, which engine/src/os/windows/mod.rs points GStreamer at; the libraries they
and the engine are linked to go to OUT itself, where Windows looks first. So do the files of CRT, Microsoft's folder with
the C++ runtime, that anything in OUT is linked to: a new Windows does not have them."""
import shutil
import struct
import sys
from pathlib import Path

PLUGINS = """
app audioconvert audioparsers audioresample audiotestsrc coreelements d3d11 d3d12 dtls isomp4 level matroska
mediafoundation nice openh264 opus opusparse playback rtp rtpmanager sctp soup srtp typefindfunctions videoconvertscale
videofilter videoparsersbad videorate videotestsrc volume vpx wasapi2 webrtc
""".split()
# What the engine itself is linked to.
ENGINE = "gstreamer-1.0-0 gstapp-1.0-0 gstvideo-1.0-0 gstwebrtc-1.0-0 gstsdp-1.0-0 gstrtp-1.0-0 gdk_pixbuf-2.0-0".split()


def linked(dll: Path) -> set[str]:
    """The names of the libraries `dll` loads, at its start or later."""
    data = dll.read_bytes()
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if struct.unpack_from("<H", data, pe + 24)[0] != 0x20B:
        return set()  # .NET's own, for any processor: linked to nothing
    count, optional = struct.unpack_from("<H", data, pe + 6)[0], struct.unpack_from("<H", data, pe + 20)[0]
    tables = pe + 24 + 112  # of a 64-bit file
    sections = [struct.unpack_from("<4I", data, pe + 24 + optional + 40 * at + 8) for at in range(count)]

    def place(address: int) -> int:
        return next(raw + address - start for size, start, rawsize, raw in sections if start <= address < start + max(size, rawsize))

    names = set()
    # (which table, how long an entry is, where in it the name's address is)
    for table, length, name in [(1, 20, 12), (13, 32, 4)]:
        address = struct.unpack_from("<I", data, tables + 8 * table)[0]
        at = place(address) if address else 0
        while at and (where := struct.unpack_from("<I", data, at + name)[0]):
            names.add(data[place(where) :].split(b"\0", 1)[0].decode().lower())
            at += length
    return names


def main(gstreamer: Path, out: Path, runtime: Path | None = None) -> None:
    libraries = {file.name.lower(): file for file in (gstreamer / "bin").glob("*.dll")}
    libraries |= {file.name.lower(): file for file in runtime.glob("*.dll")} if runtime else {}
    plugins = [gstreamer / "lib/gstreamer-1.0" / f"gst{name}.dll" for name in PLUGINS]
    # Without the one that looks for a web proxy: it does not load on Windows, and nothing here goes through a proxy.
    modules = sorted(file for file in (gstreamer / "lib/gio/modules").glob("*.dll") if file.stem.lower() != "giolibproxy")
    ours = [file for file in out.glob("*.*") if file.suffix.lower() in (".dll", ".exe") and file.name.lower() not in libraries]
    waiting = [*plugins, *modules, *(libraries[f"{name}.dll"] for name in ENGINE)]
    needed: set[Path] = set(waiting[len(plugins) + len(modules) :])
    waiting += ours
    while waiting:
        for name in linked(waiting.pop()):
            if (file := libraries.get(name)) and file not in needed:
                needed.add(file)
                waiting.append(file)
    size = 0
    for folder, files in [(out / "gstreamer", plugins), (out / "gio", modules), (out, sorted(needed))]:
        folder.mkdir(parents=True, exist_ok=True)
        for file in files:
            shutil.copy2(file, folder / file.name)
            size += file.stat().st_size
    print(f"{len(plugins)} plugins, {len(modules)} modules and {len(needed)} libraries: {size / 1e6:.0f} MB")


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
