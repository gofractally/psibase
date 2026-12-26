// One-time maintainer export. Only this step knows the source checkout layout.
import { readFile, readdir } from "node:fs/promises";
import { join } from "node:path";

const docs = {
  accounts: [
    "Accounts", "Review app access and manage who owns and controls an account.", "network",
    "Open an account to see its owner and manager. Under Security, review which account or authentication service controls each role. Take care before changing either role.\n\nUse the access tabs to inspect requests and the apps you trust. The page follows updates from the Accounts client plugin.",
    "#3757ce", "M16 5a6 6 0 1 0 0 12a6 6 0 1 0 0-12M5 28a11 9 0 0 1 22 0z",
  ],
  nft: [
    "NFT approvals", "Review requests from other apps to transfer or accept a unique asset.", "network",
    "Open a collectible or ticket in its original app. When that app asks to move the asset, Home opens a review page here. Check the requesting app, asset ID, destination and memo before choosing Allow once. Decline anything unexpected.\n\nThis service handles approvals. Your collection stays in the app that issued or displays it.",
    "#6a3dc5", "M16 4L28 11L28 22L16 29L4 22L4 11Z M16 10L10 14V19L16 23L22 19V14Z",
  ],
  "auth-multi": [
    "Shared accounts", "Start a shared account, choose approval thresholds and review invitations.", "tools",
    "Create a shared account and invite others to run it with you. Choose how many approvals a change requires. People become members after accepting.\n\nThis modern client build supports creation, invitations and reading account details. Sending a proposal and reviewing packed actions still require a separate component and are disabled here.",
    "#245469", "M11 6a5 5 0 1 0 0 10a5 5 0 1 0 0-10M2 26a9 8 0 0 1 18 0zM23 9a4 4 0 1 0 0 8a4 4 0 1 0 0-8M22 26l-2-6a7 6 0 0 1 10 6z",
  ],
};
const utf8 = s => new TextEncoder().encode(s);
const json = s => utf8(JSON.stringify(s, null, 2) + "\n");

export async function exportNetworkSite(account, packagesDirectory) {
  const base = new Map([["accounts","system/Accounts"],["auth-multi","system/MultiAuth"],["nft","user/Nft"],["tokens","user/Tokens"]]).get(account);
  if (!base) throw Error("Unknown app site " + account);
  const folder = join(packagesDirectory, base), files = new Map();
  const read = async path => new Uint8Array(await readFile(join(folder, path)));
  const shared = account === "auth-multi", nft = account === "nft", wallet = account === "tokens";
  const copy = async (target, path) => {
    let data = await read(path);
    // The wallet's Zod validator is handwritten TypeScript. Reserve schemas/
    // in exported projects for compiler artifacts, which Verify must flag.
    if (wallet && /\.tsx?$/.test(target)) {
      if (target === "ui/shared/lib/schemas/account.ts")
        target = "ui/shared/lib/validation/account.ts";
      const source = new TextDecoder("utf-8", {fatal:true}).decode(data);
      const updated = source.replace(
        /(\bfrom\s+["'](?:@shared\/lib\/|\.\.\/lib\/|\.\/))schemas\/account(?=(?:\.ts)?["'])/g,
        "$1validation/account",
      );
      if (updated !== source) data = utf8(updated);
    }
    files.set(target, data);
  };
  const policy = (await readFile(join(folder, shared ? "ui/site" : nft ? "approval" : "site-settings", "_csp"),"utf8")).trim();
  const config = wallet ? JSON.parse(await readFile(join(folder,"listing/app.json"), "utf8")) : {account};
  config.site = {"single-page":wallet || account === "accounts","content-policy":policy};
  config.code = {"server/service.wasm":"","server/query.wasm":"+1"};
  if (shared) config.dependencies = { roles:{reason:"Find shared accounts and follow membership changes."} };
  files.set("release/psibase.json", json(config));
  if (wallet) {
    for (const path of ["profile.json","appstore/listing.md","appstore/img/icon.svg","appstore/img/banner.svg"])
      await copy("release/" + path, "listing/" + path);
  } else {
    const [name,summary,category,body,color,path] = docs[account];
    files.set("release/profile.json", json({name,summary,category}));
    files.set("release/appstore/listing.md", utf8("# " + name + "\n\n" + body + "\n"));
    const mark = '<path fill="#fff" fill-rule="evenodd" d="' + path + '"/>';
    for (const [file,width,content] of [
      ["icon",32,mark], ["banner",96,'<g transform="translate(32)">' + mark + '</g>'],
    ]) files.set("release/appstore/img/" + file + ".svg",utf8('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 '+width+' 32"><rect width="'+width+'" height="32" rx="5" fill="'+color+'"/>'+content+'</svg>\n'));
    if (nft) {
      files.set("ui/static/index.html", utf8('<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>'+name+'</title><style>html{color-scheme:light dark}body{font:1rem/1.6 system-ui;max-width:34rem;margin:8vh auto;padding:1rem}</style><main><h1>'+name+'</h1><p>'+body.replace("\n\n","</p><p>")+'</p></main></html>\n'));
      for (const path of ["approve.html","approve.js"]) await copy("ui/static/" + path, "approval/" + path);
      return files;
    }
  }
  if (shared) {
    for (const file of ["main.js","page.css","base.css","shared.css"]) await copy("ui/static/" + file,"../AuthSig/ui/site/" + file);
    for (const file of ["page-config.js","ask.css"]) await copy("ui/static/" + file, "ui/site/" + file);
    const notice = "This build can show shared account details. Signing and sending proposals require the legacy approval component.";
    const page = await readFile(join(folder,"ui/site/index.html"), "utf8");
    files.set("ui/static/index.html",utf8(page.replace('<div class="frame">','<div class="frame"><p role="status">'+notice+' <a href="/new.html">Create or join a shared account</a></p>')));
    const ask = await readFile(join(folder,"ui/site/ask.html"), "utf8");
    files.set("ui/static/ask.html",utf8(ask.replace('One moment…',notice).replace('<script type="module" src="/ask.js"></script>',"")));
    const hooks = await readFile(join(folder,"ui/site/hooks.js"), "utf8");
    const limited = hooks.replace(/^const command = .*$/m,'const command = async () => { throw Error('+JSON.stringify(notice)+'); };')
      .replace('clientPlugin, getSupervisor','clientPlugin').replace(/^ *await getSupervisor\(\)\.preLoadPlugins.*$/m,'');
    if (limited === hooks || /getSupervisor\(|\.functionCall\(/.test(limited)) throw Error("Review legacy component calls.");
    files.set("ui/static/hooks.js", utf8(limited));
  }
  const ui = shared ? "ui/new" : "ui";
  for (const page of shared ? ["new.html"] : wallet ? ["index.html","approve.html"] : ["index.html"])
    await copy("ui/" + page, ui + "/" + page);
  for (const path of (await readdir(join(folder,ui,"src"), {recursive:true})).sort()) {
    if (!/\.(?:tsx?|css|graphql|json)$/.test(path) || /(?:\.test\.|\.d\.ts$|^fixtures\/|^(?:hooks-dummy|hooks-mock|panels-mock|spec-view|spec-status)\.ts$)/.test(path)) continue;
    await copy("ui/src/" + path,ui + "/src/" + path);
  }
  if (wallet) for (const file of [
  "components/account-menu/account-menu-items.tsx",
  "components/account-menu/account-menu.tsx",
  "components/account-menu/index.ts",
  "components/avatar.tsx",
  "components/copy-button.tsx",
  "components/network-logo.tsx",
  "components/theme-provider.tsx",
  "hooks/plugin-function/index.ts",
  "hooks/types.ts",
  "hooks/use-avatar.ts",
  "hooks/use-branding.ts",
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
  "lib/plugins/lib/call-plugin-function.ts",
  "lib/query-client.ts",
  "lib/query-keys.ts",
  "lib/schemas/account.ts",
  "lib/supervisor.ts",
  "lib/utils.ts",
  "shadcn/ui/alert-dialog.tsx",
  "shadcn/ui/alert.tsx",
  "shadcn/ui/button.tsx",
  "shadcn/ui/card.tsx",
  "shadcn/ui/checkbox.tsx",
  "shadcn/ui/dialog.tsx",
  "shadcn/ui/dropdown-menu.tsx",
  "shadcn/ui/input.tsx",
  "shadcn/ui/label.tsx",
  "shadcn/ui/popover.tsx",
  "shadcn/ui/select.tsx",
  "shadcn/ui/skeleton.tsx",
  "shadcn/ui/sonner.tsx",
  "shadcn/ui/switch.tsx",
  "styles/globals.css"
]) await copy("ui/shared/" + file,"../../shared-ui/" + file);
  return files;
}
