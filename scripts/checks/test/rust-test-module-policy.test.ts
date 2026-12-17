import assert from "node:assert/strict";
import test from "node:test";
import { rustTestModuleViolations } from "../rust-test-module-policy.ts";

test("test modules declared from tests/ pass", () => {
  assert.deepEqual(
    rustTestModuleViolations(
      'fn a() {}\n\n#[cfg(test)]\n#[path = "tests/foo.rs"]\nmod tests;\n',
    ),
    [],
  );
  assert.deepEqual(
    rustTestModuleViolations("#[cfg(test)]\npub(crate) mod test_support;\n"),
    [],
  );
});

test("inline test modules and undirected test files fail", () => {
  assert.equal(
    rustTestModuleViolations(
      "#[cfg(test)]\nmod tests {\n    use super::*;\n}\n",
    ).length,
    1,
  );
  assert.equal(
    rustTestModuleViolations(
      '#[cfg(test)]\n#[allow(dead_code)]\nmod e2e {\n}\n#[cfg(test)]\n#[path = "foo_tests.rs"]\nmod tests;\n',
    ).length,
    2,
  );
});
