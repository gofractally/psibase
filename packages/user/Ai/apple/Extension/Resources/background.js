// Safari only delivers messages from this extension. Require the browser's
// frame URL, the matching Home parent checked by our isolated content script,
// and a native operation with no filesystem, network or tool capabilities.
let running = 0;
browser.runtime.onMessage.addListener(async (message, sender) => {
  const denied = {error: "Psibase AI requires the Supervisor frame in a trusted Home web app."};
  if (sender.id !== browser.runtime.id || !sender.tab || sender.frameId === 0) return denied;
  try {
    const frame = new URL(sender.url);
    if (frame.protocol !== "https:" || !frame.hostname.startsWith("supervisor.") ||
        frame.pathname !== "/host.html" || frame.username || frame.password ||
        frame.origin.replace("https://supervisor.", "https://home.") !== message.home ||
        (sender.tab.url && new URL(sender.tab.url).origin !== message.home)) return denied;
    const req = message.request;
    if (!(req?.action === "status" || (req?.action === "infer" &&
          req.input?.model === "apple-on-device")) || JSON.stringify(req).length > 65536) return denied;
    if (running >= 4) return {error: "Apple Intelligence is busy. Try again shortly."};
    running++;
    try {
      return await browser.runtime.sendNativeMessage("com.psibase.ai", req);
    } finally { running--; }
  } catch {
    return {error: "Open Psibase AI and check Safari extension access for this network."};
  }
});
