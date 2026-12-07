// The entry point of the web UI. Step 1 of phase 4 only shows that the
// server answers. Later steps of phase 4 in designs/roadmap.md add the
// views.

import { getStatus } from "./api";

function show(text: string, className = ""): void {
  const status = document.getElementById("status");
  if (status === null) {
    return;
  }
  status.textContent = text;
  status.className = className;
}

async function start(): Promise<void> {
  try {
    const status = await getStatus();
    show(`Vault ${status.vault} · Cairn ${status.version}`, "muted");
  } catch (error) {
    show(error instanceof Error ? error.message : String(error), "error");
  }
}

void start();
