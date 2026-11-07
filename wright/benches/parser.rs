//! Parser benchmarks.

use criterion::{BenchmarkId, Criterion, Throughput, black_box, criterion_group, criterion_main};
use std::sync::Arc;
use wright::{
    parser::{parse_expr, parse_source_file, parse_type},
    source_tracking::{SourceRef, filename::FileName, source::Source},
};

/// A sample program that uses every construct the parser supports.
const KITCHEN_SINK: &str = include_str!("../tests/samples/kitchen_sink.wr");

fn make_source(text: &str) -> SourceRef {
    Arc::new(Source::new_from_string(FileName::None, text.to_owned()))
}

/// Build a large source file by repeating the body of the kitchen sink sample (without its inner doc comments, which
/// are only allowed at the start of a file).
fn large_source(repeats: usize) -> String {
    let body: String = KITCHEN_SINK
        .lines()
        .filter(|line| !line.starts_with("//!"))
        .collect::<Vec<_>>()
        .join("\n");

    (0..repeats)
        .map(|_| body.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

fn bench_source_files(c: &mut Criterion) {
    let mut group = c.benchmark_group("parse source file");

    for (name, text) in [
        ("kitchen sink", KITCHEN_SINK.to_owned()),
        ("kitchen sink x50", large_source(50)),
    ] {
        let source = make_source(&text);
        group.throughput(Throughput::Bytes(text.len() as u64));
        group.bench_with_input(BenchmarkId::from_parameter(name), &source, |b, source| {
            b.iter(|| black_box(parse_source_file(Arc::clone(source))));
        });
    }

    group.finish();
}

fn bench_small_inputs(c: &mut Criterion) {
    let mut group = c.benchmark_group("parse small input");

    let expr = make_source("a.b(c, d)[0] + 2 * -x as u64 - f(Point { x: 1, y: 2 })");
    group.bench_function("expression", |b| {
        b.iter(|| black_box(parse_expr(Arc::clone(&expr))));
    });

    let ty = make_source("Map<String, Vec<func(@u8, [i32; 4]) -> bool>>");
    group.bench_function("type", |b| {
        b.iter(|| black_box(parse_type(Arc::clone(&ty))));
    });

    let identifier = make_source("test_ident");
    group.bench_function("identifier", |b| {
        b.iter(|| black_box(parse_expr(Arc::clone(&identifier))));
    });

    group.finish();
}

fn bench_errors(c: &mut Criterion) {
    // A file where every line has a syntax error, to measure error recovery and diagnostic creation.
    let text = "func f( { let = ; x + ; }\nrecord R { a: u8 b: u8 }\n".repeat(200);
    let source = make_source(&text);

    let mut group = c.benchmark_group("parse with errors");
    group.throughput(Throughput::Bytes(text.len() as u64));
    group.bench_function("broken file", |b| {
        b.iter(|| black_box(parse_source_file(Arc::clone(&source))));
    });
    group.finish();
}

criterion_group!(benches, bench_source_files, bench_small_inputs, bench_errors);
criterion_main!(benches);
