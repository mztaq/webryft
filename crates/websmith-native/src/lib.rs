//! Measured native kernels behind slice-based, ownership-preserving Rust APIs.
#[cfg(not(target_arch = "wasm32"))]
#[allow(unsafe_code)]
mod ffi;
#[cfg(windows)]
pub use ffi::file_stream;
#[cfg(all(windows, test))]
#[allow(unsafe_code)]
mod stream_tests;

pub fn prefix_scalar(a: &[u8], b: &[u8]) -> usize {
    a.iter().zip(b).take_while(|(a, b)| a == b).count()
}
pub fn suffix_scalar(a: &[u8], b: &[u8]) -> usize {
    a.iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(a, b)| a == b)
        .count()
}
pub fn common_prefix(a: &[u8], b: &[u8]) -> usize {
    #[cfg(not(target_arch = "wasm32"))]
    {
        ffi::prefix(a, b)
    }
    #[cfg(target_arch = "wasm32")]
    {
        prefix_scalar(a, b)
    }
}
pub fn common_suffix(a: &[u8], b: &[u8]) -> usize {
    #[cfg(not(target_arch = "wasm32"))]
    {
        ffi::suffix(a, b)
    }
    #[cfg(target_arch = "wasm32")]
    {
        suffix_scalar(a, b)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_scans_match_scalar_at_every_boundary_and_unaligned_offset() {
        for length in 0..260 {
            let a = vec![91; length + 3];
            for changed in 0..=length {
                let mut b = a.clone();
                if changed < length {
                    b[changed + 1] ^= 0x80;
                }
                let (a, b) = (&a[1..length + 1], &b[1..length + 1]);
                assert_eq!(common_prefix(a, b), prefix_scalar(a, b));
                assert_eq!(common_suffix(a, b), suffix_scalar(a, b));
            }
        }
        assert_eq!(common_prefix(b"a", b"abc"), 1);
        assert_eq!(common_suffix(b"ab", b"cab"), 2);
    }
}
