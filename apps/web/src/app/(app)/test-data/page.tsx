import { ModulePage, moduleMetadata } from "@/features/modules/module-page";

export const generateMetadata = () => moduleMetadata("testData");

export default function TestDataPage() {
  return <ModulePage moduleId="testData" />;
}
