//! Endpoint HTTP (spesifikasi §13): bentuk output `code.http` dan `httpDefaults`, serta
//! pembaca nilai yang tidak bergantung ke analyzer (path, placeholder, format `rate`).

use serde::{Deserialize, Serialize};

use crate::code::TypeDoc;

pub const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS"];
pub const AUTH_SCHEMES: &[&str] = &["none", "bearer", "cookie", "basic", "apikey"];
/// Kunci `rate` yang dikenal, sekaligus urutannya di output.
pub const RATE_KEYS: &[&str] = &["ip", "session", "user", "account", "key"];

/// Atribut yang hanya berlaku untuk `form endpoint`.
pub const ENDPOINT_ATTRS: &[&str] = &["http", "query", "header", "cookie", "body", "status", "sets"];
/// Atribut yang ditulis di container/component/code lalu diwariskan ke endpoint di bawahnya.
pub const SCOPE_ATTRS: &[&str] = &["auth", "rate", "prefix"];

/// Kontrak endpoint setelah pewarisan (§13.6).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct HttpDetail {
    pub method: String,
    /// Path lengkap: semua `prefix` leluhur lalu path `http`.
    pub path: String,
    pub status: u16,
    pub auth: Option<Inherited<Auth>>,
    pub rate: Vec<Inherited<Rate>>,
    pub query: Vec<NamedType>,
    pub headers: Vec<NamedType>,
    pub cookies: Vec<NamedType>,
    pub body: Option<TypeDoc>,
    pub sets: Vec<SetItem>,
}

/// Nilai warisan beserta id elemen yang menulisnya.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Inherited<T> {
    #[serde(flatten)]
    pub value: T,
    pub from: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Auth {
    pub scheme: String,
    pub requires: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Rate {
    pub key: String,
    pub limit: u32,
    /// Panjang jendela dalam detik.
    pub window: u32,
}

/// Satu parameter `query`, `header`, atau `cookie`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct NamedType {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub description: Option<String>,
    #[serde(default)]
    pub refs: Vec<String>,
}

/// Cookie atau header yang di-set di respons.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct SetItem {
    pub kind: String,
    pub name: String,
    pub description: Option<String>,
}

/// `prefix`, `auth`, dan `rate` yang ditulis di satu elemen non-endpoint, tanpa warisan.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct HttpDefaults {
    pub prefix: Option<String>,
    pub auth: Option<Auth>,
    pub rate: Vec<Rate>,
}

/// Kunci pengurutan `rate`: kunci yang dikenal sesuai `RATE_KEYS`, lalu sisanya sesuai abjad.
pub fn rate_order(key: &str) -> (usize, &str) {
    let rank = RATE_KEYS.iter().position(|k| *k == key).unwrap_or(RATE_KEYS.len());
    (rank, key)
}

/// `"<n>/<jendela>"`, mis. `"5/1m"`, menjadi `(batas, jendela dalam detik)`.
pub fn parse_rate(s: &str) -> Option<(u32, u32)> {
    let (limit, window) = s.split_once('/')?;
    let limit = positive(limit)?;
    let unit = window.chars().last()?;
    let seconds = match unit {
        's' => 1,
        'm' => 60,
        'h' => 3600,
        'd' => 86_400,
        _ => return None,
    };
    let count = positive(&window[..window.len() - 1])?;
    Some((limit, count.checked_mul(seconds)?))
}

fn positive(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|n| *n > 0)
}

/// Nama placeholder `{nama}` di path `http` atau `prefix`, sesuai urutan.
/// `Err` berisi pesan E062.
pub fn placeholders(path: &str) -> Result<Vec<String>, String> {
    if !path.starts_with('/') {
        return Err(format!("path `{path}` harus diawali `/`"));
    }
    if path.len() > 1 && path.ends_with('/') {
        return Err(format!("path `{path}` tidak boleh diakhiri `/`"));
    }
    let mut out = Vec::new();
    let mut open = None;
    for (i, c) in path.char_indices() {
        match c {
            '{' if open.is_some() => return Err(format!("placeholder di path `{path}` tidak boleh bersarang")),
            '{' => open = Some(i),
            '}' => {
                let Some(start) = open.take() else {
                    return Err(format!("`}}` tanpa `{{` di path `{path}`"));
                };
                let name = &path[start + 1..i];
                if !is_ident(name) {
                    return Err(format!(
                        "placeholder `{{{name}}}` harus berupa nama: huruf, angka, atau `_`, tidak diawali angka"
                    ));
                }
                out.push(name.to_string());
            }
            _ => {}
        }
    }
    if open.is_some() {
        return Err(format!("`{{` tidak ditutup di path `{path}`"));
    }
    Ok(out)
}

fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Path lengkap dari prefix leluhur (atas ke bawah) dan path endpoint (§13.4).
pub fn join_path(prefixes: &[&str], path: &str) -> String {
    let mut out: String = prefixes.iter().filter(|p| **p != "/").copied().collect();
    if path != "/" {
        out.push_str(path);
    }
    if out.is_empty() { "/".to_string() } else { out }
}

/// Bentuk path untuk membandingkan route (E065): nama placeholder diabaikan.
pub fn route_shape(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    let mut in_hole = false;
    for c in path.chars() {
        match c {
            '{' => {
                in_hole = true;
                out.push_str("{}");
            }
            '}' => in_hole = false,
            _ if in_hole => {}
            _ => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_formats() {
        assert_eq!(parse_rate("5/1m"), Some((5, 60)));
        assert_eq!(parse_rate("5/60s"), Some((5, 60)));
        assert_eq!(parse_rate("1000/1d"), Some((1000, 86_400)));
        for bad in [
            "5", "5/", "/1m", "0/1m", "5/0m", "5/1w", "5/m", "five/1m", "-5/1m", "5/1.5m",
        ] {
            assert_eq!(parse_rate(bad), None, "{bad}");
        }
    }

    #[test]
    fn path_rules() {
        assert_eq!(placeholders("/"), Ok(vec![]));
        assert_eq!(
            placeholders("/orders/{id}/items/{item_id}"),
            Ok(vec!["id".into(), "item_id".into()])
        );
        for bad in ["orders", "/orders/", "/{1d}", "/{}", "/{a{b}}", "/a}", "/{id"] {
            assert!(placeholders(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn joining_and_shape() {
        assert_eq!(join_path(&["/v1", "/auth"], "/login"), "/v1/auth/login");
        assert_eq!(join_path(&["/v1"], "/"), "/v1");
        assert_eq!(join_path(&["/"], "/x"), "/x");
        assert_eq!(join_path(&[], "/"), "/");
        assert_eq!(route_shape("/m/{id}/s"), route_shape("/m/{membershipId}/s"));
    }
}
