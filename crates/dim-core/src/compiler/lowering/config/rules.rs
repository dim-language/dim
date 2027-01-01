//! `dim.config` (SPEC §5): deklarasi `tech`, `tag`, `scope`, `root`, `lint`, dan `style`.

use crate::i18n::tr;
use std::collections::{BTreeMap, HashMap};

use crate::ast::{Decl, DeclKind, Ident, Kind, Stmt, Text};
use crate::compiler::lowering::article;
use crate::compiler::lowering::values::{check_id, err, ident, one_text, one_word, text, word};
use crate::diag::{Diagnostic, Span};
use crate::literal;
use crate::model::{Background, Config, ContainerRole, Icon, InfraRole, Root, Scope, Style, StyleSelector, Tag, Tech};

/// Hasil membaca `dim.config`.
#[derive(Default)]
pub(crate) struct Project {
    pub config: Config,
    /// Lokasi setiap deklarasi, per `<jenis>.<id>`.
    pub spans: BTreeMap<String, Span>,
    /// Ada `dim.config` yang terbaca. Tanpa config, rujukan tidak dilaporkan lagi (E101 sudah cukup).
    pub loaded: bool,
}

impl Project {
    pub fn has_tech(&self, id: &str) -> bool {
        !self.loaded || self.config.techs.iter().any(|t| t.id == id)
    }

    pub fn has_tag(&self, id: &str) -> bool {
        !self.loaded || self.config.tags.iter().any(|t| t.id == id)
    }

    pub fn has_scope(&self, id: &str) -> bool {
        !self.loaded || self.config.scopes.iter().any(|t| t.id == id)
    }

    pub fn has_root(&self, id: &str) -> bool {
        !self.loaded || self.config.roots.iter().any(|t| t.id == id)
    }
}

/// Baca statement `dim.config`. Statement selain versi dan deklarasi adalah E102.
pub(crate) fn read(stmts: &[Stmt], diags: &mut Vec<Diagnostic>) -> Project {
    let mut r = Reader {
        project: Project {
            loaded: true,
            ..Project::default()
        },
        diags,
        ids: HashMap::new(),
    };
    for stmt in stmts {
        match stmt {
            Stmt::Version(..) => {}
            Stmt::Decl(d) => r.decl(d),
            Stmt::Prop(p) if p.key.name == "lint" => {
                if let [crate::ast::Value::Text(code), level] = p.values.as_slice()
                    && crate::model::LINT_CODES.contains(&code.value.as_str())
                    && let Some(level) = level.word().and_then(crate::model::LintLevel::parse)
                    && p.block.is_none()
                {
                    if r.project.config.lint.insert(code.value.clone(), level).is_some() {
                        err(
                            r.diags,
                            "E103",
                            p.span,
                            tr("duplicate lint setting", "pengaturan lint duplikat"),
                        );
                    }
                    r.project.spans.insert(format!("lint.{}", code.value), p.span);
                } else {
                    err(
                        r.diags,
                        "E108",
                        p.span,
                        tr(
                            "expected lint \"W001\" off|warn|error (W001–W008)",
                            "tulis lint \"W001\" off|warn|error (W001–W008)",
                        ),
                    );
                }
            }
            other => err(
                r.diags,
                "E102",
                other.span(),
                tr(
                    "`dim.config` holds only `dim`, `tech`, `tag`, `scope`, `root`, `lint`, and `style`",
                    "`dim.config` hanya berisi `dim`, `tech`, `tag`, `scope`, `root`, dan `style`",
                ),
            ),
        }
    }
    r.project
}

struct Reader<'d> {
    project: Project,
    diags: &'d mut Vec<Diagnostic>,
    /// Id per jenis deklarasi, untuk E103.
    ids: HashMap<(&'static str, String), Span>,
}

/// Properti di dalam blok deklarasi.
struct Body<'a> {
    props: Vec<&'a crate::ast::Prop>,
}

impl Reader<'_> {
    fn decl(&mut self, d: &Decl) {
        match d.kind {
            DeclKind::Tech => self.tech(d),
            DeclKind::Tag => self.tag(d),
            DeclKind::Scope => self.scope(d),
            DeclKind::Root => self.root(d),
            DeclKind::Style => self.style(d),
        }
    }

    /// `<id> "<name>"` atau `<id> "<value>"`.
    fn id_and_text<'a>(&mut self, d: &'a Decl, what: &str) -> Option<(Ident, &'a Text)> {
        match d.head.as_slice() {
            [id, name] if word(id).is_some() && text(name).is_some() => {
                let id = ident(id)?;
                check_id(&id.name, id.span, self.diags).then_some((id, text(name)?))
            }
            _ => {
                let kind = d.kind.as_str();
                err(
                    self.diags,
                    "E207",
                    d.span,
                    tr(
                        format!(
                            "write `{kind} <id> \"<{}>\"`",
                            crate::compiler::lowering::values::en_word(what)
                        ),
                        format!("tulis `{kind} <id> \"<{what}>\"`"),
                    ),
                );
                None
            }
        }
    }

    fn unique(&mut self, kind: &'static str, id: &Ident) -> bool {
        if self.ids.contains_key(&(kind, id.name.clone())) {
            err(
                self.diags,
                "E103",
                id.span,
                tr(
                    format!("`{kind} {}` is already declared", id.name),
                    format!("`{kind} {}` sudah dideklarasikan", id.name),
                ),
            );
            return false;
        }
        self.ids.insert((kind, id.name.clone()), id.span);
        self.project.spans.insert(format!("{kind}.{}", id.name), id.span);
        true
    }

    /// Properti blok deklarasi; yang tidak dikenal adalah E204, yang ganda E206.
    fn body<'a>(&mut self, d: &'a Decl, allowed: &[&str]) -> Body<'a> {
        let mut props: Vec<&crate::ast::Prop> = Vec::new();
        let Some(block) = &d.body else { return Body { props } };
        for stmt in &block.stmts {
            let Stmt::Prop(p) = stmt else {
                err(
                    self.diags,
                    "E102",
                    stmt.span(),
                    tr(
                        format!(
                            "{} `{}` block holds only properties",
                            article(d.kind.as_str()),
                            d.kind.as_str()
                        ),
                        format!("blok `{}` hanya berisi properti", d.kind.as_str()),
                    ),
                );
                continue;
            };
            if !allowed.contains(&p.key.name.as_str()) {
                let list = allowed.iter().map(|a| format!("`{a}`")).collect::<Vec<_>>().join(", ");
                let (key, kind) = (&p.key.name, d.kind.as_str());
                let msg = tr(
                    format!("`{key}` doesn't apply to `{kind}`; these do: {list}"),
                    format!("`{key}` tidak berlaku di `{kind}`; yang berlaku: {list}"),
                );
                err(self.diags, "E204", p.key.span, msg);
                continue;
            }
            if props.iter().any(|q| q.key.name == p.key.name) {
                err(
                    self.diags,
                    "E206",
                    p.key.span,
                    tr(
                        format!("`{}` is written more than once", p.key.name),
                        format!("`{}` ditulis lebih dari sekali", p.key.name),
                    ),
                );
                continue;
            }
            props.push(p);
        }
        Body { props }
    }

    fn checked_text(&mut self, body: &Body, key: &str, check: fn(&str) -> literal::Check) -> Option<String> {
        let p = body.props.iter().find(|p| p.key.name == key)?;
        let t = one_text(p, self.diags)?;
        if key == "description" {
            return Some(t.value.clone());
        }
        match check(&t.value) {
            Ok(()) => Some(t.value.clone()),
            Err(e) => {
                err(
                    self.diags,
                    "E007",
                    t.span,
                    tr(
                        format!("`{}` isn't {}", t.value, e.en),
                        format!("`{}` bukan {}", t.value, e.id),
                    ),
                );
                None
            }
        }
    }

    fn tech(&mut self, d: &Decl) {
        let Some((id, name)) = self.id_and_text(d, "nama") else {
            return;
        };
        let body = self.body(d, &["version", "url", "description"]);
        let version = self.checked_text(&body, "version", literal::version);
        let url = self.checked_text(&body, "url", literal::url);
        let description = self.checked_text(&body, "description", |_| Ok(()));
        if self.unique("tech", &id) {
            self.project.config.techs.push(Tech {
                id: id.name,
                name: name.value.clone(),
                version,
                url,
                description,
            });
        }
    }

    fn tag(&mut self, d: &Decl) {
        let Some((id, name)) = self.id_and_text(d, "nama") else {
            return;
        };
        let body = self.body(d, &["description"]);
        let description = self.checked_text(&body, "description", |_| Ok(()));
        if self.unique("tag", &id) {
            self.project.config.tags.push(Tag {
                id: id.name,
                name: name.value.clone(),
                description,
            });
        }
    }

    fn scope(&mut self, d: &Decl) {
        let Some((id, value)) = self.id_and_text(d, "nilai") else {
            return;
        };
        self.body(d, &[]);
        if let Err(e) = literal::scope_value(&value.value) {
            err(
                self.diags,
                "E007",
                value.span,
                tr(
                    format!("`{}` isn't {}", value.value, e.en),
                    format!("`{}` bukan {}", value.value, e.id),
                ),
            );
            return;
        }
        if self.project.config.scopes.iter().any(|s| s.value == value.value) {
            err(
                self.diags,
                "E103",
                value.span,
                tr(
                    format!("scope value `{}` is already declared", value.value),
                    format!("nilai scope `{}` sudah dideklarasikan", value.value),
                ),
            );
            return;
        }
        if self.unique("scope", &id) {
            self.project.config.scopes.push(Scope {
                id: id.name,
                value: value.value.clone(),
            });
        }
    }

    fn root(&mut self, d: &Decl) {
        let id = match d.head.as_slice() {
            [id] if word(id).is_some() => ident(id).filter(|i| check_id(&i.name, i.span, self.diags)),
            _ => {
                err(
                    self.diags,
                    "E207",
                    d.span,
                    tr(
                        "write `root <id> { repo \"<url>\"; branch \"<branch>\"; }`",
                        "tulis `root <id> { repo \"<url>\"; branch \"<branch>\"; }`",
                    ),
                );
                None
            }
        };
        let Some(id) = id else { return };
        let body = self.body(d, &["repo", "branch"]);
        let has = |k: &str| body.props.iter().any(|p| p.key.name == k);
        let (has_repo, has_branch) = (has("repo"), has("branch"));
        let repo = self.checked_text(&body, "repo", literal::url);
        let branch = self.checked_text(&body, "branch", literal::branch);
        if !has_repo || !has_branch {
            let missing = if has_repo { "branch" } else { "repo" };
            err(
                self.diags,
                "E106",
                id.span,
                tr(
                    format!("`root {}` needs `{missing}`", id.name),
                    format!("`root {}` butuh `{missing}`", id.name),
                ),
            );
        }
        if self.unique("root", &id)
            && let (Some(repo), Some(branch)) = (repo, branch)
        {
            self.project.config.roots.push(Root {
                id: id.name,
                repo,
                branch,
            });
        }
    }

    fn style(&mut self, d: &Decl) {
        let (Some((sel_kind, sel_span)), Some((value, value_span))) =
            (d.head.first().and_then(word), d.head.get(1).and_then(word))
        else {
            err(
                self.diags,
                "E207",
                d.span,
                tr(
                    "write `style kind|role|tag <value> { … }`",
                    "tulis `style kind|role|tag <nilai> { … }`",
                ),
            );
            return;
        };
        if d.head.len() != 2 {
            err(
                self.diags,
                "E207",
                d.span,
                tr(
                    "write `style kind|role|tag <value> { … }`",
                    "tulis `style kind|role|tag <nilai> { … }`",
                ),
            );
            return;
        }
        let selector = match sel_kind {
            "kind" if Kind::styleable(value).is_some() => StyleSelector::Kind(value.into()),
            "role" if ContainerRole::parse(value).is_some() || InfraRole::parse(value).is_some() => {
                StyleSelector::Role(value.into())
            }
            "tag" => {
                if !self.project.config.tags.iter().any(|t| t.id == value) {
                    err(
                        self.diags,
                        "E104",
                        value_span,
                        tr(
                            format!("tag `{value}` isn't declared"),
                            format!("tag `{value}` tidak dideklarasikan"),
                        ),
                    );
                    return;
                }
                StyleSelector::Tag(value.into())
            }
            "kind" | "role" => {
                err(
                    self.diags,
                    "E105",
                    value_span,
                    tr(
                        format!("`{value}` isn't a known {sel_kind}"),
                        format!("`{value}` bukan {sel_kind} yang dikenal"),
                    ),
                );
                return;
            }
            other => {
                err(
                    self.diags,
                    "E105",
                    sel_span,
                    tr(
                        format!("unknown style selector `{other}`; use `kind`, `role`, or `tag`"),
                        format!("selector style `{other}` tidak dikenal; pakai `kind`, `role`, atau `tag`"),
                    ),
                );
                return;
            }
        };
        let body = self.body(d, &["icon", "background"]);
        let mut style = Style {
            selector,
            icon: None,
            background: None,
        };
        for p in &body.props {
            let Some((w, span)) = one_word(p, self.diags, "nama") else {
                continue;
            };
            if p.key.name == "icon" {
                match Icon::parse(w) {
                    Some(i) => style.icon = Some(i),
                    None => err(
                        self.diags,
                        "E105",
                        span,
                        tr(format!("unknown icon `{w}`"), format!("ikon `{w}` tidak dikenal")),
                    ),
                }
            } else {
                match Background::parse(w) {
                    Some(b) => style.background = Some(b),
                    None => err(
                        self.diags,
                        "E105",
                        span,
                        tr(
                            format!("unknown palette token `{w}`"),
                            format!("token palet `{w}` tidak dikenal"),
                        ),
                    ),
                }
            }
        }
        if body.props.is_empty() {
            err(
                self.diags,
                "E105",
                d.span,
                tr(
                    "a style must set at least one property (`icon` or `background`)",
                    "style harus mengatur minimal satu properti (`icon` atau `background`)",
                ),
            );
            return;
        }
        let key = format!("style.{sel_kind}.{value}");
        if self.project.spans.contains_key(&key) {
            err(
                self.diags,
                "E105",
                d.span,
                tr(
                    format!("selector `{sel_kind} {value}` already has a style"),
                    format!("selector `{sel_kind} {value}` sudah punya style"),
                ),
            );
            return;
        }
        self.project.spans.insert(key, d.span);
        self.project.config.styles.push(style);
    }
}
