import { ModulePage, moduleMetadata } from "@/features/modules/module-page";

export const generateMetadata = () => moduleMetadata("docs");

export default function DocsPage() {
  return <ModulePage moduleId="docs" />;
}
