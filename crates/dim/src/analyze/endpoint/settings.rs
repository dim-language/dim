//! Nilai dan pewarisan prefix, auth, dan rate, serta pemeriksaan parameter path (SPEC §10.7).

use std::collections::HashMap;

use super::Proto;
use crate::analyze::Analyzer;
use crate::analyze::members::Mem;
use crate::analyze::values::word;
use crate::ast::{Kind, Prop, Value};
use crate::diag::Span;
use crate::i18n::tr;
use crate::literal;
use crate::model::{Auth, AuthScheme, Rate, RateKey};

impl Analyzer<'_> {
    fn duration_text(&self, span: Span) -> String {
        self.files[span.file as usize].text[span.start..span.end].to_string()
    }

    pub(in crate::analyze) fn auth(&mut self, p: &Prop) -> Option<Auth> {
        let mut vals = p.values.iter();
        let Some((scheme_word, span)) = vals.next().and_then(word) else {
            self.error(
                "E207",
                p.span,
                tr(
                    "write `auth <scheme> [scope…]`, e.g. `auth bearer ordersWrite;` or `auth none;`",
                    "tulis `auth <skema> [scope…]`, mis. `auth bearer ordersWrite;` atau `auth none;`",
                ),
            );
            return None;
        };
        let Some(scheme) = AuthScheme::parse(scheme_word) else {
            self.error(
                "E207",
                span,
                tr(
                    format!(
                        "unknown auth scheme `{scheme_word}`; use {}",
                        AuthScheme::WORDS.join(", ")
                    ),
                    format!(
                        "skema auth `{scheme_word}` tidak dikenal; pakai {}",
                        AuthScheme::WORDS.join(", ")
                    ),
                ),
            );
            return None;
        };
        let mut scopes = Vec::new();
        for v in vals {
            let Some((w, s)) = word(v) else {
                self.error(
                    "E207",
                    v.span(),
                    tr(
                        "a scope is written as an id from `dim.config`",
                        "scope ditulis sebagai id dari `dim.config`",
                    ),
                );
                continue;
            };
            if scheme == AuthScheme::None {
                self.error(
                    "E508",
                    s,
                    tr(
                        "`auth none` can't be followed by scopes",
                        "`auth none` tidak boleh diikuti scope",
                    ),
                );
                continue;
            }
            if !self.project.has_scope(w) {
                self.error(
                    "E104",
                    s,
                    tr(
                        format!("scope `{w}` isn't declared in `dim.config`"),
                        format!("scope `{w}` tidak dideklarasikan di `dim.config`"),
                    ),
                );
                continue;
            }
            scopes.push(w.to_string());
        }
        Some(Auth { scheme, scopes })
    }

    pub(in crate::analyze) fn rate(&mut self, p: &Prop) -> Option<Rate> {
        let usage = tr(
            "write `rate <key> <limit> per <duration>`, e.g. `rate ip 100 per 1m;`",
            "tulis `rate <key> <jumlah> per <durasi>`, mis. `rate ip 100 per 1m;`",
        );
        match p.values.as_slice() {
            [k, Value::Int(n, _), per, Value::Duration(ms, dspan)] if word(per).is_some_and(|(w, _)| w == "per") => {
                let (kw, kspan) = word(k).or_else(|| {
                    self.error("E207", k.span(), usage.clone());
                    None
                })?;
                let Some(key) = RateKey::parse(kw) else {
                    self.error(
                        "E207",
                        kspan,
                        tr(
                            format!("unknown rate key `{kw}`; use {}", RateKey::WORDS.join(", ")),
                            format!("key rate `{kw}` tidak dikenal; pakai {}", RateKey::WORDS.join(", ")),
                        ),
                    );
                    return None;
                };
                Some(Rate {
                    key,
                    limit: *n,
                    per: self.duration_text(*dspan),
                    per_ms: *ms,
                })
            }
            _ => {
                self.error("E207", p.span, usage.clone());
                None
            }
        }
    }

    /// `auth` yang berlaku: milik sendiri atau leluhur terdekat yang menulisnya.
    pub(in crate::analyze) fn inherited_auth(&self, i: usize) -> Option<Auth> {
        let mut cur = Some(i);
        while let Some(n) = cur {
            if let Some((a, _)) = &self.info[n].auth {
                return Some(a.clone());
            }
            cur = self.nodes[n].parent;
        }
        None
    }

    /// `rate` yang berlaku, per key dari elemen terdekat yang menulisnya.
    pub(in crate::analyze) fn inherited_rates(&self, i: usize) -> Vec<Rate> {
        let mut by_key: HashMap<RateKey, Rate> = HashMap::new();
        let mut cur = Some(i);
        while let Some(n) = cur {
            for (r, _) in &self.info[n].rates {
                by_key.entry(r.key).or_insert_with(|| r.clone());
            }
            cur = self.nodes[n].parent;
        }
        RateKey::ALL.iter().filter_map(|k| by_key.remove(k)).collect()
    }

    /// E510: `prefix`, `auth`, atau `rate` tanpa endpoint yang cocok di bawahnya.
    pub(in crate::analyze) fn check_endpoint_defaults(&mut self, i: usize) {
        let endpoints: Vec<usize> = self
            .descendants(i)
            .into_iter()
            .filter(|&d| self.kind(d) == Kind::Endpoint)
            .collect();
        let http = endpoints
            .iter()
            .any(|&e| matches!(self.info[e].protocol, Some(Proto::Http { .. })));
        let callable = endpoints
            .iter()
            .any(|&e| !matches!(self.info[e].protocol, Some(Proto::Event { .. }) | None));
        if let Some((_, span)) = &self.info[i].prefix
            && !http
        {
            let span = *span;
            self.error(
                "E510",
                span,
                tr(
                    "`prefix` only matters when there's an HTTP endpoint below this element",
                    "`prefix` hanya berguna kalau ada endpoint HTTP di bawah elemen ini",
                ),
            );
        }
        if let Some((_, span)) = &self.info[i].auth
            && !callable
        {
            let span = *span;
            self.error(
                "E510",
                span,
                tr(
                    "`auth` only matters when there's an HTTP, gRPC, or GraphQL endpoint below this element",
                    "`auth` hanya berguna kalau ada endpoint HTTP, gRPC, atau GraphQL di bawah elemen ini",
                ),
            );
        }
        if let Some((_, span)) = self.info[i].rates.first()
            && !callable
        {
            let span = *span;
            self.error(
                "E510",
                span,
                tr(
                    "`rate` only matters when there's an HTTP, gRPC, or GraphQL endpoint below this element",
                    "`rate` hanya berguna kalau ada endpoint HTTP, gRPC, atau GraphQL di bawah elemen ini",
                ),
            );
        }
    }

    /// `prefix` dari semua leluhur, dari luar ke dalam.
    pub(crate) fn prefixes(&self, idx: usize) -> Vec<String> {
        let mut out = Vec::new();
        let mut cur = self.nodes[idx].parent;
        while let Some(i) = cur {
            if let Some((p, _)) = &self.info[i].prefix {
                out.push(p.clone());
            }
            cur = self.nodes[i].parent;
        }
        out.reverse();
        out
    }

    /// E503: setiap `{name}` di path penuh punya tepat satu `param`, dan sebaliknya.
    pub(in crate::analyze) fn check_placeholders(&mut self, i: usize) {
        let Some(Proto::Http { path, span, .. }) = &self.info[i].protocol else {
            return;
        };
        let (path, span) = (path.clone(), *span);
        let mut placeholders: Vec<String> = Vec::new();
        for prefix in self.prefixes(i) {
            placeholders.extend(literal::http_path(&prefix).unwrap_or_default());
        }
        placeholders.extend(literal::http_path(&path).unwrap_or_default());
        let params: Vec<(String, Span)> = self.info[i]
            .members
            .iter()
            .filter_map(|m| {
                if let Mem::Param { id, span, .. } = m {
                    Some((id.clone(), *span))
                } else {
                    None
                }
            })
            .collect();
        let mut seen: Vec<&str> = Vec::new();
        for ph in &placeholders {
            if seen.contains(&ph.as_str()) {
                self.error(
                    "E503",
                    span,
                    tr(
                        format!("`{{{ph}}}` appears more than once in the full path"),
                        format!("`{{{ph}}}` muncul lebih dari sekali di path penuh"),
                    ),
                );
            }
            seen.push(ph);
            if !params.iter().any(|(p, _)| p == ph) {
                self.error(
                    "E503",
                    span,
                    tr(
                        format!("`{{{ph}}}` in the path needs `param {ph}: <type>;`"),
                        format!("`{{{ph}}}` di path butuh `param {ph}: <tipe>;`"),
                    ),
                );
            }
        }
        for (p, pspan) in &params {
            if !placeholders.contains(p) {
                self.error(
                    "E503",
                    *pspan,
                    tr(
                        format!("`param {p}` has no `{{{p}}}` in the full path"),
                        format!("`param {p}` tidak punya `{{{p}}}` di path penuh"),
                    ),
                );
            }
        }
    }
}
