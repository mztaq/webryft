// Original Webryft code, MIT. This translation unit alone targets AVX2.
// Rust dispatch checks CPU and OS register support before calling either entry.
#include <cstddef>
#include <immintrin.h>
extern "C" std::size_t webryft_prefix_avx2(const unsigned char* a,
                                         const unsigned char* b, std::size_t n) noexcept {
    std::size_t i = 0;
    for (; n-i >= 32; i += 32) {
        const auto x = _mm256_loadu_si256(reinterpret_cast<const __m256i*>(a+i));
        const auto y = _mm256_loadu_si256(reinterpret_cast<const __m256i*>(b+i));
        if (_mm256_movemask_epi8(_mm256_cmpeq_epi8(x,y)) != -1) break;
    }
    while (i < n && a[i] == b[i]) ++i;
    return i;
}
extern "C" std::size_t webryft_suffix_avx2(const unsigned char* a,
                                         const unsigned char* b, std::size_t n) noexcept {
    std::size_t i = 0;
    for (; n-i >= 32; i += 32) {
        const auto x = _mm256_loadu_si256(reinterpret_cast<const __m256i*>(a+n-i-32));
        const auto y = _mm256_loadu_si256(reinterpret_cast<const __m256i*>(b+n-i-32));
        if (_mm256_movemask_epi8(_mm256_cmpeq_epi8(x,y)) != -1) break;
    }
    while (i < n && a[n-i-1] == b[n-i-1]) ++i;
    return i;
}
