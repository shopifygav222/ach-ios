"""A small made-up server for the checks: https, on this machine only, with pages that do what
the real ones do. Every request and every report from a page is kept in `Server.log`.
"""
import http.server
import json
import re
import ssl
import threading
import time

STYLE = """
  :root { color-scheme: dark; }
  * { box-sizing: border-box; }
  body { margin: 0; background: #141413; color: #eeeae3; font: 17px -apple-system;
    padding: calc(env(safe-area-inset-top) + 16px) 20px calc(env(safe-area-inset-bottom) + 16px); }
  h1 { font-size: 24px; }
  a, button { display: block; width: 100%; margin: 10px 0; padding: 12px; border: 0; border-radius: 10px;
    background: #2a2824; color: #e0b058; font: inherit; text-align: center; text-decoration: none; }
  input { width: 100%; padding: 12px; border: 1px solid #55524b; border-radius: 10px; background: #1e1d1b;
    color: inherit; font-size: 14px; }
"""

SCRIPT = """
  const report = (what, more) => fetch('/seen', { method: 'POST', body: JSON.stringify({ what, page: location.pathname, ...more }) });
  const size = () => ({ width: innerWidth, height: innerHeight, pixels: devicePixelRatio, zoom: visualViewport.scale,
    moved: visualViewport.offsetTop, free: visualViewport.height, scrolled: scrollY, ...where() });
  let where = () => ({}); // for a page with something to say about its place
  matchMedia('(orientation: portrait)').addEventListener('change', () => setTimeout(() => report('turned', size()), 2500));
  addEventListener('pageshow', () => report('came'));
  // The whole screen: with a second keyboard, `innerHeight` is only what the keyboard leaves of it.
  const watch = (field) => {
    const more = () => ({ ...size(), typed: field.value, top: field.getBoundingClientRect().top,
      end: field.getBoundingClientRect().bottom });
    // A phone's first keyboard can take seconds to come. Told when it is there, or after 8 seconds anyway.
    const tell = (what, up) => {
      const began = performance.now();
      (function look() {
        const whole = window.orientation % 180 ? screen.width : screen.height;
        const there = visualViewport.height < whole - 150;
        if (there !== up && performance.now() - began < 8000) return setTimeout(look, 50);
        setTimeout(() => report(what, more()), 1500); // when everything has come to rest
      })();
    };
    field.addEventListener('focus', () => tell('keyboard up', true));
    field.addEventListener('blur', () => tell('keyboard down', false));
  };
"""

# In the shape of the real one: everything in the middle of the screen, and it says nothing about the
# clock and the home bar.
PAIRING = """<style>
  body { min-height: 100vh; margin: 0; padding: 16px 0; box-sizing: border-box; display: grid;
    place-content: center; justify-items: center; }
  form { width: min(420px, 100vw - 40px); } input { height: 48px; }
</style>
<form method="post" action="/pair"><h1>Pairing</h1><p>Which code does the computer show?</p>
<input name="code" placeholder="Code" aria-label="Code" inputmode="numeric"><button>Pair</button></form>"""

HOME = """<h1>Home</h1>
<a href="/long">Long page</a><a href="/fixed">Fixed page</a><a href="/video">Video</a><a href="/upload">Upload</a>
<a href="/save">Saving</a><a href="/form">Form</a><a href="/pictures">Pictures</a><a href="/questions">Questions</a><a href="/slow">Slow page</a>
<a href="https://localhost:8444/" target="_blank" rel="noopener">Elsewhere</a>
<script>
  const probe = document.createElement('div');
  probe.style.cssText = 'position:fixed;top:env(safe-area-inset-top);bottom:env(safe-area-inset-bottom)';
  document.body.append(probe);
  // The phone tells a new page about its clock and home bar only after the first frame.
  const began = performance.now();
  (function measure() {
  const box = probe.getBoundingClientRect();
  const waited = Math.round(performance.now() - began);
  if (!box.top && waited < 5000) return setTimeout(measure, 5);
  report('home', { waited, ...size(), top: box.top, bottom: innerHeight - box.bottom, secure: isSecureContext,
    dark: matchMedia('(prefers-color-scheme: dark)').matches, standalone: matchMedia('(display-mode: standalone)').matches,
    haptic: navigator.vibrate(14) && navigator.vibrate([18, 60, 30]), browser: navigator.userAgent });
  })();
</script>"""

LINES = """<div id="lines"></div>
<script>
  for (let i = 1; i <= 60; i++) lines.insertAdjacentHTML('beforeend', `<p>Line ${i}</p>`);
  let wait = 0;
  addEventListener('scroll', () => { clearTimeout(wait); wait = setTimeout(() => report('scrolled', size()), 300); });
</script>"""

# With a color that goes up to the edge of the screen.
LONG = """<div style="position:absolute;inset:0 0 auto;height:120px;z-index:-1;background:linear-gradient(#7a5f2c,#141413)"></div>
<h1>Long page</h1>""" + LINES + """
<div id="bar" style="position:fixed;left:0;right:0;bottom:0;padding:10px 20px calc(env(safe-area-inset-bottom) + 10px);background:#1e1d1b">
  <input id="field" placeholder="Write something" aria-label="Write something"></div>
<script>
  watch(field);
  where = () => ({ top: field.getBoundingClientRect().top, end: field.getBoundingClientRect().bottom });
  report('open', size());
  setTimeout(() => report('place', size()), 1500);
</script>"""

# Its own bar stays at the top and keeps clear of the clock itself.
BAR = """<style>
  body { padding-top: 0; }
  header { position: sticky; top: 0; margin: 0 -20px; padding: calc(env(safe-area-inset-top) + 12px) 20px 12px;
    background: #141413; border-bottom: 1px solid #55524b; }
</style>
<header>The page's own bar</header>""" + LINES

FORM = """<h1>Form</h1><p style="height: calc(100vh - 180px)">The field is at the very end of the page.</p>
<a href="/long">Onward</a>
<input id="field" placeholder="Last field" aria-label="Last field">
<script>watch(field)</script>"""

PICTURES = """<h1>Pictures</h1>
<a href="/long">Text link</a>
<img src="/picture.png" alt="Loose picture" style="width:100%;height:140px;object-fit:cover">
<button><img src="/picture.png" alt="Picture in a button" style="width:100%;height:120px;object-fit:cover"></button>
<a href="/picture.png"><img src="/picture.png" alt="Picture in a link" style="width:100%;height:120px;object-fit:cover"></a>"""

FIXED = """<style>body { height: 100dvh; overflow: hidden; border: 2px solid #e0b058; border-radius: 55px; }</style>
<h1>Fixed page</h1><p>Nothing here scrolls.</p><a href="/bar">Page with a bar</a><a href="/text">Reading page</a>
<script>
  let moves = 0;
  addEventListener('scroll', () => moves++);
  visualViewport.addEventListener('scroll', () => moves++);
  addEventListener('touchend', () => setTimeout(() => report('swiped', { ...size(), moves }), 800));
</script>"""

# Its lines are broken anew when the phone is turned. It says which of its parts is in the middle of the screen,
# and how far it keeps from the sides.
TEXT = """<h1>Reading page</h1><div id="parts"></div>
<script>
  for (let i = 1; i <= 60; i++) parts.insertAdjacentHTML('beforeend',
    `<p style="margin:0;padding:8px 0">Part ${i}: ` + 'some words to fill the lines of this part, '.repeat(6) + '</p>');
  where = () => {
    const all = [...parts.children].map((it) => it.getBoundingClientRect());
    return { middle: 1 + all.findIndex((it) => it.bottom >= innerHeight / 2), left: all[0].left, right: innerWidth - all[0].right };
  };
  let wait = 0;
  addEventListener('scroll', () => { clearTimeout(wait); wait = setTimeout(() => report('scrolled', size()), 300); });
  setTimeout(() => report('place', size()), 1500);
</script>"""

VIDEO = """<h1>Video</h1>
<video id="film" src="/film.mp4" playsinline muted controls loop style="width:100%;height:240px;background:#000"></video>
<button onclick="film.play()">Start the film</button>
<button onclick="film.webkitEnterFullscreen()">Full screen</button>
<script>
  // Not before it plays: until then WebKit has nothing yet that could jump, and never comes to an end of it.
  film.addEventListener('playing', () => {
    report('playing', { wide: film.videoWidth, inline: !film.webkitDisplayingFullscreen });
    film.currentTime = film.duration * 0.6;
  }, { once: true });
  film.addEventListener('seeked', () => report('seeked', { at: film.currentTime, of: film.duration }), { once: true });
  film.addEventListener('webkitbeginfullscreen', () => report('full screen'));
  film.addEventListener('webkitendfullscreen', () => setTimeout(() => report('back in the page', size()), 1200));
</script>"""

UPLOAD = """<h1>Upload</h1>
<input type="file" accept="image/*,video/*" multiple aria-label="Choose a file">
<p id="result"></p>
<script>
  document.querySelector('input').addEventListener('change', async (e) => {
    for (const file of e.target.files) await fetch('/file?' + encodeURIComponent(file.name), { method: 'POST', body: file });
    result.textContent = 'Uploaded';
    report('shown', { text: result.textContent });
  });
</script>"""

SAVE = """<h1>Saving</h1>
<a href="/picture.png" download="picture.png">Save picture</a>
<button onclick="blob()">Save text</button>
<a href="/picture.png" download="new window.png" target="_blank" rel="noopener">Save from a new window</a>
<button onclick="open('/picture.png', '_blank', 'noopener')">Open original</button>
<button onclick="project.submit()">Save project</button>
<a href="/big.bin" download>Save big file</a>
<a href="/gone.png" download>Save missing file</a>
<form id="project" method="post" action="/project" target="frame" style="display:none"><input name="n" value="1"></form>
<iframe name="frame" style="display:none"></iframe>
<script>
  function blob() {
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob(['made in the page'], { type: 'text/plain;charset=utf-8' }));
    a.download = 'notes.txt';
    a.click();
    URL.revokeObjectURL(a.href);
  }
</script>"""

QUESTIONS = """<h1>Questions</h1>
<button onclick="alert('Something to know'); report('alert')">Tell me</button>
<button onclick="report('confirm', { answer: confirm('Delete it?') })">Ask me</button>
<button onclick="report('prompt', { answer: prompt('What is its name?', 'Old name') })">Let me type</button>"""

BACK = """<button onclick="history.back()" style="position:fixed;top:calc(env(safe-area-inset-top) + 12px);right:20px;
  width:auto;margin:0;padding:6px 14px">Way back</button>"""

PAGES = {"/": HOME, "/long": LONG, "/fixed": FIXED, "/video": VIDEO, "/upload": UPLOAD, "/save": SAVE,
         "/form": FORM, "/bar": BAR, "/text": TEXT, "/pictures": PICTURES,
         "/questions": QUESTIONS, "/slow": "<h1>Slow page</h1>"}


def page(body, plain=False):
    """`plain`: a page that knows nothing of the clock and the home bar."""
    fit = "" if plain else ", viewport-fit=cover"
    style = re.sub(r"padding: calc.*;", "", STYLE) if plain else STYLE
    return (f'<!doctype html><html lang="en"><meta charset="utf-8"><title>Test</title><meta name="viewport" '
            f'content="width=device-width, initial-scale=1{fit}"><style>{style}</style>'
            f"<script>{SCRIPT}</script>{body}</html>").encode()


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def parse_request(self):
        if self.server is not self.server.owner.running:  # switched off: old connections end too
            self.close_connection = True
            return False
        return super().parse_request()

    def keep(self, **more):
        self.server.owner.keep(method=self.command, path=self.path, **more)

    def answer(self, status, body=b"", kind="text/html; charset=utf-8", **headers):
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        for name, value in headers.items():
            self.send_header(name.replace("_", "-"), value)
        self.end_headers()
        self.wfile.write(body)

    def known(self):
        return self.server.owner.open or "key=made-up" in self.headers.get("Cookie", "")

    def do_GET(self):
        owner = self.server.owner
        self.keep(range=self.headers.get("Range"))
        owner.go.wait(60)
        if owner.status == "silent":
            return time.sleep(100)
        if owner.status == "half":
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", "100000")
            self.end_headers()
            self.wfile.write(page("<h1>Half a page</h1>" + "<p>And no more of it comes.</p>" * 40).removesuffix(b"</html>"))
            return time.sleep(100)
        if owner.status == "away":
            return self.answer(302, Location="https://localhost:8444/")
        if owner.status == "file":
            return self.answer(200, b"PK\x05\x06" + bytes(18), "application/zip")
        if owner.status != 200:
            return self.answer(owner.status, b"<h1>No page</h1>")
        if owner.elsewhere:
            self.answer(200, page("<h1>Another website</h1>"))
            return self.keep(answered=True)
        if not self.known():
            return self.answer(401, page(PAIRING, plain=True))
        if self.path in PAGES:
            if self.path == "/slow":
                time.sleep(12)
            return self.answer(200, page(PAGES[self.path] + (BACK if self.path != "/" else ""), plain=self.path == "/text"))
        if self.path == "/picture.png":
            return self.answer(200, owner.picture, "image/png")
        if self.path == "/film.mp4":
            return self.part_of(owner.film, "video/mp4")
        if self.path == "/big.bin":
            return self.slowly(120)
        self.answer(404, b'{"error":"not here"}', "application/json")

    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        if self.path == "/pair":
            self.keep(code=body.decode())
            return self.answer(303, Location="/", Set_Cookie="key=made-up; Max-Age=31536000; Path=/; HttpOnly; Secure; SameSite=Lax")
        if not self.known():
            return self.answer(401)
        if self.path == "/seen":
            self.keep(**json.loads(body))
            return self.answer(204)
        if self.path.startswith("/file?"):
            self.keep(size=len(body))
            return self.answer(204)
        if self.path == "/project":
            self.keep()
            return self.answer(200, b"PK\x05\x06" + bytes(18), "application/zip", Content_Disposition='attachment; filename="project.zip"')
        self.answer(404)

    def part_of(self, data, kind):
        asked = self.headers.get("Range")
        if not asked:
            return self.answer(200, data, kind, Accept_Ranges="bytes")
        first, _, last = asked.removeprefix("bytes=").partition("-")
        first, last = int(first), min(int(last or len(data)), len(data) - 1)
        self.answer(206, data[first:last + 1], kind, Accept_Ranges="bytes", Content_Range=f"bytes {first}-{last}/{len(data)}")

    def slowly(self, parts):
        self.send_response(200)
        self.send_header("Content-Type", "application/octet-stream")
        self.send_header("Content-Length", str(parts * 100_000))
        self.end_headers()
        for _ in range(parts):
            self.wfile.write(bytes(100_000))
            time.sleep(0.5)

    def log_message(self, *_):
        pass


class Quiet(http.server.ThreadingHTTPServer):
    daemon_threads = True

    def handle_error(self, *_):
        pass  # a phone that hangs up is no error


class Server:
    """`stop` and `start` switch it off and on, as when it cannot be reached."""

    def __init__(self, port, cert, key, log=None, elsewhere=False):
        self.port, self.cert, self.key, self.elsewhere = port, cert, key, elsewhere
        self.picture = self.film = b""
        self.log, self.file, self.running = [], log and open(log, "a"), None
        self.status, self.open, self.go = 200, False, threading.Event()  # nothing is answered before `go`
        self.go.set()

    def keep(self, **what):
        self.log.append(what)
        if self.file:
            print(json.dumps(what), file=self.file, flush=True)

    def start(self, certificate=None):
        self.running = Quiet(("127.0.0.1", self.port), Handler)
        self.running.owner = self
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(*(certificate or (self.cert, self.key)))
        # The greeting of each connection happens in its own thread: a slow one does not hold up the others.
        self.running.socket = context.wrap_socket(self.running.socket, server_side=True, do_handshake_on_connect=False)
        threading.Thread(target=self.running.serve_forever, daemon=True).start()

    def stop(self):
        was, self.running = self.running, None
        if was:
            was.shutdown()
            was.server_close()
