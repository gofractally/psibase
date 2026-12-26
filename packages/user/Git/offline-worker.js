// assemble.mjs supplies BUILD. Only the isolated /__offline__/ route is
// controlled. Leave active editors on their installed release during updates.
const root = new URL("/__offline__/", self.location.origin);
const prefix = "git-offline:" + root.href + ":";
const name = prefix + BUILD.version;
const files = new Map(
  Object.entries(BUILD.assets).map(([path, digest]) => [
    new URL(path, root).href,
    { path, digest },
  ]),
);
const home = new URL(self.location.origin);
home.hostname = home.hostname.replace(/^git\./, "home.");
const csp =
  "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'none'; worker-src 'none'; frame-src 'none'; frame-ancestors " +
  home.origin +
  "; base-uri 'none'; form-action 'none'; object-src 'none'";
const mime = {
  html: "text/html",
  js: "text/javascript",
  mjs: "text/javascript",
  css: "text/css",
  svg: "image/svg+xml",
};

async function verified(bytes, digest) {
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  return (
    Array.from(hash, (b) => b.toString(16).padStart(2, "0")).join("") === digest
  );
}
async function download({ path, digest }) {
  let bytes;
  if (path === "index.html") {
    bytes = new TextEncoder().encode(BUILD.html);
  } else {
    // Private installations need the current session for same-origin public
    // assets. Only the exact bytes below are cached, never headers or a token.
    const url = new URL("/" + path, root).href;
    const response = await fetch(url, {
      mode: "same-origin",
      credentials: "same-origin",
      cache: "no-store",
      redirect: "error",
    });
    if (response.status !== 200 || response.url !== url)
      throw Error("Unavailable Git asset");
    bytes = await response.arrayBuffer();
  }
  if (!(await verified(bytes, digest))) throw Error("Changed Git asset");
  return bytes;
}
async function load(cache, url, file, repair) {
  const saved = await cache.match(url);
  if (saved) {
    const bytes = await saved.arrayBuffer();
    if (await verified(bytes, file.digest)) return bytes;
  }
  if (!repair) throw Error("Incomplete offline Git installation");
  const bytes = await download(file);
  await cache.put(url, new Response(bytes));
  return bytes;
}
async function prepare() {
  if (
    self.registration.scope !== root.href ||
    !self.location.hostname.startsWith("git.")
  )
    throw Error("Unexpected Git worker scope");
  const cache = await caches.open(name);
  await Promise.all(
    Array.from(files, ([url, file]) => load(cache, url, file, true)),
  );
}
self.addEventListener("install", (event) => event.waitUntil(prepare()));
self.addEventListener("activate", (event) => {
  event.waitUntil(
    (async () => {
      const old = (await caches.keys()).filter(
        (k) => k.startsWith(prefix) && k !== name,
      );
      await Promise.all(old.map((k) => caches.delete(k)));
    })(),
  );
});
self.addEventListener("message", (event) => {
  const port = event.ports[0];
  if (!port || !event.source?.url || event.data?.type !== "git-offline-check")
    return;
  const source = new URL(event.source.url);
  if (
    source.origin !== root.origin ||
    source.pathname.startsWith(root.pathname)
  )
    return;
  event.waitUntil(
    (async () => {
      let ok = false;
      try {
        if (event.data.version === BUILD.version) {
          await prepare();
          ok = true;
        }
      } finally {
        port.postMessage({ ok, version: BUILD.version });
        port.close();
      }
    })(),
  );
});
async function offline(request) {
  const file = files.get(request.url);
  if (request.method !== "GET" || !file) return Response.error();
  // Never refetch or involve an online login from the offline page.
  const bytes = await load(await caches.open(name), request.url, file, false);
  return new Response(bytes, {
    headers: {
      "Content-Type": mime[file.path.split(".").pop()] + "; charset=utf-8",
      "Content-Security-Policy": csp,
      "Cache-Control": "no-store",
      "X-Content-Type-Options": "nosniff",
      "Referrer-Policy": "no-referrer",
    },
  });
}
self.addEventListener("fetch", (event) =>
  event.respondWith(offline(event.request).catch(() => Response.error())),
);
