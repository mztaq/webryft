fn main() {
    println!("cargo:rerun-if-changed=native/span_compare.cpp");
    println!("cargo:rerun-if-changed=native/span_avx2.cpp");
    println!("cargo:rerun-if-changed=native/file_stream.cpp");
    let target = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap();
    if target == "wasm32" {
        return;
    }
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        cc::Build::new()
            .cpp(true)
            .file("native/file_stream.cpp")
            .warnings_into_errors(true)
            .compile("webryft_file_stream");
        println!("cargo:rustc-link-lib=ole32");
        println!("cargo:rustc-link-lib=uuid");
    }
    cc::Build::new()
        .cpp(true)
        .file("native/span_compare.cpp")
        .flag_if_supported("/std:c++17")
        .flag_if_supported("-std=c++17")
        .warnings_into_errors(true)
        .compile("webryft_span");
    if target == "x86_64" || target == "x86" {
        let mut avx = cc::Build::new();
        avx.cpp(true)
            .file("native/span_avx2.cpp")
            .warnings_into_errors(true);
        if avx.get_compiler().is_like_msvc() {
            avx.flag("/arch:AVX2");
        } else {
            avx.flag("-mavx2");
        }
        avx.compile("webryft_span_avx2");
    }
}
