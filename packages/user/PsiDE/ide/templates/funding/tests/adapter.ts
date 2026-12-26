// Installed only in the isolated UI preview by the IDE's preview build.
import { useState, useRef } from "react";
import { initial, apply } from "../tests/preview.mjs";
export type { State, Receipt, Campaign } from "../ui/state";
export function useStory(id: number | undefined) {
  return "";
}
export function useFunding(_page: unknown, _before: number) {
  const [value, set] = useState(initial),
    current = useRef(value),
    [error, setError] = useState("");
  function run(
    op: "create" | "donate" | "close" | "switch",
    args: Record<string, string | number>,
  ) {
    try {
      current.current = apply(current.current, op, args);
      set(current.current);
      setError("");
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      throw e;
    }
  }
  const balances: Record<string, number> = value.balances;
  return {
    state: { ...value, balance: balances[value.user] },
    pending: false,
    error,
    create: async (title: string, story: string, goal: number) =>
      run("create", { title, story, goal }),
    donate: async (id: number, amount: number) => run("donate", { id, amount }),
    close: async (id: number) => run("close", { id }),
    switchAccount: (name: string) => run("switch", { name }),
  };
}
