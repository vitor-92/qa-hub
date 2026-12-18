//! Source-to-test mapping by name: a heuristic, and labeled as one.

use std::collections::BTreeSet;

use crate::model::{UntestedModule, UntestedModules};
use crate::testfiles;

/// Modules smaller than this are not worth listing.
const MIN_CODE_LINES: usize = 5;

pub const METHOD: &str = "Name-based heuristic: a module counts as tested when a test file's name \
(cart.test.ts, test_cart.py, cart_test.go, CartTest.java) or one of a test file's imports matches \
its file name. A match does not prove the module is exercised, and a test named differently is \
missed. Ranked by code lines.";

/// Directories whose files are support code, not modules under test.
const SUPPORT_DIRS: &[&str] = &[
    "test",
    "tests",
    "__tests__",
    "spec",
    "e2e",
    "cypress",
    "playwright",
    "fixtures",
    "__fixtures__",
    "__mocks__",
    "mocks",
    "testdata",
    "test-utils",
    "test_utils",
    "testutils",
    "examples",
    "example",
    "docs",
    "scripts",
    "migrations",
    "benches",
    "benchmarks",
    ".storybook",
    ".github",
];

pub struct Source {
    pub rel: String,
    pub language: &'static str,
    pub code_lines: usize,
}

fn is_support(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    let (dir, name) = lower.rsplit_once('/').unwrap_or(("", lower.as_str()));
    if dir.split('/').any(|d| SUPPORT_DIRS.contains(&d)) {
        return true;
    }
    name.starts_with('.')
        || name.contains(".config.")
        || name.contains(".stories.")
        || name.contains(".generated.")
        || name.ends_with(".min.js")
        || name.ends_with(".pb.go")
        || name.ends_with("_pb2.py")
        || matches!(
            name,
            "setup.py" | "conftest.py" | "manage.py" | "build.rs" | "gulpfile.js" | "gruntfile.js"
        )
}

pub fn untested(sources: &[Source], test_keys: &BTreeSet<String>, max: usize) -> UntestedModules {
    let mut items: Vec<UntestedModule> = sources
        .iter()
        .filter(|s| s.code_lines >= MIN_CODE_LINES && !is_support(&s.rel))
        .filter(|s| {
            !testfiles::module_keys(&s.rel)
                .iter()
                .any(|k| test_keys.contains(k))
        })
        .map(|s| UntestedModule {
            path: s.rel.clone(),
            language: s.language.to_string(),
            code_lines: s.code_lines,
        })
        .collect();
    items.sort_by(|a, b| {
        b.code_lines
            .cmp(&a.code_lines)
            .then_with(|| a.path.cmp(&b.path))
    });
    let total = items.len();
    items.truncate(max);
    UntestedModules {
        heuristic: true,
        method: METHOD.to_string(),
        total,
        items,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranks_unmatched_modules_by_size() {
        let src = |rel: &str, code_lines| Source {
            rel: rel.into(),
            language: "JavaScript",
            code_lines,
        };
        let sources = [
            src("src/cart.js", 20),
            src("src/refunds.js", 12),
            src("src/big.js", 90),
            src("src/tiny.js", 2),
            src("scripts/release.js", 50),
            src("vite.config.js", 30),
        ];
        let keys: BTreeSet<String> = ["cart".to_string()].into();
        let out = untested(&sources, &keys, 1);
        assert!(out.heuristic);
        assert_eq!(out.total, 2);
        assert_eq!(out.items.len(), 1);
        assert_eq!(out.items[0].path, "src/big.js");
    }
}
