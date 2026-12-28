//! `spec-tool notices [--check]` writes what each package says about the licenses of the code in it, or checks that it is up to date: a copy of this project's own license, and THIRD-PARTY-NOTICES.txt with those of the crates that are compiled into it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use serde_json::Value as J;

use crate::{read, root, write_or_check};

const NOTICES: &str = "THIRD-PARTY-NOTICES.txt";
const NATIVE: [&str; 4] = ["aarch64-apple-darwin", "x86_64-unknown-linux-gnu", "aarch64-unknown-linux-gnu", "x86_64-pc-windows-msvc"];
const WASM: [&str; 1] = ["wasm32-unknown-unknown"];

pub fn run(check: bool) -> ExitCode {
    let crates = Crates::read();
    let mut files = Vec::new();
    // The Swift package, the Go module and the C library are at the root, with the project's own license.
    files.push((NOTICES.to_string(), crates.notices("ffi-c", &NATIVE)));
    for (dir, member, targets) in [
        ("bindings/js", "wasm-js", &WASM[..]),
        ("bindings/java/src/main/resources/META-INF", "ffi-c", &NATIVE),
        ("bindings/python", "ffi-python", &NATIVE),
        ("bindings/ruby", "ffi-c", &NATIVE),
        ("bindings/perl", "ffi-c", &NATIVE),
        ("bindings/php", "ffi-c", &NATIVE),
    ] {
        files.push((format!("{dir}/{NOTICES}"), crates.notices(member, targets)));
        files.push((format!("{dir}/LICENSE"), read("LICENSE")));
    }
    // The core has the regular expression engine in it, so it is published with the licenses of ICU and Unicode as well.
    for member in ["core", "uregex"] {
        files.push((format!("rust/{member}/LICENSE"), read("LICENSE")));
    }
    for engine in ["LICENSE-ICU", "LICENSE-UNICODE"] {
        files.push((format!("rust/core/{engine}"), read(&format!("rust/uregex/{engine}"))));
    }
    write_or_check("notices", &files, check)
}

/// Crates is every crate that cargo knows here, by name and version.
struct Crates(BTreeMap<(String, String), Crate>);

struct Crate {
    dir: PathBuf,
    license: String,
    repository: String,
    // a crate of this workspace
    own: bool,
}

fn cargo(args: &[&str]) -> String {
    let out = Command::new(std::env::var("CARGO").unwrap_or("cargo".into()))
        .args(args)
        .current_dir(root().join("rust"))
        .output()
        .expect("run cargo");
    assert!(out.status.success(), "cargo {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).expect("cargo writes UTF-8")
}

impl Crates {
    fn read() -> Crates {
        let metadata: J = serde_json::from_str(&cargo(&["metadata", "--format-version", "1", "--locked"])).expect("cargo metadata is JSON");
        let text = |p: &J, key: &str| p[key].as_str().unwrap_or_default().to_string();
        let packages = metadata["packages"].as_array().expect("packages");
        Crates(
            packages
                .iter()
                .map(|p| {
                    let dir = Path::new(&text(p, "manifest_path")).parent().expect("a manifest in a directory").to_path_buf();
                    let entry = Crate {
                        dir,
                        license: text(p, "license"),
                        repository: text(p, "repository"),
                        own: p["source"].is_null(),
                    };
                    ((text(p, "name"), text(p, "version")), entry)
                })
                .collect(),
        )
    }

    /// compiled_in is the crates of a workspace member's library on some targets, without those that only run while it is built.
    fn compiled_in(&self, member: &str, targets: &[&str]) -> BTreeSet<(String, String)> {
        let manifest = format!("{member}/Cargo.toml");
        let mut found = BTreeSet::new();
        for target in targets {
            let tree = cargo(&[
                "tree",
                "--locked",
                "--manifest-path",
                &manifest,
                "--target",
                target,
                "-e",
                "normal,no-proc-macro",
                "--prefix",
                "none",
                "--format",
                "{p}",
            ]);
            for line in tree.lines().filter(|l| !l.is_empty()) {
                let mut words = line.split(' ');
                let (Some(name), Some(version)) = (words.next(), words.next()) else {
                    panic!("cargo tree: {line}")
                };
                found.insert((name.to_string(), version.trim_start_matches('v').to_string()));
            }
        }
        found
    }

    fn notices(&self, member: &str, targets: &[&str]) -> String {
        let mit = read("LICENSE").trim().to_string();
        // the crates that each text is for, in the order of the first of them
        let mut texts: Vec<(String, Vec<String>)> = Vec::new();
        for id in self.compiled_in(member, targets) {
            let found = &self.0[&id];
            // This project's own licenses are beside the notices. The crate with the regular expression engine has those of ICU on top of them.
            let title = match (found.own, found.license.split_once(" AND ")) {
                (false, _) => format!("{} {} ({})", id.0, id.1, found.license),
                (true, Some((_, engine))) => format!("ICU, which the regular expression engine is a port of ({engine})"),
                (true, None) => continue,
            };
            for text in found.texts().into_iter().filter(|t| !found.own || *t != mit) {
                match texts.iter_mut().find(|(t, _)| *t == text) {
                    Some((_, titles)) => titles.push(title.clone()),
                    None => texts.push((text, vec![title.clone()])),
                }
            }
        }
        let mut out = "This package contains code and data from the projects below, under the licenses that follow each group. Where a project gives a choice of licenses, it is used under the MIT license. It also contains parts of the Rust standard library (https://github.com/rust-lang/rust), Copyright The Rust Project Contributors, which is licensed under the MIT license or the Apache License 2.0.\n".to_string();
        for (text, titles) in texts {
            out += &format!("\n{}\n\n{}\n\n{}\n", "=".repeat(80), titles.join("\n"), text);
        }
        out
    }
}

impl Crate {
    /// texts is the licenses that a crate has to be passed on with: the MIT license where it can be chosen, and those that come on top of a choice, for data.
    fn texts(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.dir)
            .expect("a crate's directory")
            .map(|f| f.expect("a file").file_name().to_string_lossy().into_owned())
            .filter(|n| n.to_uppercase().starts_with("LICENSE"))
            .collect();
        names.sort();
        let is = |n: &String, of: &str| n.trim_end_matches(".md").trim_end_matches(".txt").eq_ignore_ascii_case(of);
        let chosen: Vec<&String> = match names.iter().find(|n| is(n, "LICENSE-MIT")).or_else(|| names.iter().find(|n| is(n, "LICENSE"))) {
            Some(main) => names.iter().filter(|n| *n == main || is(n, "LICENSE-UNICODE") || is(n, "LICENSE-ICU")).collect(),
            None => Vec::new(),
        };
        // a license that joins several has a text for each
        assert!(
            chosen.is_empty() || chosen.len() > self.license.matches(" AND ").count(),
            "{}: {} of {:?}",
            self.dir.display(),
            self.license,
            names
        );
        if chosen.is_empty() {
            assert_eq!(self.license, "MPL-2.0", "{} has no license text", self.dir.display());
            return vec![format!(
                "Licensed under the Mozilla Public License 2.0, https://www.mozilla.org/MPL/2.0/. The source code is at {}.",
                self.repository
            )];
        }
        chosen
            .iter()
            .map(|n| std::fs::read_to_string(self.dir.join(n)).expect("a license's text").replace("\r\n", "\n").trim().to_string())
            .collect()
    }
}
