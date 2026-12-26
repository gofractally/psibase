// Only the production build uses this module. PsiDE substitutes a separate
// component in the sandbox. No fake accounts or balances in the published UI.
import { useState, useEffect, useRef } from "react";
import { clientPlugin } from "@psibase/common-lib";
import { deskQuery } from "./generated/desk.pql";
import { receiptsQuery } from "./generated/receipts.pql";
import { storyQuery } from "./generated/story.pql";
import { sessionQuery } from "./generated/session.pql";
import type { Page, State } from "./state";
export type { State, Receipt, Campaign } from "./state";
type Methods = {
  create: {
    args: { title: string; story: string; goal: string };
    result: string;
  };
  donate: {
    args: { campaign: number; owner: string; amount: string };
    result: string;
  };
  close: { args: { campaign: number }; result: string };
};
const plugin = clientPlugin<Methods, Record<string, never>>();
const integer = (raw: unknown) => {
  const value = Number(raw);
  if (!Number.isSafeInteger(value) || value < 0)
    throw Error("An amount exceeds the supported range.");
  return value;
};
type Answer<T> =
  | { kind: "data"; data: T | null; errors: readonly { message: string }[] }
  | { kind: "refused"; reason: string }
  | { kind: "otherDefinitions" };
function checked<T>(result: Answer<T>): T {
  if (result.kind === "refused") throw Error(result.reason);
  if (result.kind === "otherDefinitions")
    throw Error("Reopen Home to update this application.");
  if (!result.data || result.errors.length)
    throw Error(result.errors[0]?.message || "Campaigns unavailable.");
  return result.data;
}
// A story is immutable. Its subscription never receives donation events.
export function useStory(id: number | undefined) {
  const [story, setStory] = useState<{ id: number; text: string } | null>(null);
  useEffect(() => {
    if (id === undefined) return;
    let active = true;
    const show = (text: string) => {
      if (active) setStory({ id, text });
    };
    let stop: (() => void) | undefined;
    try {
      stop = plugin.live(
        storyQuery.request({ id }),
        (item) => {
          try {
            show(
              checked(storyQuery.read(item.answer)).story ??
                "Story unavailable.",
            );
          } catch (e) {
            show(String(e));
          }
        },
        (message) => show(message || "Story unavailable."),
      );
    } catch (e) {
      show(String(e));
    }
    return () => {
      active = false;
      stop?.();
    };
  }, [id]);
  return story && story.id === id ? story.text : "Loading story…";
}
export function useFunding(page: Page, before: number) {
  const [snapshot, setSnapshot] = useState<{
    page: Page;
    before: number;
    value: State;
  } | null>(null);
  const state =
    snapshot?.page === page && snapshot.before === before
      ? snapshot.value
      : null;
  // Titles are immutable. Reuse recent names for receipt links without rereading
  // entire campaign pages. A cold link still opens the exact campaign by ID.
  const titles = useRef(new Map<number, string>());
  const [pending, setPending] = useState(false);
  const [error, setError] = useState("");
  const busy = useRef(false);
  const session = useRef(0);
  useEffect(() => {
    let stop: (() => void) | undefined;
    const setState = (value: State | null) =>
      setSnapshot(value ? { page, before, value } : null);
    function open() {
      const n = ++session.current;
      stop?.();
      setState(null);
      setError("");
      try {
        const request =
          page === "Receipts"
            ? receiptsQuery.request({ before })
            : page === "Start"
              ? sessionQuery.request()
              : deskQuery.request({
                  before,
                  mine: page === "My campaigns",
                  id: typeof page === "number" ? page : 0,
                });
        stop = plugin.live(
          request,
          (item) => {
            if (n !== session.current) return;
            try {
              const shared = (d: { user: string; precision: number }) => ({
                user: d.user,
                preview: false,
                balance: null,
                precision: integer(d.precision),
              });
              if (page === "Receipts") {
                const d = checked(receiptsQuery.read(item.answer)).desk;
                setState({
                  ...shared(d),
                  campaigns: [],
                  receipts: d.receipts.map((r) => ({
                    ...r,
                    title: titles.current.get(r.campaign),
                    amount: integer(r.amount),
                  })),
                });
              } else if (page === "Start") {
                const d = checked(sessionQuery.read(item.answer)).desk;
                setState({ ...shared(d), campaigns: [], receipts: [] });
              } else {
                const d = checked(deskQuery.read(item.answer)).desk;
                for (const c of d.campaigns) {
                  const recent = titles.current;
                  recent.delete(c.id);
                  recent.set(c.id, c.title);
                  const oldest = recent.keys().next();
                  if (recent.size > 128 && !oldest.done)
                    recent.delete(oldest.value);
                }
                setState({
                  ...shared(d),
                  receipts: [],
                  campaigns: d.campaigns.map((c) => ({
                    ...c,
                    goal: integer(c.goal),
                    raised: integer(c.raised),
                  })),
                });
              }
              setError("");
            } catch (e) {
              setState(null);
              setError(String(e));
            }
          },
          (message) => {
            if (n === session.current) {
              setState(null);
              setError(message || "Connection closed.");
            }
          },
        );
      } catch (e) {
        setError(String(e));
      }
    }
    const end = plugin.onSession(() => {
      titles.current.clear();
      open();
    });
    open();
    return () => {
      ++session.current;
      end();
      stop?.();
    };
  }, [page, before]);
  async function run(fn: () => Promise<unknown>) {
    if (!state?.user) throw Error("Sign in through Home first.");
    if (busy.current) throw Error("An operation is already in progress.");
    busy.current = true;
    setPending(true);
    setError("");
    const n = session.current;
    try {
      await fn();
      if (session.current !== n)
        throw Error("Account changed. Check your receipts.");
    } catch (e) {
      if (session.current === n)
        setError(e instanceof Error ? e.message : String(e));
      throw e;
    } finally {
      busy.current = false;
      setPending(false);
    }
  }
  return {
    state,
    pending,
    error,
    create: (title: string, story: string, goal: number) =>
      run(() =>
        plugin.call("create", { title, story, goal: String(integer(goal)) }),
      ),
    donate: (id: number, amount: number) =>
      run(() => {
        const c = state?.campaigns.find((c) => c.id === id);
        if (!c || c.closed) throw Error("Campaign closed or missing.");
        return plugin.call("donate", {
          campaign: id,
          owner: c.owner,
          amount: String(integer(amount)),
        });
      }),
    close: (id: number) => run(() => plugin.call("close", { campaign: id })),
    switchAccount: (_name: string) => {
      throw Error("Switch accounts in Home.");
    },
  };
}
