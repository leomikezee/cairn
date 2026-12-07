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
import { errorText, h, icon, replace } from "./dom";
import * as pwa from "./pwa";

/**
 * The message after a change of the timer, from the timer before the change
 * and the seconds that remained then. A phase that ran to its end is logged
 * when the next one starts or when it stops; a phase stopped early is not.
 */
function message(kind: "start" | "stop", before: TimerView | null, remaining: number | null, after: TimerView | null): string {
  const finished = before !== null && remaining !== null && remaining <= 0;
  const logged = finished ? `Logged the ${PHASE_NOUNS[before.phase]}. ` : "";
  if (kind === "start" && after !== null) {
    const started = `${PHASE_LABELS[after.phase]} started, ${clock(after.seconds)}`;
    return `${logged}${after.task === null ? started : `${started}: ${after.task}`}`;
  }
  if (before === null) {
    return "No timer was running.";
  }
  return finished
    ? logged.trim()
    : `Stopped the ${PHASE_NOUNS[before.phase]} early. It is not logged.`;
}

const SECOND_MS = 1000;
const MINUTE = 60;

const PHASE_LABELS: Record<TimerView["phase"], string> = {
  work: "Work",
  "short-break": "Short break",
  "long-break": "Long break",
};

/** The phases as a sentence names them, such as `Logged the work session.` */
const PHASE_NOUNS: Record<TimerView["phase"], string> = {
  work: "work session",
  "short-break": "short break",
  "long-break": "long break",
};

/** Returns seconds as `MM:SS`. A negative number gives the same text as the positive one. */
export function clock(seconds: number): string {
  const all = Math.abs(Math.round(seconds));
  const minutes = Math.floor(all / MINUTE);
  return `${String(minutes).padStart(2, "0")}:${String(all % MINUTE).padStart(2, "0")}`;
}

export class Timer {
  /** The chip of the top bar. */
  readonly chip: HTMLElement;
  /** The bar above the tabs of a phone. It shows only while a timer runs. */
  readonly strip: HTMLElement;
  private readonly sheet: HTMLDialogElement;
  private readonly sheetBody: HTMLElement;
  private answer: TimerAnswer | null = null;
  /** The time of the answer, by the clock of the browser. */
  private answeredAt = 0;
  /** True after the end of the phase was announced, so it is announced once. */
  private announced = false;
  /** True while a change of the timer waits for the server. */
  private pending = false;
  private readonly notify: (message: string, error?: boolean) => void;

  constructor(notify: (message: string, error?: boolean) => void) {
    this.notify = notify;
    this.chip = h("button", { type: "button", class: "timer-chip", onclick: () => this.open() });
    this.strip = h("button", { type: "button", class: "timer-strip", onclick: () => this.open() });
    this.sheetBody = h("div", { class: "timer-sheet-body" });
    this.sheet = h(
      "dialog",
      { class: "sheet timer-sheet", "aria-label": "Pomodoro timer" },
      this.sheetBody,
      h("button", { type: "button", class: "button text", onclick: () => this.sheet.close() }, "Close"),
    );
    this.sheet.addEventListener("click", (event) => {
      if (event.target === this.sheet) {
        this.sheet.close();
      }
    });
    document.body.appendChild(this.sheet);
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
   * with the short lines of the terminal; the app writes its own message
   * from the timer before and after the change.
   */
  private async change(request: () => Promise<TimerAnswer>, kind: "start" | "stop"): Promise<void> {
    if (this.pending) {
      return;
    }
    askForNotifications();
    const before = this.answer?.timer ?? null;
    const remaining = this.remaining();
    this.pending = true;
    this.draw();
    try {
      const answer = await request();
      this.pending = false;
      this.take(answer);
      this.notify(message(kind, before, remaining, answer.timer));
    } catch (error) {
      this.pending = false;
      this.notify(errorText(error), true);
      await this.refresh();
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

  /** The seconds that remain now, from the answer and the time since it came. */
  private remaining(): number | null {
    const timer = this.answer?.timer;
    if (timer === undefined || timer === null) {
      return null;
    }
    return timer.remaining - (Date.now() - this.answeredAt) / SECOND_MS;
  }

  /** Draws the chip, the bar, the title of the page, and the sheet if it is open. */
  private draw(): void {
    const timer = this.answer?.timer ?? null;
    const remaining = this.remaining();
    const title = document.title.replace(/^\d\d:\d\d · /, "");
    if (timer === null || remaining === null) {
      replace(this.chip, icon("timer", 16), h("span", {}, "Pomodoro"));
      this.chip.className = "timer-chip";
      this.strip.hidden = true;
      document.title = title;
    } else {
      const over = remaining <= 0;
      const label = over ? `${PHASE_LABELS[timer.phase]} is over` : `${PHASE_LABELS[timer.phase]} ${clock(remaining)}`;
      replace(
        this.chip,
        icon("timer", 16),
        h("span", { class: "mono" }, over ? `${clock(remaining)} over` : clock(remaining)),
        timer.task === null ? null : h("span", { class: "timer-task" }, timer.task),
      );
      this.chip.className = `timer-chip running ${timer.phase}${over ? " over" : ""}`;
      replace(
        this.strip,
        ring(timer, remaining, 36),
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
        announce(`${PHASE_LABELS[timer.phase]} is over`, timer.task);
      }
    }
    if (this.sheet.open) {
      this.drawSheet();
    }
  }

  private open(): void {
    this.drawSheet();
    this.sheet.showModal();
  }

  /** The sheet: the clock, the phase, the task, and the buttons that fit the state. */
  private drawSheet(): void {
    const answer = this.answer;
    const timer = answer?.timer ?? null;
    const remaining = this.remaining();
    const every = answer?.lengths.long_break_every ?? 0;
    const today = answer?.work_today ?? 0;
    const sessions = `${today} work ${today === 1 ? "session" : "sessions"}`;
    const count = every > 0 ? `${sessions} today. A long break comes after every ${every}.` : `${sessions} today`;
    // The sheet is drawn again each second, so a button that waits for the
    // server is drawn disabled until the answer comes.
    const button = (label: string, filled: boolean, request: () => Promise<TimerAnswer>, kind: "start" | "stop"): HTMLElement =>
      h(
        "button",
        {
          type: "button",
          class: filled ? "button filled" : "button",
          disabled: this.pending,
          "aria-busy": this.pending ? "true" : null,
          onclick: () => void this.change(request, kind),
        },
        label,
      );
    const buttons: HTMLElement[] = [];
    if (timer === null || remaining === null) {
      buttons.push(button("Start work", true, () => startWork(), "start"), button("Start a break", false, () => startBreak(), "start"));
    } else if (remaining <= 0) {
      buttons.push(
        timer.phase === "work"
          ? button("Start a break", true, () => startBreak(), "start")
          : button("Start work", true, () => startWork(), "start"),
        button(`Log ${PHASE_NOUNS[timer.phase]} and stop`, false, stopTimer, "stop"),
      );
    } else {
      buttons.push(button("Stop early", false, stopTimer, "stop"));
    }
    replace(
      this.sheetBody,
      h("h2", { class: "timer-sheet-title" }, "Pomodoro"),
      timer === null || remaining === null
        ? h("div", { class: "timer-clock idle" }, h("strong", {}, "Not running"))
        : h(
            "div",
            { class: `timer-clock ${timer.phase}` },
            ring(timer, remaining, 200),
            h(
              "div",
              { class: "timer-clock-text" },
              h("span", { class: "muted" }, PHASE_LABELS[timer.phase]),
              h("strong", { class: "mono" }, clock(remaining)),
              h("span", { class: "muted" }, remaining <= 0 ? "over" : `of ${clock(timer.seconds)}`),
            ),
          ),
      timer?.task ? h("p", { class: "timer-sheet-task" }, timer.task) : null,
      h("p", { class: "muted" }, count),
      h("div", { class: "button-row centered" }, buttons),
      remaining !== null && remaining > 0
        ? h("p", { class: "hint" }, "A phase stopped early is not logged.")
        : null,
      timer === null ? h("p", { class: "hint" }, "The terminal and your other devices share this timer.") : null,
    );
  }
}

const SVG = "http://www.w3.org/2000/svg";

/** A ring that shows how much of the phase remains. */
function ring(timer: TimerView, remaining: number, size: number): SVGSVGElement {
  const stroke = Math.max(3, Math.round(size / 18));
  const radius = (size - stroke) / 2;
  const length = 2 * Math.PI * radius;
  const part = Math.min(Math.max(remaining / timer.seconds, 0), 1);
  const svg = document.createElementNS(SVG, "svg");
  svg.setAttribute("width", String(size));
  svg.setAttribute("height", String(size));
  svg.setAttribute("viewBox", `0 0 ${size} ${size}`);
  svg.setAttribute("aria-hidden", "true");
  svg.setAttribute("class", "ring");
  const circle = (kind: string, dash: number): SVGCircleElement => {
    const element = document.createElementNS(SVG, "circle");
    element.setAttribute("cx", String(size / 2));
    element.setAttribute("cy", String(size / 2));
    element.setAttribute("r", String(radius));
    element.setAttribute("fill", "none");
    element.setAttribute("stroke-width", String(stroke));
    element.setAttribute("stroke-linecap", "round");
    element.setAttribute("class", kind);
    element.setAttribute("stroke-dasharray", `${dash} ${length}`);
    element.setAttribute("transform", `rotate(-90 ${size / 2} ${size / 2})`);
    return element;
  };
  svg.appendChild(circle("ring-track", length));
  svg.appendChild(circle("ring-fill", length * part));
  return svg;
}


/** Asks once for the permission to show a notification at the end of a phase. */
function askForNotifications(): void {
  void pwa.askForNotifications();
}

/** Shows a notification of the system, if the person allowed it. */
function announce(title: string, task: string | null): void {
  void pwa.showNotification(title, task);
}
