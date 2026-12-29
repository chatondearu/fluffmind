"""One https connection through the AppImage's bundled GIO, its TLS module, its proxy resolver and
this system's CA certificates, set up as the app's window is
(crates/fluffmind-server/src/appimage.rs, work_dir). The connection must go through the proxy
`https_proxy` names, a local one here.

Usage: python3 linux-tls-smoke.py <AppDir>
"""

import ctypes
import os
import socket
import sys
import tempfile
import threading

CA_BUNDLES = (
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem",
    "/etc/ssl/ca-bundle.pem",
)


class GError(ctypes.Structure):
    _fields_ = [("domain", ctypes.c_uint32), ("code", ctypes.c_int), ("message", ctypes.c_char_p)]


def relay(source, sink):
    try:
        while data := source.recv(65536):
            sink.sendall(data)
        sink.shutdown(socket.SHUT_WR)
    except OSError:
        pass


def tunnel(listener, seen):
    """A one-shot CONNECT proxy; `seen` gets the request line."""
    client, _ = listener.accept()
    request = b""
    while b"\r\n\r\n" not in request:
        data = client.recv(4096)
        if not data:
            return
        request += data
    seen.append(request.split(b"\r\n")[0])
    host, port = seen[0].split()[1].decode().rsplit(":", 1)
    upstream = socket.create_connection((host, int(port)), timeout=30)
    client.sendall(b"HTTP/1.1 200 OK\r\n\r\n")
    threading.Thread(target=relay, args=(upstream, client), daemon=True).start()
    relay(client, upstream)


appdir = os.path.abspath(sys.argv[1])
work = tempfile.mkdtemp()
os.symlink(os.path.join(appdir, "usr/lib"), os.path.join(work, "lib"))
os.symlink(next(filter(os.path.exists, CA_BUNDLES)), os.path.join(work, "ca.pem"))
os.chdir(work)

listener = socket.create_server(("127.0.0.1", 0))
seen = []
threading.Thread(target=tunnel, args=(listener, seen), daemon=True).start()
# Before GIO is loaded: libproxy reads the environment.
os.environ["https_proxy"] = f"http://127.0.0.1:{listener.getsockname()[1]}"
# As AppRun does: the GNOME proxy module aborts without its schema, and a bare image has none.
os.environ["XDG_DATA_DIRS"] = "/usr/local/share:/usr/share:" + os.path.join(appdir, "usr/share")

gio = ctypes.CDLL(os.path.join(appdir, "usr/lib/libgio-2.0.so.0"))
gio.g_socket_client_new.restype = ctypes.c_void_p
gio.g_socket_client_connect_to_uri.restype = ctypes.c_void_p
client = ctypes.c_void_p(gio.g_socket_client_new())
gio.g_socket_client_set_tls(client, 1)
error = ctypes.POINTER(GError)()
if not gio.g_socket_client_connect_to_uri(client, b"https://github.com", 443, None, ctypes.byref(error)):
    sys.exit("tls smoke failed: " + error.contents.message.decode())
if not seen or not seen[0].startswith(b"CONNECT github.com:443 "):
    sys.exit(f"proxy smoke failed: the connection did not go through https_proxy ({seen})")
print("tls and proxy smoke: ok")
