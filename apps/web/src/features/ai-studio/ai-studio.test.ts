import { describe, expect, it } from "vitest";

import { markdownFileName } from "./doc-result";
import { requirementText } from "./requirement-form";

describe("requirementText", () => {
  it("appends acceptance criteria when there are any", () => {
    expect(requirementText("  As a shopper I apply a coupon ", "")).toBe("As a shopper I apply a coupon");
    expect(requirementText("As a shopper", "Valid coupon\nExpired coupon\n")).toBe(
      "As a shopper\n\nAcceptance criteria:\nValid coupon\nExpired coupon",
    );
  });
});

describe("markdownFileName", () => {
  it("makes a safe file name from the title", () => {
    expect(markdownFileName("Plano de Testes: Checkout 2.0")).toBe("plano-de-testes-checkout-2-0.md");
    expect(markdownFileName("../../etc/passwd")).toBe("etc-passwd.md");
    expect(markdownFileName("???")).toBe("test-document.md");
  });
});
