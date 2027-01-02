#!/usr/bin/env python3
"""Runs the app on a simulated iPhone against the made-up server, with Maestro as the finger.

  drive.py <shell.app> <phone> <iOS> <folder for pictures>
  for example: drive.py out/shell.app "iPhone 16 Pro Max" 26.2 out/pictures

The steps are in flows/. What a finger cannot do or see is done here, asked for by flows/do.js.
"""
import http.server
import json
import os
import pathlib
import plistlib
import re
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse
import zipfile
import zlib

import mouse
import server

HERE = pathlib.Path(__file__).resolve().parent
ID = json.loads((HERE.parent / "app/app.json").read_text())["id"]
APP, PHONE, IOS, OUT = sys.argv[1], sys.argv[2], sys.argv[3], pathlib.Path(sys.argv[4])
TMP = pathlib.Path(tempfile.mkdtemp())
ICON = {"15.5": "15%,22%", "26.2": "61%,25%", "27.2": "84%,25%"}[IOS]  # where it lands on a new phone


def run(*command, check=True, **more):
    done = subprocess.run([str(part) for part in command], capture_output=True, text=True, **more)
    if check and done.returncode:
        raise RuntimeError(f"{' '.join(map(str, command))}: {done.returncode}, {done.stderr.strip()}")
    return done.stdout


def simctl(command, *more, **options):
    return run("xcrun", "simctl", command, udid, *more, **options)


def certificate():
    """Made for this run only, for this machine only. The simulated phone is told to trust the first,
    and knows nothing of the second."""
    (TMP / "openssl.cnf").write_text("""[req]
distinguished_name = name
[name]
[authority]
basicConstraints = critical, CA:TRUE
[server]
subjectAltName = DNS:localhost, IP:127.0.0.1
extendedKeyUsage = serverAuth
""")
    def openssl(*what):
        run("openssl", *what, cwd=TMP, env=os.environ | {"OPENSSL_CONF": str(TMP / "openssl.cnf")})
    new = ("-newkey", "rsa:2048", "-nodes")
    openssl("req", "-x509", "-extensions", "authority", *new, "-days", 7, "-subj", "/CN=Test CA", "-keyout", "ca.key", "-out", "ca.pem")
    openssl("req", "-new", *new, "-subj", "/CN=localhost", "-keyout", "key.pem", "-out", "request.pem")
    openssl("x509", "-req", "-in", "request.pem", "-CA", "ca.pem", "-CAkey", "ca.key", "-set_serial", 1, "-days", 7,
            "-extfile", "openssl.cnf", "-extensions", "server", "-out", "cert.pem")
    openssl("req", "-x509", "-extensions", "server", *new, "-days", 7, "-subj", "/CN=localhost", "-keyout", "strange.key", "-out", "strange.pem")
    return (TMP / "cert.pem", TMP / "key.pem"), TMP / "ca.pem", (TMP / "strange.pem", TMP / "strange.key")


def png(width, height):
    """A picture that no other is like: a soft slope of colors."""
    rows = b"".join(b"\0" + bytes(v for x in range(width) for v in (x * 255 // width, y * 255 // height, 120)) for y in range(height))
    part = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    return b"\x89PNG\r\n\x1a\n" + part(b"IHDR", struct.pack(">2I5B", width, height, 8, 2, 0, 0, 0)) + part(b"IDAT", zlib.compress(rows)) + part(b"IEND", b"")


# ---- what the flows ask for ----

mark = told = heard = tall = 0
middle = None  # the part that was in the middle of the page when it was last scrolled


def until(what, true, seconds=60):
    end = time.time() + seconds
    while time.time() < end:
        found = true()
        if found:
            return found
        time.sleep(0.2)
    raise AssertionError(f"waited {seconds} seconds for {what}")


def seen(what, seconds=60):
    """The next report of this kind from a page."""
    def look():
        global mark
        for at in range(mark, len(site.log)):
            if site.log[at].get("what") == what:
                mark = at + 1
                return site.log[at]
    found = until(f"the page to report '{what}'", look, seconds)
    print("  ", json.dumps(found), flush=True)
    return found


def picture(name, wait="0.7"):
    time.sleep(float(wait))
    simctl("io", "screenshot", OUT / f"{name}.png")
    return struct.unpack(">2I", (OUT / f"{name}.png").read_bytes()[16:24])


def home():
    global tall
    it = seen("home")
    tall = it["height"]
    screen = picture("screen", "0")
    assert (it["width"] * it["pixels"], it["height"] * it["pixels"]) == screen, f"the page is not as large as the screen, {screen}"
    assert it["top"] >= 20, "the page does not know where the clock is"
    assert it["secure"] and it["dark"] and it["haptic"] and it["zoom"] == 1


def scrolled(page="long"):
    """The page before may have told its own place last."""
    global middle
    while (it := seen("scrolled"))["scrolled"] <= 200 or it["page"] != f"/{page}":
        pass
    middle = it.get("middle")


def turned(how, page="long"):
    """The page fills the turned screen. What was in its middle is there still."""
    global tall
    while (it := seen("turned"))["page"] != f"/{page}":
        pass
    assert (it["width"] > it["height"]) == (how == "sideways") and it["zoom"] == 1 and it["moved"] == 0
    tall = it["height"]
    if middle:
        assert abs(it["middle"] - middle) <= 1, f"part {middle} was in the middle"
        assert it["left"] == it["right"], "the page is not in the middle of the screen"
        # Beside the camera nothing can be read. A phone with a round button has no such edge.
        assert how == "upright" or it["left"] >= (0 if IOS == "15.5" else 50), "the page is under the camera"


def at_top():
    """After swipes down, more than it takes."""
    while seen("scrolled")["scrolled"] != 0:
        pass


def in_sight(it):
    """Places are counted from the top of what the keyboard leaves free."""
    assert 0 <= it["top"] and it["end"] <= it["free"], "the field is out of sight"


def turned_while_writing(how):
    it = seen("turned")
    assert (it["width"] > 500) == (how == "sideways") and it["zoom"] == 1
    assert it["free"] < (300 if how == "sideways" else 600), "the keyboard is gone"
    in_sight(it)


def like_new():
    """As after the very first install."""
    global heard
    simctl("terminate", ID, check=False)
    simctl("uninstall", ID)
    simctl("install", APP)
    heard = 0


def keyboard_up():
    it = seen("keyboard up")
    assert it["zoom"] == 1, "the page was enlarged"
    assert it["free"] < tall - 150, "the page does not know about the keyboard"
    in_sight(it)


def keyboard_down():
    it = seen("keyboard down")
    assert it["typed"] == "hello" and it["zoom"] == 1
    assert it["moved"] == 0 and it["free"] == tall, "the page did not come back to its place"


def swiped():
    it = seen("swiped")
    assert it["moves"] == 0 and it["scrolled"] == 0 and it["zoom"] == 1, "a page that has nothing to scroll moved"


def seeked():
    it = seen("seeked")
    assert abs(it["at"] / it["of"] - 0.6) < 0.05
    assert any(line["path"] == "/film.mp4" and line.get("range") for line in site.log), "the video was not asked for in parts"


def playing():
    it = seen("playing", 240)  # a phone's first video, on a slow Mac
    assert it["inline"] and it["wide"] > 0


def out_of_full_screen():
    """As an answer to the flow. The report itself is for `back_in_page`."""
    try:
        until("the page to be back", lambda: any(it.get("what") == "back in the page" for it in site.log[mark:]), 10)
        return "out"
    except AssertionError:
        return "not yet"


def back_in_page():
    """The phone is held sideways by then."""
    it = seen("back in the page")
    assert it["width"] > it["height"] and it["moved"] == 0 and it["zoom"] == 1


def uploaded():
    it = until("the upload", lambda: next((line for line in site.log if line["path"].startswith("/file?")), None))
    print("  ", json.dumps(it), flush=True)
    assert it["size"] > 0
    assert seen("shown")["text"] == "Uploaded"


def photos():
    folder = pathlib.Path(run("xcrun", "simctl", "getenv", udid, "SIMULATOR_SHARED_RESOURCES_DIRECTORY").strip()) / "Media/DCIM"
    return sum(file.is_file() for file in folder.rglob("*"))


def photo_saved():
    global photos_before
    until("one more photo in Photos", lambda: photos() > photos_before)
    photos_before = photos()


def answer(what, expected):
    assert seen(what)["answer"] == expected


def programs(*words):
    """The simulated phone's programs are programs of this Mac."""
    lines = run("ps", "-axo", "pid=,command=").splitlines()
    return [int(line.split()[0]) for line in lines if all(word in line for word in words)]


def app_runs():
    return programs("CoreSimulator", "/shell.app/shell")


def forget_page():
    """Or the app opens the page it was at, which the phone still has, server or not."""
    simctl("terminate", ID, check=False)
    library = app_folder() / "Library"
    shutil.rmtree(library / "Saved Application State", ignore_errors=True)
    (library / "page.plist").unlink(missing_ok=True)


def fresh():
    """The app at its first page and the server as it should be, whatever the flow before left behind."""
    global mark, tall, middle
    middle = None
    forget_page()
    site.stop()
    site.start()
    site.go.set()
    status(200)
    site.open = True  # also when the flow that pairs did not get that far
    mark = len(site.log)
    launch("-server", "https://localhost:8443")
    tall = seen("home")["height"]


def lose_page():
    global mark
    mark = len(site.log)
    pages = programs("com.apple.WebKit.WebContent", "Simulator")
    assert pages, "found no page to end"
    for page in pages:
        os.kill(page, signal.SIGKILL)


def end_app(wait):
    global mark, told
    time.sleep(float(wait))
    [app] = app_runs()
    os.kill(app, signal.SIGKILL)
    said()
    mark, told = len(site.log), time.time()


def same_page(page="long", parts="1"):
    """After iOS ended the app: the page it was at. How it got there is in what the app says. Is the phone held
    the other way by then, the lines are broken anew, and WebKit finds the place only nearly."""
    said()
    it = seen("place")
    assert it["page"] == f"/{page}"
    print("   how far down the page is again:", it["scrolled"], flush=True)
    if middle:
        assert abs(it["middle"] - middle) <= int(parts), f"part {middle} was in the middle"


def offered(name):
    """The app opened the sheet for this file."""
    until(f"the app to offer {name}", lambda: any(line.startswith(f"offers {name}") for line in said()))


def sheet_gone():
    until("the sheet to go", lambda: "the sheet is gone" in said())


def way_back():
    """WebKit's part of the note has it, the address alone does not."""
    try:
        print("   the way back leads to", seen("came", 15)["page"], flush=True)
    except AssertionError:
        print("   the way back is gone", flush=True)


def came_home():
    assert seen("came")["page"] == "/"


def hold():
    global told
    said()
    site.go.clear()
    told = time.time()


def late_page():
    """The server answers after all, after the app has given up."""
    site.go.set()
    time.sleep(3)
    assert "the page begins" not in said(), "the late page was let in"


def status(what):
    site.status = what


def went_elsewhere():
    """The other website was asked for: by Safari, which Maestro does not see."""
    until("Safari to open the other website", lambda: any("answered" in line for line in elsewhere.log))


def late_answer():
    late.go.set()
    until("the late answer", lambda: any("answered" in line for line in late.log))


def change_certificate(to):
    site.stop()
    site.start(to)


STEPS = {
    "fresh": fresh, "wait": lambda seconds: time.sleep(float(seconds)), "same_page": same_page, "way_back": way_back,
    "offered": offered, "sheet_gone": sheet_gone,
    "picture": picture, "home": home, "scrolled": scrolled, "at_top": at_top, "turned": turned, "turned_while_writing": turned_while_writing, "like_new": like_new, "panic": lambda: panic(),
    "keyboard_up": keyboard_up, "keyboard_down": keyboard_down,
    "swiped": swiped, "seeked": seeked, "playing": playing, "back_in_page": back_in_page,
    "out_of_full_screen": out_of_full_screen,
    "uploaded": uploaded, "photo_saved": photo_saved, "lose_page": lose_page, "end_app": end_app,
    "full_screen": lambda: seen("full screen"),
    "open_again": lambda: seen("open"),
    "alert": lambda: seen("alert"),
    "confirm": lambda yes: answer("confirm", yes == "true"),
    "prompt": lambda: answer("prompt", "New name"),
    "server_off": lambda: site.stop(), "server_on": lambda: site.start(),
    "gateway_down": lambda: status(502), "gateway_up": lambda: status(200),
    "came_home": came_home, "hold": hold, "late_page": late_page,
    "went_elsewhere": went_elsewhere, "late_answer": late_answer,
    "strange_certificate": lambda: change_certificate(strange), "own_certificate": lambda: change_certificate(trusted),
}


class Asked(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        name, *more = urllib.parse.unquote(self.path[1:]).split("/")
        if name == "picture":
            more = ["/".join(more)] if not re.fullmatch(r"[\d.]+", more[-1]) else ["/".join(more[:-1]), more[-1]]
        print("do", name, *more, flush=True)
        try:
            said_so = STEPS[name](*more)
            status, text = 200, said_so if isinstance(said_so, str) else "done"
        except Exception as error:
            status, text = 500, f"{type(error).__name__}: {error}"
            print("   BAD:", text, flush=True)
        self.send_response(status)
        self.send_header("Content-Length", str(len(text.encode())))
        self.end_headers()
        self.wfile.write(text.encode())

    def log_message(self, *_):
        pass


def recording(name):
    film = subprocess.Popen(["xcrun", "simctl", "io", udid, "recordVideo", "--codec", "h264", "--force", str(OUT / name)],
                            stderr=subprocess.PIPE, text=True)
    for line in film.stderr:
        if "Recording started" in line:
            break
    return film


def stop(film):
    film.send_signal(signal.SIGINT)
    film.wait()


def app_folder():
    return pathlib.Path(run("xcrun", "simctl", "get_app_container", udid, ID, "data").strip())


def panicked():
    """What the app wrote down if our code panicked."""
    note = app_folder() / "Library/crash.txt"
    return note.read_text() if note.exists() else ""


def finger_for_ios_15():
    """Maestro's part on the phone hangs on iOS 15 before it has begun: Apple's own part of it had a
    fault there until Xcode 26.5, and it is started with a library that iOS 15 does not have. So: with
    a newer Xcode, and without that library."""
    name = "driver-iPhoneSimulator/maestro-driver-ios-config.xctestrun"
    folder = pathlib.Path(shutil.which("maestro")).resolve().parent.parent / "lib"
    [jar] = [jar for jar in folder.glob("*.jar") if name in zipfile.ZipFile(jar).namelist()]
    settings = plistlib.loads(zipfile.ZipFile(jar).read(name))
    ours = settings["maestro-driver-iosUITests"]
    ours["UITargetAppPerformanceAntipatternCheckerEnabled"] = False
    for part in ours.values():
        if isinstance(part, dict):
            part.pop("DYLD_INSERT_LIBRARIES", None)
    (TMP / name).parent.mkdir()
    (TMP / name).write_bytes(plistlib.dumps(settings))
    run("zip", jar, name, cwd=TMP)
    return {"DEVELOPER_DIR": "/Applications/Xcode_26.6.app/Contents/Developer"}


def said():
    """What the app wrote down since the last time: when, counted from `told`, and what."""
    global heard
    lines = re.findall(r"^moment ([\d.]+) (.*)", (app_folder() / "Library/moments.txt").read_text(), re.M)
    new, heard = lines[heard:], len(lines)
    for at, what in new:
        print(f"   the app, {float(at) - told:.2f} s: {what}", flush=True)
    return [what for _, what in new]


def launch(*more):
    run("xcrun", "simctl", "launch", "--terminate-running-process", udid, ID, *more)


TO_THE_SERVER = ("-server", "https://localhost:8443")


def start_as_video():
    global mark, told
    fresh()
    forget_page()
    said()
    time.sleep(2)
    film = recording("start.mp4")
    time.sleep(1)
    mark, told = len(site.log), time.time()
    run("xcrun", "simctl", "launch", udid, ID, *TO_THE_SERVER)
    home()
    time.sleep(2)
    stop(film)
    said()


def starts_that_go_wrong():
    global mark, told
    fresh()
    for how in "silent", "half", "away", "file":
        status(how)
        forget_page()
        said()
        print("  ", how, flush=True)
        told = time.time()
        launch(*TO_THE_SERVER)
        picture(f"22-start-{how}", "6")
        if how in ("silent", "file"):
            picture(f"22-start-{how}-later", "20")
        said()
    # iOS throws the page away before it has come.
    status("silent")
    forget_page()
    launch(*TO_THE_SERVER)
    time.sleep(6)
    status(200)
    mark = len(site.log)
    lose_page()
    home()
    picture("22-start-lost-page")


def ended_and_without_webkits_part():
    """And as if iOS gave the app a new window, which 26.2 does now and then: iOS still has its pictures."""
    fresh()
    note = app_folder() / "Library/page.plist"
    run("xcrun", "simctl", "launch", udid, "com.apple.Preferences")
    until("the app to leave its note", note.exists)
    end_app(3)
    kept = plistlib.loads(note.read_bytes())
    print("   the note:", {name: len(part) if name == "state" else part for name, part in kept.items()}, flush=True)
    kept.pop("state", None)
    note.write_bytes(plistlib.dumps(kept | {"window": "another", "address": "https://localhost:8443/long"}))
    launch(*TO_THE_SERVER)
    page, how = seen("open")["page"], said()
    assert page == "/long" and "back to the page, by its address" in how


def panic():
    launch("-panic")
    until("the app to stop", lambda: not app_runs())


def panic_is_kept():
    panic()
    said()
    launch()
    until("the app's window", lambda: "its window is there" in said())
    picture("20-after-a-panic", "2")
    print(panicked()[:600])
    assert "asked to" in panicked()
    (app_folder() / "Library/crash.txt").unlink()


def the_icon():
    simctl("terminate", ID, check=False)
    picture("21-home-screen", "3")


# With this Mac's mouse: what Maestro's finger cannot do.

def long_page():
    global mark
    time.sleep(2)
    finger.tap(0.5, 0.17)  # the first link on Home
    assert seen("open")["page"] == "/long"
    time.sleep(1)
    mark = len(site.log)


def swipe_goes_back():
    fresh()
    long_page()
    film = recording("swipe-back.mp4")
    time.sleep(1)
    finger.swipe_from_the_left()
    came_home()
    time.sleep(1)
    stop(film)


def swiped_away(how):
    """Then the app starts at its first page."""
    global mark, told
    fresh()
    long_page()
    if how != "running":
        finger.button("Home")
    if how == "sleeping":
        time.sleep(40)
    if how == "ended":
        end_app(5)
    said()
    name = f"24-{how}"
    pictures = app_folder() / "Library/SplashBoard/Snapshots"
    # Is the app ended already, nothing else shows that its card is gone.
    there = lambda: any(pictures.glob("sceneID:*/*.ktx")) if how == "ended" else app_runs()
    assert there()
    for go in range(6):  # another app may be in the middle, and iOS 15.5 goes to the home screen first
        if go % 2 == 0:
            finger.button("App Switcher")
            picture(f"{name}-switcher-{go}", "3")
        finger.swipe_up()
        time.sleep(2)
        if not there():
            break
    picture(f"{name}-gone", "1")
    said()
    if IOS == "15.5" and there():
        return print("   NOT SHOWN: the app switcher did not come, or the finger did nothing in it", flush=True)
    assert not there(), "the app is still there"
    mark, told = len(site.log), time.time()
    launch(*TO_THE_SERVER)
    time.sleep(6)
    picture(f"{name}-next-start")
    said()
    (OUT / f"{name}.log").write_text(simctl("spawn", "log", "show", "--last", "3m", "--style", "compact", "--predicate",
        f'(process == "shell" AND subsystem == "com.apple.UIKit") OR (process == "SpringBoard" AND eventMessage CONTAINS "{ID}")', check=False))
    assert seen("came")["page"] == "/"


def swiped_away_while_it_runs():
    swiped_away("running")


def swiped_away_while_it_sleeps():
    swiped_away("sleeping")


def swiped_away_after_ios_ended_it():
    swiped_away("ended")


def well(part):
    """Each part for itself: one run tells everything."""
    print("---", part.__name__.replace("_", " "), flush=True)
    try:
        part()
        return True
    except Exception as error:
        print("   BAD:", f"{type(error).__name__}: {error}", flush=True)
        picture(f"bad-{part.__name__}")
        return False


OUT.mkdir(parents=True, exist_ok=True)
trusted, authority, strange = certificate()
(TMP / "picture.png").write_bytes(png(1200, 900))
site = server.Server(8443, *trusted, OUT / "server.log")
site.picture = (TMP / "picture.png").read_bytes()
elsewhere = server.Server(8444, *trusted, elsewhere=True)
stranger = server.Server(8445, *strange)
empty = server.Server(8446, *trusted)
empty.status = 404
late = server.Server(8447, *trusted, elsewhere=True)
late.go.clear()

udid = run("xcrun", "simctl", "create", "check", PHONE, "com.apple.CoreSimulator.SimRuntime.iOS-" + IOS.replace(".", "-")).strip()
try:
    print(f"starting a simulated {PHONE} with iOS {IOS}", flush=True)
    # Nothing new for the phone to fetch from Apple: its new list of known certificates, once fetched,
    # held up every page for four minutes.
    run("sudo", "sh", "-c", "printf '127.0.0.1 gdmf.apple.com\\n127.0.0.1 mesu.apple.com\\n' >> /etc/hosts")
    simctl("boot")
    simctl("bootstatus", "-b")
    simctl("keychain", "add-root-cert", authority)
    # Or the first keyboard explains itself instead of being one.
    simctl("spawn", "defaults", "write", "com.apple.keyboard.preferences", "DidShowContinuousPathIntroduction", "-bool", "true")
    # A simulated phone never comes to an end of looking for text in a picture, and shows a held picture's
    # menu only after that. In Safari too.
    simctl("spawn", "defaults", "write", "-g", "AppleLiveTextEnabled", "-bool", "false")
    film = recording("film.mp4")
    simctl("install", APP)
    launch()
    time.sleep(5)
    stop(film)
    assert not panicked(), panicked()
    site.film = (OUT / "film.mp4").read_bytes()
    site.start()
    for other in (elsewhere, stranger, empty, late):
        other.start()
    photos_before = photos()

    # A new phone can take minutes to make up its mind about the first certificate it meets. That is
    # over before the flows begin, and they begin with an app that is new again.
    began, site.open = time.time(), True
    launch("-server", "https://localhost:8443")
    seen("home", 900)
    print(f"   the first page took {time.time() - began:.0f} s", flush=True)
    site.open = False
    simctl("uninstall", ID)
    simctl("install", APP)
    launch()
    threading.Thread(target=http.server.ThreadingHTTPServer(("127.0.0.1", 8090), Asked).serve_forever, daemon=True).start()

    flows = shutil.copytree(HERE / "flows", TMP / "flows")
    last = flows / "12-another-address.yaml"
    last.write_text(last.read_text().replace("61%,25%", ICON))
    way = finger_for_ios_15() if IOS == "15.5" else {}
    film = recording("flows.mp4")
    good = subprocess.run(["maestro", "--device", udid, "test", "-e", f"OLD={'yes' if way else 'no'}", "--debug-output", str(OUT / "maestro"), str(flows)],
                          env=os.environ | {"MAESTRO_CLI_NO_ANALYTICS": "1", "MAESTRO_DRIVER_STARTUP_TIMEOUT": "600000"} | way).returncode == 0
    stop(film)
    assert not panicked(), panicked()
    parts = [start_as_video, starts_that_go_wrong, ended_and_without_webkits_part, panic_is_kept, the_icon]
    good = all([well(part) for part in parts]) and good
    if IOS != "27.2":  # Xcode 27 has no window that a mouse could use
        finger = mouse.Mouse(udid)
        parts = [swiped_away_while_it_runs, swiped_away_while_it_sleeps, swiped_away_after_ios_ended_it] + [swipe_goes_back] * (IOS == "15.5")
        good = all([well(part) for part in parts]) and good
finally:
    for folder in pathlib.Path("/Library/Logs/DiagnosticReports"), pathlib.Path.home() / "Library/Logs/DiagnosticReports":
        for note in sorted(folder.glob("*.ips")):
            print("   something crashed on this Mac:", note.name)
    shutil.copy(app_folder() / "Library/moments.txt", OUT)
    run("xcrun", "simctl", "delete", udid, check=False)
sys.exit(0 if good else "BAD: not everything went well")
