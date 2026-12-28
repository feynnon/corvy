#!/usr/bin/env python3
"""Tests the login window against a local stand-in for a login page.

    tests/login-window.py PATH_TO_inbox-login-window

The window stays off-screen (INBOX_LOGIN_HIDDEN=1). Four cases: headers come
from a hidden frame; headers come only from the second page; a popup opens;
the page's own script finds a token after the login (Slack).
"""
import http.server, json, os, subprocess, sys, threading, time

FRAME = "<script>const x=new XMLHttpRequest();x.open('GET','/voyager/api/x');x.setRequestHeader('X-LI-Track','{\"clientVersion\":\"1\"}');x.setRequestHeader('X-LI-Page-Instance','urn:li:page:test');x.send()</script>"


class Site(http.server.BaseHTTPRequestHandler):
    seen = []

    def log_message(self, *a):
        pass

    def do_GET(self):
        Site.seen.append(self.path)
        page = {
            "/login": "<script>setTimeout(()=>location='/feed/'+location.search,700)</script>",
            "/feed/?frame": "<iframe src='/preload/'></iframe>",
            "/feed/?bare": "nothing here",
            "/feed/?popup": "<iframe src='/preload/'></iframe>",
            "/preload/": FRAME,
            "/groups/": FRAME,
            "/popup": "<script>window.close()</script>",
            "/signin": "<script>setTimeout(()=>{localStorage.token='xoxc-1';location='/client'},2500)</script>",
        }
        body = page.get(self.path) or page.get(self.path.split("?")[0], "ok")
        if self.path == "/login?popup":
            body = "<script>window.open('/popup','p','width=300,height=300');setTimeout(()=>location='/feed/?popup',1500)</script>"
        self.send_response(200)
        self.send_header("Content-Type", "text/html")
        self.send_header("Set-Cookie", "JSESSIONID=secret-value; Path=/; HttpOnly")
        self.end_headers()
        self.wfile.write(body.encode())


def run(window, base, case):
    header = lambda name: [{"type": "request_header", "name": name, "request_url_regex": base}]
    params = {
        "url": f"{base}/login?{case}",
        "wait_for_url_pattern": "^" + base.replace(".", r"\.") + r"/feed.*$",
        "fallback_url": base + "/groups/",
        "fields": [
            {"id": "cookie", "required": True, "pattern": r"\bJSESSIONID=[^;]+", "sources": header("Cookie")},
            {"id": "track", "required": True, "pattern": "clientVersion", "sources": header("X-LI-Track")},
            {"id": "page", "required": True, "pattern": "urn:li:page", "sources": header("X-LI-Page-Instance")},
        ],
    }
    Site.seen.clear()
    t = time.time()
    p = subprocess.run([window, "cookies"], input=json.dumps(params), capture_output=True, text=True,
                       timeout=60, env={**os.environ, "INBOX_LOGIN_HIDDEN": "1"})
    out = json.loads(p.stdout or "{}")
    ok = p.returncode == 0 and set(out) == {"cookie", "track", "page"} and "secret-value" not in p.stderr
    ok &= ("/groups/" in Site.seen) == (case == "bare")
    if case == "popup":
        ok &= "/popup" in Site.seen
    print(f"{'ok  ' if ok else 'FAIL'} {case} ({time.time() - t:.1f}s)")
    if not ok:
        print(p.returncode, sorted(out), p.stderr, Site.seen)
    return ok


def run_token(window, base):
    """The script waits on the login page, which then goes away, and answers
    by field id, not by the name of its source."""
    params = {
        "url": f"{base}/signin",
        "hint": "Sign in with your email address.",
        "extract_js": "(window.p ??= new Promise((done) => setInterval(() => localStorage.token && done({ auth_token: localStorage.token }), 300)))\n",
        "fields": [
            {"id": "auth_token", "required": True, "pattern": "^xoxc-.+$", "sources": [{"type": "special", "name": "some.other.name"}]},
            {"id": "cookie_token", "required": True, "sources": [{"type": "cookie", "name": "JSESSIONID", "cookie_domain": "127.0.0.1"}]},
        ],
    }
    p = subprocess.run([window, "cookies"], input=json.dumps(params), capture_output=True, text=True,
                       timeout=60, env={**os.environ, "INBOX_LOGIN_HIDDEN": "1"})
    ok = p.returncode == 0 and json.loads(p.stdout or "{}") == {"auth_token": "xoxc-1", "cookie_token": "secret-value"}
    print(f"{'ok  ' if ok else 'FAIL'} token")
    if not ok:
        print(p.returncode, p.stderr)
    return ok


srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
threading.Thread(target=srv.serve_forever, daemon=True).start()
base = f"http://127.0.0.1:{srv.server_port}"
sys.exit(0 if all([run(sys.argv[1], base, c) for c in ("frame", "bare", "popup")] + [run_token(sys.argv[1], base)]) else 1)
