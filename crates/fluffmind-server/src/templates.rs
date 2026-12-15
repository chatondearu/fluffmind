//! The templates of a vault (PRD-049 § 9 D12; card `templates-2-new-from-template`): the `.md`
//! files under its templates folder (`VaultEntry::templates_folder`), listed at
//! `GET /api/vaults/{vault}/templates/files` and read as written at
//! `GET …/templates/files/{*path}`, both with the `read` role.
//!
//! The notes API cannot serve them: a template may hold an unquoted variable in its
//! frontmatter (`date: {{date}}`), which the index refuses, and a note's frontmatter comes back
//! parsed.

use axum::extract::{Path as UrlPath, State};
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};

use crate::parser::{body_start, parse_note, patch_note_file};
use crate::server::{vault, ApiError, Shared};

pub(crate) fn routes() -> Router<Shared> {
    Router::new()
        .route("/api/vaults/{vault}/templates/files", get(list))
        .route("/api/vaults/{vault}/templates/files/{*path}", get(read))
}

fn folder(state: &Shared, id: &str) -> Result<String, ApiError> {
    state
        .vault_entries()
        .into_iter()
        .find(|e| e.id == id)
        .map(|e| e.templates_folder())
        .ok_or_else(|| ApiError::not_found("Unknown vault"))
}

/// `{ templates: [{ path, size }] }`, sorted by path.
async fn list(
    State(state): State<Shared>,
    UrlPath(id): UrlPath<String>,
) -> Result<Json<Value>, ApiError> {
    let files = vault(&state, &id)?
        .template_files(&folder(&state, &id)?)
        .await?;
    let templates: Vec<Value> = files
        .into_iter()
        .map(|(path, size)| json!({ "path": path, "size": size }))
        .collect();
    Ok(Json(json!({ "templates": templates })))
}

/// `{ path, text }`: the file's text, variables and frontmatter untouched.
async fn read(
    State(state): State<Shared>,
    UrlPath((id, path)): UrlPath<(String, String)>,
) -> Result<Json<Value>, ApiError> {
    let text = vault(&state, &id)?
        .template_file(&folder(&state, &id)?, &path)
        .await?;
    Ok(Json(json!({ "path": path, "text": text })))
}

// --- Rendering (the agents' `create_note`, PRD-052 § 1) ------------------------------------------
// The SPA's `expandTemplate` (`apps/web/app/utils/templates.ts`) with English names (an agent has
// no locale; Foam's names are English anyway), on the case table both run:
// `apps/web/app/utils/fixtures/template-render.json`.

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
/// `FORMAT_RE`'s tokens, in its order (the longest first where one starts another).
const TOKENS: [&str; 22] = [
    "YYYY", "YY", "MMMM", "MMM", "MM", "M", "DD", "Do", "D", "dddd", "ddd", "HH", "H", "hh", "h",
    "mm", "ss", "A", "a", "WW", "W", "X",
];

/// A local date and time, and its Unix seconds.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    pub year: i64,
    pub month: i64,
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
    pub unix: i64,
}

/// Days since 1970-01-01 of a proleptic Gregorian date (H. Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let (era, doe) = (z.div_euclid(146_097), z.rem_euclid(146_097));
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// The local time zone's offset at `secs`, in seconds east of UTC (UTC where the OS is not asked).
#[cfg(unix)]
fn utc_offset(secs: i64) -> i64 {
    let time = secs as libc::time_t;
    // SAFETY: `localtime_r` only writes the `tm` it is given; a zeroed `tm` is a valid one.
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    match unsafe { libc::localtime_r(&time, &mut tm) }.is_null() {
        true => 0,
        false => tm.tm_gmtoff as i64,
    }
}

#[cfg(not(unix))]
fn utc_offset(_secs: i64) -> i64 {
    0
}

impl Moment {
    /// Now, in the server's local time (UTC on Windows).
    pub fn now() -> Self {
        let unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs() as i64);
        let local = unix + utc_offset(unix);
        let (year, month, day) = civil_from_days(local.div_euclid(86_400));
        let rest = local.rem_euclid(86_400);
        Self {
            year,
            month,
            day,
            hour: rest / 3600,
            minute: rest % 3600 / 60,
            second: rest % 60,
            unix,
        }
    }

    fn days(&self) -> i64 {
        days_from_civil(self.year, self.month, self.day)
    }

    /// 0 = Sunday.
    fn weekday(&self) -> usize {
        (self.days() + 4).rem_euclid(7) as usize
    }

    /// `isoWeek` of `daily-note.ts`.
    fn iso_week(&self) -> i64 {
        let iso_day = match self.weekday() {
            0 => 7,
            d => d as i64,
        };
        let thursday = self.days() + 4 - iso_day;
        let year_start = days_from_civil(civil_from_days(thursday).0, 1, 1);
        (thursday - year_start + 1 + 6) / 7
    }
}

fn pad(n: i64) -> String {
    format!("{n:02}")
}

/// `ordinal` of `templates.ts`, English.
fn ordinal(day: i64) -> String {
    let suffix = match (day % 100, day % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    };
    format!("{day}{suffix}")
}

/// `formatDate` of `templates.ts`: a moment-style format, `[text]` literal.
fn format_date(format: &str, now: &Moment) -> String {
    let hour12 = match now.hour % 12 {
        0 => 12,
        h => h,
    };
    let month = MONTHS[(now.month - 1) as usize];
    let day = DAYS[now.weekday()];
    let mut out = String::new();
    let mut rest = format;
    while let Some(c) = rest.chars().next() {
        if let Some(close) = rest.strip_prefix('[').and_then(|r| r.find(']')) {
            out.push_str(&rest[1..=close]);
            rest = &rest[close + 2..];
            continue;
        }
        let Some(token) = TOKENS.iter().find(|t| rest.starts_with(**t)) else {
            out.push(c);
            rest = &rest[c.len_utf8()..];
            continue;
        };
        let value = match *token {
            "YYYY" => now.year.to_string(),
            "YY" => pad(now.year % 100),
            "MMMM" => month.to_string(),
            "MMM" => month[..3].to_string(),
            "MM" => pad(now.month),
            "M" => now.month.to_string(),
            "DD" => pad(now.day),
            "Do" => ordinal(now.day),
            "D" => now.day.to_string(),
            "dddd" => day.to_string(),
            "ddd" => day[..3].to_string(),
            "HH" => pad(now.hour),
            "H" => now.hour.to_string(),
            "hh" => pad(hour12),
            "h" => hour12.to_string(),
            "mm" => pad(now.minute),
            "ss" => pad(now.second),
            "A" => if now.hour < 12 { "AM" } else { "PM" }.to_string(),
            "a" => if now.hour < 12 { "am" } else { "pm" }.to_string(),
            "WW" => pad(now.iso_week()),
            "W" => now.iso_week().to_string(),
            _ => now.unix.to_string(),
        };
        out.push_str(&value);
        rest = &rest[token.len()..];
    }
    out
}

/// `slugifyNoteId` of `note-document.ts`.
fn slug(title: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let mut out = String::new();
    for c in title.nfkd().collect::<String>().to_lowercase().chars() {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    let slug: String = out.trim_matches('-').chars().take(80).collect();
    match slug.is_empty() {
        true => "untitled".into(),
        false => slug,
    }
}

/// `foamVariables` of `daily-note.ts` (English names) plus `FOAM_SELECTED_TEXT`.
fn foam_variable(name: &str, title: &str, now: &Moment) -> Option<String> {
    let month = MONTHS[(now.month - 1) as usize];
    let day = DAYS[now.weekday()];
    Some(match name {
        "FOAM_DATE_YEAR" => now.year.to_string(),
        "FOAM_DATE_YEAR_SHORT" => pad(now.year % 100),
        "FOAM_DATE_MONTH" => pad(now.month),
        "FOAM_DATE_MONTH_NAME" => month.to_string(),
        "FOAM_DATE_MONTH_NAME_SHORT" => month[..3].to_string(),
        "FOAM_DATE_DATE" => pad(now.day),
        "FOAM_DATE_DAY_NAME" => day.to_string(),
        "FOAM_DATE_DAY_NAME_SHORT" => day[..3].to_string(),
        "FOAM_DATE_HOUR" => pad(now.hour),
        "FOAM_DATE_MINUTE" => pad(now.minute),
        "FOAM_DATE_SECOND" => pad(now.second),
        "FOAM_DATE_SECONDS_UNIX" => now.unix.to_string(),
        "FOAM_DATE_WEEK" => pad(now.iso_week()),
        "FOAM_TITLE" => title.to_string(),
        "FOAM_SLUG" => slug(title),
        "FOAM_SELECTED_TEXT" => String::new(),
        _ => return None,
    })
}

fn digits(s: &str) -> usize {
    s.bytes().take_while(u8::is_ascii_digit).count()
}

/// `[A-Z_]+`'s length at the start of `s`.
fn name_len(s: &str) -> usize {
    s.bytes()
        .take_while(|b| b.is_ascii_uppercase() || *b == b'_')
        .count()
}

/// The length of a tabstop's default (`templates.ts` `VARIABLE_RE`: non-braces, `{{…}}` and
/// `${NAME}`) when a `}` closes it.
fn default_len(d: &str) -> Option<usize> {
    let b = d.as_bytes();
    let mut i = 0;
    loop {
        while i < b.len() && b[i] != b'{' && b[i] != b'}' {
            i += 1;
        }
        match b.get(i)? {
            b'}' => return Some(i),
            _ if d[i..].starts_with("{{") => {
                let inner = &d[i + 2..];
                let end = inner.find(['{', '}'])?;
                if !inner[end..].starts_with("}}") {
                    return None;
                }
                i += end + 4;
            }
            _ if i > 0 && b[i - 1] == b'$' => {
                let n = name_len(&d[i + 1..]);
                if n == 0 || !d[i + 1 + n..].starts_with('}') {
                    return None;
                }
                i += n + 2;
            }
            _ => return None,
        }
    }
}

/// The variable at the start of `s`, if one starts there: its value and its length.
fn variable(s: &str, title: &str, now: &Moment) -> Option<(String, usize)> {
    if let Some(r) = s.strip_prefix("{{") {
        let name = ["title", "date", "time"]
            .into_iter()
            .find(|n| r.starts_with(n))?;
        let after = &r[name.len()..];
        let (format, tail) = match after.strip_prefix(':') {
            Some(f) => {
                let end = f.find(['{', '}', '\r', '\n']).unwrap_or(f.len());
                (&f[..end], &f[end..])
            }
            None => ("", after),
        };
        if !tail.starts_with("}}") {
            return None;
        }
        let value = match (name, format) {
            ("title", _) => title.to_string(),
            ("date", "") => format_date("YYYY-MM-DD", now),
            ("time", "") => format_date("HH:mm", now),
            (_, format) => format_date(format, now),
        };
        return Some((value, s.len() - tail.len() + 2));
    }
    let r = s.strip_prefix('$')?;
    if let Some(inner) = r.strip_prefix('{') {
        let n = digits(inner);
        if n > 0 {
            // `${1}` or `${1:default}`: the default (expanded), or nothing.
            let after = &inner[n..];
            if after.starts_with('}') {
                return Some((String::new(), 3 + n));
            }
            let default = after.strip_prefix(':')?;
            let len = default_len(default)?;
            let value = render(&default[..len], title, now);
            return Some((value, 4 + n + len));
        }
        let n = name_len(inner);
        if n == 0 || !inner[n..].starts_with('}') {
            return None;
        }
        let value = foam_variable(&inner[..n], title, now).unwrap_or_else(|| s[..n + 3].into());
        return Some((value, n + 3));
    }
    let n = digits(r);
    if n > 0 {
        return Some((String::new(), 1 + n));
    }
    let n = name_len(r);
    if n == 0 {
        return None;
    }
    let value = foam_variable(&r[..n], title, now).unwrap_or_else(|| s[..n + 1].into());
    Some((value, n + 1))
}

/// `expandTemplate` of `templates.ts`: the text with its variables filled, frontmatter included;
/// unknown names stay as written, a value is never expanded again.
pub fn render(text: &str, title: &str, now: &Moment) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        match variable(rest, title, now) {
            Some((value, used)) => {
                out.push_str(&value);
                rest = &rest[used..];
            }
            None => {
                out.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    out
}

/// `fromTemplate` of `daily-note.ts`: the `foam_template` key is not copied, and a frontmatter
/// left empty goes too. Through `patch_note_file`, so the other keys stay as written; a block it
/// cannot patch keeps the key.
pub fn without_foam_template(text: String) -> String {
    let Ok(Value::Object(mut keys)) = parse_note(&text).map(|note| note.frontmatter) else {
        return text;
    };
    if keys.shift_remove("foam_template").is_none() {
        return text;
    }
    let body = &text[body_start(&text)..];
    if keys.is_empty() {
        return body.to_string();
    }
    let patched = patch_note_file(&text, body, Some(&keys));
    patched.unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(now: &[i64]) -> Moment {
        Moment {
            year: now[0],
            month: now[1],
            day: now[2],
            hour: now[3],
            minute: now[4],
            second: now[5],
            unix: 0,
        }
    }

    #[test]
    fn rendering_follows_the_shared_case_table() {
        // The SPA's `templates.test.ts` runs the same table.
        let cases: Vec<Value> = serde_json::from_str(include_str!(
            "../../../apps/web/app/utils/fixtures/template-render.json"
        ))
        .unwrap();
        assert!(cases.len() > 20);
        for case in cases {
            let now: Vec<i64> = match case.get("now") {
                Some(now) => serde_json::from_value(now.clone()).unwrap(),
                None => vec![2026, 12, 8, 9, 5, 3],
            };
            let title = case
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Untitled");
            assert_eq!(
                render(case["text"].as_str().unwrap(), title, &at(&now)),
                case["expected"].as_str().unwrap(),
                "{}",
                case["case"]
            );
        }
    }

    #[test]
    fn unix_seconds_and_civil_dates_round_trip() {
        let mut now = at(&[2026, 12, 8, 9, 5, 3]);
        now.unix = 1_796_720_703;
        assert_eq!(
            render("{{date:X}} $FOAM_DATE_SECONDS_UNIX", "t", &now),
            "1796720703 1796720703"
        );
        for days in [-1, 0, 59, 10_957, 20_795, 2_932_896] {
            let (y, m, d) = civil_from_days(days);
            assert_eq!(days_from_civil(y, m, d), days);
        }
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        let now = Moment::now();
        assert!((1..=12).contains(&now.month) && (0..24).contains(&now.hour));
    }

    #[test]
    fn foam_template_is_dropped_and_the_rest_kept() {
        let text = "---\ndate: 2026-12-08 # kept\ntags: [meeting]\nfoam_template:\n  name: M\n---\n# Untitled\n";
        assert_eq!(
            without_foam_template(text.into()),
            "---\ndate: 2026-12-08 # kept\ntags: [meeting]\n---\n# Untitled\n"
        );
        assert_eq!(
            without_foam_template("---\nfoam_template:\n  name: M\n---\n# x\n".into()),
            "# x\n"
        );
        for text in [
            "# x\n",
            "---\ntags:    [a]   # kept\n---\nbody",
            "---\n: : broken\n---\n",
        ] {
            assert_eq!(without_foam_template(text.into()), text);
        }
    }
}
