//! Literal bertipe (SPEC §3.9): string yang isinya diperiksa terhadap format. Setiap fungsi mengembalikan
//! `Err` berisi nama dan aturan format untuk pesan E007.

use crate::ast::is_camel_case;

pub type Check = Result<(), String>;

fn fail(format: &str, rule: &str) -> Check {
    Err(format!("format `{format}`: {rule}"))
}

/// URL absolut berskema `https` atau `http`.
pub fn url(s: &str) -> Check {
    let rest = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://"));
    match rest {
        Some(r) if !r.is_empty() && !r.starts_with('/') && !s.chars().any(char::is_whitespace) => Ok(()),
        _ => fail("url", "URL absolut yang diawali `https://` atau `http://`"),
    }
}

/// Path relatif dengan pemisah `/`; `.` berarti root itu sendiri.
pub fn file_path(s: &str) -> Check {
    const RULE: &str = "path relatif dengan pemisah `/`, tanpa `\\`, `..`, segmen kosong, atau `/` di akhir";
    if s == "." {
        return Ok(());
    }
    if s.is_empty() || s.contains('\\') || s.starts_with('/') || s.ends_with('/') {
        return fail("filePath", RULE);
    }
    if s.split('/').any(|seg| seg.is_empty() || seg == "." || seg == "..") {
        return fail("filePath", RULE);
    }
    Ok(())
}

/// Path HTTP; mengembalikan nama parameter `{name}` berurutan.
pub fn http_path(s: &str) -> Result<Vec<String>, String> {
    const RULE: &str = "diawali `/`, tidak diakhiri `/` kecuali `\"/\"`, parameter ditulis `{name}` camelCase";
    let err = || Err(format!("format `httpPath`: {RULE}"));
    if !s.starts_with('/') || (s.len() > 1 && s.ends_with('/')) || s.contains("//") {
        return err();
    }
    if s.chars().any(|c| c.is_whitespace() || c == '?' || c == '#') {
        return err();
    }
    let mut params = Vec::new();
    let mut rest = s;
    while let Some(open) = rest.find(['{', '}']) {
        if &rest[open..open + 1] == "}" {
            return err();
        }
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else { return err() };
        let name = &after[..close];
        if !is_camel_case(name) || name.contains('{') {
            return err();
        }
        params.push(name.to_string());
        rest = &after[close + 1..];
    }
    Ok(params)
}

/// Gabungkan `prefix` dan path endpoint (SPEC §10.7): bagian `"/"` diabaikan, hasil kosong menjadi `"/"`.
pub fn join_http(parts: &[&str]) -> String {
    let joined: String = parts.iter().filter(|p| **p != "/").copied().collect();
    if joined.is_empty() { "/".to_string() } else { joined }
}

pub fn version(s: &str) -> Check {
    let ok = s.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-'));
    if ok {
        Ok(())
    } else {
        fail("version", "huruf, angka, `.`, `+`, `-`, diawali huruf atau angka")
    }
}

/// Nama ref git yang valid (`git check-ref-format`), tanpa spasi.
pub fn branch(s: &str) -> Check {
    let bad = s.is_empty()
        || s == "@"
        || s.starts_with('/')
        || s.ends_with('/')
        || s.ends_with('.')
        || s.ends_with(".lock")
        || s.contains("..")
        || s.contains("//")
        || s.contains("@{")
        || s.split('/').any(|seg| seg.starts_with('.'))
        || s.chars()
            .any(|c| c.is_control() || c.is_whitespace() || "~^:?*[\\".contains(c));
    if bad {
        fail("branch", "nama ref git yang valid, tanpa spasi")
    } else {
        Ok(())
    }
}

pub fn external_name(s: &str) -> Check {
    let mut chars = s.chars();
    let ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    if ok {
        Ok(())
    } else {
        fail("externalName", "`[A-Za-z_][A-Za-z0-9_]*`")
    }
}

pub fn header_name(s: &str) -> Check {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        Ok(())
    } else {
        fail("headerName", "huruf, angka, dan `-`")
    }
}

/// Karakter token HTTP (RFC 9110).
pub fn cookie_name(s: &str) -> Check {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(c))
    {
        Ok(())
    } else {
        fail("cookieName", "karakter token HTTP (RFC 9110)")
    }
}

pub fn scope_value(s: &str) -> Check {
    if !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || ":._-".contains(c)) {
        Ok(())
    } else {
        fail("scopeValue", "huruf, angka, dan `:._-`")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert!(url("https://github.com/acme/shop").is_ok());
        assert!(url("ftp://x").is_err());
        assert!(url("https://").is_err());
        for ok in [".", "services/api", "a/b.dim"] {
            assert!(file_path(ok).is_ok(), "{ok}");
        }
        for bad in ["", "/abs", "a/", "a//b", "../x", "a\\b", "./a"] {
            assert!(file_path(bad).is_err(), "{bad}");
        }
        assert_eq!(http_path("/orders/{id}/items/{itemId}").unwrap(), ["id", "itemId"]);
        assert!(http_path("/").unwrap().is_empty());
        for bad in ["orders", "/orders/", "/a//b", "/{Id}", "/{a", "/a}"] {
            assert!(http_path(bad).is_err(), "{bad}");
        }
        assert_eq!(join_http(&["/v1", "/auth", "/login"]), "/v1/auth/login");
        assert_eq!(join_http(&["/orders", "/"]), "/orders");
        assert_eq!(join_http(&["/"]), "/");
        assert!(version("2.1.0-rc+1").is_ok());
        assert!(version(".1").is_err());
        assert!(branch("feature/x").is_ok());
        assert!(branch("a b").is_err());
        assert!(branch("a..b").is_err());
        assert!(external_name("OrderService").is_ok());
        assert!(external_name("1x").is_err());
        assert!(header_name("X-Request-Id").is_ok());
        assert!(header_name("X Request").is_err());
        assert!(cookie_name("sid").is_ok());
        assert!(cookie_name("a;b").is_err());
        assert!(scope_value("orders:write").is_ok());
        assert!(scope_value("orders write").is_err());
    }
}
