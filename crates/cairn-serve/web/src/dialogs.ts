// The sheets of the app: a dialog over the page, a form in a sheet, and the
// question before a delete.

import { busy, button, errorText, h, replace, type Child } from "./dom";

/**
 * Builds a sheet, a dialog that opens over the page. A press outside the
 * sheet closes it, as Esc does.
 */
export function sheet(kind: string, label: string, ...children: (Child | Child[])[]): HTMLDialogElement {
  const dialog = h("dialog", { class: `sheet ${kind}`, "aria-label": label }, ...children);
  dialog.addEventListener("click", (event: MouseEvent) => {
    // The backdrop belongs to the dialog, so a press on it has the dialog
    // as its target and a place outside the box of the dialog.
    const box = dialog.getBoundingClientRect();
    const inside =
      event.clientX >= box.left &&
      event.clientX <= box.right &&
      event.clientY >= box.top &&
      event.clientY <= box.bottom;
    if (event.target === dialog && !inside) {
      dialog.close();
    }
  });
  return dialog;
}

/** Opens a sheet that is made for one use. The sheet leaves the page when it closes. */
export function openSheet(dialog: HTMLDialogElement): void {
  dialog.addEventListener("close", () => dialog.remove());
  document.body.appendChild(dialog);
  dialog.showModal();
  dialog.querySelector<HTMLElement>("input")?.focus();
}

/** A field of a form with its name above it and an optional line of help below it. */
export function field(label: string, control: HTMLElement, hint: string | null = null): HTMLElement {
  return h(
    "label",
    { class: "stack-field" },
    h("span", { class: "label" }, label),
    control,
    hint === null ? null : h("span", { class: "hint" }, hint),
  );
}

export interface FormOptions {
  title: string;
  fields: Node[];
  /** The text of the button that sends the form, such as `Create`. */
  submitLabel: string;
  /**
   * Sends the form. The sheet closes after it. An error shows in the form
   * and the sheet stays open, because a message under the open sheet would
   * be hidden.
   */
  submit: () => Promise<void>;
}

/** Builds a sheet with a form: a title, the fields, Cancel, and the button that sends it. */
export function formDialog(options: FormOptions): HTMLDialogElement {
  const problem = h("p", { class: "error", role: "alert" });
  const form: HTMLFormElement = h(
    "form",
    {
      class: "stack",
      onsubmit: (event: SubmitEvent) => {
        event.preventDefault();
        void busy(form, async () => {
          try {
            await options.submit();
            dialog.close();
          } catch (error) {
            replace(problem, errorText(error));
          }
        });
      },
    },
    h("h2", {}, options.title),
    problem,
    options.fields,
    h(
      "div",
      { class: "button-row" },
      button("Cancel", { class: "button text", press: () => dialog.close() }),
      button(options.submitLabel, { type: "submit", class: "button filled" }),
    ),
  );
  const dialog = sheet("form-sheet", options.title, form);
  return dialog;
}

/**
 * Asks before something is deleted. The question takes the place of the
 * buttons that opened it, and `cancel` puts them back.
 */
export function confirmDelete(
  label: string,
  question: string,
  remove: () => Promise<unknown>,
  cancel: () => void,
): HTMLElement {
  const confirm = button("Delete", { class: "button danger", icon: "trash", press: remove });
  queueMicrotask(() => confirm.focus());
  return h(
    "div",
    { class: "confirm", role: "group", "aria-label": label },
    h("p", {}, question),
    h("div", { class: "button-row" }, button("Cancel", { class: "button text", press: cancel }), confirm),
  );
}
