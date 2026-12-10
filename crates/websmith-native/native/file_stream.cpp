// Original Webryft code, MIT. Read-only, bounded, agile COM stream over an
// already-opened and root-validated file. No path is reopened across the FFI.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <objidl.h>
#include <new>
#include <algorithm>

class FileStream final : public IStream {
    LONG references_ = 1;
    HANDLE file_ = INVALID_HANDLE_VALUE;
    ULONGLONG size_ = 0;
    ULONGLONG position_ = 0;
    SRWLOCK lock_ = SRWLOCK_INIT;
    IUnknown* marshaler_ = nullptr;
    ~FileStream() {
        if (marshaler_) marshaler_->Release();
        if (file_ != INVALID_HANDLE_VALUE) CloseHandle(file_);
    }
public:
    HRESULT initialize(HANDLE file, ULONGLONG size) {
        const HRESULT hr = CoCreateFreeThreadedMarshaler(this, &marshaler_);
        if (FAILED(hr)) return hr;
        file_ = file; size_ = size;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE QueryInterface(REFIID iid, void** out) override {
        if (!out) return E_POINTER;
        *out = nullptr;
        if (iid == IID_IUnknown || iid == IID_ISequentialStream || iid == IID_IStream || iid == __uuidof(IAgileObject)) {
            *out = static_cast<IStream*>(this); AddRef(); return S_OK;
        }
        if (iid == IID_IMarshal && marshaler_) return marshaler_->QueryInterface(iid, out);
        return E_NOINTERFACE;
    }
    ULONG STDMETHODCALLTYPE AddRef() override { return static_cast<ULONG>(InterlockedIncrement(&references_)); }
    ULONG STDMETHODCALLTYPE Release() override {
        const ULONG remaining = static_cast<ULONG>(InterlockedDecrement(&references_));
        if (!remaining) delete this;
        return remaining;
    }
    HRESULT STDMETHODCALLTYPE Read(void* output, ULONG requested, ULONG* read) override {
        if (read) *read = 0;
        if (!output && requested) return STG_E_INVALIDPOINTER;
        AcquireSRWLockExclusive(&lock_);
        const ULONG available = static_cast<ULONG>(std::min<ULONGLONG>(requested, size_ - std::min(position_, size_)));
        DWORD count = 0;
        LARGE_INTEGER offset; offset.QuadPart = static_cast<LONGLONG>(position_);
        const BOOL ok = SetFilePointerEx(file_, offset, nullptr, FILE_BEGIN) && ReadFile(file_, output, available, &count, nullptr);
        const DWORD error = ok ? ERROR_SUCCESS : GetLastError();
        position_ += count;
        ReleaseSRWLockExclusive(&lock_);
        if (read) *read = count;
        if (!ok) return HRESULT_FROM_WIN32(error);
        return count == requested ? S_OK : S_FALSE;
    }
    HRESULT STDMETHODCALLTYPE Seek(LARGE_INTEGER move, DWORD origin, ULARGE_INTEGER* position) override {
        AcquireSRWLockExclusive(&lock_);
        const ULONGLONG base = origin == STREAM_SEEK_SET ? 0 : origin == STREAM_SEEK_CUR ? position_ : size_;
        HRESULT hr = S_OK;
        if (origin > STREAM_SEEK_END || (move.QuadPart < 0 && static_cast<ULONGLONG>(-(move.QuadPart + 1)) + 1 > base)
            || (move.QuadPart >= 0 && static_cast<ULONGLONG>(move.QuadPart) > MAXLONGLONG - base)) hr = STG_E_INVALIDFUNCTION;
        else { position_ = base + move.QuadPart; if (position) position->QuadPart = position_; }
        ReleaseSRWLockExclusive(&lock_); return hr;
    }
    HRESULT STDMETHODCALLTYPE Stat(STATSTG* stat, DWORD) override {
        if (!stat) return STG_E_INVALIDPOINTER;
        *stat = {}; stat->type = STGTY_STREAM; stat->cbSize.QuadPart = size_; stat->grfMode = STGM_READ;
        return S_OK;
    }
    HRESULT STDMETHODCALLTYPE Write(const void*, ULONG, ULONG* written) override { if (written) *written = 0; return STG_E_ACCESSDENIED; }
    HRESULT STDMETHODCALLTYPE SetSize(ULARGE_INTEGER) override { return STG_E_ACCESSDENIED; }
    HRESULT STDMETHODCALLTYPE CopyTo(IStream*, ULARGE_INTEGER, ULARGE_INTEGER*, ULARGE_INTEGER*) override { return E_NOTIMPL; }
    HRESULT STDMETHODCALLTYPE Commit(DWORD) override { return S_OK; }
    HRESULT STDMETHODCALLTYPE Revert() override { return STG_E_REVERTED; }
    HRESULT STDMETHODCALLTYPE LockRegion(ULARGE_INTEGER, ULARGE_INTEGER, DWORD) override { return STG_E_INVALIDFUNCTION; }
    HRESULT STDMETHODCALLTYPE UnlockRegion(ULARGE_INTEGER, ULARGE_INTEGER, DWORD) override { return STG_E_INVALIDFUNCTION; }
    HRESULT STDMETHODCALLTYPE Clone(IStream** stream) override { if (stream) *stream = nullptr; return E_NOTIMPL; }
};

extern "C" HRESULT webryft_file_stream(HANDLE file, ULONGLONG size, IStream** output) {
    if (!output) return E_POINTER;
    *output = nullptr;
    if (file == INVALID_HANDLE_VALUE || size > 128ULL*1024*1024) return E_INVALIDARG;
    auto* stream = new(std::nothrow) FileStream();
    if (!stream) return E_OUTOFMEMORY;
    const HRESULT hr = stream->initialize(file, size);
    if (FAILED(hr)) { stream->Release(); return hr; }
    *output = stream;
    return S_OK; // Exactly this successful call transfers file ownership.
}
