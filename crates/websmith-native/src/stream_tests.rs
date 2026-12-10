use super::file_stream;
use std::{io::Write, sync::Arc};
use windows::Win32::System::Com::Marshal::IMarshal;
use windows::Win32::System::Com::*;
use windows::core::Interface;

#[test]
fn owned_file_stream_preserves_bytes_seek_bounds_and_agile_ownership() {
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
    }
    let mut temporary = tempfile::NamedTempFile::new().unwrap();
    let bytes: Vec<u8> = (0..200000).map(|n| (n % 251) as u8).collect();
    temporary.write_all(&bytes).unwrap();
    let stream = file_stream(temporary.reopen().unwrap()).unwrap();
    assert!(stream.cast::<IAgileObject>().is_ok());
    assert!(stream.cast::<IMarshal>().is_ok());
    let mut output = vec![0u8; bytes.len() + 10];
    let mut count = 0;
    unsafe {
        stream
            .Read(
                output.as_mut_ptr().cast(),
                output.len() as u32,
                Some(&mut count),
            )
            .ok()
            .unwrap();
    }
    assert_eq!(count as usize, bytes.len());
    assert_eq!(&output[..bytes.len()], bytes);
    unsafe {
        stream.Seek(-7, STREAM_SEEK_END, None).unwrap();
        stream
            .Read(output.as_mut_ptr().cast(), 7, Some(&mut count))
            .ok()
            .unwrap();
        assert_eq!(&output[..7], &bytes[bytes.len() - 7..]);
        assert!(stream.Seek(-1, STREAM_SEEK_SET, None).is_err());
        assert!(stream.Write(output.as_ptr().cast(), 1, None).is_err());
    }
    // Independent Rust threads may share this explicitly agile object. Its
    // position is serialized; each seek+read pair is intentionally not atomic.
    let shared = Arc::new(windows::core::AgileReference::new(&stream).unwrap());
    std::thread::scope(|scope| {
        for _ in 0..4 {
            let shared = shared.clone();
            scope.spawn(move || unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
                let stream = shared.resolve().unwrap();
                for _ in 0..100 {
                    let mut byte = 0u8;
                    stream.Seek(0, STREAM_SEEK_SET, None).unwrap();
                    stream
                        .Read((&mut byte as *mut u8).cast(), 1, None)
                        .ok()
                        .unwrap();
                }
                drop(stream);
                CoUninitialize();
            });
        }
    });
    drop(shared);
    drop(stream);
    unsafe {
        CoUninitialize();
    }
}
