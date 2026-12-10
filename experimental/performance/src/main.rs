//! Opt-in deterministic workloads; allocation accounting covers Rust's global
//! allocator, not Chromium, COM or allocations made internally by C libraries.
#[cfg(feature = "allocations")]
mod allocations;
#[cfg(feature = "libraries")]
mod libraries;
use serde_json::{Value, json};
use std::{hint::black_box, path::PathBuf, time::Instant};
use websmith_html::Html;
#[cfg(windows)]
mod streams;

#[global_allocator]
#[cfg(feature = "allocations")]
static ALLOCATOR: allocations::Counted = allocations::Counted;
#[global_allocator]
#[cfg(all(feature = "mimalloc", not(feature = "allocations")))]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn measure(name: &str, bytes: usize, n: usize, mut run: impl FnMut() -> usize) -> Value {
    black_box(run());
    let mut samples = Vec::with_capacity(n);
    for _ in 0..n {
        #[cfg(feature = "allocations")]
        let before = allocations::begin();
        let start = Instant::now();
        let result = black_box(run());
        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
        #[cfg(feature = "allocations")]
        let counters = allocations::end(before);
        #[cfg(not(feature = "allocations"))]
        let counters = (0usize, 0usize, 0usize);
        samples.push(json!({"ms":elapsed,"allocations":counters.0,"allocated_bytes":counters.1,"peak_additional_live_bytes":counters.2,"result":result}));
    }
    let mut times: Vec<f64> = samples.iter().map(|s| s["ms"].as_f64().unwrap()).collect();
    times.sort_by(f64::total_cmp);
    let rank = |p: f64| times[((p * n as f64).ceil() as usize).saturating_sub(1)];
    let value = json!({"name":name,"bytes":bytes,"n":n,"median_ms":if n%2==1 {times[n/2]}else{(times[n/2-1]+times[n/2])/2.0},"p95_ms":rank(0.95),"p99_ms":rank(0.99),"maximum_ms":times[n-1],"samples":samples});
    eprintln!(
        "{name} {bytes}: median {:.3}ms, p99 {:.3}ms",
        value["median_ms"].as_f64().unwrap(),
        rank(0.99)
    );
    value
}

fn html(bytes: usize) -> String {
    let mut s = String::with_capacity(bytes + 2000);
    s.push_str("<!doctype html>\n<html><head><meta charset='utf-8'><title>Performance fixture</title></head><body>\n");
    let text = "Coastal fieldwork, Ελληνικά, العربية, 日本語, 🌊. ".repeat(15);
    while s.len() + text.len() + 80 < bytes {
        s.push_str(&format!("<p id='n{}'>{text}</p>\n", s.len()));
    }
    s.push_str(&" ".repeat(bytes.saturating_sub(s.len() + 14)));
    s.push_str("</body></html>");
    s
}

fn legacy_preview(model: &Html) -> String {
    let mut source = model.source.to_string();
    for (id, node) in model.elements.iter().enumerate().rev() {
        source.insert_str(
            node.opening.start + 1 + node.tag.len(),
            &format!(" data-webryft-node=\"{id}\""),
        );
    }
    source
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let output = args.get(1).expect("Output JSON path");
    #[cfg(feature = "libraries")]
    if args.get(2).is_some_and(|s| s == "libraries") {
        libraries::run(output);
        return;
    }
    let mut results = Vec::new();
    #[cfg(windows)]
    if args.get(2).is_some_and(|s| s == "streams") {
        streams::run(&mut results);
        std::fs::write(
            output,
            serde_json::to_vec_pretty(&json!({"results":results})).unwrap(),
        )
        .unwrap();
        return;
    }
    for bytes in [
        10 * 1024,
        100 * 1024,
        1024 * 1024,
        5 * 1024 * 1024,
        16 * 1024 * 1024,
    ] {
        let source = html(bytes);
        let model = Html::parse(&source);
        let n = if bytes >= 5 * 1024 * 1024 { 11 } else { 31 };
        results.push(measure("html_parse", source.len(), n, || {
            Html::parse(black_box(&source)).elements.len()
        }));
        results.push(measure("html_preview", source.len(), n, || {
            model.preview().len()
        }));
        if args.get(2).is_none_or(|s| s != "quick") {
            assert_eq!(
                model.preview(),
                legacy_preview(&model),
                "Preview changed authored bytes"
            );
        }
        if args.get(2).is_some_and(|s| s == "paired") {
            results.push(measure(
                "legacy_html_preview",
                source.len(),
                if bytes >= 5 * 1024 * 1024 { 3 } else { 11 },
                || legacy_preview(&model).len(),
            ));
        }
        results.push(measure(
            "checkpoint_two_full_copies",
            source.len(),
            n,
            || {
                let a = black_box(source.clone());
                let b = black_box(source.clone());
                a.len() + b.len()
            },
        ));
        let snapshot = websmith_core::text::Snapshot::new(source.clone().into());
        let mut edited = source.clone();
        let point = edited.find("Coastal").unwrap() + 3;
        edited.insert(point, 'x');
        let changed: websmith_core::text::Text = edited.clone().into();
        results.push(measure("html_incremental_leaf", source.len(), n, || {
            let next = model.reparse(changed.clone());
            assert!(next.change.is_some());
            next.elements.len()
        }));
        results.push(measure(
            "persistent_checkpoint_reconcile",
            source.len(),
            n,
            || black_box(snapshot.reconcile(&edited)).len(),
        ));
        results.push(measure("json_utf16", source.len(), n, || {
            let json = serde_json::to_string(black_box(&source)).unwrap();
            let utf16: Vec<u16> = json.encode_utf16().collect();
            black_box(utf16).len()
        }));
    }
    for count in [1000, 10000, 50000] {
        let source = format!(
            "<html><body>{}</body></html>",
            "<span class='sample'>🌊</span>".repeat(count)
        );
        let model = Html::parse(&source);
        results.push(measure(
            &format!("dense_preview_{count}_elements"),
            source.len(),
            11,
            || model.preview().len(),
        ));
    }
    let names: Vec<_> = (0..10000)
        .rev()
        .map(|i| PathBuf::from(format!("Folder/Example_{}_{}.HTML", i % 37, i)))
        .collect();
    results.push(measure(
        "directory_comparator_lowercase_10000",
        0,
        31,
        || {
            let mut n = names.clone();
            n.sort_by(|a, b| {
                a.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_lowercase()
                    .cmp(&b.file_name().unwrap().to_string_lossy().to_lowercase())
            });
            black_box(n).len()
        },
    ));
    results.push(measure("directory_cached_lowercase_10000", 0, 31, || {
        let mut n = names.clone();
        n.sort_by_cached_key(|p| p.file_name().unwrap().to_string_lossy().to_lowercase());
        black_box(n).len()
    }));
    let result = json!({"schema":1,"label":args.get(2),"allocation_counting":cfg!(feature="allocations"),"allocator":if cfg!(feature="mimalloc"){"mimalloc"}else{"system"},"scope":"Deterministic synthetic source workload, release binary, warm caches. Nearest-rank percentiles; n=11 large cases have weak tail resolution. Rust allocator counts exclude C/browser allocations. Zero allocation fields mean disabled when allocation_counting=false. Paired mode asserts full preview byte equality; quick mode omits the slow legacy oracle.","results":results});
    std::fs::write(output, serde_json::to_vec_pretty(&result).unwrap()).unwrap();
}
