import { ModulePage, moduleMetadata } from "@/features/modules/module-page";

export const generateMetadata = () => moduleMetadata("repoQuality");

export default function RepoQualityPage() {
  return <ModulePage moduleId="repoQuality" />;
}
