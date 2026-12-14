//! cargo bench -p dim-core --bench lookup
use std::fmt::Write;
use std::time::Instant;

use dim_core::load::MemLoader;

fn source(count: usize, width: usize, relations: bool) -> String {
    let mut text = String::from("dim \"0.6\";\n");
    for start in (0..count).step_by(width) {
        writeln!(text, "system s{start} \"System\" {{ description \"System\";").unwrap();
        for i in start..start + width {
            writeln!(
                text,
                "container c{i:05} \"Container\" {{ role service; description \"Container\"; }}"
            )
            .unwrap();
        }
        if relations {
            for i in start + 1..start + width {
                writeln!(text, "r{i}: c{:05} -> c{i:05} {{ op call; }}", i - 1).unwrap();
            }
        }
        text.push_str("}\n");
    }
    text
}

fn main() {
    let loader = MemLoader::new([("dim.config", "dim \"0.6\";")]);
    for count in [2000, 4000, 8000] {
        for (width, relations) in [(100, false), (count, false), (count, true)] {
            let text = source(count, width, relations);
            let compile = || dim_core::compile_with("main.dim", &text, &loader);
            let warmup = compile();
            assert!(warmup.model.is_some(), "diagnostik: {:?}", warmup.diagnostics.first());
            drop(warmup);
            let mut samples = [0.0; 5];
            for sample in &mut samples {
                let start = Instant::now();
                drop(std::hint::black_box(compile()));
                *sample = start.elapsed().as_secs_f64() * 1000.0;
            }
            samples.sort_by(f64::total_cmp);
            println!(
                "containers={count} width={width} relations={relations} median={:.2} ms",
                samples[2]
            );
        }
    }
}
