// The pomodoro timer of the vault: a chip in the top bar, a bar above the
// tabs on a phone, and a sheet with the clock and the buttons. The timer is
// a file in the vault, so the terminal and every browser share it. This
// module counts down from the seconds that the server sent, and reads the
// timer again after each change of the vault.

import {
  getTimer,
  startBreak,
  startWork,
  stopTimer,
  type TimerAnswer,
  type TimerView,
} from "./api";
import { sheet } from "./dialogs";
import { button, errorText, h, icon, replace, svg } from "./dom";
import { PHASE_LABELS } from "./labels";
import * as pwa from "./pwa";

const SECOND_MS = 1000;
const MINUTE = 60;

/** The phases as a sentence names them, such as `Logged the work session.` */
const PHASE_NOUNS: Record<TimerView["phase"], string> = {
  work: "work session",
  "short-break": "short break",
  "long-break": "long break",
};

/** A timer that runs, with the seconds that remain now. 0 or less after the end. */
interface Running {
  timer: TimerView;
  remaining: number;
}

/**
 * The message after a change of the timer, from the timer before the change
 * and the timer after it. The server logs a phase that ran to its end, when
 * the next phase starts or when the timer stops. The server does not log a
 * phase that stopped early.
 */
function message(kind: "start" | "stop", before: Running | null, after: TimerView | null): string {
  const finished = before !== null && before.remaining <= 0;
  const logged = finished ? `Logged the ${PHASE_NOUNS[before.timer.phase]}. ` : "";
  if (kind === "start" && after !== null) {
    const started = `${PHASE_LABELS[after.phase]} started, ${clock(after.seconds)}`;
    return `${logged}${after.task === null ? started : `${started}: ${after.task}`}`;
  }
  if (before === null) {
    return "No timer was running.";
  }
  return finished
    ? logged.trim()
    : `Stopped the ${PHASE_NOUNS[before.timer.phase]} early. It is not logged.`;
}

/** Returns seconds as `MM:SS`. A negative number gives the same text as the positive one. */
function clock(seconds: number): string {
  const all = Math.abs(Math.round(seconds));
  const minutes = Math.floor(all / MINUTE);
  return `${String(minutes).padStart(2, "0")}:${String(all % MINUTE).padStart(2, "0")}`;
}

/** A ring that shows how much of a phase remains. */
interface Ring {
  svg: SVGSVGElement;
  /** Shows a part of the ring, from 0 for nothing to 1 for the whole ring. */
  show(part: number): void;
}

function ring(size: number): Ring {
  const stroke = Math.max(3, Math.round(size / 18));
  const radius = (size - stroke) / 2;
  const length = 2 * Math.PI * radius;
  const circle = (kind: string): SVGCircleElement =>
    svg("circle", {
      cx: size / 2,
      cy: size / 2,
      r: radius,
      fill: "none",
      "stroke-width": stroke,
      "stroke-linecap": "round",
      class: kind,
      "stroke-dasharray": `${length} ${length}`,
      transform: `rotate(-90 ${size / 2} ${size / 2})`,
    });
  const fill = circle("ring-fill");
  return {
    svg: svg(
      "svg",
      { width: size, height: size, viewBox: `0 0 ${size} ${size}`, "aria-hidden": "true", class: "ring" },
      circle("ring-track"),
      fill,
    ),
    show: (part) => fill.setAttribute("stroke-dasharray", `${length * part} ${length}`),
  };
}

/** Returns the part of the phase that remains, from 0 to 1. */
function partLeft(running: Running): number {
  return Math.min(Math.max(running.remaining / running.timer.seconds, 0), 1);
}

export class Timer {
  /** The chip of the top bar. */
  readonly chip: HTMLElement;
  /** The bar above the tabs of a phone. It shows only while a timer runs. */
  readonly strip: HTMLElement;
  private readonly dialog: HTMLDialogElement;
  private readonly sheetBody = h("div", { class: "timer-sheet-body" });
  /** The clock and the ring of the sheet. Each second changes only these two. */
  private readonly sheetClock = h("strong", { class: "mono" });
  private readonly sheetRing = ring(200);
  /** What the sheet shows besides the clock. `drawSheet` builds the sheet again when it changes. */
  private sheetState = "";
  private answer: TimerAnswer | null = null;
  /** The time of the answer, by the clock of the browser. */
  private answeredAt = 0;
  /** True after `draw` announced the end of the phase, so `draw` announces it once. */
  private announced = false;
  /** True while a change of the timer waits for the server, so a second one does not start. */
  private changing = false;
  private readonly notify: (message: string, error?: boolean) => void;

  constructor(notify: (message: string, error?: boolean) => void) {
    this.notify = notify;
    this.chip = button(null, { class: "timer-chip", press: () => this.open() });
    this.strip = button(null, { class: "timer-strip", press: () => this.open() });
    this.dialog = sheet(
      "timer-sheet",
      "Pomodoro timer",
      this.sheetBody,
      button("Close", { class: "button text", press: () => this.dialog.close() }),
    );
    document.body.appendChild(this.dialog);
    window.setInterval(() => this.draw(), SECOND_MS);
    this.draw();
  }

  /** Reads the timer of the vault again. */
  async refresh(): Promise<void> {
    try {
      this.take(await getTimer());
    } catch {
      // The view shows the error of the server. The timer keeps its last answer.
    }
  }

  /** Starts a work session on a task, or on nothing. */
  async startWork(ref?: string): Promise<void> {
    await this.change(() => startWork(ref), "start");
  }

  /**
   * Sends a change of the timer and says what happened. The server answers
   * with the short lines of the terminal. The app writes its own message
   * from the timer before and after the change.
   */
  private async change(request: () => Promise<TimerAnswer>, kind: "start" | "stop"): Promise<void> {
    if (this.changing) {
      return;
    }
    this.changing = true;
    // The end of the phase shows as a notification, if the person allows it.
    void pwa.askForNotifications();
    const before = this.now();
    try {
      const answer = await request();
      this.take(answer);
      this.notify(message(kind, before, answer.timer));
    } catch (error) {
      this.notify(errorText(error), true);
      await this.refresh();
    } finally {
      this.changing = false;
    }
  }

  private take(answer: TimerAnswer): void {
    const before = this.answer?.timer?.started;
    this.answer = answer;
    this.answeredAt = Date.now();
    if (answer.timer?.started !== before || (answer.timer?.remaining ?? 0) > 0) {
      this.announced = false;
    }
    this.draw();
  }

  /** The timer with the seconds that remain now, from the answer and the time since it came. */
  private now(): Running | null {
    const timer = this.answer?.timer ?? null;
    if (timer === null) {
      return null;
    }
    return { timer, remaining: timer.remaining - (Date.now() - this.answeredAt) / SECOND_MS };
  }

  /** Draws the chip, the bar, the title of the page, and the sheet if it is open. */
  private draw(): void {
    const running = this.now();
    const title = document.title.replace(/^\d\d:\d\d · /, "");
    if (running === null) {
      replace(this.chip, icon("timer", 16), h("span", {}, "Pomodoro"));
      this.chip.className = "timer-chip";
      this.strip.hidden = true;
      document.title = title;
    } else {
      const { timer, remaining } = running;
      const over = remaining <= 0;
      const label = over ? `${PHASE_LABELS[timer.phase]} is over` : `${PHASE_LABELS[timer.phase]} ${clock(remaining)}`;
      replace(
        this.chip,
        icon("timer", 16),
        h("span", { class: "mono" }, over ? `${clock(remaining)} over` : clock(remaining)),
        timer.task === null ? null : h("span", { class: "timer-task" }, timer.task),
      );
      this.chip.className = `timer-chip running ${timer.phase}${over ? " over" : ""}`;
      const small = ring(36);
      small.show(partLeft(running));
      replace(
        this.strip,
        small.svg,
        h(
          "span",
          { class: "timer-strip-text" },
          h("strong", { class: "mono" }, label),
          timer.task === null ? null : h("span", { class: "timer-task" }, timer.task),
        ),
      );
      this.strip.className = `timer-strip ${timer.phase}${over ? " over" : ""}`;
      this.strip.hidden = false;
      document.title = over ? title : `${clock(remaining)} · ${title}`;
      if (over && !this.announced) {
        this.announced = true;
        void pwa.showNotification(`${PHASE_LABELS[timer.phase]} is over`, timer.task);
      }
    }
    if (this.dialog.open) {
      this.drawSheet(running);
    }
  }

  private open(): void {
    this.drawSheet(this.now());
    this.dialog.showModal();
  }

  /**
   * Draws the sheet. Each second changes only the clock and the ring.
   * `buildSheet` builds the rest again when the state of the timer changes.
   * A button then keeps the focus, and a press is not lost between two
   * seconds.
   */
  private drawSheet(running: Running | null): void {
    const over = running !== null && running.remaining <= 0;
    const timer = running?.timer ?? null;
    const state = JSON.stringify([
      timer === null ? null : [timer.phase, timer.started, timer.seconds, timer.task, over],
      this.answer?.work_today,
      this.answer?.lengths.long_break_every,
    ]);
    if (state !== this.sheetState) {
      this.sheetState = state;
      this.buildSheet(running);
    }
    if (running !== null) {
      this.sheetClock.textContent = clock(running.remaining);
      this.sheetRing.show(partLeft(running));
    }
  }

  /** Builds the sheet: the clock, the phase, the task, and the buttons that fit the state. */
  private buildSheet(running: Running | null): void {
    const focused = this.sheetBody.contains(document.activeElement);
    const every = this.answer?.lengths.long_break_every ?? 0;
    const today = this.answer?.work_today ?? 0;
    const sessions = `${today} work ${today === 1 ? "session" : "sessions"}`;
    const count = every > 0 ? `${sessions} today. A long break comes after every ${every}.` : `${sessions} today`;
    const act = (label: string, filled: boolean, request: () => Promise<TimerAnswer>, kind: "start" | "stop"): HTMLButtonElement =>
      button(label, { class: filled ? "button filled" : "button", press: () => this.change(request, kind) });
    const over = running !== null && running.remaining <= 0;
    let buttons: HTMLButtonElement[];
    if (running === null) {
      buttons = [act("Start work", true, () => startWork(), "start"), act("Start a break", false, () => startBreak(), "start")];
    } else if (over) {
      buttons = [
        running.timer.phase === "work"
          ? act("Start a break", true, () => startBreak(), "start")
          : act("Start work", true, () => startWork(), "start"),
        act(`Log ${PHASE_NOUNS[running.timer.phase]} and stop`, false, stopTimer, "stop"),
      ];
    } else {
      buttons = [act("Stop early", false, stopTimer, "stop")];
    }
    replace(
      this.sheetBody,
      h("h2", { class: "timer-sheet-title" }, "Pomodoro"),
      running === null
        ? h("div", { class: "timer-clock idle" }, h("strong", {}, "Not running"))
        : h(
            "div",
            { class: `timer-clock ${running.timer.phase}` },
            this.sheetRing.svg,
            h(
              "div",
              { class: "timer-clock-text" },
              h("span", { class: "muted" }, PHASE_LABELS[running.timer.phase]),
              this.sheetClock,
              h("span", { class: "muted" }, over ? "over" : `of ${clock(running.timer.seconds)}`),
            ),
          ),
      running?.timer.task ? h("p", { class: "timer-sheet-task" }, running.timer.task) : null,
      h("p", { class: "muted" }, count),
      h("div", { class: "button-row centered" }, buttons),
      running !== null && !over ? h("p", { class: "hint" }, "A phase stopped early is not logged.") : null,
      running === null ? h("p", { class: "hint" }, "The terminal and your other devices share this timer.") : null,
    );
    // The buttons are new, so the focus that was on one of them goes to the first.
    if (focused) {
      buttons[0]?.focus();
    }
  }
}
