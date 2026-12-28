"""One https connection through the AppImage's bundled GIO, its TLS module and this system's CA
certificates, set up as the app's window is (crates/fluffmind-server/src/appimage.rs, work_dir).

Usage: python3 linux-tls-smoke.py <AppDir>
"""

import ctypes
import os
import sys
import tempfile

CA_BUNDLES = (
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/ssl/ca-bundle.pem",
)


class GError(ctypes.Structure):
    _fields_ = [("domain", ctypes.c_uint32), ("code", ctypes.c_int), ("message", ctypes.c_char_p)]


appdir = os.path.abspath(sys.argv[1])
work = tempfile.mkdtemp()
os.symlink(os.path.join(appdir, "usr/lib"), os.path.join(work, "lib"))
os.symlink(next(filter(os.path.exists, CA_BUNDLES)), os.path.join(work, "ca.pem"))
os.chdir(work)

gio = ctypes.CDLL(os.path.join(appdir, "usr/lib/libgio-2.0.so.0"))
gio.g_socket_client_new.restype = ctypes.c_void_p
gio.g_socket_client_connect_to_host.restype = ctypes.c_void_p
client = ctypes.c_void_p(gio.g_socket_client_new())
gio.g_socket_client_set_tls(client, 1)
error = ctypes.POINTER(GError)()
if not gio.g_socket_client_connect_to_host(client, b"github.com", 443, None, ctypes.byref(error)):
    sys.exit("tls smoke failed: " + error.contents.message.decode())
print("tls smoke: ok")
