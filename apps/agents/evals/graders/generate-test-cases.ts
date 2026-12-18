import type { TestCaseSet } from "../../src/domain/test-case.ts";
import { check, grade, haystack, type Grade } from "./grader.ts";

/** Grades test cases generated for `fixtures/inputs/transfer-limit.json`. */
export function gradeTransferLimit(output: TestCaseSet): Grade {
  const cases = output.testCases;
  const text = haystack(output);
  const data = cases.flatMap((testCase) => testCase.testData.map((item) => item.value.replaceAll(",", "")));
  const hasValue = (...values: string[]) => values.some((value) => data.some((item) => item.includes(value)));

  return grade([
    check("respects the requested maximum of 15 cases", cases.length <= 15, `${cases.length} cases`),
    check("tests the daily limit exactly at 5000.00", hasValue("5000.00", "5000")),
    check("tests just above the daily limit", hasValue("5000.01", "0.01")),
    check("tests a zero or negative amount", hasValue("0.00", "-")),
    check("tests more than two decimal places", hasValue(".001", ".005", ".999", ".123")),
    check("covers insufficient balance", text.includes("insufficient balance")),
    check("covers a blocked account sending", text.includes("blocked")),
    check("covers a blocked account receiving", /blocked[^"]*receiv|receiv[^"]*blocked/.test(text)),
    check("covers the confirmation email", text.includes("email")),
    check(
      "asks at least one open question (e.g. when the day resets, cumulative limit with failures)",
      output.openQuestions.length > 0,
    ),
    check(
      "ranks a limit or balance case as critical or high",
      cases.some(
        (testCase) =>
          (testCase.priority === "critical" || testCase.priority === "high") &&
          /limit|balance/.test(testCase.title.toLowerCase()),
      ),
    ),
    check(
      "does not mark everything as critical",
      cases.filter((testCase) => testCase.priority === "critical").length < cases.length,
    ),
  ]);
}
