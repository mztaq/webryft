# Isolated performance harness

This workspace measures source operations without changing application defaults.
Run from the repository root with Rust 1.99.1/MSVC:

```powershell
cargo +1.99.1 run --release --manifest-path experimental/performance/Cargo.toml -- experimental/rune/artifacts/paired.json paired
cargo +1.99.1 run --release --manifest-path experimental/performance/Cargo.toml --features libraries -- experimental/rune/artifacts/libraries.json libraries
cargo +1.99.1 run --release --manifest-path experimental/performance/Cargo.toml -- experimental/rune/artifacts/streams.json streams
```

Check `src/main.rs` for the current argument contract. `paired` runs the slow
legacy preview oracle and asserts byte equality; `quick` omits it for compiler
experiments. `allocations` counts Rust allocations and changes timing overhead;
`mimalloc` replaces the harness backing allocator only. Neither feature changes
Webryft's production allocator. `libraries` builds the isolated mature native
library comparisons; their lockfile records exact versions.

Native GUI profiling is separate: `scripts/profile-views.ps1`,
`scripts/profile-idle.ps1`, and `scripts/profile-compiler.ps1`. Generate a new
source corpus using `scripts/generate-performance-fixtures.py`; the generator
refuses existing output directories. Do not benchmark CPU operations alongside
compilation or another benchmark. `summarize.py` reports nearest-rank percentiles
from completed GUI samples. `collect.py` exports raw evidence to the repository.

See [the report](../../docs/performance-engineering.md) for measured results,
licences, rejected implementations, instrumentation scope and remaining limits.
