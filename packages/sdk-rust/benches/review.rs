//! Run with `cargo bench -p dim --bench review --no-default-features`.
//! Compile includes parsing and rule evaluation. Lint uses an already compiled model.
use dim::{compile_with, lint::lint, load::MemLoader};
use std::fmt::Write;
use std::time::Instant;

fn median_ms<T>(run: impl Fn() -> T) -> f64 {
    drop(run());
    let mut samples = [0.; 7];
    for sample in &mut samples {
        let start = Instant::now();
        let result = std::hint::black_box(run());
        *sample = start.elapsed().as_secs_f64() * 1000.;
        drop(result);
    }
    samples.sort_by(f64::total_cmp);
    samples[3]
}

fn main() {
    let loader = MemLoader::new([("dim.config", r#"dim "0.6";"#)]);
    for n in [500, 1000, 2000, 4000] {
        let mut src = String::from("dim \"0.6\";\nsystem shop \"Shop\" {\n");
        for i in 0..n {
            writeln!(src, "container svc{i} \"Service {i}\" {{ role service; }}").unwrap();
        }
        for i in 0..n {
            writeln!(src, "call{i}: svc{i} -> svc{} {{ op call; }}", (i + 1) % n).unwrap();
        }
        src.push_str("}\n");
        let mut previous = 0;
        for count in [0, 1, 10, 50] {
            for i in previous..count {
                writeln!(src, "rule noDb{i} {{ from role service; to role database; }}").unwrap();
            }
            previous = count;
            let compile = || compile_with("main.dim", &src, &loader);
            let out = compile();
            assert!(out.diagnostics.is_empty(), "{}", out.render_diagnostics());
            let model = out.model.unwrap();
            assert_eq!(model.architecture.rules.len(), count);
            println!("{n} services, {count} rules, compile {:.3} ms", median_ms(compile));
            if count == 0 {
                let check = || lint(&model, &out.references);
                let findings = check();
                for code in ["W003", "W005"] {
                    assert_eq!(findings.iter().filter(|f| f.code == code).count(), n);
                }
                assert_eq!(findings.len(), 2 * n);
                println!("{n} services, lint {:.3} ms", median_ms(check));
            }
        }
    }
}
