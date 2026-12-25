// Only these locally bundled compiler profiles can run. Never import code from a project.
const previous =
  "7529c2762dbd412bf0974ff63935b3d839c321fea0863edb32d72e864b5ecb82";
function legacy(tree) {
  try {
    const data = tree.get("source/pside.lock") ?? tree.get("pside.lock");
    return data && JSON.parse(new TextDecoder().decode(data)).sdk === previous;
  } catch {
    return false;
  }
}
export const toolchain = (tree) =>
  legacy(tree) ? import("./sdk/legacy/verify.mjs") : import("./verify.mjs");
export async function checkPinned(tree) {
  const p = legacy(tree)
    ? await import("./sdk/legacy/provenance.mjs")
    : await import("./provenance.mjs");
  return p.checkSDK(tree);
}
