// Isolated WebExtension world. Only the Supervisor document directly below
// Home can talk to the extension. Never relay messages from sibling apps.
(() => {
  if (window === top || parent !== top || location.protocol !== "https:" ||
      location.pathname !== "/host.html" || !location.hostname.startsWith("supervisor.")) return;
  const expected = location.origin.replace("https://supervisor.", "https://home.");
  let home;
  try {
    home = location.ancestorOrigins?.[0] || new URL(document.referrer).origin;
  } catch { return; }
  if (home !== expected) return;
  window.addEventListener("message", async (event) => {
    if (event.source !== window || event.origin !== location.origin ||
        event.data?.psibaseOnDevice !== 1 || event.ports.length !== 1) return;
    const [port] = event.ports;
    try {
      const reply = await browser.runtime.sendMessage({
        home, request: event.data.request,
      });
      port.postMessage(reply);
    } catch {
      port.postMessage({error: "Psibase AI could not reach Apple Intelligence."});
    } finally { port.close(); }
  });
})();
