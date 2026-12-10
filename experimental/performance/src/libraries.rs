use super::*;
use rayon::prelude::*;
use tree_sitter::{InputEdit, Parser, Point};

pub fn run(output: &str) {
    let mut results = vec![];
    for bytes in [
        10 * 1024,
        100 * 1024,
        1024 * 1024,
        5 * 1024 * 1024,
        16 * 1024 * 1024,
    ] {
        let source = html(bytes);
        let mut changed = source.as_bytes().to_vec();
        let last = changed.len() - 20;
        changed[last] ^= 1;
        results.push(measure("rust_scalar_difference", bytes, 31, || {
            websmith_native::prefix_scalar(source.as_bytes(), &changed)
        }));
        results.push(measure("native_dispatched_difference", bytes, 31, || {
            websmith_native::common_prefix(source.as_bytes(), &changed)
        }));
        results.push(measure("rust_chunked_difference", bytes, 31, || {
            let mut at = 0;
            for (a, b) in source.as_bytes().chunks(256).zip(changed.chunks(256)) {
                if a != b {
                    return at + websmith_native::prefix_scalar(a, b);
                }
                at += a.len();
            }
            at
        }));
        assert_eq!(
            websmith_native::common_prefix(source.as_bytes(), &changed),
            last
        );
        results.push(measure("rust_newlines", bytes, 31, || {
            source.bytes().filter(|b| *b == b'\n').count()
        }));
        results.push(measure("memchr_newlines", bytes, 31, || {
            memchr::memchr_iter(b'\n', source.as_bytes()).count()
        }));
        results.push(measure("rust_utf16", bytes, 31, || {
            black_box(source.encode_utf16().collect::<Vec<_>>()).len()
        }));
        assert_eq!(utf16(&source), source.encode_utf16().collect::<Vec<_>>());
        results.push(measure("simdutf_utf16", bytes, 31, || utf16(&source).len()));
        #[cfg(windows)]
        {
            results.push(measure("rust_hstring", bytes, 31, || {
                windows_core::HSTRING::from(source.as_str()).len()
            }));
            results.push(measure("simdutf_terminated_argument", bytes, 31, || {
                let mut units = utf16(&source);
                units.push(0);
                black_box(units).len() - 1
            }));
        }
        let rope = ropey::Rope::from_str(&source);
        results.push(measure("string_middle_edit_snapshot", bytes, 31, || {
            let mut s = source.clone();
            let at = s.find("Coastal").unwrap() + 3;
            s.insert(at, 'x');
            black_box(s.clone()).len()
        }));
        results.push(measure("rope_middle_edit_snapshot", bytes, 31, || {
            let mut r = rope.clone();
            r.insert(200, "x");
            black_box(r.clone()).len_bytes()
        }));
        if bytes <= 5 * 1024 * 1024 {
            let mut parser = Parser::new();
            parser
                .set_language(&tree_sitter_html::LANGUAGE.into())
                .unwrap();
            let tree = parser.parse(&source, None).unwrap();
            results.push(measure("tree_sitter_full", bytes, 11, || {
                parser.parse(&source, None).unwrap().root_node().end_byte()
            }));
            let at = source.find("Coastal").unwrap() + 2;
            let mut next = source.clone();
            next.insert(at, 'x');
            let row = source[..at].bytes().filter(|b| *b == b'\n').count();
            let col = at - source[..at].rfind('\n').map_or(0, |i| i + 1);
            results.push(measure("tree_sitter_incremental", bytes, 31, || {
                let mut old = tree.clone();
                old.edit(&InputEdit {
                    start_byte: at,
                    old_end_byte: at,
                    new_end_byte: at + 1,
                    start_position: Point::new(row, col),
                    old_end_position: Point::new(row, col),
                    new_end_position: Point::new(row, col + 1),
                });
                parser
                    .parse(&next, Some(&old))
                    .unwrap()
                    .root_node()
                    .end_byte()
            }));
        }
    }
    let css = ".coast { color: #24685e; margin: 1rem; display: grid; }\n".repeat(20000);
    results.push(measure("lightningcss_parse_1mib", css.len(), 11, || {
        lightningcss::stylesheet::StyleSheet::parse(&css, Default::default())
            .unwrap()
            .rules
            .0
            .len()
    }));
    let source = html(5 * 1024 * 1024);
    let matcher = grep_regex::RegexMatcher::new("Coastal").unwrap();
    results.push(measure("rust_line_search", source.len(), 31, || {
        source.lines().filter(|s| s.contains("Coastal")).count()
    }));
    results.push(measure("ripgrep_searcher", source.len(), 31, || {
        let mut count = 0;
        grep_searcher::Searcher::new()
            .search_slice(
                &matcher,
                source.as_bytes(),
                grep_searcher::sinks::UTF8(|_, _| {
                    count += 1;
                    Ok(true)
                }),
            )
            .unwrap();
        count
    }));
    let docs: Vec<_> = (0..8).map(|_| html(100 * 1024)).collect();
    results.push(measure("serial_eight_html", 8 * 100 * 1024, 11, || {
        docs.iter().map(|s| Html::parse(s).elements.len()).sum()
    }));
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(4)
        .build()
        .unwrap();
    results.push(measure("rayon_four_eight_html", 8 * 100 * 1024, 11, || {
        pool.install(|| docs.par_iter().map(|s| Html::parse(s).elements.len()).sum())
    }));
    let temporary =
        std::env::temp_dir().join(format!("webryft-git-benchmark-{}", std::process::id()));
    std::fs::create_dir_all(&temporary).unwrap();
    let repository = git2::Repository::init(&temporary).unwrap();
    for i in 0..1000 {
        std::fs::write(temporary.join(format!("file-{i}.html")), "<h1>Coast</h1>").unwrap();
    }
    results.push(measure("libgit2_status_1000_untracked", 0, 11, || {
        repository.statuses(None).unwrap().len()
    }));
    results.push(measure("git_cli_status_1000_untracked", 0, 11, || {
        std::process::Command::new("git")
            .args(["status", "--porcelain", "--untracked-files=all"])
            .current_dir(&temporary)
            .output()
            .unwrap()
            .stdout
            .len()
    }));
    let result = json!({"schema":1,"scope":"Isolated library workloads, not whole-app claims. Native SIMD, Unicode, parser, rope, search, parallel and Git comparisons. Rust allocation counters exclude native allocation interiors.","results":results});
    std::fs::write(output, serde_json::to_vec_pretty(&result).unwrap()).unwrap();
}

// SAFETY: Rust str guarantees valid UTF-8. Its byte length bounds UTF-16 output;
// the allocation stays Rust-owned and is initialized only up to written units.
fn utf16(source: &str) -> Vec<u16> {
    let mut output = Vec::<u16>::with_capacity(source.len());
    let written = unsafe {
        simdutf::convert_utf8_to_utf16le(source.as_ptr(), source.len(), output.as_mut_ptr())
    };
    assert!(written <= output.capacity());
    unsafe {
        output.set_len(written);
    }

    output
}
