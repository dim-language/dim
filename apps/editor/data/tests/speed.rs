//! Measure the data-source work before the host paints, separately for edits and zooms.
use std::time::{Duration, Instant};

use dim_editor_data::DimEditor;
use exact_runner::{DataSource, Value};

fn median(samples: &mut [Duration]) -> f64 {
    samples.sort_unstable();
    samples[samples.len() / 2].as_secs_f64() * 1000.0
}

#[test]
fn editor_query_timings() {
    let shop = include_str!("../../../../docs/examples/shop/shop.dim");
    let mut large = shop.to_owned();
    for i in 0..256 {
        large.push_str(&format!(
            "\nperson person{i} \"Person {i}\" {{ description \"Person {i}.\"; }}"
        ));
    }
    for (name, source) in [("shop", shop), ("shop+256", large.as_str())] {
        let mut editor = DimEditor::default();
        let edited = format!("{source}\n ");
        for zoom_only in [false, true] {
            let mut samples = Vec::new();
            for i in 0..32 {
                let text = if zoom_only || i % 2 == 0 { source } else { &edited };
                let zoom = if zoom_only && i % 2 == 0 { 0.8 } else { 1.0 };
                let args = [
                    Value::str("shop.dim"),
                    Value::str(text),
                    Value::Number(zoom),
                    Value::str("checkout"),
                    Value::Number(0.0),
                    Value::str("en"),
                ];
                let start = Instant::now();
                let map = editor.query("compile", &args).unwrap();
                if !zoom_only {
                    editor.query("highlight", &args[1..2]).unwrap();
                }
                let elapsed = start.elapsed();
                assert!(matches!(map, Value::Record(ref fields) if matches!(fields.first(), Some(Value::Bool(true)))));
                if i > 0 {
                    samples.push(elapsed);
                }
            }
            let action = if zoom_only { "zoom" } else { "edit" };
            println!("{name} {action}: {:.3} ms", median(&mut samples));
        }
    }
}
