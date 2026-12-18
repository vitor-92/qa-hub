import { ModulePage, moduleMetadata } from "@/features/modules/module-page";

export const generateMetadata = () => moduleMetadata("aiStudio");

export default function AiStudioPage() {
  return <ModulePage moduleId="aiStudio" />;
}
