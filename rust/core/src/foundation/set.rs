//! The set, which has each of its items once. Which ones are one item depends on the release.

use std::borrow::Cow;
use std::cmp::Ordering;
use std::fmt;
use std::panic::{RefUnwindSafe, UnwindSafe};
use std::sync::{Arc, OnceLock};

use crate::foundation::behavior::{SETS_COMPARE_NUMBERS_EXACTLY, SETS_TELL_A_BOOLEAN_FROM_AN_INTEGER, SETS_TELL_A_BOOLEAN_FROM_A_REAL, SETS_TELL_MINUS_ZERO_FROM_ZERO};
use crate::foundation::value::{num, Value};
use crate::foundation::view::{bits, same};

/**
Set is the items of a set. It is in one order whatever order they were given in, so that a set has one text: nil, numbers and booleans by their value, strings, dates, data, arrays, sets, dictionaries, as spec/foundation/wire.md has it.

Items that are one item on some releases, such as 1 and true, are next to each other in the order they were given in, since a set keeps the first of them. Whatever reads the items asks for those of a release.

Two sets are `==` if each has the items of the other, whatever order they were given in. An item is another one if its type is, so 1 isn't true or 1.0 there, 0.0 isn't -0.0, and a NaN is a NaN.
*/
#[derive(Clone)]
pub struct Set(Arc<Inside>);

struct Inside {
    all: Vec<Value>,
    /// None if no two items are of one rank, as in nearly every set. Then all of them are items on every release.
    mixed: Option<Box<Mixed>>,
}

struct Mixed {
    /// where each group starts, which is the items of one rank
    groups: Vec<u32>,
    /// the places of the items with each group in the order of tie
    by_tie: Vec<u32>,
    /// what each kind of release makes of the set, which is worked out when one first asks. A set can be compared with thousands of others.
    kept: Box<dyn Keeps>,
}

/// Keeps has a place for what is kept for each kind of release. It is a trait so that Clippy doesn't warn whoever has nodes in a HashSet about a key that can change: nothing that is kept changes what a set is equal to, or its hash.
trait Keeps: Send + Sync + UnwindSafe + RefUnwindSafe {
    fn of(&self, apart: Apart) -> &OnceLock<Box<Kept>>;
}

impl Keeps for [OnceLock<Box<Kept>>; Apart::KINDS] {
    fn of(&self, apart: Apart) -> &OnceLock<Box<Kept>> {
        &self[apart.kind()]
    }
}

fn nothing_kept() -> Box<dyn Keeps> {
    Box::new(<[OnceLock<Box<Kept>>; Apart::KINDS]>::default())
}

/// Kept is the items that a set has on a release.
struct Kept {
    /// the places of the items in the order given, then the same ones with each group in the order of form, then for each of those how far alike goes with the one before it, then where each group starts in all of these
    places: Box<[u32]>,
    count: usize,
    /// what weigh says of the items
    weight: Weight,
}

/// Members is some items of a set, or all of a list.
#[derive(Clone, Copy)]
pub(crate) struct Members<'a> {
    all: &'a [Value],
    /// the places of the items, or None for all of them
    places: Option<&'a [u32]>,
}

impl<'a> Members<'a> {
    pub fn of_list(all: &'a [Value]) -> Members<'a> {
        Members { all, places: None }
    }

    pub fn len(self) -> usize {
        self.places.map_or(self.all.len(), <[u32]>::len)
    }

    pub fn get(self, i: usize) -> Option<&'a Value> {
        match self.places {
            Some(places) => places.get(i).map(|at| &self.all[*at as usize]),
            None => self.all.get(i),
        }
    }

    /// as_list is the items as a list, which copies them if they aren't all of them.
    pub fn as_list(self) -> Cow<'a, [Value]> {
        match self.places {
            Some(_) => Cow::Owned(self.iter().cloned().collect()),
            None => Cow::Borrowed(self.all),
        }
    }

    pub fn iter(self) -> impl ExactSizeIterator<Item = &'a Value> {
        (0..self.len()).map(move |i| self.get(i).expect("a place of an item"))
    }
}

impl fmt::Debug for Set {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_set().entries(self.all()).finish()
    }
}

impl PartialEq for Set {
    fn eq(&self, other: &Set) -> bool {
        self.all().len() == other.all().len() && self.starts() == other.starts() && self.by_tie().zip(other.by_tie()).all(|(a, b)| same(a, b))
    }
}

/// Apart is what a release has as two items of a set where the newest has one.
#[derive(Clone, Copy)]
pub(crate) struct Apart {
    /// true and 1
    pub integers: bool,
    /// true and 1.0
    pub reals: bool,
    /// 0.0 and -0.0
    pub zeros: bool,
    /// 2^53 + 1 and the real 2^53
    pub exact: bool,
}

impl Apart {
    const KINDS: usize = 4;

    // kind is a number for each of what of can return: 0 for the newest, 1 for 10.4, 2 for 10.7, and 3 for 10.5 and 10.6.
    fn kind(self) -> usize {
        usize::from(self.reals) + usize::from(self.zeros) + usize::from(self.exact)
    }

    pub const NEWEST: Apart = Apart {
        integers: false,
        reals: false,
        zeros: false,
        exact: false,
    };

    pub fn of(version: [u32; 3]) -> Apart {
        // every comparison asks, so the releases that have none of it are told by one look
        if version[0] > 10 {
            return Apart::NEWEST;
        }
        Apart {
            integers: SETS_TELL_A_BOOLEAN_FROM_AN_INTEGER.on(version),
            reals: SETS_TELL_A_BOOLEAN_FROM_A_REAL.on(version),
            zeros: SETS_TELL_MINUS_ZERO_FROM_ZERO.on(version),
            exact: SETS_COMPARE_NUMBERS_EXACTLY.on(version),
        }
    }
}

impl Set {
    /// new is the set of these items. The first one stays of those that are the same.
    pub fn new(items: impl IntoIterator<Item = Value>) -> Set {
        Set::of(items.into_iter().collect())
    }

    pub(crate) fn of(items: Vec<Value>) -> Set {
        let mut all = sorted(items, &rank);
        let (mut groups, mut by_tie) = (Vec::new(), Vec::new());
        if all.windows(2).any(|w| rank(&w[0], &w[1]).is_eq()) {
            let mut left = std::mem::take(&mut all).into_iter().peekable();
            while let Some(first) = left.next() {
                let mut group = vec![first];
                while let Some(v) = left.next_if(|v| rank(&group[0], v).is_eq()) {
                    group.push(v);
                }
                let from = all.len();
                groups.push(from as u32);
                if group.len() > 1 {
                    // the first one stays of those that are the same
                    let places = in_order(group.len(), &|a, b| tie(&group[a], &group[b]));
                    let mut stays = vec![true; group.len()];
                    places.windows(2).for_each(|w| stays[w[1] as usize] = tie(&group[w[0] as usize], &group[w[1] as usize]).is_ne());
                    let mut stays = stays.into_iter();
                    group.retain(|_| stays.next() == Some(true));
                    // integers so large that a real is nearest to several of them are different items on every release, so they don't have to be as they were given
                    for whole in group.chunk_by_mut(|a, b| matches!((a, b), (Value::Int(_), Value::Int(_)))).filter(|w| w.len() > 1) {
                        whole.clone_from_slice(&sorted(whole.to_vec(), &tie));
                    }
                }
                by_tie.extend(in_order(group.len(), &|a, b| tie(&group[a], &group[b])).iter().map(|at| at + from as u32));
                all.append(&mut group);
            }
            if groups.len() == all.len() {
                (groups, by_tie) = (Vec::new(), Vec::new());
            }
            all.shrink_to_fit();
        }
        let mixed = (!groups.is_empty()).then(|| Box::new(Mixed { groups, by_tie, kept: nothing_kept() }));
        Set(Arc::new(Inside { all, mixed }))
    }

    /// all is the items, and of those that are one on some releases each.
    pub fn all(&self) -> &[Value] {
        &self.0.all
    }

    // starts is where each group starts, or nothing if each item is a group.
    fn starts(&self) -> &[u32] {
        self.0.mixed.as_ref().map_or(&[], |mixed| &mixed.groups)
    }

    // group is the items of one rank, which are nearly always one.
    fn group(&self, i: usize) -> &[Value] {
        let starts = self.starts();
        match starts.get(i) {
            Some(from) => &self.all()[*from as usize..starts.get(i + 1).map_or(self.all().len(), |to| *to as usize)],
            None => &self.all()[i..=i],
        }
    }

    fn groups(&self) -> impl ExactSizeIterator<Item = &[Value]> {
        let len = self.0.mixed.as_ref().map_or(self.all().len(), |mixed| mixed.groups.len());
        (0..len).map(|i| self.group(i))
    }

    // by_tie is all of the items in the order of rank and then of tie, which doesn't depend on how they were given.
    fn by_tie(&self) -> impl ExactSizeIterator<Item = &Value> {
        let places = self.0.mixed.as_ref().map(|mixed| &*mixed.by_tie);
        Members { all: self.all(), places }.iter()
    }

    /// items is those of a release.
    pub(crate) fn items(&self, apart: Apart) -> Members<'_> {
        Members {
            all: self.all(),
            places: self.kept(apart).map(|kept| &kept.places[..kept.count]),
        }
    }

    // sorted is the items of a release in an order that is the same for all sets that write the same.
    pub(crate) fn sorted(&self, apart: Apart) -> Members<'_> {
        Members {
            all: self.all(),
            places: self.kept(apart).map(|kept| &kept.places[kept.count..2 * kept.count]),
        }
    }

    // within is what a group has of the items of a release, in the order of either of the two above.
    fn within<'a>(&self, items: Members<'a>, group: usize, apart: Apart) -> Members<'a> {
        match (self.kept(apart), items.places) {
            (Some(kept), Some(places)) => {
                let starts = &kept.places[3 * kept.count..];
                let to = starts.get(group + 1).map_or(kept.count, |to| *to as usize);
                Members {
                    places: Some(&places[starts[group] as usize..to]),
                    ..items
                }
            }
            _ => Members::of_list(&items.all[group..=group]),
        }
    }

    pub(crate) fn into_items(self, apart: Apart) -> Vec<Value> {
        let places = self.kept(apart).map(|kept| kept.places[..kept.count].to_vec());
        let mut all = Arc::try_unwrap(self.0).map_or_else(|shared| shared.all.clone(), |own| own.all);
        match places {
            Some(places) => places.iter().map(|at| std::mem::replace(&mut all[*at as usize], Value::Null)).collect(),
            None => all,
        }
    }

    fn kept(&self, apart: Apart) -> Option<&Kept> {
        let mixed = self.0.mixed.as_ref()?;
        Some(mixed.kept.of(apart).get_or_init(|| Box::new(self.keep(apart))))
    }

    /*
    keep works out which items are the first ones of those that are one on a release.

    Sorting them by form tells, and only a number between two others (see leaf) takes more, which is to look for each item among those before it. There is an end to that, or some sets of 16,000 lists would take seconds.
    */
    fn keep(&self, apart: Apart) -> Kept {
        let (mut given, mut by_form, mut begins, mut starts) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut from = 0;
        for group in self.groups() {
            starts.push(given.len() as u32);
            // before anything is sorted, so that the sets inside have theirs and it isn't done in the middle of sorting
            let weight = weigh_all(group.iter(), apart);
            let mut places = in_order(group.len(), &|a, b| form(&group[a], &group[b], apart));
            places.dedup_by(|a, b| form(&group[*a as usize], &group[*b as usize], apart).is_eq());
            // how far two items begin in the same way
            let begin = |a: u32, b: u32| {
                let mut walk = Walk {
                    by_form: true,
                    known: 0,
                    same: 0,
                    left: &mut (usize::MAX - 1),
                };
                alike(&group[a as usize], &group[b as usize], apart, &mut walk);
                walk.same as u32
            };
            let mut alike_to_last = Vec::new();
            if weight.between {
                let mut left = comparisons(weight.size);
                // those that stay so far, as numbers of places and as places
                let (mut order, mut stay) = (Vec::new(), Vec::new());
                for at in in_order(places.len(), &|a, b| places[a].cmp(&places[b])) {
                    let place = places[at as usize];
                    let before = Members { all: group, places: Some(&stay) };
                    if seek(before, &alike_to_last, &group[place as usize], false, apart, &mut left).is_none() {
                        let i = order.partition_point(|o| *o < at);
                        alike_to_last.insert(i, if i > 0 { begin(stay[i - 1], place) } else { 0 });
                        if i < stay.len() {
                            alike_to_last[i + 1] = begin(place, stay[i]);
                        }
                        order.insert(i, at);
                        stay.insert(i, place);
                    }
                }
                places = stay;
            } else {
                alike_to_last.push(0);
                alike_to_last.extend(places.windows(2).map(|w| begin(w[0], w[1])));
            }
            given.extend(in_order(places.len(), &|a, b| places[a].cmp(&places[b])).iter().map(|at| from + places[*at as usize]));
            by_form.extend(places.iter().map(|at| from + at));
            begins.append(&mut alike_to_last);
            from += group.len() as u32;
        }
        let count = given.len();
        let weight = weigh_all(given.iter().map(|at| &self.all()[*at as usize]), apart);
        given.append(&mut by_form);
        given.append(&mut begins);
        given.append(&mut starts);
        Kept { places: given.into(), count, weight }
    }

    /// find is an item that is the same one as a value. There can be more than one if the value has a number between two others.
    pub(crate) fn find(&self, v: &Value, apart: Apart) -> Option<&Value> {
        let Some(mixed) = &self.0.mixed else {
            let at = self.all().partition_point(|item| rank(item, v).is_lt());
            return self.all().get(at).filter(|item| is_one(item, v, apart));
        };
        let at = mixed.groups.partition_point(|at| rank(&self.all()[*at as usize], v).is_lt());
        if at == mixed.groups.len() || rank(&self.group(at)[0], v).is_ne() {
            return None;
        }
        let sorted = self.within(self.sorted(apart), at, apart);
        if sorted.len() == 1 {
            return sorted.get(0).filter(|item| is_one(item, v, apart));
        }
        let weight = weigh(v, apart);
        let places = sorted.places.unwrap_or_default();
        let place = places.partition_point(|at| form(&self.all()[*at as usize], v, apart).is_lt());
        let exact = sorted.get(place).filter(|item| form(item, v, apart).is_eq());
        if exact.is_some() || !weight.between && self.kept(apart).is_some_and(|kept| !kept.weight.between) {
            return exact;
        }
        // a large set can be asked for thousands of values, so this grows with the value alone
        self.seek(at, v, false, apart, &mut (500 + 20 * weight.size))
    }

    // seek is seek for a group of the items on a release.
    fn seek(&self, group: usize, v: &Value, turned: bool, apart: Apart, left: &mut usize) -> Option<&Value> {
        let sorted = self.within(self.sorted(apart), group, apart);
        let alike_to_last = self.kept(apart).map_or(&[][..], |kept| {
            let from = kept.places[3 * kept.count + group] as usize;
            &kept.places[2 * kept.count..][from..from + sorted.len()]
        });
        seek(sorted, alike_to_last, v, turned, apart, left)
    }

    /// equals says whether each has the items of the other on a release.
    pub(crate) fn equals(&self, other: &Set, apart: Apart) -> bool {
        if Arc::ptr_eq(&self.0, &other.0) {
            return true;
        }
        if self.groups().len() != other.groups().len() {
            return false;
        }
        if self.0.mixed.is_none() && other.0.mixed.is_none() {
            return self.all().iter().zip(other.all()).all(|(a, b)| is_one(a, b, apart));
        }
        if self.items(apart).len() != other.items(apart).len() {
            return false;
        }
        if form_of_sets(self, other, apart).is_eq() {
            return true;
        }
        // what comes after this looks at all of both, so a small set and a large one have to be told apart before
        if self.groups().zip(other.groups()).any(|(a, b)| rank(&a[0], &b[0]).is_ne()) {
            return false;
        }
        let (a, b) = (self.weigh(apart), other.weigh(apart));
        (a.between || b.between) && self.has_each_of(other, apart, &mut comparisons(a.size.min(b.size)))
    }

    // has_each_of says whether the sets have as many items on a release, and each item of this one is one with an item of the other. That is all that a Mac looks at, but here the numbers in them have to have the same values too.
    fn has_each_of(&self, other: &Set, apart: Apart, left: &mut usize) -> bool {
        let (ours, theirs) = (self.sorted(apart), other.sorted(apart));
        let groups = self.groups().len();
        ours.len() == theirs.len()
            && groups == other.groups().len()
            && (0..groups).all(|group| {
                let (a, b) = (self.within(ours, group, apart), other.within(theirs, group, apart));
                // both are sorted, so an item is most likely at the same place
                a.iter()
                    .enumerate()
                    .all(|(i, v)| b.get(i).is_some_and(|o| is_one_within(v, o, apart, left)) || other.seek(group, v, true, apart, left).is_some())
            })
    }

    fn weigh(&self, apart: Apart) -> Weight {
        self.kept(apart).map_or_else(|| weigh_all(self.all().iter(), apart), |kept| kept.weight)
    }
}

/// sorted is a list in an order, where the items that are equal in it stay as they are.
pub(crate) fn sorted(mut items: Vec<Value>, by: &dyn Fn(&Value, &Value) -> Ordering) -> Vec<Value> {
    if items.is_sorted_by(|a, b| by(a, b).is_le()) {
        return items;
    }
    let places = in_order(items.len(), &|a, b| by(&items[a], &items[b]));
    places.iter().map(|at| std::mem::replace(&mut items[*at as usize], Value::Null)).collect()
}

/*
in_order is the places of so many items in an order, where those that are equal in it stay as they are. The standard library's sort would be some 6 KB more of WebAssembly in each place.
*/
pub(crate) fn in_order(items: usize, by: &dyn Fn(usize, usize) -> Ordering) -> Vec<u32> {
    fn sort(places: &mut [u32], by: &dyn Fn(usize, usize) -> Ordering) {
        if places.is_sorted_by(|a, b| by(*a as usize, *b as usize).is_le()) {
            return;
        }
        let (first, last) = places.split_at_mut(places.len() / 2);
        sort(first, by);
        sort(last, by);
        let (first, mut at) = (first.to_vec(), first.len());
        let mut to = 0;
        for v in first {
            while at < places.len() && by(places[at] as usize, v as usize).is_lt() {
                places[to] = places[at];
                (to, at) = (to + 1, at + 1);
            }
            places[to] = v;
            to += 1;
        }
    }
    let mut places: Vec<u32> = (0..items as u32).collect();
    sort(&mut places, by);
    places
}

// comparisons is how many of them go with the size of some items. A number is nine, so that is each one with some 70 others in a large set, and a small one has enough for all of its items.
fn comparisons(size: usize) -> usize {
    10_000 + 8 * size
}

/// Weight is about how many bytes it would take to write a value down, and whether a number in it is between two others.
#[derive(Clone, Copy)]
struct Weight {
    size: usize,
    between: bool,
}

fn weigh_all<'a>(items: impl Iterator<Item = &'a Value>, apart: Apart) -> Weight {
    items.map(|v| weigh(v, apart)).fold(Weight { size: 9, between: false }, |all, v| Weight {
        size: all.size + v.size,
        between: all.between | v.between,
    })
}

fn weigh(v: &Value, apart: Apart) -> Weight {
    steps();
    match v {
        Value::Array(items) => weigh_all(items.iter(), apart),
        Value::Dictionary(items) => {
            let weight = weigh_all(items.values(), apart);
            Weight {
                size: weight.size + items.keys().map(|k| 8 + k.len()).sum::<usize>(),
                ..weight
            }
        }
        Value::Set(s) => s.weigh(apart),
        Value::String(s) => Weight { size: 9 + s.len(), between: false },
        Value::Data(b) => Weight { size: 9 + b.len(), between: false },
        _ => Weight { size: 9, between: leaf(v, apart).2 },
    }
}

/*
form is an order in which two values are equal if they are one item of a set on a release, and otherwise not, unless leaf says that a number in one of them is between two others.
*/
fn form(a: &Value, b: &Value, apart: Apart) -> Ordering {
    steps();
    let (x, y) = (leaf(a, apart), leaf(b, apart));
    (x.0, x.1).cmp(&(y.0, y.1)).then_with(|| match (a, b) {
        (Value::String(a), Value::String(b)) => a.cmp(b),
        (Value::Data(a), Value::Data(b)) => a.cmp(b),
        (Value::Symbol(a), Value::Symbol(b)) => a.name().cmp(&b.name()),
        (Value::Decimal(a), Value::Decimal(b)) => a.text.cmp(&b.text),
        (Value::Array(a), Value::Array(b)) => form_each(a.iter().zip(b), apart),
        (Value::Dictionary(a), Value::Dictionary(b)) => a.keys().cmp(b.keys()).then_with(|| form_each(a.values().zip(b.values()), apart)),
        (Value::Set(a), Value::Set(b)) => form_of_sets(a, b, apart),
        _ => Ordering::Equal,
    })
}

fn form_each<'a>(mut each: impl Iterator<Item = (&'a Value, &'a Value)>, apart: Apart) -> Ordering {
    each.find_map(|(a, b)| Some(form(a, b, apart)).filter(|order| order.is_ne())).unwrap_or(Ordering::Equal)
}

fn form_of_sets(a: &Set, b: &Set, apart: Apart) -> Ordering {
    let (a, b) = (a.sorted(apart), b.sorted(apart));
    a.len().cmp(&b.len()).then_with(|| form_each(a.iter().zip(b.iter()), apart))
}

/*
leaf is a number for the kind of a value and one for what it is, so that two numbers have the same ones if they are one item of a set on a release, and otherwise not. For what has values inside the second one is how many.

It also returns whether that isn't all, since a number is between two others: it is one item with each of them, and they are two. This is so for a real from 2^53 up and the integers that it is nearest to, on 10.7 for the integer 1 with true and 1.0, and from 10.5 to 10.7 for the integer 0. Such a number has its own form, and is_one has to tell.
*/
fn leaf(v: &Value, apart: Apart) -> (u8, u64, bool) {
    let past = (1u64 << 53) as f64;
    // -0.0 as 0.0
    let real = |f: f64| bits(f + 0.0);
    match v {
        Value::Char(c) => leaf(&Value::Int((*c).into()), apart),
        Value::Null => (0, 0, false),
        Value::Bool(b) => (if apart.reals { 1 } else { 2 }, real(f64::from(u8::from(*b))), false),
        Value::Int(i) => {
            let between = *i == 0 && apart.zeros || matches!(i, 0 | 1) && apart.reals && !apart.integers;
            if between || (*i as f64).abs() >= past {
                (3, *i as u64, between)
            } else {
                (2, real(*i as f64), false)
            }
        }
        Value::Real(f) if f.abs() >= past && f.abs() <= -(i64::MIN as f64) => {
            // the integer of its value, if there is one
            let whole = (apart.exact && *f < -(i64::MIN as f64)).then_some(*f as i64);
            (if whole.is_some() { 3 } else { 4 }, whole.map_or(f.to_bits(), |i| i as u64), !apart.exact)
        }
        Value::Real(f) => (2, if apart.zeros { bits(*f) } else { real(*f) }, false),
        Value::Date(d) => (5, real(d.as_seconds()), false),
        Value::Opaque(o) => (6, o.id as u64, false),
        Value::Symbol(_) => (7, 0, false),
        Value::Decimal(_) => (8, 0, true),
        Value::String(_) => (9, 0, false),
        Value::Data(_) => (10, 0, false),
        Value::Array(items) => (11, items.len() as u64, false),
        Value::Dictionary(items) => (12, items.len() as u64, false),
        Value::Set(_) => (13, 0, false),
    }
}

// steps counts what is looked at, for the tests of how the time grows.
#[cfg(not(test))]
fn steps() {}
#[cfg(test)]
use tests::steps;

// rank is the order of two values, in which those that are one item on any release are equal: numbers by their doubles, text and data by their bytes, and collections by their items.
fn rank(a: &Value, b: &Value) -> Ordering {
    steps();
    let kind = |v: &Value| match v {
        Value::Null => 0,
        Value::Bool(_) | Value::Int(_) | Value::Char(_) | Value::Real(_) | Value::Decimal(_) => 1,
        Value::String(_) => 2,
        Value::Date(_) => 3,
        Value::Data(_) => 4,
        Value::Array(_) => 5,
        Value::Set(_) => 6,
        Value::Dictionary(_) => 7,
        Value::Opaque(_) => 8,
        Value::Symbol(_) => 9,
    };
    // a NaN is the largest
    let number = |a: f64, b: f64| a.partial_cmp(&b).unwrap_or_else(|| a.is_nan().cmp(&b.is_nan()));
    match (a, b) {
        (Value::String(a), Value::String(b)) => a.cmp(b),
        (Value::Date(a), Value::Date(b)) => number(a.as_seconds(), b.as_seconds()),
        (Value::Data(a), Value::Data(b)) => a.cmp(b),
        (Value::Array(a), Value::Array(b)) => rank_each(a.iter().map(|v| ("", v)), b.iter().map(|v| ("", v))),
        // those that may be one item count as one
        (Value::Set(a), Value::Set(b)) => rank_each(a.groups().map(|g| ("", &g[0])), b.groups().map(|g| ("", &g[0]))),
        (Value::Dictionary(a), Value::Dictionary(b)) => rank_each(a.iter().map(|(k, v)| (&**k, v)), b.iter().map(|(k, v)| (&**k, v))),
        (Value::Opaque(a), Value::Opaque(b)) => a.id.cmp(&b.id),
        _ => match (num(a), num(b)) {
            (Some((a, _)), Some((b, _))) => number(a, b),
            _ => kind(a).cmp(&kind(b)),
        },
    }
}

fn rank_each<'a>(mut a: impl Iterator<Item = (&'a str, &'a Value)>, mut b: impl Iterator<Item = (&'a str, &'a Value)>) -> Ordering {
    loop {
        let order = match (a.next(), b.next()) {
            (Some((k, a)), Some((l, b))) => k.cmp(l).then_with(|| rank(a, b)),
            (None, None) => return Ordering::Equal,
            (a, b) => a.is_some().cmp(&b.is_some()),
        };
        if order.is_ne() {
            return order;
        }
    }
}

// tie is the order of two values of one rank by what they still differ in, their types or the bits of a real. Those that are equal in it are the same.
fn tie(a: &Value, b: &Value) -> Ordering {
    steps();
    let first = |mut each: &mut dyn Iterator<Item = (&Value, &Value)>| (&mut each).map(|(a, b)| tie(a, b)).find(|o| o.is_ne()).unwrap_or(Ordering::Equal);
    let number = |v: &Value| match v {
        Value::Bool(_) => (0, 0),
        Value::Int(i) => (1, *i as u64),
        Value::Char(c) => (1, i64::from(*c) as u64),
        Value::Real(f) => (2, bits(*f)),
        _ => (3, 0),
    };
    match (a, b) {
        (Value::Array(a), Value::Array(b)) => first(&mut a.iter().zip(b)),
        (Value::Dictionary(a), Value::Dictionary(b)) => first(&mut a.values().zip(b.values())),
        // how many there are first, or what only one of them has would be left out
        (Value::Set(a), Value::Set(b)) => a
            .all()
            .len()
            .cmp(&b.all().len())
            .then_with(|| a.starts().cmp(b.starts()))
            .then_with(|| first(&mut a.by_tie().zip(b.by_tie()))),
        (Value::Date(a), Value::Date(b)) => a.cmp(b),
        (Value::Decimal(a), Value::Decimal(b)) => a.text.cmp(&b.text),
        _ => number(a).cmp(&number(b)),
    }
}

/// is_one says whether two values are one item of a set.
pub(crate) fn is_one(a: &Value, b: &Value, apart: Apart) -> bool {
    is_one_within(a, b, apart, &mut { usize::MAX })
}

// is_one_within is is_one for as many comparisons as are left, and false after them. usize::MAX is no end.
fn is_one_within(a: &Value, b: &Value, apart: Apart, left: &mut usize) -> bool {
    alike(
        a,
        b,
        apart,
        &mut Walk {
            by_form: false,
            known: 0,
            same: 0,
            left,
        },
    )
}

/// Walk is how alike goes through two values.
struct Walk<'a> {
    /// whether they have to have the same form, and not just be one item
    by_form: bool,
    /// how many of the numbers and texts are known to be alike from another walk
    known: usize,
    /// how many of them were, up to the first that isn't
    same: usize,
    /// how many comparisons are left, where usize::MAX is no end
    left: &'a mut usize,
}

// alike goes through two values in the order of form, for as long as each number or text of the one is one item with that of the other.
fn alike(a: &Value, b: &Value, apart: Apart, walk: &mut Walk) -> bool {
    if *walk.left == 0 {
        return false;
    }
    steps();
    if *walk.left != usize::MAX {
        *walk.left -= 1;
    }
    let same = match (a, b) {
        (Value::Array(a), Value::Array(b)) => return a.len() == b.len() && a.iter().zip(b).all(|(a, b)| alike(a, b, apart, walk)),
        (Value::Dictionary(a), Value::Dictionary(b)) => {
            return a.len() == b.len() && a.iter().zip(b).all(|((k, a), (l, b))| k == l && alike(a, b, apart, walk));
        }
        (Value::Set(a), Value::Set(b)) if *walk.left == usize::MAX => a.equals(b, apart),
        (Value::Set(a), Value::Set(b)) => {
            let (x, y) = (a.sorted(apart), b.sorted(apart));
            if x.len() != y.len() || a.groups().len() != b.groups().len() {
                return false;
            }
            walk.same += 1;
            // with one item of each value there is one that it can be
            if x.len() == a.groups().len() {
                return x.iter().zip(y.iter()).all(|(a, b)| alike(a, b, apart, walk));
            }
            if walk.same < walk.known {
                true
            } else if walk.by_form {
                *walk.left = walk.left.saturating_sub(a.weigh(apart).size / 9);
                form_of_sets(a, b, apart).is_eq()
            } else {
                a.has_each_of(b, apart, walk.left)
            }
        }
        _ if walk.same < walk.known => true,
        _ if walk.by_form => form(a, b, apart).is_eq(),
        (Value::Int(a), Value::Int(b)) => a == b,
        (Value::Decimal(a), Value::Decimal(b)) => a == b,
        (Value::Bool(_), Value::Bool(_)) => a == b,
        (Value::Bool(_), Value::Int(_)) | (Value::Int(_), Value::Bool(_)) if apart.integers => false,
        (Value::Bool(_), Value::Real(_)) | (Value::Real(_), Value::Bool(_)) if apart.reals => false,
        (Value::Int(i), Value::Real(f)) | (Value::Real(f), Value::Int(i)) if apart.exact && f.fract() == 0.0 => *f as i64 == *i && *f < -(i64::MIN as f64),
        (Value::Real(a), Value::Real(b)) if apart.zeros && *a == 0.0 && *b == 0.0 => a.is_sign_negative() == b.is_sign_negative(),
        _ => rank(a, b).is_eq(),
    };
    walk.same += usize::from(same);
    same
}

// FEW is how many items are passed over one by one before it takes fewer steps to jump.
const FEW: usize = 128;

// last_that_begins is the last item that is alike to the one at a place in more than so many numbers and texts. It takes steps that double and then halve.
fn last_that_begins(sorted: Members, mut at: usize, same: usize, apart: Apart, left: &mut usize) -> usize {
    let mut begins = |a: usize, b: usize| {
        let (Some(a), Some(b)) = (sorted.get(a), sorted.get(b)) else { return false };
        let mut walk = Walk {
            by_form: true,
            known: 0,
            same: 0,
            left,
        };
        alike(a, b, apart, &mut walk) || walk.same > same
    };
    let mut step = FEW;
    while begins(at, at + step) {
        at += step;
        step *= 2;
    }
    while step > 0 {
        if begins(at, at + step) {
            at += step;
        }
        step /= 2;
    }
    at
}

/*
seek is an item of one group that is one with a value, for as many comparisons as are left. The items are in the order of form, and alike_to_last has how far each is alike to the one before it.

If an item isn't the one, neither are those that begin in the same way as far as what is different, and they come right after it. So most of them are never compared.

With sets inside, a value can be one with an item and the item not with the value: with N for 2^53, both items of {[N, N], [N + 1, N]} are one with the first of {[N.0, N], [N, N + 1]}, whose second is one with neither. turned asks it of the value and not of the item.
*/
fn seek<'a>(sorted: Members<'a>, alike_to_last: &[u32], v: &Value, turned: bool, apart: Apart, left: &mut usize) -> Option<&'a Value> {
    let (mut at, mut known) = (0, 0);
    while let Some(item) = sorted.get(at) {
        let mut walk = Walk { by_form: false, known, same: 0, left };
        let (a, b) = if turned { (v, item) } else { (item, v) };
        if alike(a, b, apart, &mut walk) {
            return Some(item);
        }
        let same = walk.same;
        if *left == 0 {
            return None;
        }
        // the last one that begins in the same way, first one by one
        let to = at + alike_to_last.iter().skip(at + 1).take(FEW).take_while(|to| **to as usize > same).count();
        at = if to - at < FEW { to } else { last_that_begins(sorted, to, same, apart, left) } + 1;
        // the next one begins like this one that far, and this one like the value
        known = alike_to_last.get(at).map_or(0, |to| same.min(*to as usize));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::cell::Cell;
    use std::slice::from_ref;

    thread_local!(static STEPS: Cell<usize> = const { Cell::new(0) });

    pub(super) fn steps() {
        STEPS.set(STEPS.get() + 1);
    }

    const PAST: i64 = 1 << 53;

    fn list(items: &[Value]) -> Value {
        Value::Array(items.to_vec())
    }

    fn set(items: &[Value]) -> Value {
        Value::Set(Set::new(items.to_vec()))
    }

    fn dictionary(key: &str, v: &Value) -> Value {
        Value::Dictionary([(key.to_string(), v.clone())].into())
    }

    fn object(name: &str, id: i64) -> Value {
        let read = Value::given_from_wire(&json!({"opaque": {"name": name, "id": id}})).unwrap();
        assert!(matches!(read, Value::Opaque(_)));
        read
    }

    // singles are values that are hard to put in order or to tell apart.
    fn singles() -> Vec<Value> {
        let reals = [
            0.0,
            -0.0,
            1.0,
            -1.0,
            0.5,
            f64::NAN,
            -f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            PAST as f64,
            (PAST + 2) as f64,
            i64::MAX as f64,
            i64::MIN as f64,
            5e-324,
        ];
        let whole = [0, 1, -1, PAST - 1, PAST, PAST + 1, PAST + 2, PAST + 3, -PAST, -PAST - 1, i64::MAX, i64::MAX - 1, i64::MIN];
        let wire = [
            json!(null),
            json!(true),
            json!(false),
            json!(""),
            json!("a"),
            json!("B"),
            json!("\u{e9}"),
            json!("e\u{301}"),
            json!({"date": "2001-01-01T00:00:00Z"}),
            json!({"data": ""}),
            json!({"data": "AQ=="}),
        ];
        let mut all: Vec<Value> = reals
            .map(Value::Real)
            .into_iter()
            .chain(whole.map(Value::Int))
            .chain(wire.iter().map(|w| Value::from_wire(w).unwrap()))
            .collect();
        all.extend([object("Thing", 1), object("Thing", 2), object("Other", 1)]);
        all
    }

    // values is singles, and lists, sets and dictionaries of them, some of which hold those.
    fn values() -> Vec<Value> {
        let mut all = singles();
        let deep: Vec<Value> = [
            Value::Int(1),
            Value::Real(1.0),
            Value::Bool(true),
            Value::Real(0.0),
            Value::Real(-0.0),
            Value::Real(f64::NAN),
            Value::Int(PAST),
            Value::Int(PAST + 1),
            Value::Real(PAST as f64),
            Value::Null,
            object("Thing", 1),
        ]
        .into();
        for v in &deep {
            all.extend([list(from_ref(v)), set(from_ref(v)), dictionary("k", v), dictionary("z", v)]);
            all.extend([list(&[set(from_ref(v)), Value::Null]), set(&[dictionary("k", v)]), dictionary("k", &set(&[list(from_ref(v))]))]);
            for other in &deep {
                all.extend([list(&[v.clone(), other.clone()]), set(&[v.clone(), other.clone()])]);
            }
        }
        all.extend([list(&[]), set(&[]), Value::Dictionary([].into())]);
        all
    }

    fn releases() -> [Apart; 5] {
        [[10, 4, 11], [10, 5, 8], [10, 6, 8], [10, 7, 5], [27, 3, 0]].map(Apart::of)
    }

    // What a set keeps doesn't stop a value from being used by many threads at once, or after a panic.
    #[test]
    fn a_value_can_be_shared() {
        fn shared<T: Send + Sync + std::panic::UnwindSafe + std::panic::RefUnwindSafe>() {}
        shared::<Value>();
        let set = Set::new((0..2_000).map(|i| bits_of(i, &Value::Int(0), &Value::Real(-0.0))));
        let counts: Vec<usize> = std::thread::scope(|scope| {
            let asked: Vec<_> = (0..8)
                .map(|i| {
                    scope.spawn({
                        let set = &set;
                        move || set.items(releases()[i % 5]).len()
                    })
                })
                .collect();
            asked.into_iter().map(|thread| thread.join().unwrap()).collect()
        });
        assert_eq!(counts[..3], counts[5..]);
    }

    // The order is one: each two are the same way around, and what is before the one is before all that come after it.
    #[test]
    fn rank_is_an_order_of_all_values() {
        let all = values();
        for a in &all {
            assert!(rank(a, a).is_eq(), "{a:?}");
            for b in &all {
                let ab = rank(a, b);
                assert_eq!(ab, rank(b, a).reverse(), "{a:?} and {b:?}");
                for c in &all {
                    if ab.is_le() && rank(b, c).is_le() {
                        let ac = rank(a, c);
                        assert!(ac.is_le() && (ac.is_lt() || ab.is_eq() && rank(b, c).is_eq()), "{a:?}, {b:?}, {c:?}");
                    }
                }
            }
        }
    }

    // What is one item on some release has one rank, or it wouldn't be found.
    #[test]
    fn one_item_has_one_rank() {
        let all = values();
        for apart in releases() {
            for a in &all {
                assert!(is_one(a, a, apart), "{a:?}");
                for b in &all {
                    let one = is_one(a, b, apart);
                    assert_eq!(one, is_one(b, a, apart), "{a:?} and {b:?}");
                    assert!(!one || rank(a, b).is_eq(), "{a:?} and {b:?}");
                    assert!(!same(a, b) || one, "{a:?} and {b:?}");
                }
            }
        }
    }

    // A set is the same one whatever order its items were given in, and each of them is found in it.
    #[test]
    fn the_order_given_makes_no_difference() {
        let all = values();
        let mut turned = all.clone();
        let sorted = Set::new(all.clone());
        for by in [1, 7, 100] {
            turned.rotate_left(by);
            turned.reverse();
            let other = Set::new(turned.clone());
            assert_eq!(sorted.all().len(), other.all().len());
            assert!(sorted.all().iter().zip(other.all()).all(|(a, b)| rank(a, b).is_eq()));
            for apart in releases() {
                assert!(all.iter().all(|v| sorted.find(v, apart).is_some() && other.find(v, apart).is_some()));
                assert!(all
                    .iter()
                    .filter(|v| !v.is_nil())
                    .all(|v| Set::new(all.iter().filter(|o| !is_one(v, o, apart)).cloned()).find(v, apart).is_none()));
            }
            // without the ones that a release may join, the two are the same to the letter
            let alone = |s: &Set| {
                let runs = s.all().chunk_by(|a, b| rank(a, b).is_eq());
                Set::new(runs.filter(|run| run.len() == 1).map(|run| run[0].clone()))
            };
            assert!(alone(&sorted).all().len() > 30, "{}", alone(&sorted).all().len());
            assert!(same(&Value::Set(alone(&sorted)), &Value::Set(alone(&other))));
        }
    }

    // The items of a release, where what makes them one or two is inside of a list, a set or a dictionary.
    #[test]
    fn items_are_one_by_what_is_inside() {
        let [old, leopard, snow, lion, newest] = releases();
        let (one, real, yes) = (Value::Int(1), Value::Real(1.0), Value::Bool(true));
        let count = |items: &[Value], apart| Set::new(items.to_vec()).items(apart).len();
        let inside: [&dyn Fn(&Value) -> Value; 6] = [
            &Value::clone,
            &|v| list(&[Value::Null, v.clone()]),
            &|v| set(&[Value::Null, v.clone()]),
            &|v| dictionary("k", v),
            &|v| set(&[list(&[dictionary("k", &set(from_ref(v)))])]),
            &|v| dictionary("k", &dictionary("l", &list(&[set(from_ref(v))]))),
        ];
        for put in inside {
            let of = |items: &[&Value]| items.iter().map(|v| put(v)).collect::<Vec<_>>();
            for (items, counts) in [
                (of(&[&one, &yes]), [2, 2, 2, 1, 1]),
                (of(&[&real, &yes]), [2, 2, 2, 2, 1]),
                (of(&[&one, &real]), [1, 1, 1, 1, 1]),
                (of(&[&Value::Real(0.0), &Value::Real(-0.0)]), [1, 2, 2, 2, 1]),
                (of(&[&Value::Int(PAST + 1), &Value::Real(PAST as f64)]), [1, 2, 2, 1, 1]),
                (of(&[&Value::Int(PAST + 1), &Value::Int(PAST)]), [2, 2, 2, 2, 2]),
                (of(&[&Value::Real(f64::NAN), &Value::Real(-f64::NAN)]), [1, 1, 1, 1, 1]),
                (of(&[&object("Thing", 1), &object("Other", 1), &object("Thing", 2)]), [2, 2, 2, 2, 2]),
            ] {
                assert_eq!([old, leopard, snow, lion, newest].map(|apart| count(&items, apart)), counts, "{items:?}");
            }
            // the first one stays
            for (first, second) in [(&one, &yes), (&yes, &one), (&real, &one)] {
                let set = Set::new([put(first), put(second)]);
                assert!(same(set.items(newest).get(0).unwrap(), &put(first)));
            }
        }
    }

    /*
    Plain is a value by the rules for sets in their plainest form: every item is compared with every other, in the order given, without an end to it. What it says is what the set of the library has to say.
    */
    #[derive(Clone, Debug)]
    enum Plain {
        One(Value),
        List(Vec<Plain>),
        Record(Entries),
        Set(Vec<Plain>),
    }

    type Entries = Box<[(&'static str, Plain)]>;

    impl Plain {
        fn value(&self) -> Value {
            let all = |items: &[Plain]| items.iter().map(Plain::value).collect::<Vec<_>>();
            match self {
                Plain::One(v) => v.clone(),
                Plain::List(items) => Value::Array(all(items)),
                Plain::Record(items) => Value::Dictionary(items.iter().map(|(k, v)| (k.to_string(), v.value())).collect()),
                Plain::Set(items) => Value::Set(Set::new(all(items))),
            }
        }

        // items is those of a release. What is the same as another for a constant is left out first, which can only matter to sets of the same items in another order, with numbers of which one is between two others.
        fn items(given: &[Plain], apart: Apart) -> Vec<&Plain> {
            let mut different: Vec<&Plain> = Vec::new();
            for v in given {
                if !different.iter().any(|k| k.is_same(v)) {
                    different.push(v);
                }
            }
            let mut kept: Vec<&Plain> = Vec::new();
            for v in different {
                if !kept.iter().any(|k| k.is_one(v, apart)) {
                    kept.push(v);
                }
            }
            kept
        }

        // both says whether two values have the same shape, and is_one is true for what is inside of them. each compares the items of two sets.
        fn both(&self, other: &Plain, is_one: &dyn Fn(&Plain, &Plain) -> bool, each: &dyn Fn(&[Plain], &[Plain]) -> bool) -> Option<bool> {
            Some(match (self, other) {
                (Plain::One(_), Plain::One(_)) => return None,
                (Plain::List(a), Plain::List(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| is_one(a, b)),
                (Plain::Record(a), Plain::Record(b)) => a.len() == b.len() && a.iter().zip(b).all(|((k, a), (l, b))| k == l && is_one(a, b)),
                (Plain::Set(a), Plain::Set(b)) => each(a, b),
                _ => false,
            })
        }

        // has_values says whether the numbers in two values have the same doubles.
        fn has_values(&self, other: &Plain) -> bool {
            let within = |a: &[Plain], b: &[Plain]| a.iter().all(|v| b.iter().any(|o| v.has_values(o)));
            self.both(other, &Plain::has_values, &|a, b| within(a, b) && within(b, a)).unwrap_or_else(|| {
                let (Plain::One(a), Plain::One(b)) = (self, other) else { unreachable!() };
                match (num(a), num(b), a, b) {
                    (Some((a, _)), Some((b, _)), ..) => a == b || a.is_nan() && b.is_nan(),
                    // a Mac's date is a double
                    (.., Value::Date(a), Value::Date(b)) => a.as_seconds() == b.as_seconds(),
                    _ => a == b,
                }
            })
        }

        fn is_one(&self, other: &Plain, apart: Apart) -> bool {
            let each = |a: &[Plain], b: &[Plain]| {
                let (x, y) = (Plain::items(a, apart), Plain::items(b, apart));
                self.has_values(other) && x.len() == y.len() && x.iter().all(|v| y.iter().any(|o| v.is_one(o, apart)))
            };
            self.both(other, &|a, b| a.is_one(b, apart), &each).unwrap_or_else(|| {
                let (Plain::One(a), Plain::One(b)) = (self, other) else { unreachable!() };
                let exactly = |i: i64, f: f64| f.fract() == 0.0 && f as i128 == i.into();
                match (a, b) {
                    (Value::Int(a), Value::Int(b)) => a == b,
                    (Value::Bool(a), Value::Bool(b)) => a == b,
                    (Value::Real(a), Value::Real(b)) if *a == 0.0 && *b == 0.0 => !apart.zeros || a.to_bits() == b.to_bits(),
                    (Value::Int(a), Value::Bool(b)) | (Value::Bool(b), Value::Int(a)) => !apart.integers && *a == i64::from(*b),
                    (Value::Real(a), Value::Bool(b)) | (Value::Bool(b), Value::Real(a)) => !apart.reals && *a == f64::from(u8::from(*b)),
                    (Value::Int(a), Value::Real(b)) | (Value::Real(b), Value::Int(a)) if apart.exact => exactly(*a, *b),
                    _ => self.has_values(other),
                }
            })
        }

        // is_same is what a constant goes by, and so what may be dropped for good.
        fn is_same(&self, other: &Plain) -> bool {
            let within = |a: &[Plain], b: &[Plain]| a.iter().all(|v| b.iter().any(|o| v.is_same(o)));
            self.both(other, &Plain::is_same, &|a, b| within(a, b) && within(b, a)).unwrap_or_else(|| {
                let (Plain::One(a), Plain::One(b)) = (self, other) else { unreachable!() };
                match (a, b) {
                    (Value::Real(a), Value::Real(b)) => a.to_bits() == b.to_bits() || a.is_nan() && b.is_nan(),
                    _ => a == b,
                }
            })
        }
    }

    // random makes a value of a few numbers, of which many are one on some release, in up to so many levels.
    fn random(below: &mut dyn FnMut(usize) -> usize, numbers: &[Value], levels: usize) -> Plain {
        let kind = if levels == 0 { 0 } else { below(8) };
        let mut items = |least: usize| (0..(least + below(4)).saturating_sub(below(8) / 7)).map(|_| random(below, numbers, levels - 1)).collect::<Vec<_>>();
        match kind {
            0..=2 => Plain::One(numbers[below(numbers.len())].clone()),
            3 => Plain::List(items(1)),
            4 => Plain::Record(["k", "l", "m"].into_iter().zip(items(1)).take(3).collect()),
            _ => Plain::Set(items(1)),
        }
    }

    // What the fast code says of small and middling sets is what comparing everything with everything says, on every release.
    #[test]
    fn a_set_is_what_the_plain_rules_say() {
        const LARGE: i64 = 1 << 62;
        let ordinary = [
            Value::Int(1),
            Value::Real(1.0),
            Value::Bool(true),
            Value::Real(0.0),
            Value::Real(-0.0),
            Value::Int(0),
            Value::Bool(false),
            Value::Int(2),
        ];
        let past = [PAST, PAST + 1, PAST + 2]
            .map(Value::Int)
            .into_iter()
            .chain([PAST as f64, (PAST + 2) as f64, f64::NAN].map(Value::Real))
            .collect::<Vec<_>>();
        let large = [LARGE, LARGE + 1, LARGE + 2].map(Value::Int).into_iter().chain([Value::Real(LARGE as f64)]).collect::<Vec<_>>();
        let whole = [LARGE, LARGE + 1, LARGE + 2].map(Value::Int);
        // the first two dates are the same double
        let others = [
            json!(null),
            json!(""),
            json!("a"),
            json!("\u{e9}"),
            json!("e\u{301}"),
            json!({"date": "2026-01-01T00:00:00.000000001Z"}),
            json!({"date": "2026-01-01T00:00:00.000000002Z"}),
            json!({"date": "2026-01-01T00:00:01Z"}),
            json!({"data": ""}),
            json!({"data": "AQ=="}),
            json!(1),
            json!(true),
        ];
        let others: Vec<Value> = others.iter().map(|v| Value::from_wire(v).unwrap()).collect();
        let mut state = 7_u64;
        let mut below = |n: usize| {
            state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
            ((state >> 33) % n as u64) as usize
        };
        let mut wrong = std::collections::BTreeMap::new();
        for i in 0..60_600 {
            let numbers: &[Value] = [&ordinary[..], &past, &large, &whole, &others][i % 5];
            let levels = 1 + below(2);
            // the last ones are large
            let size = if i < 60_000 { 1 + i % 6 } else { 20 + below(41) };
            // and half of those are sets of lists of the same length, which only the numbers tell apart
            let (lists, long) = (if i < 60_000 || i % 2 == 0 { 0 } else { 2 + below(3) }, 2 + below(3));
            let mut some = |n: usize| {
                let mut one = || match lists {
                    0 => random(&mut below, numbers, levels),
                    _ => Plain::Set(
                        (0..lists)
                            .map(|_| Plain::List((0..long).map(|_| Plain::One(numbers[below(numbers.len())].clone())).collect()))
                            .collect(),
                    ),
                };
                (0..n).map(|_| one()).collect::<Vec<_>>()
            };
            let (a, b) = (some(size), some(size));
            // often one with the same items, or all but one
            let b = if i % 3 == 0 { b } else { a.iter().rev().chain(&b[..i % 2]).cloned().collect() };
            let (x, y) = (Set::new(a.iter().map(Plain::value)), Set::new(b.iter().map(Plain::value)));
            let (p, q) = (Plain::Set(a.clone()), Plain::Set(b.clone()));
            let mut check = |what: &'static str, right: bool| {
                if !right {
                    wrong.entry(what).or_insert_with(|| (0, format!("{a:?} and {b:?}"))).0 += 1;
                }
            };
            check("==", (x == y) == p.is_same(&q));
            for (apart, release) in releases().into_iter().zip(["10.4", "10.5", "10.6", "10.7", "27"]) {
                let (items, plain) = (x.items(apart), Plain::items(&a, apart));
                // integers of one double are in the order of their values, and not as they were given
                let as_given = |v: &Plain| items.iter().any(|item| same(item, &v.value()));
                check(release, items.len() == plain.len() && plain.iter().all(|v| as_given(v)));
                check("equals", x.equals(&y, apart) == p.is_one(&q, apart));
                for v in &b {
                    let mut those = plain.iter().filter(|k| k.is_one(v, apart));
                    check(
                        "find",
                        match x.find(&v.value(), apart) {
                            Some(found) => those.any(|k| same(found, &k.value())),
                            None => those.next().is_none(),
                        },
                    );
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    // Two sets are the same if their items are, whatever order they were given in and however often.
    #[test]
    fn sets_are_equal_in_any_order() {
        let all = values();
        let mut turned: Vec<Value> = all.iter().chain(&all).cloned().collect();
        turned.reverse();
        turned.rotate_left(77);
        let (a, b) = (Set::new(all.clone()), Set::new(turned));
        assert!(a == b && set(&[Value::Set(a.clone()), Value::Null]) == set(&[Value::Null, Value::Set(b)]));
        for (i, v) in all.iter().enumerate() {
            let without = Set::new(all.iter().filter(|o| !same(v, o)).cloned());
            assert!(without != a, "{v:?}");
            // it is the same as another only if the two are
            for o in &all[i..] {
                assert_eq!(set(from_ref(v)) == set(from_ref(o)), same(v, o), "{v:?} and {o:?}");
                assert_eq!(same(v, o), rank(v, o).is_eq() && tie(v, o).is_eq(), "{v:?} and {o:?}");
            }
        }
    }

    // The form of two values is the same if they are one item, and only then unless a number is between two others. It is an order.
    #[test]
    fn one_item_has_one_form() {
        let all = values();
        for apart in releases() {
            let mut sorted: Vec<&Value> = all.iter().collect();
            sorted.sort_by(|a, b| form(a, b, apart));
            for (i, a) in sorted.iter().enumerate() {
                for (j, b) in sorted.iter().enumerate() {
                    let (one, order) = (is_one(a, b, apart), form(a, b, apart));
                    assert!(order.is_eq() || order == i.cmp(&j), "{a:?} and {b:?}");
                    let between = weigh(a, apart).between || weigh(b, apart).between;
                    assert!(if order.is_eq() { one } else { !one || between }, "{a:?} and {b:?}");
                }
            }
        }
    }

    fn steps_of(run: impl FnOnce()) -> usize {
        let before = STEPS.get();
        run();
        STEPS.get() - before
    }

    // bits_of is a list of numbers that are one item in pairs, by the bits of i.
    fn bits_of(i: usize, one: &Value, other: &Value) -> Value {
        Value::Array((0..14).map(|bit| if i >> bit & 1 == 1 { one.clone() } else { other.clone() }).collect())
    }

    /*
    What takes the longest to read, to count and to compare, which data alone can ask for. Each has some 15 values for each item, and the steps are counted, as a clock depends on what else is running. Comparing every item with every other would take several times as many as they may be at the larger of the sizes.
    */
    #[test]
    fn the_steps_grow_with_the_size() {
        let (one, yes, real) = (Value::Int(1), Value::Bool(true), Value::Real(1.0));
        let (past, next, near) = (Value::Int(PAST), Value::Int(PAST + 1), Value::Real(PAST as f64));
        let pairs = [(&one, &yes), (&real, &yes), (&one, &real), (&past, &next), (&next, &near), (&Value::Real(0.0), &Value::Real(-0.0))];
        type Make = Box<dyn Fn(usize) -> Vec<Value>>;
        let mut makes: Vec<(String, Make)> = Vec::new();
        for (a, b) in pairs.map(|(a, b)| (a.clone(), b.clone())) {
            let (c, d) = (a.clone(), b.clone());
            makes.push((format!("lists of {a:?} and {b:?}"), Box::new(move |n| (0..n).map(|i| bits_of(i, &a, &b)).collect())));
            // sets of two sets, where the three of each level differ only in the numbers at the bottom
            makes.push((
                format!("sets of sets of {c:?} and {d:?}"),
                Box::new(move |n| {
                    let mut three = [set(from_ref(&c)), set(from_ref(&d)), set(&[c.clone(), d.clone()])];
                    for _ in 0..(5 * n).ilog2() {
                        let [a, b, c] = &three;
                        three = [(a, b), (b, c), (a, c)].map(|(a, b)| set(&[a.clone(), b.clone()]));
                    }
                    three.into()
                }),
            ));
        }
        makes.push((
            "lists of three numbers".into(),
            Box::new(move |n| (0..n).map(|i| Value::Array((0..14).map(|at| [&one, &yes, &real][i / 3usize.pow(at) % 3].clone()).collect())).collect()),
        ));
        makes.push(("large integers".into(), Box::new(|n| (0..15 * n as i64).map(|i| Value::Int(i64::MAX - i)).collect())));
        makes.push((
            "a chain of sets".into(),
            Box::new(|n| {
                (0..n / 4)
                    .map(|i| (0..60).fold(Value::Int(i as i64 % 7), |v, at| set(&if at == 30 { vec![v, Value::Int(i as i64)] } else { vec![v] })))
                    .collect()
            }),
        ));
        for (name, make) in &makes {
            for n in [1_000, 8_000] {
                let (items, turned) = (make(n), make(n).into_iter().rev().collect::<Vec<_>>());
                let mut a = Set::new([]);
                let made = steps_of(|| a = Set::new(items));
                let b = Set::new(turned);
                let read = releases().map(|apart| steps_of(|| assert!(a.items(apart).len() > 0)));
                let compared = releases().map(|apart| steps_of(|| assert!(a.equals(&a.clone(), apart))));
                let turned = releases().map(|apart| steps_of(|| _ = a.equals(&b, apart)));
                for steps in [made].iter().chain(&read).chain(&compared).chain(&turned) {
                    assert!(*steps < 120 * 15 * n, "{name}, {n}: {steps}");
                }
            }
        }
    }

    /*
    One set that is compared with many others, or asked for many values, as ANY l == s and SUBQUERY(l, $x, $x IN s) do. All of the sets have as many items as the one, so that isn't what tells them apart, and the large sets have thousands of items of one value. The steps for all of them together may only grow with the size of what is given.
    */
    #[test]
    fn many_questions_about_one_set_take_few_steps() {
        let (one, yes, real) = (Value::Int(1), Value::Bool(true), Value::Real(1.0));
        let (past, next, near) = (Value::Int(PAST), Value::Int(PAST + 1), Value::Real(PAST as f64));
        let (zero, plus, minus) = (Value::Int(0), Value::Real(0.0), Value::Real(-0.0));
        let mut state = 3_u64;
        let mut below = |n: usize| {
            state = state.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
            ((state >> 33) % n as u64) as usize
        };
        for numbers in [[&one, &yes, &real], [&past, &next, &near], [&zero, &plus, &minus]] {
            // lists of the same number at first, and then of those that are easily mixed up
            for same in [0, 40] {
                let mut lists = |n: usize| -> Vec<Value> {
                    let list = |_| Value::Array((0..same + 12).map(|at| numbers[if at < same { 0 } else { below(3) }].clone()).collect());
                    (0..n).map(list).collect()
                };
                for n in [500, 4_000] {
                    let sets = |lists: &[Value], of: usize| lists.chunks(of).map(set).collect::<Vec<_>>();
                    let (asked, all) = (lists(n), lists(n));
                    // sets of one list and one of thousands, which can be as many items on a release; then sets of so many lists each and one more of those; then what is asked for, and what is in the set
                    for (name, asked, of) in [
                        ("== of one", sets(&asked, 1), set(&all)),
                        ("== of ten", sets(&asked, 10), set(&all[..10])),
                        ("== of a hundred", sets(&asked, 100), set(&all[..100])),
                        ("IN lists", asked.clone(), set(&all)),
                        ("IN sets of one", sets(&asked, 1), set(&sets(&all, 1))),
                        ("IN sets of ten", sets(&asked, 10), set(&sets(&all, 10))),
                    ] {
                        let Value::Set(of) = of else { unreachable!() };
                        for (apart, release) in releases().into_iter().zip(["10.4", "10.5", "10.6", "10.7", "27"]) {
                            let steps = steps_of(|| {
                                for v in &asked {
                                    match v {
                                        Value::Set(v) if name.starts_with("==") => _ = (v.equals(&of, apart), of.equals(v, apart)),
                                        v => _ = of.find(v, apart),
                                    }
                                }
                            });
                            let numbers = 2 * n * (same + 12);
                            assert!(steps < 200 * numbers, "{name}, {numbers:?} numbers, {same} the same, {n} on {release}: {} for each", steps / numbers);
                        }
                    }
                }
            }
        }
    }

    // A SUBQUERY asks for the same union again for each of its items, so what each takes has to be close to the size of what is joined.
    #[test]
    fn unions_take_few_steps_for_each_question() {
        const TIMES: usize = 5;
        let (one, yes) = (json!(1), json!(true));
        type Make<'m> = &'m dyn Fn(usize) -> serde_json::Value;
        let texts: Make = &|i| json!(format!("text {i}"));
        // lists of a number and a boolean that are one item in pairs
        let lists: Make = &|i| (0..14).map(|bit| if i >> bit & 1 == 1 { one.clone() } else { yes.clone() }).collect();
        for (name, make, values) in [("texts", texts, 1), ("lists", lists, 15)] {
            for n in [500, 4_000] {
                let items: Vec<_> = (0..n).map(make).collect();
                let turned: Vec<_> = items.iter().rev().cloned().collect();
                let records: Vec<_> = items.iter().map(|v| json!({"dictionary": {"k": v, "a": [v, v]}})).collect();
                let dictionary: serde_json::Map<_, _> = turned.iter().enumerate().map(|(i, v)| (i.to_string(), v.clone())).collect();
                let object = json!({"dictionary": {
                    "few": (0..TIMES).collect::<Vec<_>>(), "l": items, "t": turned, "s": {"set": items}, "d": {"dictionary": dictionary}, "w": records, "ws": {"set": records},
                }});
                for made in [
                    "(l UNION t)",
                    "(l INTERSECT t)",
                    "(l MINUS t)",
                    "(s UNION t)",
                    "(l INTERSECT s)",
                    "(s MINUS d)",
                    "((l UNION s) MINUS (t INTERSECT d))",
                    "w.@unionOfObjects.k",
                    "w.@distinctUnionOfObjects.k",
                    "w.@distinctUnionOfArrays.a",
                    "ws.@distinctUnionOfObjects.k",
                    "ws.@distinctUnionOfArrays.a",
                ] {
                    for release in ["10.5", "27"] {
                        let request = json!({"format": format!("SUBQUERY(few, $x, $x IN {made}).@count == 0"), "object": object, "release": release}).to_string();
                        let steps = steps_of(|| {
                            let answer = crate::foundation::evaluate_predicate_json(&request);
                            assert!(answer.contains("\"result\":true"), "{made}: {answer}");
                        });
                        let numbers = TIMES * n * values;
                        assert!(steps < 200 * numbers, "{made} of {n} {name} on {release}: {} for each", steps / numbers);
                    }
                }
            }
        }
    }

    // Comparing every item with every other, or twice at every level, would take far more steps than these. They are counted, as a clock depends on what else is running.
    #[test]
    fn large_and_deep_sets_take_few_steps() {
        const N: i64 = 20_000;
        for (name, make) in [
            ("numbers", &(|i| Value::Int(i)) as &dyn Fn(i64) -> Value),
            ("texts", &|i| Value::String(format!("text {i}"))),
            ("lists", &|i| list(&[Value::Int(i % 10), Value::Int(i)])),
            ("objects", &|i| object("Thing", i)),
        ] {
            let steps = steps_of(|| {
                let a = Set::new((0..N).map(make));
                let b = Set::new((0..N).rev().map(make));
                assert_eq!(a.all().len(), N as usize);
                for apart in releases() {
                    assert!(a.equals(&b, apart));
                    assert!(b.all().iter().all(|v| a.find(v, apart).is_some()));
                }
            });
            println!("{name}: {} for each item", steps / N as usize);
            assert!(steps < 500 * N as usize, "{name}: {steps}");
        }
        for (a, b) in [(Value::Int(PAST), Value::Int(PAST + 1)), (Value::Int(1), Value::Bool(true)), (Value::Real(0.0), Value::Real(-0.0))] {
            let deep = |v: &Value, levels: usize| (0..levels).fold(v.clone(), |v, _| set(&[v]));
            let steps = [30, 60].map(|levels| {
                let (a, b) = (deep(&a, levels), deep(&b, levels));
                steps_of(|| {
                    for apart in releases() {
                        let one = is_one(&a, &b, apart);
                        assert_eq!(Set::new([a.clone(), b.clone()]).items(apart).len(), if one { 1 } else { 2 });
                    }
                })
            });
            println!("{steps:?}");
            assert!(steps[1] < 3 * steps[0], "{steps:?}");
        }
    }
}
