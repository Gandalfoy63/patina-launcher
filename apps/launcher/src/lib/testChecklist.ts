import { useState } from "react";

/**
 * What no automatic check covers: it needs a real controller, account or
 * computer. Add an item with each such change, with `test-<id>` and
 * `test-<id>-how` in both languages, and remove it once people confirmed it.
 */
export const TEST_ITEMS = [
  { id: "top-bar" },
  { id: "search-controller" },
  { id: "search-mouse" },
  { id: "controller-buttons" },
  { id: "cursor-rest" },
  { id: "sharp-pictures" },
  { id: "app-update" },
  { id: "steam-sign-in" },
  { id: "depot-link" },
  { id: "profile-picture" },
  { id: "retro-username" },
  { id: "depot-tools" },
  { id: "launch-status" },
  { id: "move-game" },
  { id: "discover-hub" },
  { id: "discover-new-games" },
  { id: "store-browse" },
  { id: "store-search" },
  { id: "store-age-limit" },
  { id: "pending-games" },
  { id: "switch-updates" },
  { id: "parallel-downloads" },
  { id: "windows-install", platform: "windows" },
] as const satisfies readonly { id: string; platform?: string }[];

export type TestId = (typeof TEST_ITEMS)[number]["id"];
export type TestResult = "works" | "broken";
type Results = Partial<Record<TestId, TestResult>>;

const RESULTS_KEY = "patina-test-results";

function readResults(): Results {
  const saved = localStorage.getItem(RESULTS_KEY);
  if (!saved) return {};
  try {
    const parsed: unknown = JSON.parse(saved);
    if (typeof parsed !== "object" || parsed === null) return {};
    const entries = new Map(Object.entries(parsed));
    const results: Results = {};
    for (const { id } of TEST_ITEMS) {
      const result = entries.get(id);
      if (result === "works" || result === "broken") results[id] = result;
    }
    return results;
  } catch {
    // Not written by this version: the list starts over.
    return {};
  }
}

/** The answers given on this computer. Giving the same one again clears it. */
export function useTestResults() {
  const [results, setResults] = useState(readResults);
  const answer = (id: TestId, result: TestResult) => {
    const next = { ...results, [id]: results[id] === result ? undefined : result };
    localStorage.setItem(RESULTS_KEY, JSON.stringify(next));
    setResults(next);
  };
  return { results, answer };
}
