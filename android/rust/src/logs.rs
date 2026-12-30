//! The server writes to stdout and stderr, which Android drops: both are sent to logcat (tag
//! `fluffmind`), with anything that looks like a secret masked. The start-error screen's
//! "Copy logs" reads them back from logcat.

/// What a secret starts with: agent and device tokens, the WebView's session, a password hash
/// (a `fluffmind.toml` parse error quotes the line it stopped on).
const SECRETS: [&str; 4] = ["fm_agent_", "fm_device_", "fm_session=", "$argon2"];

/// `text` with every secret, from its marker to the next space, quote or `;`, masked.
pub fn redact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((at, marker)) = SECRETS
        .iter()
        .filter_map(|m| rest.find(m).map(|at| (at, *m)))
        .min_by_key(|(at, _)| *at)
    {
        out.push_str(&rest[..at]);
        out.push_str("[secret]");
        let after = &rest[at + marker.len()..];
        let end = after
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ';'))
            .unwrap_or(after.len());
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

/// Gives `sink` each line of `source`, redacted, until it ends.
#[cfg(any(target_os = "android", test))]
fn forward(mut source: impl std::io::BufRead, mut sink: impl FnMut(&str)) {
    let mut line = Vec::new();
    // Bytes, not `lines()`: a path that is not UTF-8 must not end the logging.
    while matches!(source.read_until(b'\n', &mut line), Ok(n) if n > 0) {
        sink(&redact(String::from_utf8_lossy(&line).trim_end()));
        line.clear();
    }
}

/// Points this process's stdout and stderr at logcat, once.
#[cfg(target_os = "android")]
pub fn to_logcat() {
    use std::ffi::{c_char, c_int, CString};
    use std::os::fd::FromRawFd;

    #[link(name = "log")]
    extern "C" {
        fn __android_log_write(priority: c_int, tag: *const c_char, text: *const c_char) -> c_int;
    }
    const INFO: c_int = 4;

    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let mut ends = [0; 2];
        // SAFETY: `ends` has room for the pipe's two descriptors.
        if unsafe { libc::pipe(ends.as_mut_ptr()) } != 0 {
            return;
        }
        let [read, write] = ends;
        // SAFETY: `write` is the pipe's open write end; 1 and 2 become copies of it.
        unsafe {
            libc::dup2(write, 1);
            libc::dup2(write, 2);
            libc::close(write);
        }
        // SAFETY: `read` is the pipe's read end, owned by this file alone from here.
        let source = std::io::BufReader::new(unsafe { std::fs::File::from_raw_fd(read) });
        std::thread::spawn(move || {
            forward(source, |line| {
                if let Ok(text) = CString::new(line) {
                    // SAFETY: both are NUL-terminated strings that outlive the call.
                    unsafe { __android_log_write(INFO, c"fluffmind".as_ptr(), text.as_ptr()) };
                }
            })
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_masked_and_the_rest_is_kept() {
        let line = "a fm_device_abc123 b \"fm_agent_x\" fm_session=t0k; Path=/ hash = \"$argon2id$v=19$m=1$a$b\"";
        assert_eq!(
            redact(line),
            "a [secret] b \"[secret]\" [secret]; Path=/ hash = \"[secret]\""
        );
        assert_eq!(
            redact("vault notes: skipped é.md"),
            "vault notes: skipped é.md"
        );
    }

    #[test]
    fn every_line_is_forwarded_redacted_whatever_its_bytes() {
        let mut lines = Vec::new();
        forward(&b"one\nbad \xff byte\nfm_agent_secret"[..], |line| {
            lines.push(line.to_owned())
        });
        assert_eq!(lines, ["one", "bad \u{fffd} byte", "[secret]"]);
    }
}
