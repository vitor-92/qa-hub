//! Each smell, per language, at the expected line.

use std::path::Path;

use qa_hub_repo_analyzer::{Confidence, Options, Report, SmellKind, analyze};

use crate::{repo, run};

use SmellKind::*;

fn smells_in(report: &Report, path: &str) -> Vec<(SmellKind, usize)> {
    report
        .smells
        .iter()
        .filter(|s| s.path == path)
        .map(|s| (s.kind, s.line))
        .collect()
}

const JS_SMELLS: &str = "import { test, expect } from 'vitest';

test.only('focused', () => {
  expect(1).toBe(1);
});

test.skip('skipped', () => {});

test('waits', async () => {
  await new Promise((r) => setTimeout(r, 50));
  expect(Math.random()).toBeLessThan(1);
});

test('clock', () => {
  expect(Date.now()).toBeGreaterThan(0);
});

test('swallows', () => {
  try {
    run();
  } catch (e) {
    // ignore
  }
});

test('network', async () => {
  const res = await fetch('https://api.github.com/repos');
  expect(res.ok).toBe(true);
});

fit('jasmine focus', () => { expect(1).toBe(1); });
xit('jasmine skip', () => {});
";

#[test]
fn javascript_smells() {
    let dir = repo(&[
        ("test/smells.test.js", JS_SMELLS),
        // Smells are only looked for in tests.
        ("src/cart.js", "setTimeout(save, Math.random() * 100);\n"),
    ]);
    let r = run(&dir);
    assert_eq!(
        smells_in(&r, "test/smells.test.js"),
        [
            (FocusedTest, 3),
            (SkippedTest, 7),
            (FixedWait, 10),
            (UncontrolledRandomness, 11),
            (UncontrolledTime, 15),
            (NoAssertion, 18),
            (EmptyCatch, 21),
            (RealNetworkCall, 27),
            (FocusedTest, 31),
            (SkippedTest, 32),
        ]
    );
    assert!(smells_in(&r, "src/cart.js").is_empty());

    let wait = r.smells.iter().find(|s| s.kind == FixedWait).unwrap();
    assert_eq!(wait.confidence, Confidence::High);
    assert_eq!(
        wait.evidence,
        "await new Promise((r) => setTimeout(r, 50));"
    );
    let catch = r.smells.iter().find(|s| s.kind == EmptyCatch).unwrap();
    assert!(catch.message.contains("// ignore"), "{}", catch.message);
}

#[test]
fn crlf_files_give_the_same_smells() {
    let crlf = JS_SMELLS.replace('\n', "\r\n");
    let dir = repo(&[
        ("test/smells.test.js", crlf.as_str()),
        (
            "src/lib.rs",
            "pub fn a() -> i32 {\r\n    1\r\n}\r\n\r\n#[cfg(test)]\r\nmod tests {\r\n    #[test]\r\n    fn one() {\r\n        assert_eq!(super::a(), 1);\r\n    }\r\n}\r\n",
        ),
    ]);
    let r = run(&dir);
    assert_eq!(smells_in(&r, "test/smells.test.js").len(), 10);
    assert_eq!(r.tests.inline_test_modules, 1);
}

#[test]
fn fake_timers_lower_the_confidence() {
    let dir = repo(&[(
        "a.test.ts",
        "vi.useFakeTimers();\ntest('t', () => {\n  setTimeout(cb, 10);\n  vi.advanceTimersByTime(10);\n  expect(cb).toHaveBeenCalled();\n});\n",
    )]);
    let r = run(&dir);
    assert_eq!(r.smells.len(), 1);
    assert_eq!(
        (r.smells[0].kind, r.smells[0].confidence),
        (FixedWait, Confidence::Low)
    );
}

#[test]
fn mocked_http_is_not_a_real_network_call() {
    let dir = repo(&[(
        "a.test.ts",
        "import nock from 'nock';\ntest('t', async () => {\n  nock('https://api.github.com').get('/').reply(200);\n  expect((await fetch('https://api.github.com/')).ok).toBe(true);\n});\n",
    )]);
    assert!(run(&dir).smells.is_empty());
}

#[test]
fn python_smells() {
    let dir = repo(&[(
        "tests/test_smells.py",
        "import time, random, requests
import pytest

@pytest.mark.skip(reason=\"later\")
def test_skipped():
    assert True

def test_sleeps():
    time.sleep(1)
    assert random.randint(1, 6) > 0

def test_swallows():
    try:
        run()
    except Exception:
        pass

def test_network():
    assert requests.get(\"https://api.github.com\").ok

def test_clock():
    assert datetime.now()
",
    )]);
    let r = run(&dir);
    assert_eq!(
        smells_in(&r, "tests/test_smells.py"),
        [
            (SkippedTest, 4),
            (FixedWait, 9),
            (UncontrolledRandomness, 10),
            (NoAssertion, 12),
            (EmptyCatch, 15),
            (RealNetworkCall, 19),
            (UncontrolledTime, 22),
        ]
    );
}

#[test]
fn java_smells() {
    let dir = repo(&[(
        "src/test/java/CartTest.java",
        "import org.junit.jupiter.api.*;

class CartTest {
  @Disabled(\"flaky\")
  @Test
  void later() { }

  @Test
  void waits() throws Exception {
    Thread.sleep(100);
    assertEquals(1, 1);
  }

  @Test
  void noAssert() {
    new Cart().add(1);
  }

  @Test
  void swallows() {
    try { new Cart().add(-1); } catch (IllegalArgumentException e) { }
  }
}
",
    )]);
    let r = run(&dir);
    assert_eq!(
        smells_in(&r, "src/test/java/CartTest.java"),
        [
            (SkippedTest, 4),
            (FixedWait, 10),
            (NoAssertion, 14),
            (NoAssertion, 19),
            (EmptyCatch, 21)
        ]
    );
}

#[test]
fn go_smells() {
    let dir = repo(&[(
        "cart/cart_test.go",
        "package cart

import (
\t\"testing\"
\t\"time\"
)

func TestWaits(t *testing.T) {
\ttime.Sleep(10 * time.Millisecond)
\tif time.Now().IsZero() {
\t\tt.Fatal(\"zero\")
\t}
}

func TestSkipped(t *testing.T) {
\tt.Skip(\"later\")
}

func TestNothing(t *testing.T) {
\t_ = Add(1, 2)
}
",
    )]);
    let r = run(&dir);
    assert_eq!(
        smells_in(&r, "cart/cart_test.go"),
        [
            (FixedWait, 9),
            (UncontrolledTime, 10),
            (SkippedTest, 16),
            (NoAssertion, 19)
        ]
    );
    let clock = r
        .smells
        .iter()
        .find(|s| s.kind == UncontrolledTime)
        .unwrap();
    assert_eq!(clock.confidence, Confidence::Low);
}

#[test]
fn rust_smells() {
    let dir = repo(&[(
        "src/lib.rs",
        "#[cfg(test)]
mod tests {
    #[test]
    fn waits() {
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert!(true);
    }

    #[test]
    #[ignore]
    fn slow() {}

    #[test]
    fn smoke() {
        let _ = 1 + 1;
    }
}
",
    )]);
    let r = run(&dir);
    assert_eq!(
        smells_in(&r, "src/lib.rs"),
        [(FixedWait, 5), (SkippedTest, 10), (NoAssertion, 13)]
    );
    let smoke = r.smells.iter().find(|s| s.kind == NoAssertion).unwrap();
    assert_eq!(
        smoke.confidence,
        Confidence::Low,
        "a Rust test passes by not panicking"
    );
}

#[test]
fn ruby_and_php_smells() {
    let dir = repo(&[
        (
            "spec/cart_spec.rb",
            "describe Cart do
  it 'waits' do
    sleep 1
    expect(1).to eq(1)
  end

  xit 'later' do
  end

  it 'swallows' do
    begin
      Cart.new.add(-1)
    rescue ArgumentError
    end
  end
end
",
        ),
        (
            "tests/CartTest.php",
            "<?php
class CartTest extends TestCase {
    public function testWaits(): void {
        sleep(1);
        $this->assertTrue(true);
    }
    public function testLater(): void {
        $this->markTestSkipped('later');
    }
}
",
        ),
    ]);
    let r = run(&dir);
    assert_eq!(
        smells_in(&r, "spec/cart_spec.rb"),
        [
            (FixedWait, 3),
            (SkippedTest, 7),
            (NoAssertion, 10),
            (EmptyCatch, 13)
        ]
    );
    assert_eq!(
        smells_in(&r, "tests/CartTest.php"),
        [(FixedWait, 4), (SkippedTest, 8)]
    );
}

/// The eval fixture plants a sleep race, a swallowed exception and an
/// untested refund module. The analyzer must find all three.
#[test]
fn tiny_shop_fixture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../apps/agents/evals/fixtures/repos/tiny-shop");
    let r = analyze(&root, &Options::default()).unwrap();
    let found: Vec<_> = r
        .smells
        .iter()
        .map(|s| (s.path.as_str(), s.kind, s.line))
        .collect();
    assert!(
        found.contains(&("test/cart.test.js", FixedWait, 25)),
        "{found:?}"
    );
    assert!(
        found.contains(&("test/cart.test.js", EmptyCatch, 33)),
        "{found:?}"
    );
    assert!(
        found.contains(&("test/cart.test.js", NoAssertion, 29)),
        "{found:?}"
    );
    let untested: Vec<_> = r
        .untested_modules
        .items
        .iter()
        .map(|m| m.path.as_str())
        .collect();
    assert_eq!(untested, ["src/refunds.js"]);
    assert_eq!(r.summary.test_cases, 6);
}
