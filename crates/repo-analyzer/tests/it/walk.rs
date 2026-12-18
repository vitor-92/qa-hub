//! Walking rules, confinement and determinism.

use qa_hub_repo_analyzer::{Options, analyze};

use crate::{paths, repo, run, write_files};

const TEST: &str = "test('t', () => { expect(1).toBe(1); });\n";

#[test]
fn respects_gitignore_and_skips_vendored_dirs() {
    let dir = repo(&[
        (".gitignore", "generated/\n*.snap.test.js\n"),
        ("src/a.test.js", TEST),
        ("generated/b.test.js", TEST),
        ("src/c.snap.test.js", TEST),
        ("node_modules/lib/d.test.js", TEST),
        ("vendor/e.test.js", TEST),
        ("dist/f.test.js", TEST),
        ("target/g.test.js", TEST),
        (".venv/lib/test_h.py", "def test_h():\n    assert True\n"),
        ("packages/x/node_modules/i.test.js", TEST),
        ("packages/x/.gitignore", "local.test.js\n"),
        ("packages/x/local.test.js", TEST),
        ("packages/x/kept.test.js", TEST),
    ]);
    let r = run(&dir);
    assert_eq!(paths(&r), ["packages/x/kept.test.js", "src/a.test.js"]);
}

#[test]
fn ignores_gitignore_files_above_the_root() {
    let outer = tempfile::tempdir().unwrap();
    write_files(
        outer.path(),
        &[(".gitignore", "*.js\n"), ("repo/a.test.js", TEST)],
    );
    let r = analyze(&outer.path().join("repo"), &Options::default()).unwrap();
    assert_eq!(paths(&r), ["a.test.js"]);
}

#[test]
fn skips_large_and_binary_files() {
    let big = format!("{TEST}{}", "// padding\n".repeat(200));
    let dir = repo(&[
        ("a.test.js", TEST),
        ("big.test.js", big.as_str()),
        ("bin.test.js", "test(\0)"),
    ]);
    let r = analyze(
        dir.path(),
        &Options {
            max_file_size: 1024,
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(paths(&r), ["a.test.js"]);
    assert_eq!(r.summary.files_skipped.too_large, 1);
    assert_eq!(r.summary.files_skipped.binary, 1);
}

#[test]
fn root_errors() {
    let missing = analyze(
        std::path::Path::new("definitely/not/here"),
        &Options::default(),
    );
    assert!(matches!(
        missing,
        Err(qa_hub_repo_analyzer::Error::RootNotFound(_))
    ));
    let dir = repo(&[("file.txt", "x")]);
    let not_dir = analyze(&dir.path().join("file.txt"), &Options::default());
    assert!(matches!(
        not_dir,
        Err(qa_hub_repo_analyzer::Error::RootNotDirectory(_))
    ));
}

#[cfg(unix)]
fn symlink(target: &std::path::Path, link: &std::path::Path, _dir: bool) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, link)
}

#[cfg(windows)]
fn symlink(target: &std::path::Path, link: &std::path::Path, dir: bool) -> std::io::Result<()> {
    if dir {
        std::os::windows::fs::symlink_dir(target, link)
    } else {
        std::os::windows::fs::symlink_file(target, link)
    }
}

#[test]
fn never_follows_symlinks_out_of_the_root() {
    let outside = tempfile::tempdir().unwrap();
    write_files(
        outside.path(),
        &[
            ("secret.test.js", TEST),
            ("lcov.info", "SF:/etc/secret.js\nDA:1,1\nend_of_record\n"),
        ],
    );
    let dir = repo(&[("src/a.test.js", TEST)]);
    let links = [
        (
            outside.path().to_path_buf(),
            dir.path().join("linked-dir"),
            true,
        ),
        (
            outside.path().join("secret.test.js"),
            dir.path().join("src/leak.test.js"),
            false,
        ),
        (
            outside.path().join("lcov.info"),
            dir.path().join("lcov.info"),
            false,
        ),
    ];
    for (target, link, is_dir) in &links {
        if let Err(err) = symlink(target, link, *is_dir) {
            // Windows needs developer mode or admin rights for symlinks.
            eprintln!("skipping: cannot create symlinks here: {err}");
            return;
        }
    }
    let r = run(&dir);
    assert_eq!(paths(&r), ["src/a.test.js"]);
    assert!(
        r.summary.files_skipped.symlink >= 2,
        "{:?}",
        r.summary.files_skipped
    );
    assert!(
        r.coverage.is_empty(),
        "a symlinked coverage report is not read"
    );
    let json = serde_json::to_string(&r).unwrap();
    assert!(
        !json.contains("secret"),
        "nothing from outside the root leaks: {json}"
    );
}

/// Junctions need no privileges on Windows, so this runs where symlinks
/// cannot be created.
#[cfg(windows)]
#[test]
fn never_follows_junctions_out_of_the_root() {
    let outside = tempfile::tempdir().unwrap();
    write_files(outside.path(), &[("secret.test.js", TEST)]);
    let dir = repo(&[("src/a.test.js", TEST)]);
    let status = std::process::Command::new("cmd")
        .arg("/C")
        .arg("mklink")
        .arg("/J")
        .arg(dir.path().join("linked"))
        .arg(outside.path())
        .output()
        .unwrap();
    assert!(
        status.status.success(),
        "{}",
        String::from_utf8_lossy(&status.stderr)
    );
    let r = run(&dir);
    assert_eq!(paths(&r), ["src/a.test.js"]);
    assert_eq!(
        r.summary.files_skipped.symlink + r.summary.files_skipped.outside_root,
        1
    );
}

#[test]
fn output_is_deterministic() {
    let mut files: Vec<(String, String)> = Vec::new();
    for i in 0..40 {
        files.push((format!("src/m{i}.ts"), format!("export const v{i} = {i};\nexport function f{i}() {{\n  return {i};\n}}\nexport const w = 1;\n")));
        if i % 3 == 0 {
            files.push((
                format!("src/m{i}.test.ts"),
                format!("test('a', () => {{ setTimeout(done, 5); }});\ntest('b', () => {{ expect(f{i}()).toBe({i}); }});\n"),
            ));
        }
    }
    files.push((
        ".github/workflows/ci.yml".into(),
        "on: [push]\njobs:\n  t:\n    steps:\n      - run: npm test\n".into(),
    ));
    files.push((
        "package.json".into(),
        r#"{"devDependencies":{"jest":"29","eslint":"9"},"scripts":{"test":"jest"}}"#.into(),
    ));
    let borrowed: Vec<(&str, &str)> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let dir = repo(&borrowed);

    let render = || {
        let mut r = run(&dir);
        r.elapsed_ms = 0;
        serde_json::to_string_pretty(&r).unwrap()
    };
    let first = render();
    for _ in 0..3 {
        assert_eq!(first, render());
    }
    let r = run(&dir);
    assert_eq!(r.summary.test_files, 14);
    assert_eq!(r.untested_modules.total, 26);
    assert_eq!(
        r.smells.len(),
        28,
        "14 fixed waits and 14 assertion-free tests"
    );
}
