// Original Webryft code, MIT. Read-only byte comparison for persistent snapshots.
// Bounds are explicit; vector loads never extend beyond the supplied slices.
#include <cstddef>
#include <cstdint>
#if defined(_M_X64) || defined(__SSE2__)
#include <emmintrin.h>
#endif

extern "C" std::size_t webryft_prefix(const unsigned char* a,
                                    const unsigned char* b, std::size_t n) noexcept {
    std::size_t i = 0;
#if defined(_M_X64) || defined(__SSE2__)
    for (; n - i >= 16; i += 16) {
        const auto x = _mm_loadu_si128(reinterpret_cast<const __m128i*>(a+i));
        const auto y = _mm_loadu_si128(reinterpret_cast<const __m128i*>(b+i));
        if (_mm_movemask_epi8(_mm_cmpeq_epi8(x,y)) != 0xffff) break;
    }
#endif
    while (i < n && a[i] == b[i]) ++i;
    return i;
}

extern "C" std::size_t webryft_suffix(const unsigned char* a,
                                    const unsigned char* b, std::size_t n) noexcept {
    std::size_t i = 0;
#if defined(_M_X64) || defined(__SSE2__)
    for (; n - i >= 16; i += 16) {
        const auto x = _mm_loadu_si128(reinterpret_cast<const __m128i*>(a+n-i-16));
        const auto y = _mm_loadu_si128(reinterpret_cast<const __m128i*>(b+n-i-16));
        if (_mm_movemask_epi8(_mm_cmpeq_epi8(x,y)) != 0xffff) break;
    }
#endif
    while (i < n && a[n-i-1] == b[n-i-1]) ++i;
    return i;
}
