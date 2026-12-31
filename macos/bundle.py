#!/usr/bin/env python3
"""bundle.py [--gstreamer DIR] [--no-dmg] : builds DeskLink.app and DeskLink-VERSION-ARCH.dmg in macos/build, for the
processor of this Mac.

Needs Xcode 16 or newer, Rust, and GStreamer's own two packages for macOS (runtime and development). What the app needs
of GStreamer goes into it. Nothing here publishes anything.

Signing, all of it optional (docs/MACOS.md):
  DESKLINK_SIGN_IDENTITY  the name of a "Developer ID Application" certificate in the keychain. Without it the app is
                          signed "ad hoc": it runs, but macOS asks for every permission again after each build.
  DESKLINK_NOTARY_KEY, DESKLINK_NOTARY_KEY_ID, DESKLINK_NOTARY_ISSUER
                          the file, id and issuer of an App Store Connect key: the image is notarised with it."""
import argparse
import os
import platform
import plistlib
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
BUILD = HERE / "build"
OLDEST = "14.0"
FRAMEWORK = Path("/Library/Frameworks/GStreamer.framework/Versions/1.0")
# As windows/gstreamer.py has them, with the Mac's sound in place of Windows' sound, screen and video.
PLUGINS = """
app audioconvert audioparsers audioresample audiotestsrc coreelements dtls isomp4 level matroska nice openh264 opus
opusparse osxaudio playback rtp rtpmanager sctp soup srtp typefindfunctions videoconvertscale videofilter
videoparsersbad videorate videotestsrc volume vpx webrtc
""".split()
# Loaded by a plugin (soup) while it runs, so no list of what it is linked to has it.
LATER = ["libsoup-3.0.0.dylib"]


def run(*command: object, **more) -> str:
    done = subprocess.run([str(part) for part in command], check=True, text=True, stdout=subprocess.PIPE, **more)
    return done.stdout


# --- What a library says of itself -------------------------------------------------------------------------------------


def linked(file: Path) -> list[str]:
    """The names of the libraries `file` loads, its own left out."""
    own = run("otool", "-D", file).splitlines()[1:]
    names = [line.split(" (compatibility")[0].strip() for line in run("otool", "-L", file).splitlines()[1:]]
    return [name for name in names if name not in own]


def of_macos(name: str) -> bool:
    return name.startswith(("/usr/lib/", "/System/"))


def commands(file: Path) -> list[dict[str, str]]:
    """Its load commands, each as the words it has."""
    found: list[dict[str, str]] = []
    for line in run("otool", "-l", file).splitlines():
        if line.startswith("Load command"):
            found.append({})
        elif found and len(parts := line.split(None, 1)) == 2:
            found[-1][parts[0]] = parts[1]
    return found


def rpaths(file: Path) -> list[str]:
    return [one["path"].split(" (offset")[0] for one in commands(file) if one.get("cmd") == "LC_RPATH"]


def oldest(file: Path) -> str:
    for one in commands(file):
        if one.get("cmd") == "LC_BUILD_VERSION":
            return one["minos"]
        if one.get("cmd") == "LC_VERSION_MIN_MACOSX":
            return one["version"]
    return "0"


# --- Building ----------------------------------------------------------------------------------------------------------


def surroundings(gstreamer: Path) -> dict[str, str]:
    """What Cargo and Swift are run with: GStreamer's own GLib and OpenSSL, not another copy of them on this Mac."""
    return os.environ | {
        "MACOSX_DEPLOYMENT_TARGET": OLDEST,
        "PKG_CONFIG_PATH": f"{gstreamer}/lib/pkgconfig",
        "OPENSSL_DIR": str(gstreamer),
        "OPENSSL_LIBS": "ssl:crypto",
        "OPENSSL_NO_VENDOR": "1",
        # Where a program that is not in the app, such as a test, finds GStreamer's libraries.
        "RUSTFLAGS": f"-C link-arg=-Wl,-rpath,{gstreamer}/lib",
    }


def build_engine(gstreamer: Path) -> Path:
    """The folder with the engine's library, under the name the app looks for it by, and the terminal's program."""
    run("cargo", "build", "--release", "--locked", "--manifest-path", ROOT / "engine/Cargo.toml", env=surroundings(gstreamer), stderr=sys.stderr)
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "engine/target")) / "release"
    engine = BUILD / "engine"
    engine.mkdir(parents=True, exist_ok=True)
    for name in ["libdesklink_engine.dylib", "desklink-terminal"]:
        shutil.copy2(target / name, engine / name)
    run("install_name_tool", "-id", "@rpath/libdesklink_engine.dylib", engine / "libdesklink_engine.dylib")
    return engine


def build_app(engine: Path) -> Path:
    settings = os.environ | {"DESKLINK_ENGINE": str(engine), "MACOSX_DEPLOYMENT_TARGET": OLDEST}
    command = ["swift", "build", "-c", "release", "--package-path", HERE]
    run(*command, env=settings, stderr=sys.stderr)
    return Path(run(*command, "--show-bin-path", env=settings).strip()) / "DeskLink"


# --- The app -----------------------------------------------------------------------------------------------------------


def info(version: str) -> dict:
    files = "Files you receive are saved in this folder, and files you send are read from it."
    return {
        "CFBundleDevelopmentRegion": "en",
        "CFBundleDisplayName": "DeskLink",
        "CFBundleExecutable": "DeskLink",
        "CFBundleIconFile": "DeskLink",
        "CFBundleIdentifier": "derx06.desklink.com",
        "CFBundleInfoDictionaryVersion": "6.0",
        "CFBundleName": "DeskLink",
        "CFBundlePackageType": "APPL",
        "CFBundleShortVersionString": version,
        "CFBundleVersion": version,
        "ATSApplicationFontsPath": "Fonts",
        "LSApplicationCategoryType": "public.app-category.utilities",
        "LSMinimumSystemVersion": OLDEST,
        "NSHighResolutionCapable": True,
        "NSPrincipalClass": "NSApplication",
        "NSSupportsAutomaticGraphicsSwitching": True,
        # Why macOS asks, in the question itself.
        "NSLocalNetworkUsageDescription": "DeskLink finds your phone and talks to it over your own network.",
        "NSBonjourServices": ["_desklink._udp"],
        "NSMicrophoneUsageDescription": "Your phone hears this Mac's microphone while you share it.",
        "NSAppleEventsUsageDescription": "Your phone shows and controls what plays in Music and Spotify.",
        "NSDownloadsFolderUsageDescription": files,
        "NSDocumentsFolderUsageDescription": files,
        "NSDesktopFolderUsageDescription": files,
        "CFBundleURLTypes": [{"CFBundleURLName": "Phone number", "CFBundleTypeRole": "Viewer", "CFBundleURLSchemes": ["tel"]}],
        "NSServices": [
            {
                "NSMenuItem": {"default": "Send with DeskLink"},
                "NSMessage": "sendFiles",
                "NSPortName": "DeskLink",
                "NSRequiredContext": {},
                "NSSendFileTypes": ["public.item"],
            }
        ],
    }


def put(file: Path, to: Path, arch: str) -> Path:
    """Copies a program or library, only the part for this processor."""
    to.parent.mkdir(parents=True, exist_ok=True)
    real = file.resolve()
    if len(run("lipo", "-archs", real).split()) > 1:
        run("lipo", real, "-thin", arch, "-output", to)
    else:
        shutil.copyfile(real, to)
    to.chmod(0o755)
    return to


def assemble(app: Path, program: Path, engine: Path, gstreamer: Path, version: str, arch: str) -> list[Path]:
    """Puts the app together; every program and library in it, the innermost first."""
    if app.exists():
        shutil.rmtree(app)
    inside, frameworks = app / "Contents", app / "Contents/Frameworks"
    library = put(engine / "libdesklink_engine.dylib", frameworks / "libdesklink_engine.dylib", arch)
    programs = [put(program, inside / "MacOS/DeskLink", arch), put(engine / "desklink-terminal", inside / "MacOS/desklink-terminal", arch)]
    parts = [put(gstreamer / f"lib/gstreamer-1.0/libgst{name}.dylib", inside / f"PlugIns/gstreamer/libgst{name}.dylib", arch) for name in PLUGINS]
    parts.append(put(gstreamer / "lib/gio/modules/libgioopenssl.so", inside / "PlugIns/gio/libgioopenssl.so", arch))

    # Whatever these are linked to, and what that is linked to.
    libraries = {library.name: library} | {name: put(gstreamer / "lib" / name, frameworks / name, arch) for name in LATER}
    waiting = [*libraries.values(), *programs, *parts]
    while waiting:
        for name in linked(waiting.pop()):
            leaf = name.rsplit("/", 1)[-1]
            if of_macos(name) or leaf in libraries:
                continue
            libraries[leaf] = put(gstreamer / "lib" / leaf, frameworks / leaf, arch)
            waiting.append(libraries[leaf])

    everything = [*(one for one in libraries.values() if one != library), *parts, library, *programs]
    for file in everything:
        # By name, wherever the app is; never by a place on the Mac it was built on.
        change = [part for name in linked(file) if not of_macos(name) and not name.startswith("@rpath/") for part in ("-change", name, f"@rpath/{name.rsplit('/', 1)[-1]}")]
        for path in rpaths(file):
            change += ["-delete_rpath", path]
        # Each looks in Frameworks by itself: some are loaded by a program or a part that is not linked to them.
        change += ["-add_rpath", f"@loader_path/{os.path.relpath(frameworks, file.parent)}"]
        run("install_name_tool", *change, file, stderr=subprocess.DEVNULL)

    resources = inside / "Resources"
    (resources / "Fonts").mkdir(parents=True)
    for font in sorted((ROOT / "src/fonts").glob("InstrumentSerif*")):
        shutil.copyfile(font, resources / "Fonts" / font.name)
    shutil.copyfile(HERE / "DeskLink.icns", resources / "DeskLink.icns")
    shutil.copyfile(ROOT / "COPYING", resources / "COPYING")
    (inside / "Info.plist").write_bytes(plistlib.dumps(info(version)))
    (inside / "PkgInfo").write_text("APPL????")
    return everything


def check(app: Path, files: list[Path], arch: str) -> None:
    """Whether it starts on a Mac that has nothing else: what is missing is told here and not to a person."""
    frameworks, wrong = {file.name for file in (app / "Contents/Frameworks").iterdir()}, []
    for file in files:
        for name in linked(file):
            if not of_macos(name) and not (name.startswith("@rpath/") and name.removeprefix("@rpath/") in frameworks):
                wrong.append(f"{file.name} needs {name}, which is not in the app")
        if run("lipo", "-archs", file).split() != [arch]:
            wrong.append(f"{file.name} is not for {arch}")
        if tuple(map(int, oldest(file).split("."))) > tuple(map(int, OLDEST.split("."))):
            wrong.append(f"{file.name} needs macOS {oldest(file)}, and DeskLink says {OLDEST}")
        wrong += [f"{file.name} looks in {path}" for path in rpaths(file) if not path.startswith("@")]
    if wrong:
        sys.exit("The app is not whole:\n" + "\n".join(wrong))


# --- Signing and the image ---------------------------------------------------------------------------------------------


def sign(app: Path, files: list[Path]) -> None:
    identity = os.environ.get("DESKLINK_SIGN_IDENTITY") or "-"
    how = ["codesign", "--force", "--sign", identity]
    # "Hardened" is what notarising asks for. An ad hoc app cannot be: its own libraries would be somebody else's to it.
    how += ["--timestamp=none"] if identity == "-" else ["--timestamp", "--options", "runtime"]
    programs = [file for file in files if file.parent.name == "MacOS"]
    for file in files:
        if file not in programs:
            run(*how, file)
    allowed = ["--entitlements", HERE / "DeskLink.entitlements"]
    run(*how, "--identifier", "derx06.desklink.com.terminal", app / "Contents/MacOS/desklink-terminal")
    # The app last: its signature covers all the others.
    run(*how, *allowed, app)
    run("codesign", "--verify", "--deep", "--strict", app)


def image(app: Path, to: Path) -> None:
    """The dmg: the app, and Applications to drag it to."""
    stage = BUILD / "image"
    if stage.exists():
        shutil.rmtree(stage)
    stage.mkdir(parents=True)
    run("ditto", app, stage / app.name)
    (stage / "Applications").symlink_to("/Applications")
    for again in range(5):
        try:
            run("hdiutil", "create", "-volname", "DeskLink", "-srcfolder", stage, "-fs", "HFS+", "-format", "UDZO", "-ov", to)
            break
        except subprocess.CalledProcessError:
            # Something looks at the new files for a moment ("Resource busy").
            if again == 4:
                raise
            time.sleep(5)
    shutil.rmtree(stage)
    if identity := os.environ.get("DESKLINK_SIGN_IDENTITY"):
        run("codesign", "--force", "--timestamp", "--sign", identity, to)


def notarise(dmg: Path) -> None:
    key = [os.environ.get(f"DESKLINK_NOTARY_{part}") for part in ("KEY", "KEY_ID", "ISSUER")]
    if not any(key):
        return print("Not notarised: there is no key for it")
    if not all(key) or not os.environ.get("DESKLINK_SIGN_IDENTITY"):
        sys.exit("Notarising needs DESKLINK_SIGN_IDENTITY and all three of DESKLINK_NOTARY_KEY, _KEY_ID and _ISSUER")
    said = run("xcrun", "notarytool", "submit", dmg, "--key", key[0], "--key-id", key[1], "--issuer", key[2], "--wait")
    print(said)
    # It ends well even when Apple said no.
    if "status: Accepted" not in said:
        sys.exit("Apple did not accept it. `xcrun notarytool log` with the id above says why.")
    run("xcrun", "stapler", "staple", dmg)


def main() -> None:
    ask = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ask.add_argument("--gstreamer", type=Path, default=FRAMEWORK, help="where GStreamer is (%(default)s)")
    ask.add_argument("--no-dmg", action="store_true", help="only the app")
    ask.add_argument("--environment", action="store_true", help="print what the engine is built with, for a shell, and do nothing else")
    asked = ask.parse_args()
    gstreamer = asked.gstreamer
    if asked.environment:
        now = surroundings(gstreamer)
        return print("\n".join(f"{name}={now[name]}" for name in now if os.environ.get(name) != now[name]))
    if not (gstreamer / "lib/pkgconfig/gstreamer-1.0.pc").exists():
        sys.exit(f"GStreamer's development package is not in {gstreamer}. docs/MACOS.md says which one and from where.")

    arch = platform.machine()
    version = re.search(r'^version = "(.+)"', (ROOT / "engine/Cargo.toml").read_text(), re.M)[1]
    engine = build_engine(gstreamer)
    app = BUILD / "DeskLink.app"
    files = assemble(app, build_app(engine), engine, gstreamer, version, arch)
    check(app, files, arch)
    sign(app, files)
    print(f"{app}: {len(files)} programs and libraries, {sum(file.stat().st_size for file in files) / 1e6:.0f} MB")
    if not asked.no_dmg:
        dmg = BUILD / f"DeskLink-{version}-{'arm64' if arch == 'arm64' else 'x64'}.dmg"
        image(app, dmg)
        notarise(dmg)
        print(f"{dmg}: {dmg.stat().st_size / 1e6:.0f} MB")


if __name__ == "__main__":
    main()
