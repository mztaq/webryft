# Architecture

Native Rust desktop UI (Iced/wgpu planned), with WebView2 restricted to document rendering on Windows. No Electron or browser-based application shell.

The core owns documents, source ranges, transactions and undo history. Code and visual editing must share this model. Visual operations should preserve untouched source bytes. Rendering is isolated from privileged file and application commands. Remote publishing is opt-in and credentials must use OS-backed storage.

Dependencies are deliberately deferred until implementation and compatibility testing. Cross-platform renderer support is a later milestone.
