//! Convert compiler positions and map items to Exact shapes.
use super::{
    shapes::{CodeLine, CodeRun, Compiled, Diag, Environment, Flow, MapBox, MapEdge, MapRect, Place},
    view,
};
use dim::model::SourceSpan;

/// Where the SDK says something is written, as the UTF-16 range the code field selects.
pub(super) fn place(out: &dim::Output, span: Option<&SourceSpan>) -> Place {
    let Some(span) = span else { return no_place() };
    let text = out
        .files
        .iter()
        .find(|f| f.name == span.file)
        .map(|f| f.text.as_str())
        .unwrap_or("");
    Place {
        file: span.file.clone(),
        line: span.line as f64,
        start: view::utf16_line_col(text, span.line, span.col),
        end: view::utf16_line_col(text, span.end_line, span.end_col),
    }
}

pub(super) fn no_place() -> Place {
    Place {
        file: String::new(),
        line: 0.0,
        start: 0.0,
        end: 0.0,
    }
}

pub(super) fn to_shape(
    c: &view::Compiled,
    diags: &[view::ViewDiag],
    ok: bool,
    model: Option<&dim::model::Model>,
) -> Compiled {
    Compiled {
        ok,
        environment: c.environment.clone(),
        environments: model
            .into_iter()
            .flat_map(|m| &m.environments)
            .map(|e| Environment {
                id: e.id.clone(),
                name: e.name.clone(),
            })
            .collect(),
        width: c.width,
        height: c.height,
        boxes: c
            .boxes
            .iter()
            .map(|b| MapBox {
                id: b.id.clone(),
                x: b.x,
                y: b.y,
                w: b.w,
                h: b.h,
                kind: b.kind.to_string(),
                name: b.name.clone(),
                kind_label: b.kind_label.clone(),
                detail: b.detail.clone(),
                icon: b.icon.to_string(),
                mark: b.mark.to_string(),
                tone: b.tone.to_string(),
                stripe: b.stripe.to_string(),
                external: b.external,
                node: b.node.to_string(),
                depth: b.depth,
                file: b.file.clone(),
                start: b.start,
                end: b.end,
                line: b.line,
                description: b.description.clone(),
                summary: b.summary.clone(),
                contents: b.contents.clone(),
            })
            .collect(),
        edges: c
            .edges
            .iter()
            .map(|e| MapEdge {
                id: e.id.clone(),
                from: e.from.clone(),
                to: e.to.clone(),
                focus_ids: dim::map::focus_ids(&e.from, &e.to),
                from_name: e.from_name.clone(),
                to_name: e.to_name.clone(),
                sources: e.sources.clone(),
                d: e.d.clone(),
                head: e.head.clone(),
                in_flow: e.in_flow,
                structural: e.structural,
                label: e.label.clone(),
                step: e.step.clone(),
                lx: e.lx,
                ly: e.ly,
            })
            .collect(),
        diags: diags
            .iter()
            .map(|d| Diag {
                severity: d.severity.to_string(),
                code: d.code.clone(),
                message: d.message.clone(),
                message_id: d.message_id.clone(),
                file: d.file.clone(),
                line: d.line,
                col: d.col,
                start: d.start,
                end: d.end,
            })
            .collect(),
        flows: c
            .flows
            .iter()
            .map(|f| Flow {
                id: f.id.clone(),
                name: f.name.clone(),
                steps: f.steps,
            })
            .collect(),
        rects: c
            .rects
            .iter()
            .map(|r| MapRect {
                reveal_scale: r.reveal_scale,
                id: r.id.clone(),
                x: r.x,
                y: r.y,
                w: r.w,
                h: r.h,
            })
            .collect(),
        level_label: c.level_label.clone(),
    }
}

/// Split the UTF-16 colour ranges at hard breaks, retaining uncoloured gaps.
/// The preview never inserts characters into the editable buffer.
pub(super) fn code_lines(text: &str, spans: &[view::Span16]) -> Vec<CodeLine> {
    let mut spans = spans.iter().peekable();
    let mut offset = 0;
    text.split('\n')
        .map(|line| {
            let mut runs = Vec::<CodeRun>::new();
            for ch in line.chars() {
                while spans.peek().is_some_and(|s| s.end as usize <= offset) {
                    spans.next();
                }
                let ink = spans
                    .peek()
                    .filter(|s| s.start as usize <= offset)
                    .map_or("", |s| s.name);
                if let Some(run) = runs.last_mut().filter(|r| r.ink == ink) {
                    run.value.push(ch);
                } else {
                    runs.push(CodeRun {
                        offset: offset as f64,
                        ink: ink.into(),
                        value: ch.to_string(),
                    });
                }
                offset += ch.len_utf16();
            }
            offset += 1;
            // Two extra columns, capped to leave room at large text sizes.
            let columns = line.chars().take_while(|c| c.is_whitespace()).count();
            CodeLine {
                indent: (columns + 2).min(6) as f64 * 0.6,
                runs,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapped_preview_preserves_utf16_and_multiline_colours() {
        let text = "  /* 🙂\nline */\n\n    op use;\n";
        let lines = code_lines(text, &view::highlight(text));
        assert_eq!(lines.len(), 5);
        for (line, original) in lines.iter().zip(text.split('\n')) {
            assert_eq!(
                line.runs.iter().map(|run| run.value.as_str()).collect::<String>(),
                original
            );
        }
        assert!(lines[3].indent > lines[0].indent);
        assert_eq!(lines[1].runs[0].ink, "comment");
        assert_eq!(lines[1].runs[0].offset, 8.);
    }
}
