import { describe, expect, it } from "vitest";

import type { TestFolder } from "@/lib/api";

import { ancestorIds, buildFolderTree, flattenFolderTree, folderPath, moveTargets, subtreeIds } from "./folder-tree";

function folder(id: string, parent: string | null, position: number, cases = 0, name = id): TestFolder {
  return { id, name, parent_id: parent, position, case_count: cases };
}

// payment
//   card
//     3ds
//   pix
// cart
const folders: TestFolder[] = [
  folder("pix", "payment", 1, 2, "Pix"),
  folder("cart", null, 1, 4, "Cart"),
  folder("payment", null, 0, 1, "Payment"),
  folder("card", "payment", 0, 3, "Credit card"),
  folder("3ds", "card", 0, 5, "3-D Secure"),
];

const ids = (nodes: { folder: TestFolder }[]) => nodes.map((node) => node.folder.id);

describe("buildFolderTree", () => {
  const tree = buildFolderTree(folders);

  it("orders siblings by position", () => {
    expect(ids(tree)).toEqual(["payment", "cart"]);
    expect(ids(tree[0]!.children)).toEqual(["card", "pix"]);
  });

  it("counts the cases of a whole subtree", () => {
    expect(tree[0]!.totalCases).toBe(1 + 3 + 5 + 2);
    expect(tree[0]!.children[0]!.totalCases).toBe(8);
  });

  it("records depth", () => {
    expect(flattenFolderTree(tree).map((node) => node.depth)).toEqual([0, 1, 2, 1, 0]);
  });

  it("keeps a folder whose parent is missing", () => {
    expect(ids(buildFolderTree([folder("lost", "gone", 0)]))).toEqual(["lost"]);
  });

  it("survives a cycle in bad data", () => {
    const cyclic = [folder("a", "b", 0), folder("b", "a", 0), folder("top", null, 0)];
    expect(ids(flattenFolderTree(buildFolderTree(cyclic)))).toEqual(["top"]);
  });
});

describe("flattenFolderTree", () => {
  it("lists folders in reading order", () => {
    expect(ids(flattenFolderTree(buildFolderTree(folders)))).toEqual(["payment", "card", "3ds", "pix", "cart"]);
  });

  it("hides the children of collapsed folders", () => {
    const flat = flattenFolderTree(buildFolderTree(folders), (id) => id !== "card");
    expect(ids(flat)).toEqual(["payment", "card", "pix", "cart"]);
  });
});

describe("paths and ancestry", () => {
  it("collects a subtree", () => {
    expect([...subtreeIds(folders, "payment")].sort()).toEqual(["3ds", "card", "payment", "pix"]);
  });

  it("lists ancestors nearest first", () => {
    expect(ancestorIds(folders, "3ds")).toEqual(["card", "payment"]);
  });

  it("builds the folder path", () => {
    expect(folderPath(folders, "3ds")).toEqual(["Payment", "Credit card", "3-D Secure"]);
    expect(folderPath(folders, null)).toEqual([]);
    expect(folderPath(folders, "unknown")).toEqual([]);
  });
});

describe("moveTargets", () => {
  it("excludes the folder and everything below it", () => {
    expect(ids(moveTargets(folders, "card"))).toEqual(["payment", "pix", "cart"]);
  });
});
