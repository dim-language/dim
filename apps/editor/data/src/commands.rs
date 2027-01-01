//! Decode Exact's positional wire arguments here, before applying a typed command.
use super::{arg, persistence::storage, refusal, reply, DimEditor, Kind};
use dim::{edit::EditCommand, i18n::Localized, model::Op};
use exact_runner::{Answer, DataError, Value};
use serde_json::json;

fn decode<'a>(op: &str, [a, b, c, d]: [&'a str; 4]) -> Result<EditCommand<'a>, Localized> {
    Ok(match op {
        "add" => EditCommand::Add {
            parent: (!a.is_empty()).then_some(a),
            kind: b,
            name: c,
        },
        "rename" => EditCommand::Rename { id: a, name: b },
        "move" => EditCommand::Move { id: a, target: b },
        "delete" => EditCommand::Delete { id: a },
        "relate" => EditCommand::Relate {
            from: a,
            to: b,
            op: Op::parse(c).ok_or_else(|| {
                Localized::new(
                    format!("Unknown operation: {c}."),
                    format!("Operasi {c} tidak dikenal."),
                )
            })?,
            label: d,
        },
        "relabel" => EditCommand::Relabel { relation: a, label: b },
        "unrelate" => EditCommand::Unrelate { relation: a },
        _ => {
            return Err(Localized::new(
                format!("Unknown edit: {op}."),
                format!("Edit {op} tidak dikenal."),
            ));
        }
    })
}

impl DimEditor {
    /// The mutations: each changes the project in memory, then writes what it must.
    pub(super) fn mutate(&mut self, source: &str, args: &[Value]) -> Result<Answer, DataError> {
        Ok(match source {
            "putText" => {
                let (name, text) = (arg(source, args, 0)?, arg(source, args, 1)?);
                if !self.project.put_text(name, text) {
                    return Ok(Answer::Now(refusal(Localized::new(
                        "This file no longer exists.",
                        "File itu sudah tidak ada.",
                    ))));
                }
                let path = self.project.path(name);
                Answer::Later(storage("fs.atomicWriteFile", json!({ "path": path, "text": text })))
            }
            "formatFile" => {
                let name = arg(source, args, 0)?;
                let automatic = arg(source, args, 1)? == "auto";
                let Some(file) = self.project.files.get(name) else {
                    return Ok(Answer::Now(refusal(Localized::new(
                        "This file no longer exists.",
                        "File itu sudah tidak ada.",
                    ))));
                };
                match dim::format::format(&file.text) {
                    Ok(text) if text != file.text => {
                        self.project.rewrite(
                            Localized::new(format!("Format {name}"), format!("Rapikan {name}")),
                            vec![(name.to_string(), text)],
                        );
                        self.sync(source, vec![], "")
                    }
                    Err(_) if !automatic => Answer::Now(refusal(Localized::new(
                        "Fix the syntax errors before formatting.",
                        "Perbaiki kesalahan sintaks sebelum merapikan kode.",
                    ))),
                    _ => Answer::Now(reply(true, "")),
                }
            }
            "addFile" => {
                let name = self.project.add_file();
                self.sync(source, vec![], &name)
            }
            "loadExample" => {
                if self.project.kind != Kind::Local {
                    return Ok(Answer::Now(refusal(Localized::new(
                        "Only the local project can load the example.",
                        "Hanya proyek lokal yang bisa memuat contoh.",
                    ))));
                }
                let gone = self.project.load_example();
                self.compilation.clear();
                self.sync(source, gone, "")
            }
            "renameFile" => {
                let (old, raw) = (arg(source, args, 0)?, arg(source, args, 1)?);
                let new = match self.project.check_name(raw, old) {
                    Ok(new) => new,
                    Err(e) => return Ok(Answer::Now(refusal(e))),
                };
                if new == old || !self.project.files.contains_key(old) {
                    return Ok(Answer::Now(reply(true, "")));
                }
                let on_disk = self.project.files[old].disk.is_some();
                self.project.rename(old, &new);
                self.sync(source, if on_disk { vec![old.to_string()] } else { vec![] }, "")
            }
            "deleteFile" => {
                let name = arg(source, args, 0)?;
                if name == self.project.entry {
                    return Ok(Answer::Now(refusal(Localized::new(
                        "The main file cannot be deleted.",
                        "File utama tidak bisa dihapus.",
                    ))));
                }
                let on_disk = self.project.files.get(name).is_some_and(|f| f.disk.is_some());
                self.project.remove(name);
                self.sync(source, if on_disk { vec![name.to_string()] } else { vec![] }, "")
            }
            "undoLast" | "redoLast" => {
                let restored = match source {
                    "undoLast" => self.project.undo(),
                    _ => self.project.redo(),
                };
                match restored {
                    Ok(r) => self.sync(source, r.gone, ""),
                    Err(e) => Answer::Now(refusal(e)),
                }
            }
            "forgetUndo" => {
                self.project.notice = false;
                self.rev += 1;
                Answer::Now(reply(true, ""))
            }
            // An edit on the map: `op` and four arguments. The reply's message is the element to show.
            "editMap" => {
                let op = arg(source, args, 0)?;
                let rest = [
                    arg(source, args, 1)?,
                    arg(source, args, 2)?,
                    arg(source, args, 3)?,
                    arg(source, args, 4)?,
                ];
                match decode(op, rest).and_then(|cmd| self.compilation.apply(&mut self.project, cmd)) {
                    Ok((true, focus)) => self.sync(source, vec![], &focus),
                    Ok((_, focus)) => {
                        self.rev += 1;
                        Answer::Now(reply(true, &focus))
                    }
                    Err(e) => Answer::Now(refusal(e)),
                }
            }
            "setEntry" => {
                let name = arg(source, args, 0)?;
                if self.project.files.contains_key(name) {
                    self.project.entry = name.to_string();
                    self.compilation.clear();
                }
                self.rev += 1;
                Answer::Now(reply(true, ""))
            }
            _ => return Err(DataError::UnknownSource(source.into())),
        })
    }
}

pub(super) const MUTATIONS: [&str; 11] = [
    "putText",
    "formatFile",
    "addFile",
    "loadExample",
    "renameFile",
    "deleteFile",
    "undoLast",
    "redoLast",
    "forgetUndo",
    "editMap",
    "setEntry",
];
