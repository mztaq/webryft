//! Opt-in probe of composited child pixels. Includes probe/readback overhead;
//! this is not physical input-to-photon or display scanout measurement.
use super::*;
pub(super) fn marker(owner: &Rc<RefCell<Inner>>, id: u32) -> Result<(), String> {
    let context = owner
        .borrow()
        .world
        .get()
        .ok_or("Browser context is not ready")?;
    incremental::probe(owner, context, id)
}
pub(super) fn observed(owner: &Rc<RefCell<Inner>>, id: u32) -> Option<bool> {
    use windows::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{ClientToScreen, GetDC, GetPixel, ReleaseDC},
    };
    let inner = owner.borrow();
    if !inner.visible {
        return None;
    }
    let mut point = POINT {
        x: inner.bounds.left + 2,
        y: inner.bounds.top + 2,
    };
    unsafe {
        if !ClientToScreen(inner.parent, &mut point).as_bool() {
            return None;
        }
        let dc = GetDC(None);
        if dc.is_invalid() {
            return None;
        }
        let pixel = GetPixel(dc, point.x, point.y).0;
        ReleaseDC(None, dc);
        if pixel == u32::MAX {
            return None;
        }
        let (r, g, b) = (48 + id % 128, 96 + (id * 7) % 128, 32 + (id * 13) % 128);
        Some(pixel == (r | (g << 8) | (b << 16)))
    }
}
