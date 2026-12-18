import { auditRepository } from "./audit-repository.ts";
import { designTestsFromRepository } from "./design-tests-from-repository.ts";
import { generateTestCases } from "./generate-test-cases.ts";
import { planTestGaps } from "./plan-test-gaps.ts";
import type { TaskDefinition, TaskId } from "./task.ts";
import { writeTestDocumentation } from "./write-test-documentation.ts";

export * from "./task.ts";
export { auditRepository, designTestsFromRepository, generateTestCases, planTestGaps, writeTestDocumentation };

export const TASKS: ReadonlyMap<TaskId, TaskDefinition> = new Map<TaskId, TaskDefinition>(
  [generateTestCases, designTestsFromRepository, auditRepository, planTestGaps, writeTestDocumentation].map((task) => [
    task.id,
    task as unknown as TaskDefinition,
  ]),
);

export function isTaskId(value: string): value is TaskId {
  return TASKS.has(value as TaskId);
}
