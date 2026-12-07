// The agenda: the schedule of due tasks, one day, one week, one month, and
// one year. The month and the year follow the 干支 calendar when the
// settings of the vault ask for it, because the server computes them.

import {
  getAgenda,
  getDay,
  getMonth,
  getYear,
  journalNote,
  type Day,
  type DayCounts,
  type Month,
} from "../api";
import { WEEKDAYS, addDays, dayOfMonth, longDate, relative, shortDate, weekStart } from "../dates";
import { busy, empty, errorText, h, icon, replace } from "../dom";
import { type Context, group, taskList } from "./common";

/** Returns a text with a capital first letter, such as `In 4 days`. */
function capitalized(text: string): string {
  return text.charAt(0).toUpperCase() + text.slice(1);
}

const MODES = [
  { name: "schedule", label: "Schedule" },
  { name: "day", label: "Day" },
  { name: "week", label: "Week" },
  { name: "month", label: "Month" },
  { name: "year", label: "Year" },
] as const;

type AgendaMode = (typeof MODES)[number]["name"];

function isMode(value: string | undefined): value is AgendaMode {
  return MODES.some((mode) => mode.name === value);
}

/** What one step back or forward moves by, for the names of the buttons. */
const STEPS: Record<AgendaMode, string> = {
  schedule: "day",
  day: "day",
  week: "week",
  month: "month",
  year: "year",
};

const PHASES: Record<string, string> = {
  work: "Work",
  "short-break": "Short break",
  "long-break": "Long break",
};

function href(mode: AgendaMode, date?: string): string {
  return date === undefined ? `#/agenda/${mode}` : `#/agenda/${mode}?date=${date}`;
}

/** The top of the agenda: the steps back and forward, the title, and the views. */
function header(mode: AgendaMode, date: string, title: string, back: string | null, forward: string | null): HTMLElement {
  return h(
    "div",
    { class: "view-head agenda-head" },
    back === null
      ? null
      : h("a", { class: "icon-button", href: href(mode, back), "aria-label": `Previous ${STEPS[mode]}`, title: `Previous ${STEPS[mode]}` }, icon("back")),
    h("h1", {}, title),
    forward === null
      ? null
      : h("a", { class: "icon-button", href: href(mode, forward), "aria-label": `Next ${STEPS[mode]}`, title: `Next ${STEPS[mode]}` }, icon("forward")),
    mode === "schedule" ? null : h("a", { class: "button text", href: href(mode) }, "Today"),
    h(
      "nav",
      { class: "segmented", "aria-label": "Agenda view" },
      MODES.map((item) =>
        h(
          "a",
          {
            class: "segment",
            href: href(item.name, item.name === "schedule" ? undefined : date),
            "aria-current": item.name === mode ? "page" : null,
          },
          item.label,
        ),
      ),
    ),
  );
}

/** The things of one day: the tasks due and done, the journal note, and the pomodoros. */
export function dayPanel(ctx: Context, day: Day): HTMLElement {
  const today = ctx.settings.today;
  return h(
    "div",
    { class: "day-panel" },
    h(
      "div",
      { class: "panel-head" },
      h("h2", { class: "details-title" }, longDate(day.date)),
      h("p", { class: "muted" }, day.date === today ? "Today" : capitalized(relative(day.date, today))),
    ),
    h(
      "div",
      { class: "stats" },
      stat(day.due.length, "due"),
      stat(day.done.length, "done"),
      stat(`${day.work_minutes} min`, "focus"),
    ),
    day.due.length === 0 ? null : group("Due", taskList(ctx, day.due)),
    day.done.length === 0 ? null : group("Done", taskList(ctx, day.done)),
    day.journal === null
      ? h(
          "div",
          { class: "journal-missing" },
          h("p", { class: "muted" }, "No journal note for this day."),
          h(
            "button",
            {
              type: "button",
              class: "button",
              onclick: (event: Event) =>
                void busy(event.currentTarget as HTMLElement, async () => {
                  try {
                    const note = await journalNote(day.date);
                    window.location.hash = `#/notes?path=journal&note=${encodeURIComponent(note.path)}`;
                  } catch (error) {
                    ctx.notify(errorText(error), true);
                  }
                }),
            },
            "Create journal note",
          ),
        )
      : group(
          "Journal",
          h(
            "a",
            { class: "note-link", href: `#/notes?path=journal&note=${encodeURIComponent(day.journal.path)}` },
            day.journal.label === "" ? day.journal.title : day.journal.label,
          ),
        ),
    day.sessions.length === 0
      ? null
      : group(
          "Pomodoro",
          h(
            "ul",
            { class: "plain" },
            day.sessions.map((session) =>
              h(
                "li",
                {},
                h("span", { class: "mono muted" }, `${session.start.slice(11)} ${session.minutes}m`),
                " ",
                session.phase === "work" && session.task ? session.task : PHASES[session.phase] ?? session.phase,
              ),
            ),
          ),
        ),
  );
}

function stat(value: number | string, label: string): HTMLElement {
  return h("div", { class: "stat" }, h("strong", {}, String(value)), h("span", { class: "muted" }, label));
}

async function schedule(ctx: Context): Promise<void> {
  const due = await getAgenda();
  if (!ctx.current()) {
    return;
  }
  const today = ctx.settings.today;
  const groups = new Map<string, typeof due>();
  for (const item of due) {
    const key = item.date < today ? "overdue" : item.date;
    groups.set(key, [...(groups.get(key) ?? []), item]);
  }
  replace(
    ctx.shell.main,
    header("schedule", today, "Schedule", null, null),
    due.length === 0
      ? empty("Nothing is due. Add due:YYYY-MM-DD to a task line to schedule it.")
      : [...groups.entries()].map(([key, items]) =>
          group(
            key === "overdue" ? "Overdue" : `${shortDate(key)}, ${relative(key, today)}`,
            taskList(ctx, items.map((item) => item.task)),
          ),
        ),
  );
}

async function dayView(ctx: Context, date: string): Promise<void> {
  const day = await getDay(date);
  if (!ctx.current()) {
    return;
  }
  replace(
    ctx.shell.main,
    header("day", date, shortDate(date), addDays(date, -1), addDays(date, 1)),
    dayPanel(ctx, day),
  );
}

async function weekView(ctx: Context, date: string): Promise<void> {
  const monday = weekStart(date);
  const days = await Promise.all([0, 1, 2, 3, 4, 5, 6].map((offset) => getDay(addDays(monday, offset))));
  if (!ctx.current()) {
    return;
  }
  const today = ctx.settings.today;
  replace(
    ctx.shell.main,
    header("week", date, `Week of ${shortDate(monday)}`, addDays(monday, -7), addDays(monday, 7)),
    days.map((day) =>
      group(
        `${shortDate(day.date)}${day.date === today ? ", today" : ""}`,
        day.due.length === 0 && day.done.length === 0 ? h("p", { class: "muted" }, "Nothing due") : null,
        day.due.length === 0 ? null : taskList(ctx, day.due),
        day.done.length === 0 ? null : taskList(ctx, day.done),
        day.journal === null ? null : h("p", { class: "journal-line" }, `# ${day.journal.label || day.journal.title}`),
      ),
    ),
  );
}

/** The marks of one day in a month: the counts, the projects, and the journal note. */
function marks(counts: DayCounts | undefined): HTMLElement[] {
  if (counts === undefined) {
    return [];
  }
  const items: HTMLElement[] = [];
  if (counts.due > 0) {
    items.push(h("span", { class: "mark due" }, `${counts.due} due`));
  }
  if (counts.done > 0) {
    items.push(h("span", { class: "mark done" }, icon("check", 12), `${counts.done} done`));
  }
  for (const name of counts.projects.slice(0, 2)) {
    items.push(h("span", { class: "mark project" }, `+${name}`));
  }
  if (counts.journal !== null) {
    items.push(h("span", { class: "mark journal" }, `# ${counts.journal.label || counts.journal.title}`));
  }
  return items;
}

/** The grid of a month. A press on a day shows the day in the details pane. */
function monthGrid(ctx: Context, month: Month, days: Record<string, DayCounts>, compact: boolean): HTMLElement {
  const today = ctx.settings.today;
  const grid = h(
    "div",
    { class: `month-grid${compact ? " compact" : ""}`, role: "group", "aria-label": month.title },
    WEEKDAYS.map((name) => h("div", { class: "weekday", "aria-hidden": "true" }, compact ? name.slice(0, 1) : name)),
  );
  for (const week of month.weeks) {
    for (const date of week) {
      if (date === null) {
        grid.appendChild(h("div", { class: "day outside", "aria-hidden": "true" }));
        continue;
      }
      const counts = days[date];
      const cell: HTMLElement = h(
        "button",
        {
          type: "button",
          class: `day${date === today ? " today" : ""}${counts === undefined ? "" : " has-marks"}`,
          "aria-label": longDate(date),
          onclick: async () => {
            if (compact) {
              window.location.hash = href("month", date);
              return;
            }
            await busy(cell, async () => {
              try {
                const day = await getDay(date);
                for (const other of grid.querySelectorAll(".day.selected")) {
                  other.classList.remove("selected");
                }
                cell.classList.add("selected");
                ctx.shell.showDetail(dayPanel(ctx, day));
              } catch (error) {
                ctx.notify(errorText(error), true);
              }
            });
          },
        },
        h("span", { class: "day-number" }, String(dayOfMonth(date))),
        compact ? null : marks(counts),
      );
      grid.appendChild(cell);
    }
  }
  return grid;
}

async function monthView(ctx: Context, date: string): Promise<void> {
  const month = await getMonth(date);
  if (!ctx.current()) {
    return;
  }
  replace(
    ctx.shell.main,
    header("month", date, month.title, addDays(month.first, -1), addDays(month.last, 1)),
    h("div", { class: "scroll-x" }, monthGrid(ctx, month, month.days, false)),
    h(
      "div",
      { class: "legend muted" },
      h("span", { class: "mark due" }, "due"),
      h("span", { class: "mark done" }, icon("check", 12), "done"),
      h("span", { class: "mark journal" }, "# journal note"),
    ),
  );
}

async function yearView(ctx: Context, date: string): Promise<void> {
  const year = await getYear(date);
  if (!ctx.current()) {
    return;
  }
  const first = year.months[0];
  const last = year.months[year.months.length - 1];
  const title = first === undefined ? date.slice(0, 4) : first.ganzhi ? first.title.split(" ")[0] ?? first.title : first.first.slice(0, 4);
  replace(
    ctx.shell.main,
    header(
      "year",
      date,
      title,
      first === undefined ? null : addDays(first.first, -1),
      last === undefined ? null : addDays(last.last, 1),
    ),
    h(
      "div",
      { class: "year-grid" },
      year.months.map((month) =>
        h(
          "section",
          { class: "year-month" },
          h("a", { class: "year-month-title", href: href("month", month.first) }, month.short_title),
          monthGrid(ctx, month, year.days, true),
        ),
      ),
    ),
  );
}

export async function agendaView(ctx: Context): Promise<void> {
  const requested = ctx.route.rest[0];
  const mode: AgendaMode = isMode(requested) ? requested : "schedule";
  const date = ctx.route.params.get("date") ?? ctx.settings.today;
  const views: Record<AgendaMode, () => Promise<void>> = {
    schedule: () => schedule(ctx),
    day: () => dayView(ctx, date),
    week: () => weekView(ctx, date),
    month: () => monthView(ctx, date),
    year: () => yearView(ctx, date),
  };
  await views[mode]();
}
