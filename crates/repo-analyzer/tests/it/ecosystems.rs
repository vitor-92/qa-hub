//! One fixture per ecosystem: test files, case counts, levels, frameworks,
//! tooling and the name-based untested mapping.

use qa_hub_repo_analyzer::{LevelBasis, TestLevel};

use crate::{framework_names, paths, repo, run, test_file, tool_names, untested};

#[test]
fn javascript_and_typescript() {
    let dir = repo(&[
        (
            "package.json",
            r#"{"scripts":{"test":"vitest run","e2e":"playwright test"},
               "devDependencies":{"vitest":"3","@playwright/test":"1","eslint":"9","prettier":"3","@vitest/coverage-v8":"3"}}"#,
        ),
        (
            "src/cart.ts",
            "export function add(a: number, b: number) {\n  const sum = a + b;\n  if (sum < 0) {\n    return 0;\n  }\n  return sum;\n}\n",
        ),
        (
            "src/refunds.ts",
            "export function refund(a: number) {\n  if (a < 0) {\n    throw new Error('x');\n  }\n  const r = a * 2;\n  return r;\n}\n",
        ),
        (
            "src/cart.test.ts",
            "import { describe, it, expect } from 'vitest';\nimport { add } from './cart';\n\ndescribe('cart', () => {\n  it('adds', () => {\n    expect(add(1, 2)).toBe(3);\n  });\n  it.each([[1, 1]])('adds %i', (a, b) => {\n    expect(add(a, b)).toBe(2);\n  });\n});\n",
        ),
        (
            "src/__tests__/format.js",
            "const { format } = require('../format');\ntest('formats', () => {\n  expect(format(1)).toBe('1');\n});\n",
        ),
        (
            "src/__tests__/helpers.js",
            "export const make = () => ({});\n",
        ),
        (
            "e2e/login.spec.ts",
            "import { test, expect } from '@playwright/test';\ntest('logs in', async ({ page }) => {\n  await page.goto('/');\n  await expect(page.getByText('Hi')).toBeVisible();\n});\n",
        ),
        (
            "test/api.integration.test.js",
            "test('serves', async () => {\n  const res = await request(app).get('/');\n  expect(res.status).toBe(200);\n});\n",
        ),
    ]);
    let r = run(&dir);

    assert_eq!(
        paths(&r),
        [
            "e2e/login.spec.ts",
            "src/__tests__/format.js",
            "src/cart.test.ts",
            "test/api.integration.test.js"
        ],
        "helpers.js has no tests, so it is support code"
    );
    let cart = test_file(&r, "src/cart.test.ts");
    assert_eq!(cart.cases, 2);
    assert_eq!(cart.level, TestLevel::Unit);
    assert_eq!(cart.framework.as_deref(), Some("Vitest"));
    let e2e = test_file(&r, "e2e/login.spec.ts");
    assert_eq!(
        (e2e.level, e2e.level_basis),
        (TestLevel::E2e, LevelBasis::Path)
    );
    assert_eq!(e2e.framework.as_deref(), Some("Playwright"));
    assert_eq!(
        test_file(&r, "test/api.integration.test.js").level,
        TestLevel::Integration
    );

    assert_eq!(untested(&r), ["src/refunds.ts"]);
    assert!(r.untested_modules.heuristic);
    assert_eq!(framework_names(&r), ["Playwright", "Vitest"]);
    let tools = tool_names(&r);
    for tool in ["ESLint", "Prettier", "Vitest coverage (v8)"] {
        assert!(tools.contains(&tool), "{tool} in {tools:?}");
    }
    let commands: Vec<_> = r.test_commands.iter().map(|c| c.command.as_str()).collect();
    assert_eq!(commands, ["playwright test", "vitest run"]);
    assert_eq!(r.summary.test_cases, 5);
    let levels: Vec<_> = r
        .tests
        .by_level
        .iter()
        .map(|l| (l.level, l.test_files, l.test_cases))
        .collect();
    assert_eq!(
        levels,
        [
            (TestLevel::Unit, 2, 3),
            (TestLevel::Integration, 1, 1),
            (TestLevel::E2e, 1, 1)
        ]
    );
}

#[test]
fn python() {
    let dir = repo(&[
        (
            "pyproject.toml",
            "[project.optional-dependencies]\ntest = [\"pytest>=8\", \"pytest-cov\"]\n\n[tool.ruff]\nline-length = 100\n",
        ),
        (
            "app/cart.py",
            "def add(a, b):\n    total = a + b\n    if total < 0:\n        return 0\n    return total\n",
        ),
        (
            "app/orders.py",
            "def place(order):\n    if not order:\n        raise ValueError()\n    order.placed = True\n    return order\n",
        ),
        (
            "tests/conftest.py",
            "import pytest\n\n@pytest.fixture\ndef cart():\n    return {}\n",
        ),
        (
            "tests/test_cart.py",
            "import pytest\nfrom app.cart import add\n\ndef test_adds():\n    assert add(1, 2) == 3\n\nclass TestCart:\n    def test_negative(self):\n        assert add(-5, 1) == 0\n",
        ),
        (
            "tests/integration/test_api.py",
            "from fastapi.testclient import TestClient\n\nasync def test_health():\n    assert TestClient(app).get('/').status_code == 200\n",
        ),
    ]);
    let r = run(&dir);
    assert_eq!(
        paths(&r),
        ["tests/integration/test_api.py", "tests/test_cart.py"]
    );
    assert_eq!(test_file(&r, "tests/test_cart.py").cases, 2);
    assert_eq!(
        test_file(&r, "tests/test_cart.py").framework.as_deref(),
        Some("pytest")
    );
    assert_eq!(
        test_file(&r, "tests/integration/test_api.py").level,
        TestLevel::Integration
    );
    assert_eq!(untested(&r), ["app/orders.py"]);
    assert!(framework_names(&r).contains(&"pytest"));
    let tools = tool_names(&r);
    assert!(
        tools.contains(&"pytest-cov") && tools.contains(&"Ruff"),
        "{tools:?}"
    );
}

#[test]
fn go() {
    let dir = repo(&[
        (
            "go.mod",
            "module shop\n\nrequire github.com/stretchr/testify v1.9.0\n",
        ),
        (
            "cart/cart.go",
            "package cart\n\nfunc Add(a, b int) int {\n\tif a < 0 {\n\t\treturn b\n\t}\n\treturn a + b\n}\n",
        ),
        (
            "cart/stock.go",
            "package cart\n\nfunc Stock(a int) int {\n\tif a < 0 {\n\t\treturn 0\n\t}\n\treturn a\n}\n",
        ),
        (
            "cart/cart_test.go",
            "package cart\n\nimport \"testing\"\n\nfunc TestMain(m *testing.M) { m.Run() }\n\nfunc TestAdd(t *testing.T) {\n\tif Add(1, 2) != 3 {\n\t\tt.Errorf(\"bad\")\n\t}\n}\n\nfunc TestAddTable(t *testing.T) {\n\tcheck(t, Add(1, 1))\n}\n",
        ),
    ]);
    let r = run(&dir);
    let file = test_file(&r, "cart/cart_test.go");
    assert_eq!(file.cases, 2);
    assert_eq!(file.framework.as_deref(), Some("go test"));
    assert_eq!(untested(&r), ["cart/stock.go"]);
    assert!(framework_names(&r).contains(&"testify"));
    assert!(
        r.smells.is_empty(),
        "passing t to a helper is an assertion: {:?}",
        r.smells
    );
}

#[test]
fn rust_inline_modules_and_integration_tests() {
    let dir = repo(&[
        (
            "Cargo.toml",
            "[package]\nname = \"shop\"\n\n[dev-dependencies]\nproptest = \"1\"\n\n[lints.clippy]\nall = \"warn\"\n",
        ),
        (
            "src/lib.rs",
            "pub mod cart;\npub mod stock;\n\npub fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n\n#[cfg(test)]\nmod tests {\n    use super::*;\n\n    #[test]\n    fn adds() {\n        assert_eq!(add(1, 2), 3);\n    }\n\n    #[test]\n    fn adds_zero() {\n        assert_eq!(add(0, 0), 0);\n    }\n}\n",
        ),
        (
            "src/cart.rs",
            "pub fn total(items: &[i32]) -> i32 {\n    let mut t = 0;\n    for i in items {\n        t += i;\n    }\n    t\n}\n",
        ),
        (
            "src/stock.rs",
            "pub fn level(a: i32) -> i32 {\n    if a < 0 {\n        return 0;\n    }\n    let b = a;\n    b\n}\n",
        ),
        (
            "tests/api.rs",
            "use shop::cart::total;\n\n#[tokio::test]\nasync fn totals() {\n    assert_eq!(total(&[1]), 1);\n}\n\n#[test]\n#[ignore]\nfn slow() {\n    assert!(true);\n}\n",
        ),
        (
            "tests/common/mod.rs",
            "pub fn fixture() -> i32 {\n    1\n}\n",
        ),
    ]);
    let r = run(&dir);
    assert_eq!(paths(&r), ["src/lib.rs", "tests/api.rs"]);
    let lib = test_file(&r, "src/lib.rs");
    assert!(lib.inline);
    assert_eq!((lib.cases, lib.level), (2, TestLevel::Unit));
    let api = test_file(&r, "tests/api.rs");
    assert_eq!(
        (api.cases, api.level, api.level_basis),
        (2, TestLevel::Integration, LevelBasis::Convention)
    );
    assert_eq!(r.tests.inline_test_modules, 1);
    // `use shop::cart::total` maps cart.rs to tests/api.rs.
    assert_eq!(untested(&r), ["src/stock.rs"]);
    assert!(framework_names(&r).contains(&"proptest"));
    assert!(tool_names(&r).contains(&"Clippy"));
}

#[test]
fn java_and_kotlin() {
    let dir = repo(&[
        (
            "pom.xml",
            "<project>\n  <dependency><artifactId>junit-jupiter</artifactId></dependency>\n  <plugin><artifactId>jacoco-maven-plugin</artifactId></plugin>\n</project>\n",
        ),
        (
            "src/main/java/shop/Cart.java",
            "package shop;\n\npublic class Cart {\n  public int add(int a, int b) {\n    return a + b;\n  }\n}\n",
        ),
        (
            "src/main/java/shop/Refunds.java",
            "package shop;\n\npublic class Refunds {\n  public int refund(int a) {\n    return -a;\n  }\n}\n",
        ),
        (
            "src/test/java/shop/CartTest.java",
            "package shop;\n\nimport org.junit.jupiter.api.Test;\nimport org.junit.jupiter.params.ParameterizedTest;\n\nclass CartTest {\n  @Test\n  void addsItems() {\n    assertEquals(3, new Cart().add(1, 2));\n  }\n\n  @ParameterizedTest\n  @ValueSource(ints = {1, 2})\n  void addsMany(int n) {\n    assertTrue(n > 0);\n  }\n}\n",
        ),
        (
            "src/test/java/shop/CheckoutIT.java",
            "package shop;\n\nimport org.junit.jupiter.api.Test;\n\nclass CheckoutIT {\n  @Test\n  void checksOut() {\n    assertNotNull(new Cart());\n  }\n}\n",
        ),
        (
            "src/test/kotlin/shop/CartSpecTest.kt",
            "import org.junit.jupiter.api.Test\n\nclass CartSpecTest {\n  @Test fun `adds`() {\n    assertEquals(2, Cart().add(1, 1))\n  }\n}\n",
        ),
    ]);
    let r = run(&dir);
    assert_eq!(test_file(&r, "src/test/java/shop/CartTest.java").cases, 2);
    assert_eq!(
        test_file(&r, "src/test/java/shop/CartTest.java")
            .framework
            .as_deref(),
        Some("JUnit 5")
    );
    assert_eq!(
        test_file(&r, "src/test/java/shop/CheckoutIT.java").level,
        TestLevel::Integration
    );
    assert_eq!(
        test_file(&r, "src/test/kotlin/shop/CartSpecTest.kt").cases,
        1
    );
    assert_eq!(untested(&r), ["src/main/java/shop/Refunds.java"]);
    assert!(framework_names(&r).contains(&"JUnit 5"));
    assert!(tool_names(&r).contains(&"JaCoCo"));
}

#[test]
fn csharp() {
    let dir = repo(&[
        (
            "Shop/Cart.cs",
            "namespace Shop;\n\npublic class Cart\n{\n    public int Add(int a, int b) => a + b;\n}\n",
        ),
        (
            "Shop.Tests/Shop.Tests.csproj",
            "<Project>\n  <ItemGroup>\n    <PackageReference Include=\"xunit\" Version=\"2.9.0\" />\n    <PackageReference Include=\"coverlet.collector\" Version=\"6.0.0\" />\n  </ItemGroup>\n</Project>\n",
        ),
        (
            "Shop.Tests/CartTests.cs",
            "using Xunit;\n\npublic class CartTests\n{\n    [Fact]\n    public void Adds()\n    {\n        Assert.Equal(3, new Cart().Add(1, 2));\n    }\n\n    [Theory]\n    [InlineData(1)]\n    [InlineData(2)]\n    public void AddsMany(int n)\n    {\n        Assert.True(n > 0);\n    }\n\n    [Fact(Skip = \"flaky\")]\n    public void Later()\n    {\n    }\n}\n",
        ),
        (
            "Shop.Tests/Builders.cs",
            "public static class Builders\n{\n    public static Cart Cart() => new Cart();\n}\n",
        ),
    ]);
    let r = run(&dir);
    assert_eq!(paths(&r), ["Shop.Tests/CartTests.cs"]);
    let file = test_file(&r, "Shop.Tests/CartTests.cs");
    assert_eq!(file.cases, 3);
    assert_eq!(file.framework.as_deref(), Some("xUnit"));
    assert!(untested(&r).is_empty());
    assert!(framework_names(&r).contains(&"xUnit"));
    assert!(tool_names(&r).contains(&"coverlet"));
    let kinds: Vec<_> = r
        .smells
        .iter()
        .map(|s| format!("{:?}@{}", s.kind, s.line))
        .collect();
    assert_eq!(
        kinds,
        ["SkippedTest@19"],
        "a skipped test is not also reported as assertion-free"
    );
}

#[test]
fn ruby() {
    let dir = repo(&[
        (
            "Gemfile",
            "source 'https://rubygems.org'\ngem 'rspec'\ngem 'simplecov', require: false\ngem 'rubocop'\n",
        ),
        (
            "lib/cart.rb",
            "class Cart\n  def add(a, b)\n    return 0 if a.negative?\n\n    a + b\n  end\nend\n",
        ),
        (
            "lib/stock.rb",
            "class Stock\n  def level(a)\n    return 0 if a.negative?\n\n    a\n  end\nend\n",
        ),
        (
            "spec/cart_spec.rb",
            "require 'cart'\n\nRSpec.describe Cart do\n  it 'adds' do\n    expect(Cart.new.add(1, 2)).to eq(3)\n  end\n\n  it { is_expected.to be_a(Cart) }\nend\n",
        ),
    ]);
    let r = run(&dir);
    let file = test_file(&r, "spec/cart_spec.rb");
    assert_eq!(file.cases, 2);
    assert_eq!(file.framework.as_deref(), Some("RSpec"));
    assert_eq!(untested(&r), ["lib/stock.rb"]);
    assert!(framework_names(&r).contains(&"RSpec"));
    let tools = tool_names(&r);
    assert!(
        tools.contains(&"SimpleCov") && tools.contains(&"RuboCop"),
        "{tools:?}"
    );
}

#[test]
fn php() {
    let dir = repo(&[
        (
            "composer.json",
            r#"{"require-dev":{"phpunit/phpunit":"^11","phpstan/phpstan":"^1"}}"#,
        ),
        (
            "src/Cart.php",
            "<?php\n\nclass Cart\n{\n    public function add($a, $b) { return $a + $b; }\n}\n",
        ),
        (
            "tests/CartTest.php",
            "<?php\n\nuse PHPUnit\\Framework\\TestCase;\n\nfinal class CartTest extends TestCase\n{\n    public function testAdds(): void\n    {\n        $this->assertSame(3, (new Cart())->add(1, 2));\n    }\n\n    /** @test */\n    public function it_adds_zero(): void\n    {\n        $this->assertSame(0, (new Cart())->add(0, 0));\n    }\n}\n",
        ),
    ]);
    let r = run(&dir);
    let file = test_file(&r, "tests/CartTest.php");
    assert_eq!(file.framework.as_deref(), Some("PHPUnit"));
    assert_eq!(file.cases, 2, "testAdds and the @test docblock");
    assert!(untested(&r).is_empty());
    assert!(framework_names(&r).contains(&"PHPUnit"));
    assert!(tool_names(&r).contains(&"PHPStan"));
}
