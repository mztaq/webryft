use std::sync::OnceLock;
/// Transfer an owned file into a read-only agile COM stream. Caller must have
/// initialized COM on this thread. The stream owns the handle on success only.
#[cfg(windows)]
pub fn file_stream(
    file: std::fs::File,
) -> windows::core::Result<windows::Win32::System::Com::IStream> {
    use std::os::windows::io::AsRawHandle;
    use windows::core::Interface;
    unsafe extern "C" {
        fn webryft_file_stream(
            file: *mut std::ffi::c_void,
            size: u64,
            output: *mut *mut std::ffi::c_void,
        ) -> i32;
    }
    let size = file
        .metadata()
        .map_err(|_| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?
        .len();
    let mut output = std::ptr::null_mut();
    // SAFETY: File supplies a live owned handle. On success the native object
    // owns exactly this handle/reference; on failure File still closes it.
    unsafe {
        windows::core::HRESULT(webryft_file_stream(file.as_raw_handle(), size, &mut output))
            .ok()?;
        std::mem::forget(file);
        Ok(windows::Win32::System::Com::IStream::from_raw(output))
    }
}
unsafe extern "C" {
    fn webryft_prefix(a: *const u8, b: *const u8, n: usize) -> usize;
    fn webryft_suffix(a: *const u8, b: *const u8, n: usize) -> usize;
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    fn webryft_prefix_avx2(a: *const u8, b: *const u8, n: usize) -> usize;
    #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
    fn webryft_suffix_avx2(a: *const u8, b: *const u8, n: usize) -> usize;
}

type Scan = unsafe extern "C" fn(*const u8, *const u8, usize) -> usize;
fn functions() -> (Scan, Scan) {
    static FUNCTIONS: OnceLock<(Scan, Scan)> = OnceLock::new();
    *FUNCTIONS.get_or_init(|| {
        #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
        if std::is_x86_feature_detected!("avx2") {
            return (webryft_prefix_avx2, webryft_suffix_avx2);
        }
        (webryft_prefix, webryft_suffix)
    })
}
pub(super) fn prefix(a: &[u8], b: &[u8]) -> usize {
    let n = a.len().min(b.len());
    // SAFETY: both read-only spans are valid for n bytes; native code bounds all
    // loads and never writes. AVX2 entry is selected only after OS-aware detection.
    unsafe { functions().0(a.as_ptr(), b.as_ptr(), n) }
}
pub(super) fn suffix(a: &[u8], b: &[u8]) -> usize {
    let n = a.len().min(b.len());
    unsafe { functions().1(a[a.len() - n..].as_ptr(), b[b.len() - n..].as_ptr(), n) }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn baseline_dispatch_is_exact_without_avx2() {
        for n in 0..260 {
            let a = vec![91u8; n + 1];
            for changed in 0..=n {
                let mut b = a.clone();
                if changed < n {
                    b[changed + 1] ^= 0x80;
                }
                let (a, b) = (&a[1..], &b[1..]);
                unsafe {
                    assert_eq!(
                        webryft_prefix(a.as_ptr(), b.as_ptr(), n),
                        crate::prefix_scalar(a, b)
                    );
                    assert_eq!(
                        webryft_suffix(a.as_ptr(), b.as_ptr(), n),
                        crate::suffix_scalar(a, b)
                    );
                }
            }
        }
    }
}
