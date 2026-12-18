import { ModulePage, moduleMetadata } from "@/features/modules/module-page";

export const generateMetadata = () => moduleMetadata("integrations");

export default function IntegrationsPage() {
  return <ModulePage moduleId="integrations" />;
}
