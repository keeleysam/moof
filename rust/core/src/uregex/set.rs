//! Sets of code points.

use alloc::vec::Vec;

use super::property::case_run;
use super::tables::CLOSURE;

/// The highest code point.
const MAX: u32 = 0x10FFFF;

/// A set of code points, surrogates included, as sorted inclusive ranges which neither overlap nor touch.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Set {
    ranges: Vec<(u32, u32)>,
}

impl Set {
    /// An empty set.
    pub fn new() -> Set {
        Set::default()
    }

    /// Adds one code point. A number above U+10FFFF is ignored.
    pub fn add(&mut self, c: u32) {
        self.add_range(c, c);
    }

    /// Adds the code points from `first` to `last`, both included. Nothing is added when `first` is above `last`, and the part above U+10FFFF is ignored.
    pub fn add_range(&mut self, first: u32, last: u32) {
        let last = last.min(MAX);
        if first > last {
            return;
        }
        // The ranges from `start` to `end` overlap or touch the new one.
        let start = self.ranges.partition_point(|r| r.1 + 1 < first);
        let end = start + self.ranges[start..].partition_point(|r| r.0 <= last + 1);
        if start == end {
            self.ranges.insert(start, (first, last));
        } else {
            let merged = (first.min(self.ranges[start].0), last.max(self.ranges[end - 1].1));
            self.ranges[start] = merged;
            self.ranges.drain(start + 1..end);
        }
    }

    /// Whether the code point is in the set.
    pub fn contains(&self, c: u32) -> bool {
        let i = self.ranges.partition_point(|r| r.1 < c);
        self.ranges.get(i).is_some_and(|r| r.0 <= c)
    }

    /// Adds everything in `other`.
    pub fn union(&mut self, other: &Set) {
        if other.ranges.is_empty() {
            return;
        }
        if self.ranges.is_empty() {
            self.ranges.clone_from(&other.ranges);
            return;
        }
        let mut out: Vec<(u32, u32)> = Vec::with_capacity(self.ranges.len() + other.ranges.len());
        let (mut a, mut b) = (self.ranges.iter().peekable(), other.ranges.iter().peekable());
        loop {
            let next = match (a.peek(), b.peek()) {
                (Some(x), Some(y)) if x.0 <= y.0 => a.next(),
                (_, Some(_)) => b.next(),
                (Some(_), None) => a.next(),
                (None, None) => break,
            };
            let Some(&(first, last)) = next else { break };
            match out.last_mut() {
                Some(previous) if first <= previous.1 + 1 => previous.1 = previous.1.max(last),
                _ => out.push((first, last)),
            }
        }
        self.ranges = out;
    }

    /// Keeps only what is also in `other`.
    pub fn intersect(&mut self, other: &Set) {
        let mut out = Vec::new();
        let (mut i, mut j) = (0, 0);
        while i < self.ranges.len() && j < other.ranges.len() {
            let (a, b) = (self.ranges[i], other.ranges[j]);
            let (first, last) = (a.0.max(b.0), a.1.min(b.1));
            if first <= last {
                out.push((first, last));
            }
            if a.1 < b.1 {
                i += 1;
            } else {
                j += 1;
            }
        }
        self.ranges = out;
    }

    /// Removes everything in `other`.
    pub fn subtract(&mut self, other: &Set) {
        let mut rest = other.clone();
        rest.complement();
        self.intersect(&rest);
    }

    /// Replaces the set with all the code points that aren't in it.
    pub fn complement(&mut self) {
        let mut out = Vec::with_capacity(self.ranges.len() + 1);
        let mut next = 0;
        for &(first, last) in &self.ranges {
            if first > next {
                out.push((next, first - 1));
            }
            next = last + 1;
        }
        if next <= MAX {
            out.push((next, MAX));
        }
        self.ranges = out;
    }

    /// Adds every character that differs from a member only in case: what ICU's closeOver(USET_CASE_INSENSITIVE) gives, without the strings of several characters that it also adds.
    pub fn close_over_case(&mut self) {
        let (Some(&(lowest, _)), Some(&(_, highest))) = (self.ranges.first(), self.ranges.last()) else {
            return;
        };
        let mut more = Vec::new();
        for &(word, delta) in CLOSURE {
            let (first, count, stride) = case_run(word);
            if first > highest {
                break;
            }
            let last = first + (count - 1) * stride;
            if last < lowest {
                continue;
            }
            let i = self.ranges.partition_point(|r| r.1 < first);
            if self.ranges.get(i).is_none_or(|r| r.0 > last) {
                continue;
            }
            more.extend((first..=last).step_by(stride as usize).filter(|&c| self.contains(c)).map(|c| c.wrapping_add_signed(delta)));
        }
        more.sort_unstable();
        let mut added = Set::new();
        more.into_iter().for_each(|c| added.add(c));
        self.union(&added);
    }

    /// Whether the set has no code points.
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    /// The inclusive ranges, in ascending order. Between two of them there is at least one code point.
    pub fn ranges(&self) -> &[(u32, u32)] {
        &self.ranges
    }
}

impl FromIterator<(u32, u32)> for Set {
    /// A set of the given inclusive ranges, in any order.
    fn from_iter<I: IntoIterator<Item = (u32, u32)>>(ranges: I) -> Set {
        let mut set = Set::new();
        for (first, last) in ranges {
            set.add_range(first, last);
        }
        set
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::collections::BTreeSet;
    use alloc::vec;

    fn set(ranges: &[(u32, u32)]) -> Set {
        ranges.iter().copied().collect()
    }

    #[test]
    fn adding_keeps_ranges_sorted_and_merged() {
        let mut s = Set::new();
        assert!(s.is_empty());
        s.add_range(10, 20);
        s.add_range(30, 40);
        s.add(5);
        assert_eq!(s.ranges(), [(5, 5), (10, 20), (30, 40)]);
        s.add(21);
        s.add(9);
        assert_eq!(s.ranges(), [(5, 5), (9, 21), (30, 40)]);
        s.add_range(6, 35);
        assert_eq!(s.ranges(), [(5, 40)]);
        s.add_range(50, 49);
        assert_eq!(s.ranges(), [(5, 40)]);
        assert!(!s.is_empty());
    }

    #[test]
    fn nothing_above_the_highest_code_point() {
        let mut s = Set::new();
        s.add(MAX + 1);
        assert!(s.is_empty());
        s.add_range(MAX - 1, u32::MAX);
        assert_eq!(s.ranges(), [(MAX - 1, MAX)]);
        assert!(!s.contains(MAX + 1));
    }

    #[test]
    fn contains() {
        let s = set(&[(30, 40), (10, 20), (0xD800, 0xD800)]);
        for (c, want) in [(9, false), (10, true), (20, true), (21, false), (29, false), (40, true), (41, false), (0xD800, true)] {
            assert_eq!(s.contains(c), want, "{c}");
        }
    }

    #[test]
    fn complement() {
        let mut s = Set::new();
        s.complement();
        assert_eq!(s.ranges(), [(0, MAX)]);
        s.complement();
        assert!(s.is_empty());
        let mut s = set(&[(0, 9), (20, MAX)]);
        s.complement();
        assert_eq!(s.ranges(), [(10, 19)]);
    }

    /// Union, intersection and difference of pseudo-random sets agree with those of BTreeSet.
    #[test]
    fn operations_agree_with_a_plain_set() {
        let mut seed = 1u32;
        let mut next = move |n: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % n
        };
        for _ in 0..500 {
            let mut pair = vec![];
            for _ in 0..2 {
                let (mut s, mut plain) = (Set::new(), BTreeSet::new());
                for _ in 0..next(8) {
                    let first = next(100);
                    let last = first + next(10);
                    s.add_range(first, last);
                    plain.extend(first..=last);
                }
                pair.push((s, plain));
            }
            let (b, b_plain) = pair.pop().unwrap();
            let (a, a_plain) = pair.pop().unwrap();
            type Op = fn(&mut Set, &Set);
            let cases: [(Op, BTreeSet<u32>); 3] = [(Set::union, &a_plain | &b_plain), (Set::intersect, &a_plain & &b_plain), (Set::subtract, &a_plain - &b_plain)];
            for (op, want) in cases {
                let mut got = a.clone();
                op(&mut got, &b);
                let mut expected = Set::new();
                want.iter().for_each(|&c| expected.add(c));
                assert_eq!(got, expected, "{a:?} {b:?}");
                assert!((0..120).all(|c| got.contains(c) == want.contains(&c)));
                assert!(got.ranges().windows(2).all(|w| w[0].1 + 1 < w[1].0));
            }
        }
    }
}
