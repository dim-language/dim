//! Stable CI envelopes. Only a completed analysis produces a report.
use serde_json::{Value, json};
use std::io::{self, Write};

pub fn write(out: &mut impl Write, command: &str, mut fields: Value) -> io::Result<()> {
    fields["schemaVersion"] = json!(1);
    fields["command"] = json!(command);
    serde_json::to_writer(&mut *out, &fields)?;
    writeln!(out)
}

pub fn diagnostics(output: &dim::Output) -> Vec<Value> {
    output
        .diagnostics
        .iter()
        .map(|d| {
            let file = &output.files[d.span.file as usize];
            let (line, col) = file.line_col(d.span.start);
            let (end_line, end_col) = file.line_col(d.span.end);
            let mut item = json!({
                "code": d.code, "severity": "error", "message": d.message,
                "location": {"file": file.name, "line": line, "col": col, "endLine": end_line, "endCol": end_col},
            });
            if let Some(v) = &d.violation {
                item["ruleId"] = json!(v.rule);
                item["relationId"] = json!(v.relation);
                item["relationLocation"] = json!(v.location);
                item["cycle"] = json!(v.cycle);
            }
            item
        })
        .collect()
}

/// Check and lint use status 1 for invalid models. Diff retains its status 2.
type Compilation = Result<(dim::model::Model, std::path::PathBuf, Vec<dim::Reference>), std::process::ExitCode>;

pub fn compile(path: &str, command: &str, json: bool, out: &mut impl Write) -> io::Result<Compilation> {
    let (output, dir) = match crate::project::compile_output(path) {
        Ok(result) => result,
        Err(code) => return Ok(Err(code)),
    };
    if json && output.has_errors() {
        let mut fields = json!({"diagnostics": diagnostics(&output)});
        if command == "lint" {
            fields["findings"] = json!([]);
        } else {
            fields["drift"] = Value::Null;
        }
        write(out, command, fields)?;
        return Ok(Err(std::process::ExitCode::FAILURE));
    }
    Ok(crate::project::compiled(output, dir))
}
