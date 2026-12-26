// Isolated Home test wallet for a single interactive chain. Browser storage,
// production credentials and the hardware camera are deliberately absent.

// Inject this self-contained function only into the sandboxed preview frame.
// The normal Tickets scanner still reads actual pixels through jsQR. A frame
// consists of QR modules, just as if a test user had photographed a display.
export function virtualCamera({ frame }) {
  if (
    !Array.isArray(frame) ||
    frame.length !== 37 ||
    !frame.every((row) => Array.isArray(row) && row.length === frame.length)
  )
    throw Error("No Tickets image selected.");
  const getUserMedia = async () => {
    const canvas = document.createElement("canvas");
    const unit = 10;
    canvas.width = canvas.height = (frame.length + 8) * unit;
    const ctx = canvas.getContext("2d");
    if (!ctx || typeof canvas.captureStream !== "function")
      throw Error("This browser cannot stream the virtual camera.");
    const stream = canvas.captureStream(8);
    const draw = () => {
      ctx.fillStyle = "#fff";
      ctx.fillRect(0, 0, canvas.width, canvas.height);
      ctx.fillStyle = "#000";
      frame.forEach((row, y) =>
        row.forEach((on, x) => {
          if (on) ctx.fillRect((x + 4) * unit, (y + 4) * unit, unit, unit);
        }),
      );
    };
    draw();
    // WebKit needs a frame after the video element starts playback.
    const repeat = setInterval(() => {
      if (stream.active) draw();
      else clearInterval(repeat);
    }, 125);
    return stream;
  };
  Object.defineProperty(navigator, "mediaDevices", {
    configurable: true,
    value: { getUserMedia },
  });
}

function element(tag, cls, ...children) {
  const el = document.createElement(tag);
  if (cls) el.className = cls;
  el.append(...children);
  return el;
}
function button(text, click, cls) {
  const b = element("button", cls, text);
  b.type = "button";
  b.addEventListener("click", click);
  return b;
}
function check(condition, error) {
  if (!condition) throw Error(error);
}
const validId = (id) => Number.isInteger(id) && id >= 0 && id <= 0xffffffff;
const validBlock = (n) => Number.isSafeInteger(n) && n > 0;
const explain =
  "Show an entry code in My tickets as the holder, then switch to an Usher and start the camera.";
const cancel = "The test account changed. Open Tickets again.";
const prepare = "Prepare this ticket on this device first.";

export function createPassBroker() {
  const wallets = new Map();
  // Only public photos are shared between accounts. A stale photo is useful for
  // testing expiry, transfer and duplicate admission in the real verifier.
  const photos = new Map();
  let user,
    dialog,
    showing,
    epoch = 0,
    closed = false;
  let pending = Promise.resolve();

  function dismiss() {
    dialog?.close();
    dialog?.remove();
    showing = dialog = undefined;
  }
  function switchAccount(account) {
    dismiss();
    ++epoch;
    user = account;
    if (account && !closed && !wallets.has(account))
      wallets.set(account, new Map());
  }
  function dispose() {
    closed = true;
    switchAccount(undefined);
    wallets.clear();
    photos.clear();
  }
  function panel(title) {
    dismiss();
    const box = element(
      "dialog",
      "psi-pass",
      element(
        "div",
        "psi-pass-top",
        element(
          "span",
          "",
          "HOME  /  TEST CHAIN" + (user ? "  ·  @" + user : ""),
        ),
        button("Close", () => box.close(), "plain"),
      ),
      element("h2", "", title),
    );
    box.setAttribute("aria-label", title);
    box.onclose = () => {
      if (dialog === box) dismiss();
    };
    document.body.append(box);
    dialog = box;
    return box;
  }

  async function display(nftId, row) {
    const owner = user,
      session = epoch,
      details = row?.details,
      prior = dialog;
    check(details, prepare);
    const { payload, issuedAt } = await present(
      row.privateKey,
      nftId,
      details.context,
    );
    check(
      epoch === session &&
        row.details?.context === details.context &&
        wallets.get(owner)?.get(nftId) === row &&
        dialog === prior &&
        (!prior || prior.open),
      cancel,
    );
    const image = qrElement(payload, "Entry code for " + details.title);
    check(image, "Unable to draw the entry code.");
    const index = owner + "/" + nftId;
    photos.delete(index);
    photos.set(index, {
      owner,
      nftId,
      issuedAt,
      title: details.title,
      payload,
    });
    if (photos.size > 24) photos.delete(photos.keys().next().value);

    const box = panel(details.title);
    showing = nftId;
    const left = element("strong", "psi-pass-seconds");
    const status = element("progress", "");
    status.max = 60;
    const tick = () => {
      const n = remaining(issuedAt, Date.now());
      left.textContent = n ? "Expires in " + n + "s" : "Code expired";
      status.value = n;
      box.classList.toggle("expiring", n < 15);
      image.style.visibility = n ? "" : "hidden";
    };
    tick();
    const timer = setInterval(tick, 250);
    box.addEventListener("close", () => clearInterval(timer), { once: true });
    const refresh = button(
      "Refresh code",
      async () => {
        refresh.disabled = true;
        try {
          await display(nftId, row);
        } catch (e) {
          left.textContent = e.message;
        } finally {
          refresh.disabled = false;
        }
      },
      "primary",
    );
    box.append(
      element("div", "psi-pass-place", details.venue + " · " + details.when),
      image,
      element("div", "psi-pass-controls", left, refresh),
      status,
      element(
        "p",
        "psi-pass-note",
        "NFT #" +
          nftId +
          " is in the test camera. Close this code, switch to an Usher and open Check in to scan it.",
      ),
    );
    box.showModal();
    return { ready: true };
  }

  function browse() {
    if (closed) return;
    const tickets = [...(wallets.get(user) || [])].filter(
      ([, row]) => row.details,
    );
    const box = panel("My tickets");
    const note = element(
      "p",
      "psi-pass-note",
      !user
        ? "Select a test account to see its tickets."
        : tickets.length
          ? "Offline copies for this test session. Resetting the chain clears these tickets."
          : "No passes saved. Buy or accept a ticket with offline entry enabled.",
    );
    box.append(note);
    for (const [id, row] of tickets) {
      const item = button(
        "",
        () =>
          display(id, row).catch((e) => {
            note.textContent = e.message;
          }),
        "psi-pass-item",
      );
      item.append(
        element("b", "", row.details.title),
        element("small", "", row.details.when + " · NFT #" + id),
        element("span", "", "Show entry code"),
      );
      box.append(item);
    }
    box.showModal();
  }

  function camera() {
    const box = panel("Test camera");
    box.append(
      element(
        "p",
        "psi-pass-note",
        photos.size
          ? "Scan a code shown by a ticket holder. The test chain checks the original timestamp and signature."
          : explain,
      ),
    );
    return new Promise((resolve, reject) => {
      const ticks = [];
      for (const shot of [...photos.values()].reverse()) {
        const scan = button(
          "",
          () => {
            resolve({ frame: qr(shot.payload) });
            box.close();
          },
          "psi-pass-item psi-pass-scan",
        );
        const label = element("span", "");
        ticks.push(() => {
          const n = remaining(shot.issuedAt, Date.now());
          label.textContent = n
            ? "Scan code · " + n + "s left"
            : "Scan code · Expired";
        });
        scan.append(
          element("b", "", shot.title),
          element("small", "", "@" + shot.owner + " · NFT #" + shot.nftId),
          label,
        );
        box.append(scan);
      }
      const tick = () => ticks.forEach((fn) => fn());
      tick();
      const timer = setInterval(tick, 500);
      const timeout = setTimeout(() => box.close(), 120000);
      box.addEventListener(
        "close",
        () => {
          clearInterval(timer);
          clearTimeout(timeout);
          reject(Error("Test camera closed."));
        },
        { once: true },
      );
      box.showModal();
    });
  }

  async function handle(account, raw, session) {
    check(!closed && account && user === account && epoch === session, cancel);
    const { op, nftId, block } = raw;
    const wallet = wallets.get(account);
    if (op === "camera") return camera();
    if (op === "reconcile") {
      check(
        validBlock(block) &&
          Array.isArray(raw.ids) &&
          raw.ids.length <= 10000 &&
          raw.ids.every(validId),
        "Invalid ticket snapshot.",
      );
      const held = new Set(raw.ids);
      let removed = 0;
      for (const [id, row] of wallet) {
        // A purchase creates a key before its transaction lands.
        if (!held.has(id) && row.block && row.block <= block) {
          if (showing === id) dismiss();
          wallet.delete(id);
          removed++;
        }
      }
      return { removed };
    }
    check(validId(nftId), "Invalid ticket number.");
    let row = wallet.get(nftId);
    if (op === "key" && !row) {
      check(wallet.size < 10000, "Test wallet is full.");
      row = await makeKey();
      check(!closed && session === epoch, cancel);
      wallet.set(nftId, row);
    }
    if (op === "key" || op === "status") {
      const ready =
        !!row?.details && (!raw.publicKey || raw.publicKey === row.publicKey);
      return { publicKey: row?.publicKey, ready, offline: ready };
    }
    if (op === "show") return display(nftId, row);
    check(
      ["remove", "suspend", "sync"].includes(op),
      "Unknown Home operation.",
    );
    check(validBlock(block), "A confirmed block is required.");
    if (!row || row.block > block) return { ready: false };
    if (op !== "sync" || row.publicKey !== raw.publicKey) {
      if (showing === nftId) dismiss();
      if (op === "remove") wallet.delete(nftId);
      else {
        row.details = undefined;
        row.block = block;
      }
      return { ready: false };
    }
    const { context, title, when, venue } = raw;
    check(
      typeof context === "string" &&
        /^[a-f0-9]{64}$/.test(context) &&
        [title, when, venue].every(
          (text, i) =>
            typeof text === "string" &&
            text.trim() &&
            text.length <= (i === 2 ? 1024 : 256),
        ),
      "Invalid pass details.",
    );
    if (showing === nftId && row.details?.context !== context) dismiss();
    row.block = block;
    row.details = { context, title, when, venue };
    return { ready: true, offline: true, publicKey: row.publicKey };
  }

  function request(account, raw) {
    const session = epoch;
    const result = pending.then(() => handle(account, raw, session));
    pending = result.catch(() => {});
    return result;
  }

  return { request, switchAccount, browse, dispose };
}

// Generated from the Psibase Home and Invite sources by pass-tools/update-home.mjs
// MIT license in sdk/PSIBASE-LICENSE.
// packages/user/Home/ui/src/pass-crypto.ts
var utf8 = new TextEncoder();
var hex = (value) => Array.from(value, (n) => n.toString(16).padStart(2, "0")).join("");
var utf = (text) => utf8.encode(text);
var makeKey = async () => {
  const { privateKey, publicKey } = await crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, false, ["sign"]);
  const point = new Uint8Array(await crypto.subtle.exportKey("raw", publicKey));
  const compressed = point.slice(0, 33);
  compressed[0] = 2 + (point[64] & 1);
  return { privateKey, publicKey: hex(compressed) };
};
var ORDER = 0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551n;
var canonical = (signature) => {
  const raw = new Uint8Array(signature);
  if (raw.length !== 64) throw new Error("Unexpected signature format.");
  let s = BigInt("0x" + hex(raw.subarray(32)));
  if (s > ORDER / 2n) {
    s = ORDER - s;
    for (let i = 63; i >= 32; --i, s >>= 8n) raw[i] = Number(s & 255n);
  }
  return raw;
};
var statement = (context, issuedAt) => {
  if (!/^[a-f0-9]{64}$/.test(context)) throw new Error("The saved admission is incomplete.");
  if (!Number.isInteger(issuedAt) || issuedAt <= 0 || issuedAt > 4294967295) throw new Error("Check your phone\u2019s clock.");
  const message = new Uint8Array(52);
  message.set(utf("tickets/admit/v1"));
  for (let i = 0; i < 32; i++) message[16 + i] = parseInt(context.slice(i * 2, i * 2 + 2), 16);
  new DataView(message.buffer).setUint32(48, issuedAt, true);
  return message;
};
var present = async (key, nftId, context) => {
  const issuedAt = Math.floor(Date.now() / 1e3);
  const proof = await crypto.subtle.sign({ name: "ECDSA", hash: "SHA-256" }, key, statement(context, issuedAt));
  const payload = new Uint8Array(72);
  const view = new DataView(payload.buffer);
  view.setUint32(0, nftId, true);
  view.setUint32(4, issuedAt, true);
  payload.set(canonical(proof), 8);
  return { payload, issuedAt };
};
var remaining = (issuedAt, now) => {
  const age = Math.floor(now / 1e3) - issuedAt;
  return age < 0 ? 0 : Math.max(0, 60 - age);
};

// packages/user/Invite/ui/src/qr.ts
var BLOCKS = [
  [10, [[1, 16]]],
  [16, [[1, 28]]],
  [26, [[1, 44]]],
  [18, [[2, 32]]],
  [24, [[2, 43]]],
  [16, [[4, 27]]],
  [18, [[4, 31]]],
  [22, [[2, 38], [2, 39]]],
  [22, [[3, 36], [2, 37]]],
  [26, [[4, 43], [1, 44]]]
];
var ALIGN = [[], [6, 18], [6, 22], [6, 26], [6, 30], [6, 34], [6, 22, 38], [6, 24, 42], [6, 26, 46], [6, 28, 50]];
var EXP = new Uint8Array(512);
var LOG = new Uint8Array(256);
for (let i = 0, x = 1; i < 255; i++) {
  EXP[i] = x;
  LOG[x] = i;
  x <<= 1;
  if (x & 256) x ^= 285;
}
for (let i = 255; i < 512; i++) EXP[i] = EXP[i - 255];
var mul = (a, b) => a && b ? EXP[LOG[a] + LOG[b]] : 0;
var errorCorrection = (data, count) => {
  let generator = [1];
  for (let i = 0; i < count; i++) {
    const next = new Array(generator.length + 1).fill(0);
    for (let j = 0; j < generator.length; j++) {
      next[j] ^= generator[j];
      next[j + 1] ^= mul(generator[j], EXP[i]);
    }
    generator = next;
  }
  const rest = new Array(count).fill(0);
  for (const byte of data) {
    const factor = byte ^ rest.shift();
    rest.push(0);
    for (let j = 0; j < count; j++) rest[j] ^= mul(generator[j + 1], factor);
  }
  return rest;
};
var dataCapacity = (version) => BLOCKS[version - 1][1].reduce((sum, [count, size]) => sum + count * size, 0);
var versionFor = (bytes) => {
  for (let version = 1; version <= 10; version++) {
    const bits = 4 + (version < 10 ? 8 : 16) + bytes * 8;
    if (bits <= dataCapacity(version) * 8) return version;
  }
  return void 0;
};
var codewords = (bytes, version) => {
  const capacity = dataCapacity(version);
  const bits = [];
  const put = (value, length) => {
    for (let i = length - 1; i >= 0; i--) bits.push(value >>> i & 1);
  };
  put(4, 4);
  put(bytes.length, version < 10 ? 8 : 16);
  for (const byte of bytes) put(byte, 8);
  put(0, Math.min(4, capacity * 8 - bits.length));
  while (bits.length % 8) bits.push(0);
  const data = [];
  for (let i = 0; i < bits.length; i += 8) data.push(bits.slice(i, i + 8).reduce((byte, bit) => byte << 1 | bit, 0));
  for (let pad = 236; data.length < capacity; pad ^= 236 ^ 17) data.push(pad);
  const [ecCount, groups] = BLOCKS[version - 1];
  const blocks = [];
  const corrections = [];
  let at = 0;
  for (const [count, size] of groups)
    for (let i = 0; i < count; i++) {
      const block = data.slice(at, at + size);
      at += size;
      blocks.push(block);
      corrections.push(errorCorrection(block, ecCount));
    }
  const out = [];
  const longest = Math.max(...blocks.map((block) => block.length));
  for (let i = 0; i < longest; i++) for (const block of blocks) if (i < block.length) out.push(block[i]);
  for (let i = 0; i < ecCount; i++) for (const correction of corrections) out.push(correction[i]);
  return out;
};
var MASKS = [
  (r, c) => (r + c) % 2 === 0,
  (r) => r % 2 === 0,
  (_, c) => c % 3 === 0,
  (r, c) => (r + c) % 3 === 0,
  (r, c) => (Math.floor(r / 2) + Math.floor(c / 3)) % 2 === 0,
  (r, c) => r * c % 2 + r * c % 3 === 0,
  (r, c) => (r * c % 2 + r * c % 3) % 2 === 0,
  (r, c) => ((r + c) % 2 + r * c % 3) % 2 === 0
];
var formatBits = (mask) => {
  const data = 0 << 3 | mask;
  let rest = data << 10;
  for (let i = 14; i >= 10; i--) if (rest >>> i & 1) rest ^= 1335 << i - 10;
  return (data << 10 | rest) ^ 21522;
};
var versionBits = (version) => {
  let rest = version << 12;
  for (let i = 17; i >= 12; i--) if (rest >>> i & 1) rest ^= 7973 << i - 12;
  return version << 12 | rest;
};
var penalty = (modules) => {
  const size = modules.length;
  let total = 0;
  const line = (at) => {
    let run = 1;
    for (let i = 1; i <= size; i++) {
      if (i < size && at(i) === at(i - 1)) run++;
      else {
        if (run >= 5) total += run - 2;
        run = 1;
      }
    }
    for (let i = 0; i + 11 <= size; i++) {
      const bits = Array.from({ length: 11 }, (_, k) => at(i + k) ? "1" : "0").join("");
      if (bits === "10111010000" || bits === "00001011101") total += 40;
    }
  };
  for (let i = 0; i < size; i++) {
    line((k) => modules[i][k]);
    line((k) => modules[k][i]);
  }
  for (let r = 0; r + 1 < size; r++)
    for (let c = 0; c + 1 < size; c++) if (modules[r][c] === modules[r][c + 1] && modules[r][c] === modules[r + 1][c] && modules[r][c] === modules[r + 1][c + 1]) total += 3;
  const dark = modules.reduce((sum, row) => sum + row.filter(Boolean).length, 0);
  total += Math.floor(Math.abs(dark * 100 / (size * size) - 50) / 5) * 10;
  return total;
};
var qr = (text) => {
  const bytes = typeof text === "string" ? new TextEncoder().encode(text) : text;
  const version = versionFor(bytes.length);
  if (!version) return void 0;
  const size = 17 + 4 * version;
  const modules = Array.from({ length: size }, () => new Array(size).fill(false));
  const fixed = Array.from({ length: size }, () => new Array(size).fill(false));
  const set = (row, column, dark) => {
    if (row < 0 || column < 0 || row >= size || column >= size) return;
    modules[row][column] = dark;
    fixed[row][column] = true;
  };
  for (const [top, left] of [[0, 0], [0, size - 7], [size - 7, 0]])
    for (let r = -1; r <= 7; r++)
      for (let c = -1; c <= 7; c++) {
        const ring = Math.max(Math.abs(r - 3), Math.abs(c - 3));
        set(top + r, left + c, ring !== 2 && ring <= 3);
      }
  const centres = ALIGN[version - 1];
  for (const row of centres)
    for (const column of centres) {
      if (fixed[row][column]) continue;
      for (let r = -2; r <= 2; r++) for (let c = -2; c <= 2; c++) set(row + r, column + c, Math.max(Math.abs(r), Math.abs(c)) !== 1);
    }
  for (let i = 8; i < size - 8; i++) {
    if (!fixed[6][i]) set(6, i, i % 2 === 0);
    if (!fixed[i][6]) set(i, 6, i % 2 === 0);
  }
  set(size - 8, 8, true);
  for (let i = 0; i < 9; i++) {
    if (!fixed[8][i]) set(8, i, false);
    if (!fixed[i][8]) set(i, 8, false);
  }
  for (let i = 0; i < 8; i++) {
    set(8, size - 1 - i, false);
    if (!fixed[size - 1 - i][8]) set(size - 1 - i, 8, false);
  }
  if (version >= 7) {
    const bits = versionBits(version);
    for (let i = 0; i < 18; i++) {
      const dark = (bits >>> i & 1) === 1;
      set(Math.floor(i / 3), size - 11 + i % 3, dark);
      set(size - 11 + i % 3, Math.floor(i / 3), dark);
    }
  }
  const stream = codewords(bytes, version);
  let bit = 0;
  let upward = true;
  for (let right = size - 1; right > 0; right -= 2) {
    if (right === 6) right--;
    for (let i = 0; i < size; i++) {
      const row = upward ? size - 1 - i : i;
      for (const column of [right, right - 1]) {
        if (fixed[row][column]) continue;
        modules[row][column] = bit < stream.length * 8 && (stream[bit >>> 3] >>> 7 - (bit & 7) & 1) === 1;
        bit++;
      }
    }
    upward = !upward;
  }
  let best;
  let least = Infinity;
  for (let mask = 0; mask < 8; mask++) {
    const tried = modules.map((row, r) => row.map((dark, c) => fixed[r][c] ? dark : dark !== MASKS[mask](r, c)));
    const format = formatBits(mask);
    const at = (i) => (format >>> i & 1) === 1;
    for (let i = 0; i <= 5; i++) tried[8][i] = at(14 - i);
    tried[8][7] = at(8);
    tried[8][8] = at(7);
    tried[7][8] = at(6);
    for (let i = 0; i <= 5; i++) tried[5 - i][8] = at(5 - i);
    for (let i = 0; i <= 6; i++) tried[size - 1 - i][8] = at(14 - i);
    for (let i = 0; i <= 7; i++) tried[8][size - 8 + i] = at(7 - i);
    const points = penalty(tried);
    if (points < least) {
      least = points;
      best = tried;
    }
  }
  return best;
};
var SVG = "http://www.w3.org/2000/svg";
var qrElement = (text, label = "QR code of the invite link") => {
  const modules = qr(text);
  if (!modules) return void 0;
  const size = modules.length + 8;
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("viewBox", `0 0 ${size} ${size}`);
  svg.setAttribute("role", "img");
  svg.setAttribute("aria-label", label);
  svg.setAttribute("shape-rendering", "crispEdges");
  const back = document.createElementNS(SVG, "rect");
  back.setAttribute("width", String(size));
  back.setAttribute("height", String(size));
  back.setAttribute("fill", "#fff");
  const dark = document.createElementNS(SVG, "path");
  let path = "";
  modules.forEach((row, r) => row.forEach((on, c) => path += on ? `M${c + 4} ${r + 4}h1v1h-1z` : ""));
  dark.setAttribute("d", path);
  dark.setAttribute("fill", "#000");
  svg.append(back, dark);
  return svg;
};
