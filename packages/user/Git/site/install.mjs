// Called from the live Git view after Home has authenticated the account.
// This page is deliberately outside the offline worker's scope.
const folder = "/__offline__/";
export async function installOffline() {
  const version = document.querySelector(
    'meta[name="git-offline-version"]',
  )?.content;
  if (
    parent === window ||
    !isSecureContext ||
    !navigator.serviceWorker ||
    !location.hostname.startsWith("git.") ||
    location.pathname.startsWith(folder) ||
    !/^[a-f0-9]{64}$/.test(version)
  )
    return false;

  const home = new URL(location.origin);
  home.hostname = "home." + home.hostname.slice(4);
  const scope = new URL(folder, location.origin).href;
  const url = scope + "sw.js";
  try {
    const registration = await navigator.serviceWorker.register(url, {
      scope,
      updateViaCache: "none",
    });
    const worker =
      registration.installing || registration.waiting || registration.active;
    if (registration.scope !== scope || worker?.scriptURL !== url) return false;
    const ok = await new Promise((resolve) => {
      const { port1, port2 } = new MessageChannel();
      const timer = setTimeout(() => finish(false), 20000);
      function finish(complete) {
        clearTimeout(timer);
        worker.removeEventListener("statechange", check);
        port1.close();
        resolve(complete);
      }
      function check() {
        if (worker.state === "redundant") return finish(false);
        if (worker.state !== "activated") return;
        worker.removeEventListener("statechange", check);
        try {
          worker.postMessage({ type: "git-offline-check", version }, [port2]);
        } catch {
          finish(false);
        }
      }
      port1.onmessage = ({ data }) =>
        finish(data?.ok === true && data.version === version);
      worker.addEventListener("statechange", check);
      check();
    });
    if (!ok || registration.active !== worker) return false;
    parent.postMessage({ type: "psibase-offline-ready" }, home.origin);
    return true;
  } catch {
    // Quota, offline and update failures must not affect the online app or
    // remove the last successfully installed version from Home.
    return false;
  }
}
