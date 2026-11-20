//! How long one keystroke costs the data source: compile + map + highlight of the shop example.
use std::time::Instant;

use dim_editor_data::DimEditor;
use exact_runner::{DataSource, Value};

#[test]
fn a_keystroke_is_cheap() {
    let mut src = DimEditor::default();
    let text = include_str!("../../../../public/examples/shop/shop.dim");
    for level in [2.0, 3.0, 4.0] {
        let n = 200;
        let t = Instant::now();
        for _ in 0..n {
            let args = [
                Value::str("shop.dim"),
                Value::str(text),
                Value::Number(level),
                Value::str("checkout"),
                Value::Number(0.0),
                Value::str("en"),
            ];
            src.query("compile", &args).unwrap();
            src.query("highlight", &[Value::str(text)]).unwrap();
        }
        let per = t.elapsed().as_secs_f64() * 1000.0 / n as f64;
        println!("Z{level}: {per:.3} ms per keystroke (compile + scene + highlight)");
    }
}
