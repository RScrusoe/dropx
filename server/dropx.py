#!/usr/bin/env python3
import argparse
import html
import json
import os
import shutil
import signal
import socket
import subprocess
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, quote, unquote, urlparse

CHUNK = 1024 * 1024


def safe_name(name):
    if not name or name in (".", "..") or name.startswith("."):
        return None
    return None if any(c in name for c in "/\\\x00") else name


def lan_ips():
    ips = set()
    try:
        ips.update(info[4][0] for info in socket.getaddrinfo(socket.gethostname(), None, socket.AF_INET))
    except OSError:
        pass
    try:
        with socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as s:
            s.connect(("8.8.8.8", 80))
            ips.add(s.getsockname()[0])
    except OSError:
        pass
    return sorted(ip for ip in ips if not ip.startswith("127."))


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    directory = "."
    key = None

    def log_message(self, fmt, *args):
        print(f"{self.address_string()} {fmt % args}")

    def respond(self, status, body=b"", ctype=None, extra=(), length=None):
        self.send_response(status)
        if ctype:
            self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(length if length is not None else len(body)))
        for key, value in extra:
            self.send_header(key, value)
        self.end_headers()
        if body:
            self.wfile.write(body)

    def send_json(self, status, obj):
        self.respond(status, json.dumps(obj).encode(), "application/json")

    def reject(self, status, obj):
        self.close_connection = True
        self.send_json(status, obj)

    def authorized(self, query):
        if not self.key:
            return True
        return self.headers.get("X-Key") == self.key or query.get("key", [None])[0] == self.key

    def served_files(self):
        for entry in os.scandir(self.directory):
            if entry.is_file() and not entry.name.startswith("."):
                yield entry

    def do_GET(self):
        parsed = urlparse(self.path)
        query = parse_qs(parsed.query)
        if not self.authorized(query):
            return self.send_json(401, {"error": "unauthorized"})
        if parsed.path == "/api/ls":
            return self.list_files()
        if parsed.path == "/api/stat":
            return self.stat(query)
        if parsed.path.startswith("/f/"):
            return self.send_file(unquote(parsed.path[3:]), body=True)
        if parsed.path == "/":
            return self.index()
        self.send_json(404, {"error": "not found"})

    def do_HEAD(self):
        parsed = urlparse(self.path)
        if not self.authorized(parse_qs(parsed.query)):
            return self.respond(401)
        if parsed.path.startswith("/f/"):
            return self.send_file(unquote(parsed.path[3:]), body=False)
        self.respond(404)

    def do_PUT(self):
        parsed = urlparse(self.path)
        query = parse_qs(parsed.query)
        if not self.authorized(query):
            return self.reject(401, {"error": "unauthorized"})
        if parsed.path != "/api/up":
            return self.reject(404, {"error": "not found"})
        name = safe_name(query.get("name", [""])[0])
        try:
            offset = int(query["offset"][0])
            total = int(query["total"][0])
            length = int(self.headers["Content-Length"])
        except (KeyError, ValueError, TypeError):
            return self.reject(400, {"error": "bad params"})
        if name is None or offset < 0 or total < 0 or length < 0:
            return self.reject(400, {"error": "bad params"})

        part = os.path.join(self.directory, "." + name + ".part")
        cur = os.path.getsize(part) if os.path.exists(part) else 0
        if offset == 0:
            open(part, "wb").close()
        elif offset != cur:
            return self.reject(409, {"partial": cur})

        with open(part, "ab") as f:
            remaining = length
            while remaining > 0:
                chunk = self.rfile.read(min(CHUNK, remaining))
                if not chunk:
                    break
                f.write(chunk)
                remaining -= len(chunk)
            f.flush()

        new_size = os.path.getsize(part)
        if new_size != total:
            return self.send_json(200, {"partial": new_size, "done": False})
        final = self.free_name(name)
        os.replace(part, os.path.join(self.directory, final))
        self.send_json(200, {"partial": total, "done": True, "name": final})

    def free_name(self, name):
        stem, ext = os.path.splitext(name)
        final, n = name, 1
        while os.path.exists(os.path.join(self.directory, final)):
            final = f"{stem} ({n}){ext}"
            n += 1
        return final

    def list_files(self):
        items = []
        for e in self.served_files():
            st = e.stat()
            items.append({"name": e.name, "size": st.st_size, "mtime": int(st.st_mtime)})
        items.sort(key=lambda item: item["mtime"], reverse=True)
        self.send_json(200, items)

    def stat(self, query):
        name = safe_name(query.get("name", [""])[0])
        if name is None:
            return self.send_json(400, {"error": "bad name"})
        part = os.path.join(self.directory, "." + name + ".part")
        self.send_json(200, {"partial": os.path.getsize(part) if os.path.exists(part) else 0})

    def send_file(self, name, body):
        name = safe_name(name)
        full = os.path.join(self.directory, name or "")
        if name is None or not os.path.isfile(full):
            status = 400 if name is None else 404
            error = {"error": "bad name" if name is None else "not found"}
            return self.send_json(status, error) if body else self.respond(status)

        total = os.path.getsize(full)
        start, end, status = 0, total - 1, 200
        rng = self.headers.get("Range")
        if rng and rng.startswith("bytes="):
            first, _, last = rng[6:].split(",")[0].strip().partition("-")
            try:
                if first:
                    start = int(first)
                    end = int(last) if last else total - 1
                else:
                    start = max(0, total - int(last))
            except ValueError:
                start, end = 0, total - 1
            else:
                if start >= total:
                    return self.respond(416, extra=[("Content-Range", f"bytes */{total}")])
                end = min(end, total - 1)
                status = 206

        length = end - start + 1 if total else 0
        extra = [
            ("Accept-Ranges", "bytes"),
            ("Content-Disposition", "attachment; filename*=UTF-8''" + quote(name)),
        ]
        if status == 206:
            extra.append(("Content-Range", f"bytes {start}-{end}/{total}"))
        self.respond(status, ctype="application/octet-stream", length=length, extra=extra)
        if not body:
            return
        with open(full, "rb") as f:
            f.seek(start)
            remaining = length
            while remaining > 0:
                chunk = f.read(min(CHUNK, remaining))
                if not chunk:
                    break
                self.wfile.write(chunk)
                remaining -= len(chunk)

    def index(self):
        links = [
            f'<li><a href="/f/{quote(e.name)}">{html.escape(e.name)}</a> ({e.stat().st_size} bytes)</li>'
            for e in self.served_files()
        ]
        page = (
            "<!doctype html><meta charset=utf-8><title>dropx</title>"
            "<h1>dropx</h1><ul>" + "".join(links) + "</ul>"
        )
        self.respond(200, page.encode(), "text/html; charset=utf-8")


def wifi_ips():
    """macOS en* interfaces only, so VPN and virtual addresses are not offered first."""
    if not shutil.which("ipconfig"):
        return []
    found = []
    for n in range(8):
        out = subprocess.run(["ipconfig", "getifaddr", f"en{n}"], capture_output=True, text=True)
        if out.returncode == 0 and out.stdout.strip():
            found.append(out.stdout.strip())
    return found


def print_addresses(port):
    everything = lan_ips()
    primary = wifi_ips() or everything
    print("The app finds this Mac automatically. If it does not, type this in the app:")
    for ip in primary:
        print(f"    {ip}:{port}")
    others = [ip for ip in everything if ip not in primary]
    if others:
        print("Other addresses (VPN or virtual): " + ", ".join(f"{ip}:{port}" for ip in others))
    if not primary:
        print("    No network found. Connect to Wi-Fi and restart.")


def advertise(port):
    """Bonjour-announce the server so the Android app finds it without typing an IP."""
    if not shutil.which("dns-sd"):
        print("dns-sd not found: auto-discovery off, type the address in the app")
        return None
    return subprocess.Popen(
        ["dns-sd", "-R", "dropx", "_dropx._tcp", "local", str(port)],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--dir", default="~/Downloads/dropx")
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--key")
    args = parser.parse_args()
    sys.stdout.reconfigure(line_buffering=True)

    Handler.directory = os.path.abspath(os.path.expanduser(args.dir))
    Handler.key = args.key
    os.makedirs(Handler.directory, exist_ok=True)

    server = ThreadingHTTPServer(("0.0.0.0", args.port), Handler)
    print_addresses(args.port)
    print(f"Folder: {Handler.directory}")
    bonjour = advertise(args.port)
    for sig in (signal.SIGTERM, signal.SIGHUP):
        signal.signal(sig, lambda *_: sys.exit(0))
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        if bonjour:
            bonjour.terminate()


if __name__ == "__main__":
    main()
