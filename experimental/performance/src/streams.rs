//! Algorithm comparison: Rust full-file buffering + OS memory stream versus
//! original C++ file-backed stream. This does not isolate language overhead.
use super::*;
use std::io::Write;
use windows::Win32::{System::Com::*, UI::Shell::SHCreateMemStream};
pub fn run(results: &mut Vec<Value>) {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
    }
    let directory =
        std::env::temp_dir().join(format!("webryft-stream-benchmark-{}", std::process::id()));
    std::fs::create_dir_all(&directory).unwrap();
    let path = directory.join("asset.bin");
    let bytes = vec![47u8; 16 * 1024 * 1024];
    std::fs::File::create(&path)
        .unwrap()
        .write_all(&bytes)
        .unwrap();
    for size in [1024 * 1024, 16 * 1024 * 1024] {
        std::fs::File::create(&path)
            .unwrap()
            .write_all(&bytes[..size])
            .unwrap();
        results.push(measure("rust_buffered_com_asset_setup", size, 31, || {
            let bytes = std::fs::read(&path).unwrap();
            let stream = unsafe { SHCreateMemStream(Some(&bytes)).unwrap() };
            black_box(stream);
            bytes.len()
        }));
        results.push(measure("native_file_com_asset_setup", size, 31, || {
            let stream = websmith_native::file_stream(std::fs::File::open(&path).unwrap()).unwrap();
            black_box(stream);
            size
        }));
        for native in [false, true] {
            results.push(measure(
                if native {
                    "native_file_com_asset_read"
                } else {
                    "rust_buffered_com_asset_read"
                },
                size,
                31,
                || {
                    let stream = if native {
                        websmith_native::file_stream(std::fs::File::open(&path).unwrap()).unwrap()
                    } else {
                        let bytes = std::fs::read(&path).unwrap();
                        unsafe { SHCreateMemStream(Some(&bytes)).unwrap() }
                    };
                    let mut buffer = [0u8; 65536];
                    let mut total = 0;
                    loop {
                        let mut count = 0;
                        unsafe {
                            stream
                                .Read(
                                    buffer.as_mut_ptr().cast(),
                                    buffer.len() as u32,
                                    Some(&mut count),
                                )
                                .ok()
                                .unwrap();
                        }
                        if count == 0 {
                            break;
                        }
                        assert!(buffer[..count as usize].iter().all(|b| *b == 47));
                        total += count as usize;
                    }
                    assert_eq!(total, size);
                    total
                },
            ));
        }
    }
    unsafe {
        CoUninitialize();
    }
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(directory).unwrap();
}
