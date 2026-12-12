"""Software-only loopback HTTPS fixture; no real models, remote host or credentials."""
import http.server
import json
import os
from pathlib import Path
import ssl
import subprocess
import tempfile
import threading
import time

if __package__:
    from .essential_split_fixture import split_fixture_part
else:
    from essential_split_fixture import split_fixture_part

ROOT = Path(__file__).resolve().parents[1]
LIMIT = 256 * 1024
BODY = json.dumps([{"id": "fixture/model", "private": False, "disabled": False}]).encode()
REVISION = {"id": "fixture/model", "sha": "a" * 40, "private": False, "disabled": False, "gated": False,
            "siblings": [{"rfilename": "model.gguf", "size": 5,
                          "lfs": {"size": 5, "sha256": "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"}}]}


def openssl(*args, cwd):
    subprocess.run(["openssl", *args], cwd=cwd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30)


class Handler(http.server.BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def do_GET(self):
        if self.path.startswith("/artifact-"):
            self.artifact()
            return
        if (self.headers.get("Accept") != "application/json"
                or self.headers.get("Accept-Encoding") != "identity"
                or any(self.headers.get(name) is not None for name in ("Authorization", "Cookie", "Referer", "Proxy-Authorization"))):
            self.send_error(400)
            return
        if self.path == "/redirect":
            self.send_response(302)
            self.send_header("Location", "/valid")
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        body, media, encoding = BODY, "application/json", None
        if self.path == "/wrong-type":
            media = "text/html"
        elif self.path == "/compressed":
            encoding = "gzip"
        elif self.path in ("/large", "/chunked"):
            body = b"x" * (LIMIT + 1)
        elif self.path == "/revision-valid":
            body = json.dumps(REVISION).encode()
        elif self.path == "/revision-mismatch":
            body = json.dumps(dict(REVISION, sha="b" * 40)).encode()
        elif self.path == "/revision-large":
            body = b"x" * (1024 * 1024 + 1)
        elif self.path != "/valid":
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", media)
        if encoding:
            self.send_header("Content-Encoding", encoding)
        if self.path == "/chunked":
            self.send_header("Transfer-Encoding", "chunked")
        else:
            self.send_header("Content-Length", str(len(body)))
        self.send_header("Connection", "close")
        self.end_headers()
        try:
            if self.path == "/chunked":
                for offset in range(0, len(body), 8192):
                    chunk = body[offset:offset+8192]
                    self.wfile.write(f"{len(chunk):x}\r\n".encode() + chunk + b"\r\n")
                self.wfile.write(b"0\r\n\r\n")
            else:
                self.wfile.write(body)
        except (BrokenPipeError, ConnectionResetError, ssl.SSLError):
            pass  # Rejection may close the connection without reading the body.


    def artifact(self):
        if (self.headers.get("Accept") != "application/octet-stream"
                or self.headers.get("Accept-Encoding") != "identity"
                or any(self.headers.get(name) is not None for name in ("Authorization", "Cookie", "Referer", "Proxy-Authorization"))):
            self.send_error(400)
            return
        fresh = self.path in ("/artifact-valid", "/artifact-short", "/artifact-paced", "/artifact-stalled",
                              "/artifact-first")
        if self.headers.get("Range") != (None if fresh else "bytes=2-"):
            self.send_error(400)
            return
        if self.path in ("/artifact-redirect", "/artifact-denied-redirect"):
            self.send_response(302)
            self.send_header("Location", "https://cdn-lfs-us-1.hf.co/fixture?signature=synthetic"
                             if self.path == "/artifact-redirect" else "https://unapproved.invalid/file")
            self.send_header("Content-Length", "0")
            self.send_header("Connection", "close")
            self.end_headers()
            self.close_connection = True
            return
        if not fresh and self.path not in ("/artifact-resume", "/artifact-second",
                             "/artifact-range-mismatch", "/artifact-ignore-range",
                             "/artifact-wrong-mime", "/artifact-compressed"):
            self.send_error(404)
            return
        status = 200 if fresh or self.path == "/artifact-ignore-range" else 206
        part = {"/artifact-first": 0, "/artifact-second": 1}.get(self.path)
        body = split_fixture_part(part) if part is not None else b"hello"
        full_size = len(body)
        if status == 206:
            body = body[2:]
        self.send_response(status)
        self.send_header("Content-Type", "text/html" if self.path == "/artifact-wrong-mime" else "application/octet-stream")
        if self.path == "/artifact-compressed":
            self.send_header("Content-Encoding", "gzip")
        if status == 206:
            self.send_header("Content-Range", "bytes 1-3/5" if self.path == "/artifact-range-mismatch"
                             else f"bytes 2-{full_size - 1}/{full_size}")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("X-Repo-Commit", "a" * 40)
        self.send_header("Connection", "close")
        self.end_headers()
        try:
            if self.path == "/artifact-paced":
                for byte in body:
                    time.sleep(0.5)
                    self.wfile.write(bytes([byte]))
            elif self.path == "/artifact-stalled":
                self.wfile.write(body[:1])
                time.sleep(3)
                self.wfile.write(body[1:])
            else:
                self.wfile.write(body[:2] if self.path == "/artifact-short" else body)
        except (BrokenPipeError, ConnectionResetError, ssl.SSLError):
            pass
        self.close_connection = True

def main():
    with tempfile.TemporaryDirectory(prefix="autoference-catalogue-tls-") as directory:
        d = Path(directory)
        openssl("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                "-subj", "/CN=Autoference synthetic test CA", "-keyout", "ca.key", "-out", "ca.pem",
                "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=critical,keyCertSign,cRLSign", cwd=d)
        openssl("req", "-new", "-newkey", "rsa:2048", "-nodes", "-subj", "/CN=localhost",
                "-keyout", "server.key", "-out", "server.csr", cwd=d)
        (d / "extensions.cnf").write_text("basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\nextendedKeyUsage=serverAuth\nsubjectAltName=DNS:localhost\n", encoding="ascii")
        openssl("x509", "-req", "-in", "server.csr", "-CA", "ca.pem", "-CAkey", "ca.key",
                "-CAcreateserial", "-days", "1", "-out", "server.pem", "-extfile", "extensions.cnf", cwd=d)
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.minimum_version = ssl.TLSVersion.TLSv1_2
        context.load_cert_chain(d / "server.pem", d / "server.key")
        server.socket = context.wrap_socket(server.socket, server_side=True)
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        try:
            env = dict(os.environ, AUTOFERENCE_CATALOGUE_TLS_CA=str(d / "ca.pem"),
                       AUTOFERENCE_CATALOGUE_TLS_PORT=str(server.server_port))
            for test_name in ("verifies_loopback_tls_certificate_hostname_and_response_boundaries",
                              "verifies_artifact_loopback_tls_range_redirect_and_readback"):
                subprocess.run(["cargo", "test", "--locked", "--manifest-path", str(ROOT / "native/Cargo.toml"),
                                "-p", "autoference-models", test_name, "--", "--ignored"],
                               cwd=ROOT, env=env, check=True, timeout=180)
        finally:
            server.shutdown()
            server.server_close()
            worker.join(timeout=5)


if __name__ == "__main__":
    main()
