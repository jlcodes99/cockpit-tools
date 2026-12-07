import { useMemo } from "react";
import { readCodexStatsRangeSelection } from "../utils/codexStatsRangePreference";
import { localDayStart, useLocalCalendarRollover } from "./useLocalCalendarRollover";

export function useCodexStatsRangeSelection(savedRange: string | null, active = true) {
  const today = localDayStart();
  const selection = useMemo(
    () => readCodexStatsRangeSelection(savedRange, new Date(today)),
    [savedRange, today],
  );
  useLocalCalendarRollover(active && selection.key !== "custom");

  return selection;
}
