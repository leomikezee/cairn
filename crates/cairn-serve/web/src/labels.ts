// The names that more than one part of the app shows.

import type { ListName, Phase } from "./api";

/** The names of the lists, as the views call them. */
export const LIST_LABELS: Record<ListName, string> = {
  inbox: "Inbox",
  todo: "Todo",
  done: "Archive",
};

/** The names of the phases of the timer. */
export const PHASE_LABELS: Record<Phase, string> = {
  work: "Work",
  "short-break": "Short break",
  "long-break": "Long break",
};
