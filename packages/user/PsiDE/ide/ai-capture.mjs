// The Home parent owns the picker, approval and restricted video track. PsiDE
// can request individual JPEGs on this private port, never the track itself.
export function attachCapture({ review } = {}) {
  const mount = document.querySelector("#preview > #frame");
  const project = document.getElementById("project");
  const home = location.origin.replace("https://pside.", "https://home.");
  const ancestors = location.ancestorOrigins;
  if (
    !mount ||
    !project ||
    document.getElementById("share-preview") ||
    !document.querySelector('meta[name="pside-host"][content="psibase"]') ||
    home === location.origin ||
    !location.hostname.startsWith("pside.") ||
    window.parent === window ||
    ancestors?.length !== 1 ||
    ancestors[0] !== home ||
    !/Chrome\//.test(navigator.userAgent) ||
    /Android|Mobile|Edg\/|OPR\//.test(navigator.userAgent) ||
    !globalThis.RestrictionTarget?.fromElement ||
    !globalThis.createImageBitmap
  )
    return;

  const row = document.createElement("div");
  row.id = "capture-tools";
  row.hidden = true;
  row.setAttribute("role", "group");
  row.setAttribute("aria-label", "Preview screenshots");
  const add = (tag, id, text = "") => {
    const item = document.createElement(tag);
    item.id = id;
    item.textContent = text;
    row.append(item);
    return item;
  };
  const share = add("button", "share-preview", "Share preview");
  share.title =
    "Ask Home for a snapshot of just the app preview. Stays on this device.";
  const status = add("span", "capture-status");
  status.setAttribute("role", "status");
  const save = add("a", "capture-download", "Save JPEG");
  save.download = "pside-preview.jpg";
  save.title = "Save this preview on your device";
  const thumb = document.createElement("canvas");
  thumb.setAttribute("aria-hidden", "true");
  save.prepend(thumb);
  const inspect =
    typeof review === "function"
      ? add("button", "capture-review", "Review with local AI…")
      : null;
  const again = add("button", "capture-again", "Capture again");
  const stop = add("button", "capture-stop", "Stop");
  mount.after(row);

  const purpose = "Inspect and save the app preview on this device";
  const alternativePurpose =
    "Inspect and save the preview, with optional review by a local model";
  let session,
    url,
    owner,
    visible = false,
    observed;
  const app = () =>
    mount.querySelector(":scope > psibase-home > iframe[sandbox]");
  function available(frame) {
    return (
      visible &&
      !document.hidden &&
      frame &&
      frame === app() &&
      !frame.inert &&
      frame.checkVisibility({
        visibilityProperty: true,
        opacityProperty: true,
      }) &&
      frame.clientWidth > 0 &&
      frame.clientHeight > 0
    );
  }
  function current(s) {
    return session === s && owner === project.value && available(s.frame);
  }
  function render(message = "") {
    share.hidden = !!session;
    status.textContent = message || "JPEG · stays on this device";
    status.hidden = !!url;
    save.hidden = !url;
    if (inspect) {
      inspect.hidden = !url || !session?.canReview;
      inspect.disabled = !!session?.waiting;
    }
    again.hidden = !session || !url;
    again.disabled = !!session?.waiting;
    stop.hidden = !session && !message;
    stop.textContent = session ? "Stop" : "Dismiss";
    stop.title = "Stop sharing and discard the local snapshot";
  }
  function end(message = "") {
    const s = session;
    session = null;
    if (s) {
      clearTimeout(s.timer);
      s.sizeObserver?.disconnect();
      s.scaleQuery?.removeEventListener("change", s.resize);
      s.still = null;
      s.stopReview?.abort();
      s.port.postMessage({ op: "stop" });
      s.port.close();
    }
    if (url) URL.revokeObjectURL(url);
    url = null;
    save.removeAttribute("href");
    thumb.width = thumb.height = 0;
    render(message);
  }
  function refresh() {
    const frame = app();
    if (observed !== frame) {
      observer.disconnect();
      observed = frame;
      visible = false;
      if (frame) observer.observe(frame);
    }
    row.hidden = !available(frame);
    if (row.hidden || (session && !current(session))) end();
  }
  function timeout(s, ms) {
    clearTimeout(s.timer);
    s.timer = setTimeout(() => {
      if (session === s)
        end(
          "Home did not respond. Check for a Home update and reopen the app.",
        );
    }, ms);
  }
  function capture(s) {
    if (!current(s)) return end();
    if (s.waiting || !s.ready) return;
    s.waiting = true;
    render("Capturing preview…");
    clearTimeout(s.timer);
    s.timer = setTimeout(
      () => {
        if (!current(s)) return;
        s.sent = performance.now();
        s.port.postMessage({ op: "frame" });
        timeout(s, 15000);
      },
      Math.max(0, (s.sent || 0) + 150 - performance.now()),
    );
  }
  async function receive(s, data) {
    if (!current(s)) return;
    if (data?.type === "stopped") {
      end(String(data.reason || "Sharing ended.").slice(0, 135));
      return;
    }
    if (data?.type === "pending" && !s.ready) {
      timeout(s, 135000);
      return;
    }
    if (data?.type === "ready" && !s.ready) {
      s.canReview = !!inspect && data.purpose === alternativePurpose;
      s.ready = true;
      capture(s);
      return;
    }
    const blob = data?.blob;
    if (
      data?.type !== "frame" ||
      !s.waiting ||
      s.decoding ||
      !(blob instanceof Blob) ||
      blob.type !== "image/jpeg" ||
      !blob.size ||
      blob.size > 16 * 1024 * 1024
    )
      return end("Home could not return a JPEG.");
    s.decoding = true;
    const bitmap = await createImageBitmap(blob);
    try {
      if (!current(s)) return;
      clearTimeout(s.timer);
      const scale = Math.min(100 / bitmap.width, 76 / bitmap.height);
      thumb.width = Math.max(1, Math.round(bitmap.width * scale));
      thumb.height = Math.max(1, Math.round(bitmap.height * scale));
      thumb.getContext("2d").drawImage(bitmap, 0, 0, thumb.width, thumb.height);
      if (url) URL.revokeObjectURL(url);
      url = URL.createObjectURL(blob);
      s.still = blob;
      save.href = url;
      save.title = "Save JPEG · " + bitmap.width + " × " + bitmap.height;
      s.waiting = s.decoding = false;
      render();
    } finally {
      bitmap.close();
    }
  }
  share.onclick = async (event) => {
    const frame = app();
    if (!event.isTrusted || session || !available(frame)) return;
    const { port1, port2 } = new MessageChannel();
    owner = project.value;
    const s = (session = { frame, port: port1 });
    const failed = () => {
      if (session === s) end("Preview sharing unavailable. Try again in Home.");
    };
    port1.onmessageerror = failed;
    port1.onmessage = (event) => receive(s, event.data).catch(failed);
    render("Approve this preview in Home.");
    timeout(s, 8000);
    try {
      // Use the dedicated, trusted block around this one sandboxed iframe.
      // Never restrict to the editor, the entire app or a project selector.
      const target = await RestrictionTarget.fromElement(frame.parentElement);
      if (!current(s)) {
        port2.close();
        if (session === s) end();
        return;
      }
      // Limit the self-tab track to the target's physical size. An oversized
      // track can change the embedded page's effective scale in Chromium.
      const block = frame.parentElement;
      const rect = block.getBoundingClientRect();
      const scale = devicePixelRatio;
      s.resize = () => {
        if (session !== s) return;
        const next = block.getBoundingClientRect();
        if (
          scale !== devicePixelRatio ||
          rect.width !== next.width ||
          rect.height !== next.height
        )
          end("Preview resized. Share again for the new size.");
      };
      s.sizeObserver = new ResizeObserver(s.resize);
      s.sizeObserver.observe(block);
      s.scaleQuery = matchMedia(`(resolution: ${scale}dppx)`);
      s.scaleQuery.addEventListener("change", s.resize);
      const pixels = (n) =>
        Math.min(8192, Math.max(1, Math.round(n * devicePixelRatio)));
      parent.postMessage(
        {
          type: "psibase-display",
          op: "request",
          scope: "preview",
          ack: true,
          width: pixels(rect.width),
          height: pixels(rect.height),
          purpose,
          ...(inspect ? { alternativePurpose } : {}),
          id: crypto.randomUUID(),
          target,
        },
        home,
        [port2],
      );
    } catch {
      port2.close();
      failed();
    }
  };
  again.onclick = (event) => {
    if (event.isTrusted && session) capture(session);
  };
  if (inspect)
    inspect.onclick = (event) => {
      if (
        event.isTrusted &&
        session?.still &&
        session.canReview &&
        !session.waiting &&
        current(session)
      ) {
        session.stopReview?.abort();
        session.stopReview = new AbortController();
        review(session.still, session.stopReview.signal);
      }
    };
  stop.onclick = () => end();
  project.addEventListener("change", () => end());
  window.addEventListener("pagehide", () => end());
  document.addEventListener("visibilitychange", refresh);
  // Rebuilds, project changes and local Home navigation all invalidate consent.
  const observer = new IntersectionObserver((entries) => {
    for (const entry of entries)
      if (entry.target === observed)
        visible = entry.isIntersecting && entry.intersectionRatio > 0;
    refresh();
  });
  new MutationObserver(refresh).observe(mount, {
    subtree: true,
    childList: true,
    attributes: true,
    attributeFilter: ["inert", "hidden", "src", "srcdoc"],
  });
  render();
  refresh();
}
