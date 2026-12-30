"""The Mac's mouse as a finger on the simulated phone's window: for the app switcher, and for a swipe that
comes from beyond the edge of the screen, as a real one does. Maestro's finger begins on the screen, and
no app takes that for a swipe back. While Maestro is there, the mouse's does nothing either.

The swipe back works on iOS 15.5. On iOS 26.2 it does not arrive, or without the phone's mark "from the
edge", and Safari does not go back either. Xcode 27 has no such window: there Maestro's part on the
phone is asked directly, as long as a flow keeps it there.
"""
import ctypes
import json
import os
import pathlib
import subprocess
import time
import urllib.request

MOVED, DOWN, DRAGGED, UP = 5, 1, 6, 2


class Point(ctypes.Structure):
    _fields_ = [("x", ctypes.c_double), ("y", ctypes.c_double)]


def ask(what):
    question = f'tell application "System Events" to tell process "Simulator" to {what}'
    done = subprocess.run(["osascript", "-e", question], capture_output=True, text=True, timeout=90)
    if done.returncode:
        raise RuntimeError(done.stderr.strip())
    return done.stdout.strip()


def numbers(what):
    return [int(number) for number in ask(what).split(", ")]


class Mouse:
    def __init__(self, udid):
        # With the phone's frame around it: without it, the screen's edge is the window's, and moves that.
        subprocess.run(["defaults", "write", "com.apple.iphonesimulator", "ShowChrome", "-bool", "true"], check=True)
        app = pathlib.Path(os.environ["DEVELOPER_DIR"]) / "Applications/Simulator.app"
        subprocess.run(["open", "-a", app, "--args", "-CurrentDeviceUDID", udid], check=True)
        for _ in range(60):
            time.sleep(2)
            try:
                numbers("get size of window 1")
                break
            except (RuntimeError, ValueError):
                pass
        time.sleep(8)
        self.mac = ctypes.CDLL("/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices")
        self.mac.CGEventCreateMouseEvent.restype = ctypes.c_void_p
        self.mac.CGEventCreateMouseEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint32, Point, ctypes.c_uint32]
        self.mac.CGEventSetIntegerValueField.argtypes = [ctypes.c_void_p, ctypes.c_uint32, ctypes.c_int64]
        self.mac.CGEventPost.argtypes = [ctypes.c_uint32, ctypes.c_void_p]
        self.find_screen()

    def find_screen(self):
        ask("set frontmost to true")
        # To the right, clear of the questions that this Mac asks nobody.
        ask(f"set position of window 1 to {{{1014 - numbers('get size of window 1')[0]}, 30}}")
        time.sleep(1)
        self.screen = numbers('get {position, size} of (first UI element of window 1 whose subrole is "iOSContentGroup")')
        print("   the phone's screen on this Mac's:", self.screen, flush=True)

    def event(self, kind, x, y):
        left, top, width, height = self.screen
        event = self.mac.CGEventCreateMouseEvent(None, kind, Point(left + width * x, top + height * y), 0)
        if kind != MOVED:
            self.mac.CGEventSetIntegerValueField(event, 1, 1)  # one click
        self.mac.CGEventPost(0, event)

    def tap(self, x, y):
        self.event(MOVED, x, y)
        time.sleep(0.2)
        self.event(DOWN, x, y)
        time.sleep(0.08)
        self.event(UP, x, y)

    def drag(self, start, end, steps):
        self.event(MOVED, 0.5, start[1])
        time.sleep(0.1)
        self.event(MOVED, *start)
        time.sleep(0.2)
        self.event(DOWN, *start)
        time.sleep(0.03)
        for step in range(1, steps + 1):
            self.event(DRAGGED, *(a + (b - a) * step / steps for a, b in zip(start, end)))
            time.sleep(1 / 60)
        self.event(UP, *end)

    def swipe_from_the_left(self):
        self.drag((-0.01, 0.7), (0.8, 0.7), 24)

    def button(self, name):
        """One of the phone's own, from the Simulator's menu: "Home" or "App Switcher"."""
        ask(f'click menu item "{name}" of menu "Device" of menu bar 1')

    def swipe_up(self, x=0.5):
        self.drag((x, 0.6), (x, 0.05), 12)


class Robot:
    """The same by way of Maestro's part on the phone (its XCTestHTTPServer.swift)."""

    def __init__(self, port, width, height):
        self.port, self.width, self.height = port, width, height

    def ask(self, what, **more):
        urllib.request.urlopen(urllib.request.Request(
            f"http://127.0.0.1:{self.port}/{what}", json.dumps(more).encode(), {"Content-Type": "application/json"}),
            timeout=60).close()

    def tap(self, x, y):
        self.ask("touch", x=self.width * x, y=self.height * y)

    def button(self, name):
        for _ in range(2 if name == "App Switcher" else 1):
            self.ask("pressButton", button="home")

    def swipe_up(self, x=0.5):
        self.ask("swipeV2", startX=self.width * x, startY=self.height * 0.6, endX=self.width * x,
                 endY=self.height * 0.05, duration=0.2)
