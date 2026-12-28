/*!
The variables that a caller has this library keep (spec/foundation/wire.md, "Kept variables"), so that evaluating with a long list many times takes neither its text nor reading it.

They are kept until the caller has them forgotten, and by this copy of the library alone, as in cache.rs.
*/

use std::sync::{Arc, Mutex, MutexGuard};

use crate::foundation::Variables;

struct Kept {
    /// in the order of their numbers
    all: Vec<(i64, Arc<Variables>)>,
    /// how many there have been, so that no number comes twice
    count: i64,
}

static KEPT: Mutex<Kept> = Mutex::new(Kept { all: Vec::new(), count: 0 });

// Nothing that is done with it stops halfway, so it is whole even after a panic.
fn kept() -> MutexGuard<'static, Kept> {
    KEPT.lock().unwrap_or_else(|e| e.into_inner())
}

impl Kept {
    fn at(&self, number: i64) -> Option<usize> {
        self.all.binary_search_by_key(&number, |(number, _)| *number).ok()
    }
}

/// keep keeps variables, and gives the number that finds them.
pub(crate) fn keep(variables: Variables) -> i64 {
    let variables = Arc::new(variables);
    let mut kept = kept();
    kept.count += 1;
    let number = kept.count;
    kept.all.push((number, variables));
    number
}

pub(crate) fn find(number: i64) -> Option<Arc<Variables>> {
    let kept = kept();
    let at = kept.at(number)?;
    Some(kept.all[at].1.clone())
}

/// forget says whether there was something to forget. An evaluation that has it goes on with it.
pub(crate) fn forget(number: i64) -> bool {
    let mut kept = kept();
    let forgotten = kept.at(number).map(|at| kept.all.remove(at));
    // the values are dropped once other threads can go on
    drop(kept);
    forgotten.is_some()
}
