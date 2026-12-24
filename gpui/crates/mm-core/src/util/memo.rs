//! What a module keeps for the last table it was asked about, as the TypeScript keeps a cache per
//! text: here a table is told apart by its length and CRC, cheap next to reading it again.

use std::sync::{Arc, Mutex};

/// What empties each slot that holds an answer.
static FULL: Mutex<Vec<Box<dyn Fn() + Send>>> = Mutex::new(Vec::new());

/// A slot holding the answer for one text.
pub type Slot<T> = Mutex<Option<(usize, u32, Arc<T>)>>;

/// `make(text)`, or what it gave last time for the same text.
pub fn per_text<T: Send + Sync + 'static, E>(
    slot: &'static Slot<T>,
    text: &[u8],
    make: impl FnOnce(&[u8]) -> Result<T, E>,
) -> Result<Arc<T>, E> {
    let crc = crc32fast::hash(text);
    if let Some((len, c, v)) = slot.lock().unwrap().as_ref() {
        if *len == text.len() && *c == crc {
            return Ok(v.clone());
        }
    }
    let v = Arc::new(make(text)?);
    if slot.lock().unwrap().replace((text.len(), crc, v.clone())).is_none() {
        FULL.lock().unwrap_or_else(|e| e.into_inner()).push(Box::new(|| *slot.lock().unwrap() = None));
    }
    Ok(v)
}

/// Every answer kept, let go: each is made again when it is next asked for (owner_rest.rs).
pub fn let_go() {
    let full = std::mem::take(&mut *FULL.lock().unwrap_or_else(|e| e.into_inner()));
    for empty in full {
        empty();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_let_go_is_made_again_when_asked_for() {
        static SLOT: Slot<usize> = Mutex::new(None);
        let made = std::cell::Cell::new(0);
        let ask = || {
            per_text(&SLOT, b"table", |t| {
                made.set(made.get() + 1);
                Ok::<_, ()>(t.len())
            })
            .unwrap()
        };
        assert_eq!((*ask(), *ask(), made.get()), (5, 5, 1));
        let_go();
        assert!(SLOT.lock().unwrap().is_none());
        assert_eq!((*ask(), made.get()), (5, 2));
    }
}
