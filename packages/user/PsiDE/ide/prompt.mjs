// Prompt Lab never asks for keys or transmits project data. Only two files
// may be proposed, in a new workspace. All tests run in the preview iframe.
export const prompt = `Build a complete React + TypeScript app called One Seat for the PsiDE browser editor. Return ONLY a valid JSON object with two string values named "main" and "css", containing the entire src/main.tsx and src/style.css files. Escape line breaks for JSON. No Markdown or other files.

Import React hooks from "react", createRoot from "react-dom/client", and "./style.css". Mount on document.getElementById("root"). Use local React state, no dependencies beyond these, no requests, no storage, no wallet, no signing. The starter supplies the project settings, listing, and a test. Do not change the test.

Design for the Home iframe. Home shows the network, app icon, app name and signed-in Psibase account. Start with the workshop and reservation controls. Omit duplicate branding and account headers. Identify the simulated guests clearly.

Model one seat in a linocut workshop, shared between two simulated people. Give each an accessible reserve and cancel button. Keep all four buttons enabled, with IDs reserve-alice, reserve-bob, cancel-alice, cancel-bob. Show the holder in #owner with exactly Available, Alice or Bob. Initially Available. A free seat may be reserved. Any reservation attempt when held must leave the holder unchanged and show exactly Already reserved in #notice. Only the current holder may cancel. A wrong person's cancellation must preserve the holder and show exactly Only the holder can cancel in #notice. Replace stale notices after success. A holder's cancellation makes the seat Available again. Use an aria-live status region. Style for keyboard use, mobile from 320px wide, readable contrast and visible focus. Clearly label it a simulation.

The browser will test Alice taking the seat, Bob being refused twice, Alice cancelling, and Bob taking it. The app must be directly editable after the test.`;
export const scenario = [
  ["", "#owner", "Available"],
  ["#reserve-alice", "#owner", "Alice"],
  ["#reserve-bob", "#notice", "Already reserved"],
  ["", "#owner", "Alice"],
  ["#cancel-bob", "#notice", "Only the holder can cancel"],
  ["", "#owner", "Alice"],
  ["#cancel-alice", "#owner", "Available"],
  ["#reserve-bob", "#owner", "Bob"],
];
export function parseReply(input) {
  if (input.length > 120000)
    throw Error("Keep the answer under 120,000 characters.");
  const body = input
    .trim()
    .replace(/^```(?:json)?\s*/i, "")
    .replace(/\s*```$/, "");
  let reply;
  try {
    reply = JSON.parse(body);
  } catch {
    throw Error("Paste one JSON object with main and css string fields.");
  }
  if (
    !reply ||
    Object.keys(reply).sort().join(",") !== "css,main" ||
    !["css", "main"].every(
      (k) => typeof reply[k] === "string" && reply[k].trim(),
    )
  )
    throw Error("Only the main and css source strings are accepted.");
  return reply;
}
export function decodeChecks(data) {
  const s = JSON.parse(new TextDecoder().decode(data));
  if (
    !Array.isArray(s) ||
    s.length < 1 ||
    s.length > 30 ||
    !s.every(
      (row) =>
        Array.isArray(row) &&
        row.length === 3 &&
        row.every((v) => typeof v === "string" && v.length <= 120) &&
        (row[0] === "" || /^#[a-z][-a-z0-9]*$/i.test(row[0])) &&
        /^#[a-z][-a-z0-9]*$/i.test(row[1]),
    )
  )
    throw Error(
      "Invalid UI test. Each row must be [button ID or empty, result ID, expected text].",
    );
  return s;
}
// This function is serialized to a data script in a fresh, opaque iframe.
// Only a short text status is returned. It is never a release attestation.
export async function inPreview(steps, key) {
  const send = (ok, text) => parent.postMessage({ key, ok, text }, "*");
  let count = 0;
  try {
    const wait = () => new Promise((resolve) => setTimeout(resolve, 20));
    for (let i = 0; i < 100 && !document.querySelector(steps[0][1]); i++)
      await wait();
    for (const [action, target, expected] of steps) {
      if (action) {
        const el = document.querySelector(action);
        if (!(el instanceof HTMLButtonElement) || el.disabled)
          throw Error("Missing or disabled " + action);
        el.click();
      }
      await wait();
      const actual = document.querySelector(target)?.textContent?.trim();
      if (actual !== expected)
        throw Error(
          target +
            " expected “" +
            expected +
            "”, got “" +
            (actual?.slice(0, 80) ?? "missing") +
            "”",
        );
      count++;
    }
    send(true, count + " checks passed");
  } catch (e) {
    send(false, "Check " + (count + 1) + " failed · " + e.message);
  }
}
