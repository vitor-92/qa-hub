import { ModulePage, moduleMetadata } from "@/features/modules/module-page";

export const generateMetadata = () => moduleMetadata("testCycles");

export default function TestCyclesPage() {
  return <ModulePage moduleId="testCycles" />;
}
