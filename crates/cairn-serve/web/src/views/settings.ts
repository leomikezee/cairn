// The settings of this browser: the look, the install of the app, the
// notifications, and the server. The settings of the vault are in
// cairn.toml, and the settings of the server are in its config file, so
// this page only shows them.

import { h, replace } from "../dom";
import * as pwa from "../pwa";
import { lookChoosers } from "../shell";
import { type Context, group, heading } from "./common";

/** The install of the app, as far as this browser allows it. */
function installPart(): HTMLElement {
  if (pwa.installed()) {
    return h("p", {}, "Cairn runs as an installed app.");
  }
  if (pwa.canInstall()) {
    return h(
      "div",
      { class: "stack" },
      h("p", {}, "Install Cairn to open it from the home screen or the dock, in its own window."),
      h("button", { type: "button", class: "button filled", onclick: () => void pwa.install() }, "Install app"),
    );
  }
  if (!pwa.secure()) {
    return h(
      "p",
      { class: "muted" },
      "A browser installs an app only from HTTPS or from localhost. Reach cairn serve through a VPN or a reverse proxy that adds HTTPS, and open that address.",
    );
  }
  return h(
    "p",
    { class: "muted" },
    "Use the menu of the browser to install Cairn. In Safari on iOS, press Share, then Add to Home Screen.",
  );
}

/** The notifications at the end of a pomodoro phase. */
function notificationPart(ctx: Context): HTMLElement {
  const permission = pwa.notificationPermission();
  const texts: Record<typeof permission, string> = {
    granted: "Cairn shows a notification at the end of each pomodoro phase.",
    denied: "This browser blocks the notifications of Cairn. Allow them in the settings of the site.",
    default: "Cairn can show a notification at the end of each pomodoro phase.",
    none: "This browser has no notifications. An installed app on a phone may have them.",
  };
  return h(
    "div",
    { class: "stack" },
    h("p", {}, texts[permission]),
    permission === "default"
      ? h(
          "button",
          {
            type: "button",
            class: "button",
            onclick: async () => {
              await pwa.askForNotifications();
              ctx.refresh();
            },
          },
          "Allow notifications",
        )
      : null,
  );
}

export async function settingsView(ctx: Context): Promise<void> {
  const status = ctx.status;
  replace(
    ctx.shell.main,
    h(
      "div",
      { class: "settings" },
      heading("Settings"),
      group("Look of this browser", lookChoosers()),
      group("App", installPart()),
      group("Notifications", notificationPart(ctx)),
      group(
        "Server",
        h(
          "dl",
          { class: "fields" },
          h("dt", {}, "Vault"),
          h("dd", { class: "mono" }, status.vault),
          h("dt", {}, "Version"),
          h("dd", { class: "mono" }, status.version),
          h("dt", {}, "Today"),
          h("dd", { class: "mono" }, ctx.settings.today),
        ),
        h(
          "p",
          { class: "muted" },
          "The vault settings are in cairn.toml in the vault. The address, the token, and the default look are in the [serve] table of the config file on the computer that runs cairn serve.",
        ),
      ),
      status.login
        ? group(
            "This browser",
            h(
              "form",
              { method: "post", action: "/logout" },
              h("button", { type: "submit", class: "button" }, "Log out of this browser"),
            ),
          )
        : null,
    ),
  );
}
