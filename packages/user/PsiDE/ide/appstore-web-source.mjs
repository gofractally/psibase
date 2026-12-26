// One-time maintainer export, never executed by Verify.
import { readFile, readdir } from "node:fs/promises";
import { join } from "node:path";

const shared = [
  "components/account-menu/account-menu-items.tsx",
  "components/account-menu/account-menu.tsx",
  "components/account-menu/index.ts",
  "components/avatar.tsx",
  "components/theme-provider.tsx",
  "hooks/types.ts",
  "hooks/use-avatar.ts",
  "hooks/use-cache-bust.ts",
  "hooks/use-chain-id.ts",
  "hooks/use-connect-account.ts",
  "hooks/use-current-user.ts",
  "hooks/use-logout.ts",
  "hooks/use-profile.ts",
  "hooks/use-switch-account.ts",
  "lib/account-codec.ts",
  "lib/account-form.ts",
  "lib/account-model.ts",
  "lib/create-identicon.ts",
  "lib/graphql.ts",
  "lib/host-only.ts",
  "lib/host-session.ts",
  "lib/no-chain-account.ts",
  "lib/pictures.ts",
  "lib/query-client.ts",
  "lib/query-keys.ts",
  "lib/schemas/account.ts",
  "lib/supervisor.ts",
  "lib/utils.ts",
  "shadcn/ui/button.tsx",
  "shadcn/ui/dropdown-menu.tsx",
  "shadcn/ui/input.tsx",
  "shadcn/ui/sonner.tsx",
  "shadcn/ui/skeleton.tsx",
  "styles/globals.css",
];
export async function exportAppStoreUI(packagesDirectory) {
  const files = new Map();
  const root = join(packagesDirectory, "user/AppStore/ui");
  async function copy(path, from) {
    let text = await readFile(from, "utf8");
    // Do not use the SDK's reserved generated 'schemas' path for a handwritten validator.
    if (path.startsWith("shared/")) {
      path = path.replace("/schemas/account.ts", "/validation/account.ts");
      text = text.replaceAll("/schemas/account", "/validation/account");
    }
    if (path === "src/components/developer.tsx")
      text = text.replaceAll("../../../../PsiDE/ide/", "../../reader/");
    files.set("ui/" + path, new TextEncoder().encode(text));
  }
  await copy("index.html", join(root, "index.html"));
  for (const path of (await readdir(join(root, "src"), {recursive: true})).sort()) {
    if (!/\.(?:tsx?|css|graphql)$/.test(path) ||
        /^(?:test|fixtures|generated)\/|\.(?:d|test)\.tsx?$/.test(path)) continue;
    await copy("src/" + path, join(root, "src", path));
  }
  for (const path of shared) await copy("shared/" + path, join(packagesDirectory, "shared-ui", path));
  for (const path of ["developer.mjs", "developer.d.mts", "developer-reader.mjs", "developer-reader.d.mts", "service-api.mjs", "annotations.mjs", "store-read.mjs"])
    await copy("reader/" + path, join(packagesDirectory, "user/PsiDE/ide", path));
  await copy("common/preferences.ts", join(packagesDirectory,"user/CommonApi/common/packages/common-lib/src/preferences.ts"));
  return files;
}
