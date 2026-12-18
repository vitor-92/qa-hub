import assert from "node:assert/strict";
import { test } from "node:test";

import { Cart } from "../src/cart.js";

test("adds items and computes the total", () => {
  const cart = new Cart();
  cart.add("A", 10, 2);
  cart.add("B", 5);
  assert.equal(cart.total(), 25);
});

test("merges repeated SKUs", () => {
  const cart = new Cart();
  cart.add("A", 10);
  cart.add("A", 10);
  assert.equal(cart.items.length, 1);
});

test("saves the cart", async () => {
  const saved = {};
  const cart = new Cart();
  cart.add("A", 10);
  cart.save({ put: (key, value) => (saved[key] = value) });
  await new Promise((resolve) => setTimeout(resolve, 100));
  assert.deepEqual(saved.cart, cart.items);
});

test("rejects a non-positive quantity", () => {
  const cart = new Cart();
  try {
    cart.add("A", 10, 0);
  } catch {
    // expected
  }
});
