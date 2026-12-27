// THE WAY OUT of the dock's service worker (README, "Installed as an app": "taking the worker away"). Not built, not
// bundled: plain script, so that it can be put in place of `/sw.js` by hand if a build is what is broken.
//
// A browser asks the node for `/sw.js` itself, past every cache and past the worker that is installed, whenever the
// dock is opened. When THIS is what it gets (a build made with HOME_WORKER=off: vite.config.mts), it takes over at
// once, removes everything the dock's worker kept, removes itself, and loads the open pages again, from the network.
// After that the dock is an ordinary page again. It answers no request: with it in place nothing is ever served
// from a cache.
//
// THE BROWSER lets a new worker take over only when the one in place has nothing in hand, which may be a while. So
// nothing here waits for that: what the dock's worker kept is removed AS SOON AS THIS IS FETCHED. The worker in place
// then finds nothing kept and asks the network for everything (sw.ts `kept`), and the page it hands out, being a
// build with no worker, removes the registration itself (pwa.ts). (The registration is not given up here while this
// is being installed: measured, that never finishes.)
const clear = async () => {
    for (const name of await caches.keys()) if (name.startsWith("home-")) await caches.delete(name);
};
self.addEventListener("install", (event) => {
    self.skipWaiting();
    event.waitUntil(clear().catch(() => undefined));
});
self.addEventListener("activate", (event) => {
    event.waitUntil(
        (async () => {
            await clear();
            await self.registration.unregister();
            // (Its pages are loaded again, once, from the network; a page that is the build with no worker already has done this itself.)
            for (const client of await self.clients.matchAll({ type: "window" })) client.navigate(client.url).catch(() => undefined);
        })(),
    );
});
