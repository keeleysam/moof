//! The macOS releases this library can behave as (one per recording of spec/foundation/nspredicate/apple-answers/), and how a request picks one.

use crate::foundation::error::{ReleaseError, Warning};
use crate::foundation::release_table::RELEASES;
use std::cmp::Ordering;

/// Channel is how a release was published.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Stable,
    ReleaseCandidate,
    Beta,
}

/// Release is a recorded macOS release, with what its recorder linked against (Foundation applies linked-on-or-after checks, so the SDK changes what NSPredicate answers).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Release {
    pub macos: &'static str,
    pub build: &'static str,
    pub channel: Channel,
    pub sdk: &'static str,
    pub deployment_target: &'static str,
    pub arch: &'static str,
}

impl Release {
    /// name is the release's version and build, such as 27.2.1-26B131.
    pub fn name(&self) -> String {
        format!("{}-{}", self.macos, self.build)
    }

    // version is the release's version as numbers, padded with zeros to three. What follows a third is left out.
    pub(crate) fn version(&self) -> [u32; 3] {
        let mut v = [0; 3];
        let mut i = 0;
        for b in self.macos.bytes() {
            match b {
                b'.' if i == 2 => break,
                b'.' => i += 1,
                _ => v[i] = v[i] * 10 + u32::from(b - b'0'),
            }
        }
        v
    }
}

/// releases lists every recorded release, oldest first.
pub fn releases() -> &'static [Release] {
    RELEASES
}

/// ReleaseRequest says which macOS release's NSPredicate to behave as.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ReleaseRequest {
    /// the newest stable release recorded
    #[default]
    LatestStable,
    /// a release by its full name (27.2.1-26B131), its build (26B131) or a version (27.2.1, or 27 for the newest stable 27.x)
    Named(String),
}

// latest_stable is the newest recorded release published as stable.
pub(crate) fn latest_stable() -> Release {
    *RELEASES.iter().rev().find(|r| r.channel == Channel::Stable).expect("a stable recording")
}

// parse_version reads a version: whole numbers separated by dots.
fn parse_version(s: &str) -> Option<Vec<u32>> {
    s.split('.')
        .map(|c| if !c.is_empty() && c.bytes().all(|b| b.is_ascii_digit()) { c.parse().ok() } else { None })
        .collect()
}

// numbers is the numbers of a recorded version. Every one-shot evaluation for a named release looks for it here, so this doesn't allocate.
fn numbers(r: &Release) -> impl Iterator<Item = u32> {
    r.macos.split('.').map(|c| c.parse().expect("a recorded version"))
}

/// may_be_release says whether s is written as a release's full name is, recorded or not: a version, a hyphen and a build, which is a number, a capital, another number and in a beta or a quick security update a small letter (28.0-27A5279m).
pub(crate) fn may_be_release(s: &str) -> bool {
    /// LONGEST is well past any name so far, and keeps a message short.
    const LONGEST: usize = 40;
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let Some((version, build)) = s.split_once('-').filter(|_| s.len() <= LONGEST) else { return false };
    let major = digits(build);
    let Some(minor) = build[major..].strip_prefix(|c: char| c.is_ascii_uppercase()) else {
        return false;
    };
    let n = digits(minor);
    parse_version(version).is_some() && major > 0 && n > 0 && matches!(&minor.as_bytes()[n..], [] | [b'a'..=b'z'])
}

// compare compares two versions numerically by component, a missing component being 0.
fn compare(a: &[u32], b: &[u32]) -> Ordering {
    (0..a.len().max(b.len()))
        .map(|i| a.get(i).unwrap_or(&0).cmp(b.get(i).unwrap_or(&0)))
        .find(|o| o.is_ne())
        .unwrap_or(Ordering::Equal)
}

/*
resolve_release picks the recorded release a request names, with warnings about the choice.

LatestStable is the newest stable recording. Named takes a full name or a build as recorded, or a version: one that a recording has exactly picks it, release candidates and betas included; one with fewer components than a recording names a series, so 27 is the newest stable 27.x; and any other picks the newest stable recording at or below it, with the warning release-not-recorded, so a release candidate or beta is used only when named exactly. A version below 10.4, which is older than NSPredicate, is the error release-before-nspredicate, and anything else that isn't a version is release-invalid.

Trailing zero components after the second are dropped first, so 27.3.0 is 27.3 and 27.2.1.0.0 is 27.2.1, while 27.0 stays the 27.0 series. A version from 10.4 up that is older than every recording (10.4.5, say) has no recording at or below it, so it picks the oldest stable recording with the warning release-older-than-recordings instead.
*/
pub fn resolve_release(request: &ReleaseRequest) -> Result<(Release, Vec<Warning>), ReleaseError> {
    let s = match request {
        ReleaseRequest::LatestStable => return Ok((latest_stable(), Vec::new())),
        ReleaseRequest::Named(s) => s.as_str(),
    };
    if let Some(r) = RELEASES.iter().find(|r| r.build == s || s.strip_prefix(r.macos).and_then(|s| s.strip_prefix('-')) == Some(r.build)) {
        return Ok((*r, Vec::new()));
    }
    let Some(mut v) = parse_version(s) else {
        return Err(ReleaseError::new("release-invalid", vec![("requested", s.to_string())]));
    };
    while v.len() > 2 && v.last() == Some(&0) {
        v.pop();
    }
    if let Some(r) = RELEASES.iter().find(|r| numbers(r).eq(v.iter().copied())) {
        return Ok((*r, Vec::new()));
    }
    let in_series = |r: &Release| {
        let mut n = numbers(r);
        v.iter().all(|x| n.next() == Some(*x)) && n.next().is_some()
    };
    if let Some(r) = RELEASES.iter().rev().find(|r| r.channel == Channel::Stable && in_series(r)) {
        return Ok((*r, Vec::new()));
    }
    if compare(&v, &[10, 4]).is_lt() {
        return Err(ReleaseError::new("release-before-nspredicate", vec![("requested", s.to_string())]));
    }
    let stable = || RELEASES.iter().filter(|r| r.channel == Channel::Stable);
    let (r, code) = match stable().rev().find(|r| compare(&numbers(r).collect::<Vec<_>>(), &v).is_le()) {
        Some(r) => (*r, "release-not-recorded"),
        // Between 10.4 and the oldest recording (10.4.11) there is nothing below, so the oldest stable one is used.
        None => (*stable().next().expect("a stable recording"), "release-older-than-recordings"),
    };
    Ok((r, vec![Warning::new(code, vec![("requested", s.to_string()), ("used", r.name())])]))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Recordings are named by whatever version macOS has, and the behavior switches go by the first three numbers.
    #[test]
    fn a_version_has_three_numbers() {
        let version = |macos| Release { macos, ..latest_stable() }.version();
        assert_eq!(version("27"), [27, 0, 0]);
        assert_eq!(version("10.4.11"), [10, 4, 11]);
        assert_eq!(version("27.2.1.5"), [27, 2, 1]);
        assert_eq!(version("27.2.1.5.6"), [27, 2, 1]);
    }
}
