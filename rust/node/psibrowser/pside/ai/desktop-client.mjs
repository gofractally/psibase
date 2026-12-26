// Local Home needs the editor's authenticated plugin, not a second SDK.
// Derive this view only from a release verified in full by platform-pack.
import { createHash } from "node:crypto";
export function desktopClient(verified, proof) {
  const keep = /^(?:client\/|schema\/|appstore\/img\/icon\.svg$|site\/mark\.svg$|source\/(?:client-plugin\/|deps\/|docs\/|LICENSE$)|terms-of-service\.md$)/;
  const files = new Map([...verified].filter(([name])=>keep.test(name)));
  const put=(name,body)=>files.set(name,Buffer.from(typeof body==="string"?body:JSON.stringify(body,null,2)+"\n"));
  const get=name=>JSON.parse(Buffer.from(verified.get(name)).toString());
  const manifest=get("psibase.json");
  const profile=get("profile.json");
  const csp="default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'; img-src 'self'; style-src 'self'; frame-ancestors 'self' home.{{root}}; base-uri 'none'; form-action 'none'";
  manifest.site["content-policy"]=csp;
  manifest.dependencies={ai:manifest.dependencies.ai};
  put("site/_csp",csp);
  put("psibase.json",manifest);
  profile.name="PsiDE for Mac";
  profile.summary="Approve model access for the editor on this Mac through Local Home.";
  put("profile.json",profile);
  put("source/pside.json",{name:profile.name,entry:"site/index.html"});
  put("source/desktop.json",{format:1, role:"desktop-client", verifiedEditor:proof.bundle,
    source:proof.source, sdk:proof.sdk, plugin:createHash("sha256").update(files.get("client/client-plugin.wasm")).digest("hex")});
  put("appstore/listing.md",`# PsiDE for Mac

Connect the desktop editor to AI through Local Home. The editor holds your project and compiler. This app runs the same client plugin used by the verified browser edition.

## Choose models

In the desktop editor, use **AI → Connect AI**. Add an available model, then share it with PsiDE. Each inference request is covered by a separate approval. Manage these permissions in AI.

## Developer information

The exact plugin source, schema and API documentation are in this package. The desktop release references the complete editor and its SDK in source/desktop.json.
`);
  put("site/index.html",`<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<meta name="pside-host" content="psibase"><meta name="psibase-plugins" content="host-only">
<title>PsiDE for Mac</title><link rel="stylesheet" href="/desktop.css"><script type="module" src="/desktop.js"></script></head>
<body><main><img src="/mark.svg" width="52" height="52" alt=""><p class="label">PSIDE FOR MAC</p>
<h1 id="title">Connecting to Home…</h1>
<p id="state" role="status">Keep this window open while your editor connects.</p>
<button id="manage" disabled>Manage models</button></main></body></html>`);
  put("site/desktop.css",`*{box-sizing:border-box}body{margin:0;background:#10171d;color:#eef5f9;font:16px/1.55 system-ui,sans-serif;display:grid;min-height:85vh;place-items:center}main{width:min(90vw,520px);padding:28px}h1{font-size:clamp(26px,4vw,38px);letter-spacing:-.04em;line-height:1.15;margin:8px 0}.label{color:#8dedc6;font:600 12px ui-monospace,monospace;letter-spacing:.12em;margin-top:24px}p{color:#b8cad6}button{cursor:pointer;font:600 15px system-ui;background:#8dedc6;color:#0e2721;border:0;border-radius:9px;padding:12px 18px;margin-top:8px}button:disabled{opacity:.5}`);
  put("site/sdk/deps/common-lib.js", 'export {clientPlugin, dock} from "/common/common-lib.js";\n');
  put("site/desktop.js",`import {clientPlugin, dock} from "/sdk/deps/common-lib.js";
const client=clientPlugin(), by=id=>document.getElementById(id);
function display({user,status}) {
  const ready=!!user && status==="live";
  by("title").textContent=ready ? "Your editor is connected" : "Connecting to Home…";
  by("state").textContent=ready ? "Signed in as @"+user+". Continue in the PsiDE editor. Home will ask here when a model needs your permission." : "Sign in to Local Home to use AI with your project.";
  by("manage").disabled=!ready;
}
by("manage").onclick=()=>dock.open("ai","/?share=pside");
client.onState(display);
display(client.state());
`);
  return files;
}
