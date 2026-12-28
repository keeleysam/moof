/*!
The compiled predicates this library remembers by their id (spec/foundation/wire.md, "Ids"), so that evaluating one again takes neither its encoding nor reading it.

Each copy of the library has one cache: each instance of a WebAssembly module its own, and a process that links the library natively one for all its threads.
*/

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use crate::foundation::compiled::NSPredicate;

/// Id is the SHA-256 of an encoding without its derived member.
pub(crate) type Id = [u8; 32];

/// MAX_PREDICATES is how many predicates are kept.
const MAX_PREDICATES: usize = 1024;

/**
MAX_TEXT is how many bytes their encodings have in all, each without its derived member.

It is small because a tree can take far more memory than its text, and in WebAssembly that memory is the instance's: 4 MiB of nested arrays or of one-key dictionaries take about 80 MiB, and with reading the longest of them about 130 MiB.
*/
const MAX_TEXT: usize = 4 << 20;

/// MAX_ONE is the longest encoding that is kept.
const MAX_ONE: usize = 1 << 20;

static CACHE: Shared<Arc<NSPredicate>> = Shared::new();

/// find is the predicate with an id, if it is still kept.
pub(crate) fn find(id: &Id) -> Option<Arc<NSPredicate>> {
    CACHE.with(|c| c.get(id))
}

/// keep remembers a predicate by its id. length is that of its encoding without the derived member.
pub(crate) fn keep(id: Id, length: usize, predicate: Arc<NSPredicate>) {
    // what this drops, it drops here, once other threads can go on
    CACHE.with(|c| c.insert(id, length, predicate));
}

struct Shared<T>(Mutex<Cache<T>>);

impl<T: Clone> Shared<T> {
    const fn new() -> Shared<T> {
        Shared(Mutex::new(Cache::new()))
    }

    // with runs f alone on the cache. After a panic in f the cache can be half changed, so the next caller starts an empty one.
    fn with<R>(&self, f: impl FnOnce(&mut Cache<T>) -> R) -> R {
        let mut broken = None;
        let mut cache = self.0.lock().unwrap_or_else(|e| {
            let mut cache = e.into_inner();
            broken = Some(std::mem::replace(&mut *cache, Cache::new()));
            self.0.clear_poison();
            cache
        });
        let result = f(&mut cache);
        // broken is dropped after this, not under the lock
        drop(cache);
        result
    }
}

/// Cache keeps the values used last, within the bounds. Each of its operations takes a few steps in a sorted map, however many it keeps.
struct Cache<T> {
    entries: BTreeMap<Id, Entry<T>>,
    /// the ids by when each was used last
    by_use: BTreeMap<u64, Id>,
    /// how many times any was used
    uses: u64,
    /// the lengths of all of them
    text: usize,
}

struct Entry<T> {
    value: T,
    length: usize,
    used: u64,
}

impl<T: Clone> Cache<T> {
    const fn new() -> Cache<T> {
        Cache {
            entries: BTreeMap::new(),
            by_use: BTreeMap::new(),
            uses: 0,
            text: 0,
        }
    }

    fn get(&mut self, id: &Id) -> Option<T> {
        let entry = self.entries.get_mut(id)?;
        // the one used last often comes again, and is where it belongs
        if entry.used != self.uses {
            self.by_use.remove(&entry.used);
            self.uses += 1;
            entry.used = self.uses;
            self.by_use.insert(self.uses, *id);
        }
        Some(entry.value.clone())
    }

    // insert keeps a value, and returns what it doesn't keep: those that make room for it, or the value itself where it is too long or there already.
    fn insert(&mut self, id: Id, length: usize, value: T) -> Vec<T> {
        if length > MAX_ONE || self.get(&id).is_some() {
            return vec![value];
        }
        let mut dropped = Vec::new();
        while self.entries.len() >= MAX_PREDICATES || self.text + length > MAX_TEXT {
            let (_, oldest) = self.by_use.pop_first().expect("a full cache has an oldest");
            let entry = self.entries.remove(&oldest).expect("each id has its entry");
            self.text -= entry.length;
            dropped.push(entry.value);
        }
        self.uses += 1;
        self.text += length;
        self.by_use.insert(self.uses, id);
        self.entries.insert(id, Entry { value, length, used: self.uses });
        dropped
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    fn id(n: usize) -> Id {
        let mut id = [0; 32];
        id[..8].copy_from_slice(&n.to_le_bytes());
        id
    }

    // The cache keeps and forgets what a plain list in order of use does.
    #[test]
    fn it_forgets_as_a_list_in_order_of_use_does() {
        let mut cache = Cache::new();
        let mut list: Vec<(usize, usize)> = Vec::new();
        let mut random = 1u64;
        let mut next = |below: usize| {
            random = random.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (random >> 33) as usize % below
        };
        let (mut hits, mut crowded, mut long) = (0, 0, 0);
        for step in 0..60_000 {
            let n = next(3000);
            let at = list.iter().position(|(m, _)| *m == n);
            if next(3) == 0 {
                assert_eq!(cache.get(&id(n)), at.map(|_| n), "step {step}");
                hits += usize::from(at.is_some());
                if let Some(at) = at {
                    let used = list.remove(at);
                    list.push(used);
                }
                continue;
            }
            // short ones for a while, which their number bounds, then long ones, which their text does
            let length = if step % 20_000 < 10_000 { next(100) } else { next(MAX_ONE + MAX_ONE / 50) };
            let mut dropped = Vec::new();
            if length > MAX_ONE {
                long += 1;
                dropped.push(n);
            } else if let Some(at) = at {
                let used = list.remove(at);
                list.push(used);
                dropped.push(n);
            } else {
                while list.len() == MAX_PREDICATES || list.iter().map(|(_, l)| l).sum::<usize>() + length > MAX_TEXT {
                    crowded += usize::from(list.len() == MAX_PREDICATES);
                    dropped.push(list.remove(0).0);
                }
                list.push((n, length));
            }
            assert_eq!(cache.insert(id(n), length, n), dropped, "step {step}");
            assert_eq!((cache.entries.len(), cache.by_use.len()), (list.len(), list.len()));
            assert_eq!(cache.text, list.iter().map(|(_, l)| l).sum::<usize>());
        }
        assert!(hits > 100 && crowded > 100 && long > 10, "{hits} {crowded} {long}");
    }

    // Each bound is one that is still within it.
    #[test]
    fn the_limits_are_exact() {
        let mut cache = Cache::new();
        assert_eq!(cache.insert(id(0), MAX_ONE, 0), Vec::<usize>::new(), "of exactly the longest length");
        assert_eq!(cache.insert(id(100), MAX_ONE + 1, 100), [100], "one byte longer than that");
        for n in 1..MAX_TEXT / MAX_ONE {
            assert_eq!(cache.insert(id(n), MAX_ONE, n), Vec::<usize>::new());
        }
        assert_eq!((cache.text, cache.entries.len()), (MAX_TEXT, MAX_TEXT / MAX_ONE), "full to exactly the text limit");
        assert_eq!(cache.insert(id(101), 0, 101), Vec::<usize>::new(), "nothing makes room for no text");
        assert_eq!(cache.text, MAX_TEXT);
        assert_eq!(cache.insert(id(102), 1, 102), [0], "one byte more than the text limit");
        assert_eq!(cache.text, MAX_TEXT - MAX_ONE + 1);

        // one of no length still counts toward their number
        let mut cache = Cache::new();
        for n in 0..MAX_PREDICATES {
            assert_eq!(cache.insert(id(n), 0, n), Vec::<usize>::new());
        }
        assert_eq!(cache.insert(id(MAX_PREDICATES), 0, MAX_PREDICATES), [0]);
    }

    #[test]
    fn a_panic_does_not_poison_it() {
        let shared: Shared<usize> = Shared::new();
        shared.with(|c| c.insert(id(1), 1, 1));
        assert!(catch_unwind(AssertUnwindSafe(|| shared.with(|_| panic!("a bug")))).is_err());
        // it starts again empty, and goes on keeping
        assert_eq!(shared.with(|c| c.get(&id(1))), None);
        shared.with(|c| c.insert(id(2), 1, 2));
        assert_eq!(shared.with(|c| c.get(&id(2))), Some(2));
    }

    /// Probe asks, as the last of its clones is dropped, that the cache it was in isn't locked.
    struct Probe(&'static Shared<Arc<Probe>>);

    impl Drop for Probe {
        fn drop(&mut self) {
            assert!(self.0 .0.try_lock().is_ok(), "dropped under the lock");
            DROPPED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }

    static PROBED: Shared<Arc<Probe>> = Shared::new();
    static DROPPED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    #[test]
    fn nothing_is_dropped_under_the_lock() {
        let keep = |n: usize, length: usize| drop(PROBED.with(|c| c.insert(id(n), length, Arc::new(Probe(&PROBED)))));
        let dropped = || DROPPED.load(std::sync::atomic::Ordering::Relaxed);
        for n in 0..MAX_PREDICATES {
            keep(n, 1);
        }
        assert_eq!(dropped(), 0);
        keep(MAX_PREDICATES, 1);
        assert_eq!(dropped(), 1, "the oldest");
        keep(MAX_PREDICATES, 1);
        assert_eq!(dropped(), 2, "one that is there already");
        keep(MAX_PREDICATES + 1, MAX_ONE + 1);
        assert_eq!(dropped(), 3, "one too long");
        let _ = catch_unwind(AssertUnwindSafe(|| PROBED.with(|_| panic!("a bug"))));
        PROBED.with(|_| ());
        assert_eq!(dropped(), 3 + MAX_PREDICATES, "all of them, after a panic");
    }
}
