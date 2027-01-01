use dim::model::{LintLevel, Model};
use std::process::ExitCode;

pub fn view_members(model: &Model, id: &str) -> Result<Vec<String>, String> {
    model.view_members(id).ok_or_else(|| format!("unknown view `{id}`"))
}

pub fn lint(
    model: &Model,
    refs: &[dim::Reference],
    strict: bool,
    json: bool,
    out: &mut impl std::io::Write,
) -> std::io::Result<ExitCode> {
    let mut failed = false;
    let mut findings = Vec::new();
    for finding in dim::lint::lint(model, refs) {
        let error = finding.level == LintLevel::Error;
        failed |= strict || error;
        let severity = if error { "error" } else { "warning" };
        if json {
            findings.push(serde_json::json!({
                "code": finding.code, "id": finding.id, "severity": severity, "message": finding.message,
                "location": finding.location, "cycle": finding.cycle,
            }));
            continue;
        }
        let location = finding
            .location
            .map(|s| format!("{}:{}:{}: ", s.file, s.line, s.col))
            .unwrap_or_default();
        eprintln!(
            "{location}{severity}[{}] {}: {}",
            finding.code, finding.id, finding.message
        );
        if !finding.cycle.is_empty() {
            eprintln!("  {}", finding.cycle.join(" -> "));
        }
    }
    if json {
        crate::report::write(
            out,
            "lint",
            serde_json::json!({"diagnostics": [], "findings": findings, "strict": strict}),
        )?;
    }
    Ok(if failed { ExitCode::FAILURE } else { ExitCode::SUCCESS })
}
