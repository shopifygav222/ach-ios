#!/usr/bin/env python3
"""A small made-up server for the checks: https, on this machine only.

  server.py <port> <cert.pem> <key.pem> <log>

The page tells the server what it sees of the phone; every request and report is a line in the log.
"""
import http.server
import json
import ssl
import sys

PAGE = """<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>Test page</title>
<style>
  :root { color-scheme: dark; }
  html, body { height: 100%; margin: 0; background: #141413; color: #eeeae3; font: 17px -apple-system; }
  /* The frame runs along the edge of the screen, the box along the part that nothing covers. */
  body { box-sizing: border-box; border: 2px solid #e0b058; border-radius: 55px; }
  #safe { position: fixed; border: 1px dashed #a29d94; padding: 12px; overflow: hidden;
    top: env(safe-area-inset-top); right: env(safe-area-inset-right);
    bottom: env(safe-area-inset-bottom); left: env(safe-area-inset-left); }
</style>
<div id="safe"><h1>Test page</h1><pre id="facts"></pre></div>
<script>
  // The phone tells a new page about its clock and home bar only after the first frame.
  const began = performance.now();
  (function measure() {
  const box = document.getElementById('safe').getBoundingClientRect();
  const waited = Math.round(performance.now() - began);
  if (!box.top && waited < 5000) return setTimeout(measure, 5);
  const facts = { waited, width: innerWidth, height: innerHeight, pixels: devicePixelRatio, top: box.top,
    bottom: innerHeight - box.bottom, dark: matchMedia('(prefers-color-scheme: dark)').matches,
    secure: isSecureContext, browser: navigator.userAgent };
  document.getElementById('facts').textContent = JSON.stringify(facts, null, 1);
  fetch('/seen', { method: 'POST', body: JSON.stringify(facts) });
  })();
</script>
</html>
"""


class Handler(http.server.BaseHTTPRequestHandler):
    def note(self, **more):
        with open(sys.argv[4], "a") as log:
            log.write(json.dumps({"method": self.command, "path": self.path, **more}) + "\n")

    def answer(self, status, body=b"", kind="text/html; charset=utf-8"):
        self.send_response(status)
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        self.note()
        if self.path == "/":
            self.answer(200, PAGE.encode())
        else:
            self.answer(404)

    def do_POST(self):
        body = self.rfile.read(int(self.headers["Content-Length"]))
        if self.path == "/seen":
            self.note(facts=json.loads(body))
            self.answer(204)
        else:
            self.answer(404)

    def log_message(self, *_):
        pass


if __name__ == "__main__":
    server = http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), Handler)
    context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.load_cert_chain(sys.argv[2], sys.argv[3])
    # The greeting of each connection happens in its own thread: a slow one does not hold up the others.
    server.socket = context.wrap_socket(server.socket, server_side=True, do_handshake_on_connect=False)
    server.serve_forever()
