//! Immutable shared UTF-8 and persistent text snapshots. Rune retains its native
//! editable String; background consumers share ropes and flatten once per revision.
use ropey::Rope;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::{
    fmt,
    ops::Deref,
    sync::{Arc, OnceLock},
};
pub use websmith_native::{common_prefix, common_suffix};

#[derive(Debug)]
struct Buffer {
    identity: u64,
    value: String,
}
#[derive(Clone, Debug)]
pub struct Text(Arc<Buffer>);
impl Default for Text {
    fn default() -> Self {
        String::new().into()
    }
}
impl PartialEq for Text {
    fn eq(&self, other: &Self) -> bool {
        self.ptr_eq(other) || self.as_str() == other.as_str()
    }
}
impl Eq for Text {}
impl Serialize for Text {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}
impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d).map(Into::into)
    }
}
impl Text {
    pub fn as_str(&self) -> &str {
        &self.0.value
    }
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
    pub fn identity(&self) -> u64 {
        self.0.identity
    }
}
impl Deref for Text {
    type Target = str;
    fn deref(&self) -> &str {
        self.as_str()
    }
}
impl AsRef<str> for Text {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}
impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self)
    }
}
impl From<String> for Text {
    fn from(s: String) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let identity = NEXT
            .try_update(
                std::sync::atomic::Ordering::Relaxed,
                std::sync::atomic::Ordering::Relaxed,
                |id| id.checked_add(1),
            )
            .expect("Source identity overflow");
        Self(Arc::new(Buffer { identity, value: s }))
    }
}
impl From<&str> for Text {
    fn from(s: &str) -> Self {
        s.to_owned().into()
    }
}
impl PartialEq<String> for Text {
    fn eq(&self, s: &String) -> bool {
        self.as_str() == s
    }
}
impl PartialEq<Text> for String {
    fn eq(&self, s: &Text) -> bool {
        self == s.as_str()
    }
}
impl PartialEq<&str> for Text {
    fn eq(&self, s: &&str) -> bool {
        self.as_str() == *s
    }
}
impl PartialEq<Text> for &str {
    fn eq(&self, s: &Text) -> bool {
        *self == s.as_str()
    }
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    rope: Rope,
    revision: u64,
    flat: Arc<OnceLock<Text>>,
}
impl Snapshot {
    pub fn new(source: Text) -> Self {
        Self {
            rope: Rope::from_str(&source),
            revision: 0,
            flat: Arc::new(OnceLock::from(source)),
        }
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn len(&self) -> usize {
        self.rope.len_bytes()
    }
    pub fn is_empty(&self) -> bool {
        self.rope.len_bytes() == 0
    }
    pub fn text(&self) -> Text {
        self.flat
            .get_or_init(|| self.rope.to_string().into())
            .clone()
    }
    pub fn rope(&self) -> &Rope {
        &self.rope
    }
    pub fn reconcile(&self, current: &str) -> Self {
        let mut prefix = 0;
        for chunk in self.rope.chunks() {
            let remaining = &current.as_bytes()[prefix.min(current.len())..];
            let n = websmith_native::common_prefix(chunk.as_bytes(), remaining);
            prefix += n;
            if n < chunk.len() {
                break;
            }
        }
        if prefix == self.len() && prefix == current.len() {
            return self.clone();
        }
        while !current.is_char_boundary(prefix)
            || self.rope.char_to_byte(self.rope.byte_to_char(prefix)) != prefix
        {
            prefix -= 1;
        }
        let maximum = (self.len() - prefix).min(current.len() - prefix);
        let mut suffix = 0;
        for chunk in self.rope.chunks_at_byte(self.len()).0.reversed() {
            let take = chunk.len().min(maximum - suffix);
            let end = current.len() - suffix;
            let n = websmith_native::common_suffix(
                &chunk.as_bytes()[chunk.len() - take..],
                &current.as_bytes()[end - take..end],
            );
            suffix += n;
            if n < take || suffix == maximum {
                break;
            }
        }
        while !current.is_char_boundary(current.len() - suffix)
            || self
                .rope
                .char_to_byte(self.rope.byte_to_char(self.len() - suffix))
                != self.len() - suffix
        {
            suffix -= 1;
        }
        let mut rope = self.rope.clone();
        let start = rope.byte_to_char(prefix);
        let end = rope.byte_to_char(self.len() - suffix);
        rope.remove(start..end);
        rope.insert(start, &current[prefix..current.len() - suffix]);
        Self {
            rope,
            revision: self
                .revision
                .checked_add(1)
                .expect("Document revision overflow"),
            flat: Arc::new(OnceLock::new()),
        }
    }
}
impl Serialize for Snapshot {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(&self.rope)
    }
}
impl From<String> for Snapshot {
    fn from(source: String) -> Self {
        Self::new(source.into())
    }
}
impl From<&str> for Snapshot {
    fn from(source: &str) -> Self {
        Self::new(source.into())
    }
}
impl PartialEq<&str> for Snapshot {
    fn eq(&self, source: &&str) -> bool {
        self.text() == *source
    }
}
impl<'de> Deserialize<'de> for Snapshot {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Text::deserialize(d).map(Self::new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn snapshots_preserve_prior_revisions_and_utf8_boundaries() {
        for before in ["", "abc", "é 🌊 العربية\r\n", "a"]
            .into_iter()
            .chain(std::iter::once("x"))
        {
            let original = Snapshot::new(before.into());
            for after in ["", "x", "è 🌈 العربية\r\n", "a", "abc", "abc tail"] {
                let next = original.reconcile(after);
                assert_eq!(next.text(), after);
                assert_eq!(original.text(), before);
                assert_eq!(next.revision(), u64::from(before != after));
                assert!(next.text().ptr_eq(&next.text()));
            }
        }
    }
    #[test]
    fn rope_chunk_crossings_and_large_middle_edits_remain_exact() {
        let mut source = "🌊 original text Ελληνικά\n".repeat(10000);
        let old = Snapshot::new(source.clone().into());
        for point in [0, 500, 1000, source.len() / 2, source.len()] {
            let mut at = point.min(source.len());
            while !source.is_char_boundary(at) {
                at -= 1;
            }
            source.insert_str(at, " الجديدة 🦀");
            let updated = old.reconcile(&source);
            assert_eq!(updated.text(), source);
        }
    }
}
