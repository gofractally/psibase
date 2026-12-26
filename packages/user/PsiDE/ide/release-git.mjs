// The published snapshot is a real, portable Git repository with one root
// commit. Keep the upstream monorepo identity distinct from this exact tree.
import { commit } from "./git.mjs";
export async function releaseRepository(files, metadata) {
  const repo = await commit(files, null, "Published source snapshot", "PsiSDK <release@psibase.local>", 1);
  const tree = repo.commits.get(repo.head).tree;
  if (metadata && (metadata.snapshot?.head !== repo.head ||
      metadata.snapshot?.tree !== tree || metadata.snapshot?.branch !== "main"))
    throw Error("Published Git revision differs from the selected source.");
  return repo;
}
export async function releaseIdentity(files) {
  const repo = await releaseRepository(files);
  return { branch: "main", head: repo.head, tree: repo.commits.get(repo.head).tree };
}
