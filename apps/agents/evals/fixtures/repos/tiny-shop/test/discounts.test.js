import assert from "node:assert/strict";
import { test } from "node:test";

import { couponDiscount } from "../src/discounts.js";

test("applies the coupon inside the range", () => {
  assert.equal(couponDiscount(100, 10), 10);
});

test("ignores orders below the range", () => {
  assert.equal(couponDiscount(20, 10), 0);
});
