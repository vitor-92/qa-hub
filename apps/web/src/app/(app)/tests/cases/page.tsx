import { ModulePage, moduleMetadata } from "@/features/modules/module-page";

export const generateMetadata = () => moduleMetadata("testCases");

export default function TestCasesPage() {
  return <ModulePage moduleId="testCases" />;
}
