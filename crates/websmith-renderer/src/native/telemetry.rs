//! Bounded event measurements. No timer, sampling thread or document retention.
use std::collections::VecDeque;
#[derive(Default)]
pub(super) struct Telemetry {
    pub ipc: VecDeque<serde_json::Value>,
    pub captures: VecDeque<serde_json::Value>,
}
impl Telemetry {
    pub fn push(queue: &mut VecDeque<serde_json::Value>, value: serde_json::Value) {
        if queue.len() == 128 {
            queue.pop_front();
        }
        queue.push_back(value);
    }
}
