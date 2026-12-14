use dim::{
    Output,
    ast::{self, Stmt},
    diag::Span,
    lexer::{self, Tok},
    load::MemLoader,
    model::VERSION,
    parser, vocab,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn position(text: &str, byte: usize) -> Value {
    let prefix = &text[..text.floor_char_boundary(byte.min(text.len()))];
    let line = prefix.bytes().filter(|b| *b == b'\n').count();
    let character = prefix.rsplit('\n').next().unwrap().encode_utf16().count();
    json!({"line":line,"character":character})
}

pub fn range(text: &str, start: usize, end: usize) -> Value {
    json!({"start":position(text,start),"end":position(text,end)})
}

fn offset(text: &str, pos: &Value) -> Option<usize> {
    let line = pos["line"].as_u64()? as usize;
    let start = if line == 0 {
        0
    } else {
        text.match_indices('\n').nth(line - 1)?.0 + 1
    };
    let mut remaining = pos["character"].as_u64()? as usize;
    let mut byte = start;
    for c in text[start..].chars() {
        if remaining == 0 || matches!(c, '\r' | '\n') {
            break;
        }
        remaining = remaining.checked_sub(c.len_utf16())?;
        byte += c.len_utf8();
    }
    Some(byte)
}

struct Symbol {
    target: String,
    span: Span,
    declaration: Option<String>,
}

pub struct Index {
    pub out: Output,
    pub uris: Vec<String>,
    symbols: Vec<Symbol>,
}

impl Index {
    pub fn new(out: Output, uris: Vec<String>) -> Self {
        let mut index = Self {
            out,
            uris,
            symbols: vec![],
        };
        for file in 0..index.out.files.len() {
            let source = &index.out.files[file];
            let mut errors = vec![];
            let tokens = lexer::lex(file as u32, &source.text, &mut errors);
            index.declarations(&parser::parse(tokens, &mut errors), "");
        }
        // Align the written segments with the suffix of the resolved absolute path.
        // Lexing avoids counting dots in comments or editing the "this" prefix.
        for r in &index.out.references {
            let text = &index.out.files[r.span.file as usize].text[r.span.start..r.span.end];
            let mut target = r.target.as_str();
            for token in lexer::lex(r.span.file, text, &mut vec![]).into_iter().rev() {
                let Tok::Ident(name) = token.tok else { continue };
                let (parent, leaf) = target.rsplit_once('.').unwrap_or(("", target));
                if name != leaf {
                    break;
                }
                index.symbols.push(Symbol {
                    target: target.into(),
                    declaration: None,
                    span: Span::new(
                        r.span.file,
                        r.span.start + token.span.start,
                        r.span.start + token.span.end,
                    ),
                });
                target = parent;
            }
        }
        index
    }

    fn declarations(&mut self, stmts: &[Stmt], scope: &str) {
        for stmt in stmts {
            let child = match stmt {
                Stmt::Element(e) => {
                    let target = if scope.is_empty() {
                        e.id.name.clone()
                    } else {
                        format!("{scope}.{}", e.id.name)
                    };
                    let label = e.name.as_ref().map(|s| format!(" \"{}\"", s.value)).unwrap_or_default();
                    self.symbols.push(Symbol {
                        target: target.clone(),
                        span: e.id.span,
                        declaration: Some(format!("{} {target}{label}", e.kind.as_str())),
                    });
                    target
                }
                Stmt::Extend { target, .. } => {
                    let Some(reference) = self.out.references.iter().find(|r| r.span == target.span) else {
                        continue;
                    };
                    reference.target.clone()
                }
                _ => continue,
            };
            if let Some(block) = stmt.block() {
                self.declarations(&block.stmts, &child);
            }
        }
    }

    fn location(&self, span: Span) -> Value {
        let i = span.file as usize;
        json!({"uri":self.uris[i],"range":range(&self.out.files[i].text,span.start,span.end)})
    }

    fn completion(&self, prefix: &str) -> Value {
        let path = prefix
            .rsplit(|c: char| !c.is_ascii_alphanumeric() && c != '.')
            .next()
            .unwrap();
        let parent = path.rsplit_once('.').map(|(p, _)| p);
        let mut items = BTreeMap::new();
        if parent.is_none() {
            for (words, kind) in [
                (vocab::kinds(), 14),
                (vocab::statement_keywords(), 14),
                (vocab::attributes(), 10),
                (vocab::types(), 7),
                (vocab::values(), 12),
            ] {
                for label in words {
                    items.insert(label, json!({"label":label,"kind":kind}));
                }
            }
        }
        for symbol in &self.symbols {
            let Some(detail) = &symbol.declaration else { continue };
            let label = match parent {
                None => symbol.target.as_str(),
                Some(p) => {
                    let Some((scope, leaf)) = symbol.target.rsplit_once('.') else {
                        continue;
                    };
                    if scope != p && !scope.ends_with(&format!(".{p}")) {
                        continue;
                    }
                    leaf
                }
            };
            items.insert(label, json!({"label":label,"detail":detail,"kind":6}));
        }
        Value::Array(items.into_values().collect())
    }

    fn rename(&self, target: &str, name: &str) -> Result<Value, (i32, &'static str)> {
        if !ast::is_camel_case(name) || ast::is_reserved(name) {
            return Err((-32602, "Use a non-reserved camelCase identifier"));
        }
        if self.out.has_errors() {
            return Err((-32602, "Resolve project errors before renaming"));
        }
        let mut loader = MemLoader::default();
        let mut changes = BTreeMap::new();
        for (i, file) in self.out.files.iter().enumerate() {
            let mut spans: Vec<_> = self
                .symbols
                .iter()
                .filter(|s| s.span.file as usize == i && s.target == target)
                .map(|s| s.span)
                .collect();
            spans.sort_by_key(|s| std::cmp::Reverse(s.start));
            spans.dedup();
            let mut text = file.text.clone();
            let mut edits = vec![];
            for s in spans {
                edits.push(json!({"range":range(&file.text,s.start,s.end),"newText":name}));
                text.replace_range(s.start..s.end, name);
            }
            if !edits.is_empty() {
                changes.insert(&self.uris[i], edits);
            }
            loader.files.insert(file.name.clone(), text);
        }
        let after = loader
            .compile(&self.out.files[0].name)
            .map_err(|_| (-32602, "Cannot validate rename"))?;
        let new_path = target
            .rsplit_once('.')
            .map_or_else(|| name.to_owned(), |(parent, _)| format!("{parent}.{name}"));
        let expected = self.out.references.iter().map(|r| match r.target.strip_prefix(target) {
            Some(suffix) if suffix.is_empty() || suffix.starts_with('.') => format!("{new_path}{suffix}"),
            _ => r.target.clone(),
        });
        if after.has_errors() || !expected.eq(after.references.into_iter().map(|r| r.target)) {
            return Err((
                -32602,
                "Rename would invalidate the project or change reference resolution",
            ));
        }
        Ok(json!({"changes":changes}))
    }

    pub fn request(&self, method: &str, file: u32, p: &Value) -> Result<Value, (i32, &'static str)> {
        let source = &self.out.files[file as usize];
        let text = &source.text;
        match method {
            "textDocument/formatting" => {
                let formatted = dim::format_file(&source.name, text);
                return Ok(match formatted.text {
                    Some(new) if new != *text => json!([{"range":range(text,0,text.len()),"newText":new}]),
                    _ => json!([]),
                });
            }
            "textDocument/codeAction" => return Ok(version_fixes(text, &self.uris[file as usize], p)),
            "textDocument/completion"
            | "textDocument/definition"
            | "textDocument/references"
            | "textDocument/rename"
            | "textDocument/prepareRename"
            | "textDocument/hover" => {}
            _ => return Err((-32601, "Unknown method")),
        }
        let byte = offset(text, &p["position"]).ok_or((-32602, "Invalid position"))?;
        if method == "textDocument/completion" {
            return Ok(self.completion(&text[..byte]));
        }
        let Some(hit) = self
            .symbols
            .iter()
            .find(|s| s.span.file == file && (s.span.start..=s.span.end).contains(&byte))
        else {
            return Ok(Value::Null);
        };
        let matches = self.symbols.iter().filter(|s| s.target == hit.target);
        let Some(def) = matches.clone().find(|s| s.declaration.is_some()) else {
            return Ok(Value::Null);
        };
        Ok(match method {
            "textDocument/definition" => self.location(def.span),
            "textDocument/hover" => json!({"contents":{"kind":"plaintext","value":def.declaration},
                "range":range(text,hit.span.start,hit.span.end)}),
            "textDocument/references" => {
                let include = p["context"]["includeDeclaration"] == true;
                Value::Array(
                    matches
                        .filter(|s| include || s.declaration.is_none())
                        .map(|s| self.location(s.span))
                        .collect(),
                )
            }
            "textDocument/prepareRename" if !self.out.has_errors() => range(text, hit.span.start, hit.span.end),
            "textDocument/rename" => return self.rename(&hit.target, p["newName"].as_str().unwrap_or_default()),
            _ => Value::Null,
        })
    }
}

fn version_fixes(text: &str, uri: &str, p: &Value) -> Value {
    let mut actions = vec![];
    let mut errors = vec![];
    let stmts = parser::parse(lexer::lex(0, text, &mut errors), &mut errors);
    for d in p["context"]["diagnostics"].as_array().into_iter().flatten() {
        if d["code"] != "E006" || d["source"] != "dim" {
            continue;
        }
        let at = offset(text, &d["range"]["start"]);
        let (title, edit) = match stmts.first() {
            Some(Stmt::Version(v, _)) if v.value != VERSION && at == Some(v.span.start) => (
                "Update Dim version",
                json!({"range":range(text,v.span.start,v.span.end),"newText":format!("\"{VERSION}\"")}),
            ),
            _ if !stmts.iter().any(|s| matches!(s, Stmt::Version(..))) => (
                "Add Dim version",
                json!({"range":range(text,0,0),"newText":format!("dim \"{VERSION}\";\n")}),
            ),
            _ => continue,
        };
        actions.push(json!({"title":title,"kind":"quickfix","diagnostics":[d],"edit":{"changes":{(uri):[edit]}}}));
    }
    Value::Array(actions)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_positions_handle_surrogate_pairs_and_crlf() {
        let text = "a\r\n😀éx\n";
        let pos = json!({"line":1,"character":3});
        assert_eq!(position(text, 9), pos);
        assert_eq!(offset(text, &pos), Some(9));
        assert_eq!(offset(text, &json!({"line":1,"character":1})), None);
        assert_eq!(position(text, text.len()), json!({"line":2,"character":0}));
    }

    #[test]
    fn outdated_version_replaces_only_the_literal() {
        let text = "dim \"0.1\";";
        let p = json!({"context":{"diagnostics":[{"code":"E006","source":"dim","range":range(text,4,9)}]}});
        let fixes = version_fixes(text, "file:///x.dim", &p);
        assert_eq!(
            fixes[0]["edit"]["changes"]["file:///x.dim"][0],
            json!({"range":range(text,4,9),"newText":format!("\"{VERSION}\"")})
        );
    }
}
