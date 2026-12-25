// Read-only reference material. Keep this separate from the writable draft,
// its history, storage and release. Only a user's file picker supplies files.
import { safePath } from "./files.mjs";

const maxBytes = 80 * 1024 * 1024;
const maxFile = 1024 * 1024;
const maxCandidates = 25000;
const maxEntries = 500000;
const unsafeCharacters = /[\x00-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069\\:]/;
const ignored =
  /(?:^|\/)(?:\.[^/]*|node_modules|bower_components|vendor|vendors|external|third[-_]?party|deps|_deps|dependencies|target(?:-[^/.]+)?|build(?:-[^/.]+)?|cmake-build-[^/.]+|cmakefiles|dist|out|obj|coverage|cache|__pycache__|venv|artifacts|__proto__)(?:\/|$)/i;
const privateName =
  /(?:^|[\/._-])(?:credentials?|secrets?|keys?|keypairs?|(?:api|private|secret|signing|access)[-_]?key|(?:access|auth|refresh)[-_]?token|keystore|keychain|passwords?|passphrase|mnemonic|id_rsa|id_ed25519|service[-_]?account|env|pem|p12|pfx|jwk|jwks)(?:[\/._-]|$)/i;
const privateData =
  /-----BEGIN [\w ]*PRIVATE KEY-----|\b(?:sk-[a-z0-9_-]{20,}|(?:AKIA|ASIA)[A-Z0-9]{16}|github_pat_[a-z0-9_]{12,}|gh[pousr]_[a-z0-9]{22,}|glpat-[a-z0-9_-]{12,}|(?:Bearer|Basic)\s+[a-z0-9._+/=-]{16,})|(?:https?|git|ftp|ssh|postgres(?:ql)?|mysql|mongodb):\/\/[^\s/:@]+:[^\s/@]+@|(?:password|passphrase|mnemonic|private[_-]?key|secret|api[_-]?key|(?:access|auth|refresh)[_-]?token)["']?\s*[:=]\s*["']?[^"'\s,;]{8,}/i;

// Historical source must have the same credential boundary as an attached
// checkout, including old keys that were later removed from a branch.
export function sensitiveInput(path, text = "") {
  return privateName.test(path) || privateData.test(path) || privateData.test(text);
}

function rank(path) {
  if (/\.(?:bundle|min)\./i.test(path)) return -1;
  if (
    /\.(?:rs|cpp|cc|cxx|c|hpp|h|hh|hxx|inl|ipp|md|mdx|js|mjs|cjs|ts|mts|jsx|tsx|graphql|gql|wit|toml|cmake)$/i.test(
      path,
    )
  )
    return 0;
  if (
    /(?:^|\/)(?:CMakeLists\.txt|package\.json|pside\.json|psibase\.json)$/i.test(
      path,
    )
  )
    return 0;
  if (/\.(?:css|html)$/i.test(path)) return 1;
  if (/\.(?:json|txt)$/i.test(path)) return 2;
  return -1;
}

function validName(name) {
  if (
    !name ||
    name.length > 512 ||
    unsafeCharacters.test(name) ||
    ignored.test(name) ||
    privateName.test(name) ||
    privateData.test(name)
  )
    return false;
  try {
    safePath(name);
    return true;
  } catch {
    return false;
  }
}

// A chosen directory is a FileList with root-relative paths. Never derive a
// location from user text or follow a path outside the browser's selection.
export async function checkoutFiles(list, signal) {
  signal?.throwIfAborted();
  const root = list?.[0]?.webkitRelativePath?.split("/")[0];
  if (!validName(root))
    throw Error("Choose a source folder with visible project files.");
  const candidates = [];
  const prefix = root + "/";
  let truncated = list.length > maxEntries;
  for (let i = 0; i < Math.min(list.length, maxEntries); ++i) {
    if (i && i % 8192 === 0) {
      await new Promise((resolve) => setTimeout(resolve, 0));
      signal?.throwIfAborted();
    }
    const file = list[i];
    if (!file.webkitRelativePath?.startsWith(prefix)) continue;
    const path = file.webkitRelativePath.slice(prefix.length);
    const priority = rank(path);
    if (
      priority === -1 ||
      !validName(path) ||
      path.split("/").at(-1) !== file.name
    )
      continue;
    if (file.size > maxFile) {
      truncated = true;
      continue;
    }
    if (candidates.length >= maxCandidates) {
      truncated = true;
      break;
    }
    candidates.push({ path, file, priority });
  }

  // Source, docs and manifests before fixtures. Small files win within a tier.
  // Bound concurrent reads, including files that grow after enumeration.
  candidates.sort(
    (a, b) =>
      a.priority - b.priority ||
      a.file.size - b.file.size ||
      (a.path < b.path ? -1 : a.path === b.path ? 0 : 1),
  );
  const decoder = new TextDecoder("utf-8", { fatal: true });
  const files = new Map();
  let remaining = maxBytes;
  for (let i = 0; i < candidates.length; i += 8) {
    signal?.throwIfAborted();
    const batch = candidates.slice(i, i + 8);
    const buffers = await Promise.all(
      batch.map(async ({ file }) => {
        if (file.size > remaining) {
          truncated = true;
          return;
        }
        try {
          const bytes = new Uint8Array(
            await file.slice(0, maxFile).arrayBuffer(),
          );
          if (bytes.length !== file.size || bytes.length > maxFile) {
            truncated = true;
            return;
          }
          const text = decoder.decode(bytes);
          if (
            /[\x00-\x08\x0b\x0e-\x1f\x7f]/.test(text) ||
            privateData.test(text)
          )
            return;
          return bytes;
        } catch {
          // A file can disappear during the scan or contain non-UTF-8 data.
          truncated = true;
        }
      }),
    );
    signal?.throwIfAborted();
    for (const [j, bytes] of buffers.entries()) {
      if (!bytes) continue;
      const path = batch[j].path;
      if (files.has(path)) continue;
      if (bytes.length > remaining) {
        truncated = true;
        continue;
      }
      files.set(path, bytes);
      remaining -= bytes.length;
    }
  }
  if (!files.size)
    throw Error("No eligible source files found in this folder.");
  return { name: root, count: files.size, files, truncated };
}

// webkitdirectory works inside Home's cross-origin application frame. It
// returns a read-only snapshot without persistent filesystem permissions.
export async function pickCheckout(signal) {
  signal?.throwIfAborted();
  const input = document.createElement("input");
  if (!("webkitdirectory" in input))
    throw Error("This browser cannot select a source folder.");
  input.type = "file";
  input.webkitdirectory = true;
  input.multiple = true;
  input.hidden = true;
  document.body.append(input);
  let cancel;
  try {
    const selected = await new Promise((resolve, reject) => {
      cancel = () =>
        reject(new DOMException("Folder selection cancelled.", "AbortError"));
      input.oncancel = cancel;
      input.onchange = () =>
        input.files?.length ? resolve(input.files) : cancel();
      signal?.addEventListener("abort", cancel, { once: true });
      input.click();
    });
    return await checkoutFiles(selected, signal);
  } finally {
    signal?.removeEventListener("abort", cancel);
    input.remove();
  }
}
