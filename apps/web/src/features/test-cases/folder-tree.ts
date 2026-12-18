import type { TestFolder } from "@/lib/api";

export interface FolderNode {
  folder: TestFolder;
  /** 0 for a top-level folder. */
  depth: number;
  children: FolderNode[];
  /** Active cases in this folder and every folder below it. */
  totalCases: number;
}

function byPosition(a: TestFolder, b: TestFolder): number {
  return a.position - b.position || a.name.localeCompare(b.name);
}

/**
 * Arranges the flat folder list into a tree, siblings in their saved order. A
 * folder whose parent is missing from the list is shown at the top level
 * rather than lost.
 */
export function buildFolderTree(folders: readonly TestFolder[]): FolderNode[] {
  const ids = new Set(folders.map((folder) => folder.id));
  const childrenOf = new Map<string | null, TestFolder[]>();
  for (const folder of folders) {
    const parent = folder.parent_id && ids.has(folder.parent_id) ? folder.parent_id : null;
    const siblings = childrenOf.get(parent) ?? [];
    siblings.push(folder);
    childrenOf.set(parent, siblings);
  }

  const build = (parent: string | null, depth: number, seen: Set<string>): FolderNode[] =>
    (childrenOf.get(parent) ?? [])
      .filter((folder) => !seen.has(folder.id))
      .sort(byPosition)
      .map((folder) => {
        const children = build(folder.id, depth + 1, new Set(seen).add(folder.id));
        const totalCases = folder.case_count + children.reduce((sum, child) => sum + child.totalCases, 0);
        return { folder, depth, children, totalCases };
      });

  return build(null, 0, new Set());
}

/**
 * The tree in reading order. Children of a folder for which `isExpanded`
 * returns false are left out.
 */
export function flattenFolderTree(
  nodes: readonly FolderNode[],
  isExpanded: (folderId: string) => boolean = () => true,
): FolderNode[] {
  return nodes.flatMap((node) => [
    node,
    ...(isExpanded(node.folder.id) ? flattenFolderTree(node.children, isExpanded) : []),
  ]);
}

/** `folderId` and the ids of every folder below it. */
export function subtreeIds(folders: readonly TestFolder[], folderId: string): Set<string> {
  const ids = new Set([folderId]);
  let grew = true;
  while (grew) {
    grew = false;
    for (const folder of folders) {
      if (folder.parent_id && ids.has(folder.parent_id) && !ids.has(folder.id)) {
        ids.add(folder.id);
        grew = true;
      }
    }
  }
  return ids;
}

/** Ids of the folders above `folderId`, nearest first. */
export function ancestorIds(folders: readonly TestFolder[], folderId: string): string[] {
  const byId = new Map(folders.map((folder) => [folder.id, folder]));
  const ancestors: string[] = [];
  let current = byId.get(folderId)?.parent_id ?? null;
  while (current && !ancestors.includes(current)) {
    ancestors.push(current);
    current = byId.get(current)?.parent_id ?? null;
  }
  return ancestors;
}

/** Folder names from the top level down to `folderId`, as in the CSV `Folder` column. */
export function folderPath(folders: readonly TestFolder[], folderId: string | null | undefined): string[] {
  if (!folderId) {
    return [];
  }
  const byId = new Map(folders.map((folder) => [folder.id, folder]));
  const folder = byId.get(folderId);
  if (!folder) {
    return [];
  }
  return [...ancestorIds(folders, folderId)]
    .reverse()
    .flatMap((id) => {
      const ancestor = byId.get(id);
      return ancestor ? [ancestor.name] : [];
    })
    .concat(folder.name);
}

/**
 * Where `folderId` may be moved: every folder except itself and its
 * descendants, which would make a cycle. The API refuses those too.
 */
export function moveTargets(folders: readonly TestFolder[], folderId: string): FolderNode[] {
  const excluded = subtreeIds(folders, folderId);
  return flattenFolderTree(buildFolderTree(folders)).filter((node) => !excluded.has(node.folder.id));
}
