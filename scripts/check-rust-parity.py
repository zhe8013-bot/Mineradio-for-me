"""Compare both HTTP servers in isolated empty profiles. No account or external services required."""
import http.client
import http.server
import threading
import json
import os
import pathlib
import re
import shutil
import socket
import subprocess
import tempfile
import time
from contextlib import contextmanager

ROOT = pathlib.Path(__file__).resolve().parents[1]
API = (ROOT / "server.js").read_text()
ROUTES = set(re.findall(r"""\bpn\s*===\s*['"](/api/[^'"]+)""", API))
PORTS = set(re.findall(r'\.route\(\s*"(/api/[^"]+)', '\n'.join(
    p.read_text() for p in (ROOT / "crates/server/src").rglob("*.rs"))))
CASES = """app/version platform/capabilities spotify/status login/status qq/login/status
kugou/login/status qishui/status qishui/login/status user/playlists qq/user/playlists
kugou/user/playlists qishui/user/playlists podcast/my listen/total album/subscribe/check?id=1
song/like/check?id=1 login/qr/key login/qr/create login/qr/check qishui/login/qrcode
qishui/login/check update/download update/download/status update/patch update/patch/status
cuefield/feedback beatmap/cache/status +login/cookie +qq/login/cookie +kugou/login/cookie
podcast/my/items?key=liked listen/total?provider=qq listen/total?provider=kugou
listen/total?provider=qishui +album/subscribe +playlist/subscribe +playlist/create +playlist/add-song
+song/like +song/comments/like +listen/report kugou/song/like/check?hash=abc qishui/song/like/check?id=1
+logout +qq/logout +kugou/logout +qishui/logout""".split()


@contextmanager
def run(tmp, legacy):
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        port = sock.getsockname()[1]
    env = dict(HOME=str(tmp), HOST="127.0.0.1", PORT=str(port), MINERADIO_USER_DATA_DIR=str(tmp / "data"),
               MINERADIO_BEAT_CACHE_DIR=str(tmp / "beats"), MINERADIO_LOGIN_EASTER_EGG_GATE_FILE=str(tmp / "locked"),
               NODE_PATH=str(ROOT / "node_modules"), PATH=str(tmp), XDG_CONFIG_HOME=str(tmp))
    env.update(HTTPS_PROXY="http://127.0.0.1:1", HTTP_PROXY="http://127.0.0.1:1", NO_PROXY="127.0.0.1,localhost")
    if legacy:
        env["NODE_OPTIONS"] = "--require=./offline.cjs"
        (tmp / "offline.cjs").write_text("""
const dns = require('dns'), lookup = dns.lookup, fetchLocal = global.fetch;
dns.lookup = (name, opts, cb) => name === '127.0.0.1' ? lookup(name, opts, cb)
    : process.nextTick(cb || opts, new Error('offline'));
global.fetch = async (url, options) => {
    if (new URL(url).hostname !== '127.0.0.1') throw Error('offline');
    return fetchLocal(url, options);
};
""")
        # No user data, old cookies, or server caches in the working directory.
        files = subprocess.check_output(["git", "ls-files", "--", "*.js", "package.json"], cwd=ROOT, text=True)
        for f in files.splitlines():
            if '/' not in f or f.startswith(("cuefield/", "qishui-auth-v6/", "qishui-audio-decryptor/")):
                (tmp / f).parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(ROOT / f, tmp / f)
        # Only the logout branch uses the Electron partition in these cases.
        # Simulate an empty partition so standalone Node can run that branch.
        electron = tmp / "node_modules/electron"
        electron.mkdir(parents=True)
        (electron / "index.js").write_text(
            "exports.app={isReady:()=>true};exports.session={fromPartition:()=>"
            "({async clearStorageData(){},async flushStorageData(){}})};")
        args = [shutil.which("node"), "server.js"]
    else:
        target = pathlib.Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")).resolve()
        args = [str(target / "debug/mineradio-server")]
    proc = subprocess.Popen(args, cwd=tmp, env=env, stdout=subprocess.DEVNULL)
    try:
        for _ in range(120):
            if proc.poll() is not None:
                raise RuntimeError("Failed to start server")
            try:
                socket.create_connection(("127.0.0.1", port), .2).close()
                break
            except OSError:
                time.sleep(.05)
        yield port
    finally:
        proc.terminate()
        proc.wait(timeout=5)


def request(port, case, body):
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=4)
    try:
        post = case.startswith("+")
        conn.request("POST" if post else "GET", "/api/" + case.lstrip("+"), json.dumps(body) if post else None,
                     {"Content-Type": "application/json"})
        resp = conn.getresponse()
        if case in ("audio", "cover"):
            return resp.status, resp.read().decode()
        return resp.status, json.loads(resp.read() or "null")
    finally:
        conn.close()


def cases():
    for case in CASES:
        yield case, {}
    for path in sorted(ROUTES):
        if path.startswith("/api/spotify") and path != "/api/spotify/status":
            yield path.removeprefix("/api/"), {}
    yield "+spotify/logout", {}
    yield "beatmap/cache?key=mr%3Afixture", {}
    yield "+beatmap/cache", {}
    yield "+beatmap/cache", {"key": "mr:fixture", "map": {"bpm": 111, "beats": [0, .54]},
                             "provider": "local", "title": "Fixture", "mode": "mr"}
    yield "beatmap/cache?key=mr%3Afixture", {}
    for provider, key in [("cloud", "id"), ("qq", "mid"), ("kugou", "hash"), ("qishui", "trackId")]:
        for duration, listened, flags in [(30001, 15000, {}), (30001, 15001, {}), (10001, 8000, {}),
                                           (4000, 4000, {}), (180000, 60000, {"trial": True}),
                                           (180000, 60000, {"type": "local"}), (0, 31000, {})]:
            yield "+listen/report", {"sessionId": "offline-fixture", "song": {key: "123", "provider": provider, **flags},
                                     "durationMs": duration, "listenMs": listened}


# Expected status on the isolated Node server. Every entry invokes both handlers.
EXTRA = {
    200: """discover/home kugou/playlist/tracks kugou/recommendations kugou/search kugou/song/url
        podcast/search qishui/feed qishui/lyric qishui/playlist/tracks qishui/search qishui/song/comments
        qishui/song/url qq/playlist/tracks qq/search qq/song/comments qq/song/url song/url
        update/latest weather/radio""",
    400: """album/detail artist/detail audio cover +cuefield/transition kugou/lyric lyric playlist/tracks
        podcast/detail podcast/dj-beatmap podcast/programs qq/album/detail qq/artist/detail qq/lyric song/comments""",
    401: "+kugou/playlist/add-song +kugou/song/like",
    500: """podcast/hot +qishui/album/collect +qishui/playlist/add-song +qishui/playlist/collect
        +qishui/song/like search weather/ip-location""",
}


def check_pair(case, expected, old, new):
    code, left = request(old, case, {})
    status, right = request(new, case, {})
    assert code == expected, (case, code, expected)
    print(case, code, status)
    # Preserve deliberate differences in validation and upstream error reporting.
    if case.startswith("+qishui/"):
        assert left["success"] is False and left["error"].startswith("Missing Qishui")
        assert (status, right) == (401, {"loggedIn": False, "provider": "qishui", "success": False,
                                        "error": "QISHUI_COOKIE_REQUIRED"})
        return
    if case == "search":
        assert status == 200 and left["songs"] == right["songs"] == [] and right["hasMore"] is False
        return
    if case == "song/url":
        assert left["playable"] is False and left["reason"] == "login_required"
        assert (status, right) == (400, {"error": "Missing song id"})
        return
    if case in ("weather/ip-location", "podcast/hot"):
        assert status == 502 and right.pop("error") == "PROVIDER_UNAVAILABLE"
        if case == "weather/ip-location":
            assert left.pop("error") and right["location"] is None and right["ok"] is False
        else:
            assert right["podcasts"] == []
    else:
        assert status == code, case
    if case == "update/latest":
        for data in (left, right):
            assert data["configured"] and data["currentVersion"] == data["latestVersion"]
            assert data["updateAvailable"] is False and data["release"]["summary"]
        assert right["ok"] is False and right["error"] and left["reason"]
        return
    if case == "discover/home":
        for data in (left, right):
            assert data.pop("updatedAt") > 0 and data["loggedIn"] is False
    if case.split("?")[0] == "weather/radio":
        for data in (left, right):
            assert data["weather"].pop("error") and data["weather"]["location"]["fallback"]
            assert data["weather"].pop("updatedAt") > 0 and data["radio"].pop("updatedAt") > 0
    assert left == right, (case, left, right)


class Fixture(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        partial = self.headers.get("Range") == "bytes=2-4"
        self.send_response(206 if partial else 200)
        self.send_header("Content-Type", "audio/mpeg" if partial else "image/jpeg")
        if partial:
            self.send_header("Content-Range", "bytes 2-4/7")
        self.end_headers()
        self.wfile.write(b"xtu" if partial else b"fixture")


def check_remaining_routes(old, new, samples):
    exercised = {"/api/" + case.lstrip("+").split("?")[0] for case, _ in samples}
    extra = {"/api/" + case.lstrip("+") for group in EXTRA.values() for case in group.split()}
    assert extra == ROUTES - exercised, extra ^ (ROUTES - exercised)
    for expected, group in EXTRA.items():
        for case in group.split():
            check_pair(case, expected, old, new)
    print(len(exercised) + len(extra), "distinct paths with paired requests")
    for case in ("qq/search?offset=8&limit=100", "kugou/search?offset=4&limit=1", "weather/radio?city=Paris",
                 "weather/radio?city=Paris&lat=48&lon=2&timezone=Europe%2FParis", "qq/playlist/tracks?id=42",
                 "qq/playlist/tracks?disstid=42", "kugou/playlist/tracks?id=42", "podcast/search?keywords=%20",
                 "qishui/search?keywords=%20", "qishui/playlist/tracks?id=qishui-feed"):
        check_pair(case, 200, old, new)
    with http.server.HTTPServer(("127.0.0.1", 0), Fixture) as server:
        threading.Thread(target=server.serve_forever, daemon=True).start()
        try:
            for port in (old, new):
                for path in ("cover", "audio"):
                    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
                    try:
                        headers = {"Range": "bytes=2-4"} if path == "audio" else {}
                        conn.request("GET", f"/api/{path}?url=http://127.0.0.1:{server.server_port}/fixture", headers=headers)
                        result = conn.getresponse()
                        if path == "audio":
                            assert result.getheader("Content-Range") == "bytes 2-4/7"
                            assert (result.status, result.read()) == (206, b"xtu")
                        else:
                            assert result.getheader("Content-Type") == "image/jpeg"
                            assert (result.status, result.read()) == (200, b"fixture")
                    finally:
                        conn.close()
        finally:
            server.shutdown()


def contract(case, result):
    status, body = result
    assert status < 500 and isinstance(body, dict), (case, status)
    body = dict(body)
    if case == "app/version":
        assert body.pop("version")
    elif case == "beatmap/cache/status":
        assert pathlib.Path(body.pop("dir")).name == "beats"
    elif case.lstrip("+").split("?")[0] == "beatmap/cache":
        if "dir" in body:
            assert pathlib.Path(body.pop("dir")).name == "beats"
        if "savedAt" in body:
            assert body.pop("savedAt") > 0
    elif case.lstrip("+").startswith("spotify"):
        assert status == 404 and body.get("ok") is False and body["error"] == "PROVIDER_REMOVED", (case, status)
    elif case in ("qishui/status", "qishui/login/status", "+qishui/logout"):
        # Desktop Passport replaces Electron's local OAuth files/configuration.
        for field in ("oauthMissing", "oauthConfigSource", "tokenFile", "qrSize"):
            body.pop(field, None)
    return status, body


def check_methods(old, new):
    for case in ("logout", "qq/logout", "kugou/logout", "qishui/logout", "+update/download", "+update/patch"):
        left, right = request(old, case, {}), request(new, case, {})
        assert contract("+" + case.lstrip("+"), left) == contract("+" + case.lstrip("+"), right), case
    for case in ("+song/comments?id=123", "+cuefield/feedback", "+kugou/playlist/add-song", "+kugou/song/like"):
        data = {"content": "fixture", "playlistId": "42", "song": {"hash": "abc"}}
        left, right = request(old, case, data), request(new, case, data)
        assert left == right and left[0] == (400 if case == "+cuefield/feedback" else 401), case
    for case in ("+qishui/song/comments?id=123", "+qishui/playlist/add-song", "+qishui/album/collect",
                 "+qishui/playlist/collect", "+qishui/song/like"):
        data = {"content": "fixture", "playlistId": "42", "albumId": "32", "song": {"trackId": "123"}}
        code, left = request(old, case, data)
        status, right = request(new, case, data)
        assert code == (401 if case.endswith("/like") else 500) and status == 401, case
        assert left["error"] == right["error"] == "QISHUI_COOKIE_REQUIRED" and right["success"] is False
    pair = {"fromKey": "mr:a", "toKey": "mr:b"}
    assert request(old, "+cuefield/transition", pair) == (400, {"ok": False, "error": "BEATMAP_CACHE_MISS"})
    # The Rust player uses these flags to retry from memory when disk caching is disabled.
    assert request(new, "+cuefield/transition", pair) == (200, {
        "ok": False, "error": "CUEFIELD_CACHE_MISS", "needFromMap": True, "needToMap": True})
    for port in (old, new):
        status, data = request(port, "+cuefield/feedback", {"pair": pair, "rating": 2})
        assert status == 200 and data["ok"] and data["record"]["rating"] == 2
        assert pair.items() <= data["record"]["pair"].items()
        status, data = request(port, "cuefield/feedback", {})
        assert status == 200 and data["stats"]["total"] == data["stats"]["ratingCounts"]["2"] == 1
    print("Alternate methods, anonymous writes and Cuefield feedback round-trip OK")


def http_fixtures():
    root = ROOT / "tests/fixtures"
    samples = json.loads((root / "offline-contracts.json").read_text())["http"]
    required = json.loads((root / "required-offline-cases.json").read_text())["http"]
    keys = {json.dumps([s["case"], s.get("input", {})], sort_keys=True) for s in samples}
    if not required or len(keys) != len(samples):
        raise ValueError("Empty HTTP baseline or duplicate requests")
    for key in required:
        if json.dumps(key, sort_keys=True) not in keys:
            raise ValueError(f"Missing required HTTP request for {key[0]}")
    return samples


def compare():
    fixtures = http_fixtures()
    missing = [r for r in ROUTES - PORTS if not r.startswith('/api/spotify/')]
    assert not missing and '/api/spotify/{*rest}' in PORTS, missing
    print(len(ROUTES), "legacy HTTP paths including retired Spotify")
    with tempfile.TemporaryDirectory() as a, tempfile.TemporaryDirectory() as b:
        with run(pathlib.Path(a), True) as old, run(pathlib.Path(b), False) as new:
            same = 0
            failures = []
            samples = list(cases())
            check_remaining_routes(old, new, samples)
            cache_hits = []
            for case, data in samples:
                left, right = request(old, case, data), request(new, case, data)
                if case.startswith("beatmap/cache?"):
                    cache_hits.append(right[1]["hit"])
                    if right[1]["hit"]:
                        assert right[1]["map"]["bpm"] == 111
                if left == right:
                    same += 1
                if contract(case, left) != contract(case, right):
                    keys = set(left[1]) | set(right[1])
                    failures.append((case, left[0], right[0], sorted(k for k in keys if left[1].get(k) != right[1].get(k))))
            assert cache_hits == [False, True], cache_hits
            print(same, "identical responses,", len(samples)-len(failures), "matching contracts out of", len(samples))
            if failures:
                raise AssertionError(failures)
            check_methods(old, new)
            subprocess.run(["node", str(ROOT / "scripts/check-cuefield-contract.js"), str(new)], check=True)
            for sample in fixtures:
                for host, port in (("node", old), ("rust", new)):
                    actual = request(port, sample["case"], sample.get("input", {}))
                    expected = (sample["status"], sample.get(host, sample["body"]))
                    # Compare JSON types too (Python otherwise treats false and 0 as equal).
                    if json.dumps(actual, sort_keys=True) != json.dumps(expected, sort_keys=True):
                        raise AssertionError((sample["case"], host, actual, expected))
            print(len(fixtures), "explicit offline responses verified on both hosts")


if __name__ == "__main__":
    compare()
