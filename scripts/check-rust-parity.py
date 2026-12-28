"""Compare both HTTP servers in isolated empty profiles. No account or external services required."""
import http.client
import json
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
    if legacy:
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
        args = [str(ROOT / "target/debug/mineradio-server")]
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
        return resp.status, json.loads(resp.read() or "null")
    finally:
        conn.close()


def cases():
    for case in CASES:
        yield case, {}
    for provider, key in [("cloud", "id"), ("qq", "mid"), ("kugou", "hash"), ("qishui", "trackId")]:
        for duration, listened, flags in [(30001, 15000, {}), (30001, 15001, {}), (10001, 8000, {}),
                                           (4000, 4000, {}), (180000, 60000, {"trial": True}),
                                           (180000, 60000, {"type": "local"}), (0, 31000, {})]:
            yield "+listen/report", {"sessionId": "offline-fixture", "song": {key: "123", "provider": provider, **flags},
                                     "durationMs": duration, "listenMs": listened}


def contract(case, result):
    status, body = result
    assert status < 500 and isinstance(body, dict), (case, status)
    body = dict(body)
    if case == "app/version":
        assert body.pop("version")
    elif case == "beatmap/cache/status":
        assert pathlib.Path(body.pop("dir")).name == "beats"
    elif case in ("qishui/status", "qishui/login/status", "+qishui/logout"):
        # Desktop Passport replaces Electron's local OAuth files/configuration.
        for field in ("oauthMissing", "oauthConfigSource", "tokenFile", "qrSize"):
            body.pop(field, None)
    return status, body


def compare():
    missing = [r for r in ROUTES - PORTS if not r.startswith('/api/spotify/')]
    assert not missing and '/api/spotify/{*rest}' in PORTS, missing
    print(len(ROUTES), "legacy HTTP paths including retired Spotify")
    with tempfile.TemporaryDirectory() as a, tempfile.TemporaryDirectory() as b:
        with run(pathlib.Path(a), True) as old, run(pathlib.Path(b), False) as new:
            same = 0
            failures = []
            samples = list(cases())
            for case, data in samples:
                left, right = request(old, case, data), request(new, case, data)
                if left == right:
                    same += 1
                if contract(case, left) != contract(case, right):
                    keys = set(left[1]) | set(right[1])
                    failures.append((case, left[0], right[0], sorted(k for k in keys if left[1].get(k) != right[1].get(k))))
            print(same, "identical responses,", len(samples)-len(failures), "matching contracts out of", len(samples))
            if failures:
                raise AssertionError(failures)


if __name__ == "__main__":
    compare()
