// U03.1 internal view adapter; no native commands, storage, network or logs.
// The future trusted coordinator supplies observations from a single native
// attempt. The current application only constructs the unavailable view.
type Language = "en" | "nl";
const labels = {
  en: {
    unavailable: "Local chat is not available in this build.",
    status_unknown: "Native task status is unknown. A fresh observation is required.",
    awaiting_admission: "Waiting for native admission.",
    starting: "Starting — not yet running.",
    running: "Local task running.",
    draining_cancel: "Stopping — waiting for native cleanup.",
    draining_complete: "Response ended — waiting for native cleanup.",
    draining_fault: "Task fault — waiting for native cleanup.",
    cancelled: "Task cancelled.",
    refused: "Task refused by native admission.",
    completed: "Task completed; cleanup confirmed.",
    failed: "Task failed.",
    recovery_required: "Native recovery required; no new task is safe to start.",
    cancel_pending: "Stop requested — waiting for native status.",
    cancel_failed: "Stop request failed. Try again.",
    incomplete: "The displayed response may be incomplete.",
    stop: "Stop local task",
    response: "Local response",
  },
  nl: {
    unavailable: "Lokale chat is nog niet beschikbaar in deze versie.",
    status_unknown: "Native taakstatus onbekend. Nieuwe statusinformatie is nodig.",
    awaiting_admission: "Wacht op native toelating.",
    starting: "Bezig met starten — nog niet actief.",
    running: "Lokale taak actief.",
    draining_cancel: "Bezig met stoppen — wacht op native opruiming.",
    draining_complete: "Antwoord beëindigd — wacht op native opruiming.",
    draining_fault: "Taakfout — wacht op native opruiming.",
    cancelled: "Taak geannuleerd.",
    refused: "Taak geweigerd door native toelating.",
    completed: "Taak voltooid; opruiming bevestigd.",
    failed: "Taak mislukt.",
    recovery_required: "Native herstel nodig; een nieuwe taak starten is niet veilig.",
    cancel_pending: "Stop aangevraagd — wacht op native status.",
    cancel_failed: "Stopverzoek mislukt. Probeer opnieuw.",
    incomplete: "Het weergegeven antwoord is mogelijk onvolledig.",
    stop: "Lokale taak stoppen",
    response: "Lokaal antwoord",
  },
} as const;
const phases = [
  "awaiting_admission", "starting", "running", "draining_cancel",
  "draining_complete", "draining_fault", "cancelled", "refused",
  "completed", "failed", "recovery_required",
] as const;
type Phase = typeof phases[number];
const terminal = new Set<Phase>(["cancelled", "refused", "completed", "failed", "recovery_required"]);
const stoppable = new Set<Phase>(["awaiting_admission", "starting", "running", "draining_complete"]);
// Reject delayed lower-stage presentation updates for the same attempt.
// This is not a native lifecycle validator; only native observations can
// advance the displayed status. Initial reconnect may observe any phase.
const stage: Record<Phase, number> = {
  awaiting_admission: 0, starting: 1, running: 2, draining_complete: 3,
  draining_cancel: 4, draining_fault: 5, cancelled: 6, refused: 6,
  completed: 6, failed: 6, recovery_required: 6,
};
// Presentation memory limit in UTF-16 code units, not a model/token budget.
// Drop whole chunks after the limit; never claim an altered native outcome.
const maxDisplayUnits = 1_048_576;
interface Observation {
  phase: Phase | null;
  sealed: boolean;
  finalSeen: boolean;
  endSeen: boolean;
  incomplete: boolean;
  cancelPending: boolean;
  cancelFailed: boolean;
  cancel: () => Promise<void>;
}
export class LocalChatPresentation {
  private language: Language;
  private observation: Observation | null = null;
  private readonly status: HTMLElement;
  private readonly response: HTMLElement;
  private readonly detail: HTMLElement;
  private readonly stop: HTMLButtonElement;
  private readonly text = document.createTextNode("");

  constructor(root: HTMLElement, language: Language) {
    const status = root.querySelector<HTMLElement>("[data-chat-status]");
    const response = root.querySelector<HTMLElement>("[data-chat-response]");
    const detail = root.querySelector<HTMLElement>("[data-chat-detail]");
    const stop = root.querySelector<HTMLButtonElement>("[data-chat-stop]");
    if (!status || !response || !detail || !stop) throw new Error("Missing chat presentation element");
    this.status = status;
    this.response = response;
    this.detail = detail;
    this.stop = stop;
    this.language = language;
    this.response.replaceChildren(this.text);
    this.stop.addEventListener("click", () => { void this.requestStop(); });
    this.paint();
  }

  setLanguage(language: Language): void {
    this.language = language;
    this.paint();
  }

  /** Attach view callbacks for a trusted, already correlated native attempt.
   *  This does not start a job or expose an execution API. */
  observe(cancel: () => Promise<void>): {phase: (value: unknown) => void; event: (value: unknown) => void} {
    const observation: Observation = {
      phase: null, sealed: false, finalSeen: false, endSeen: false, incomplete: false,
      cancelPending: false, cancelFailed: false, cancel,
    };
    this.observation = observation;
    this.text.data = "";
    this.paint();
    return {
      phase: value => this.applyPhase(observation, value),
      event: value => this.applyEvent(observation, value),
    };
  }

  clear(): void {
    this.observation = null;
    this.text.data = "";
    this.paint();
  }

  private applyPhase(observation: Observation, value: unknown): void {
    if (this.observation !== observation || observation.sealed) return;
    if (typeof value !== "string" || !phases.includes(value as Phase)) {
      observation.phase = null;
      observation.sealed = true;
      observation.incomplete = true;
    } else {
      const next = value as Phase;
      if (observation.phase !== null && stage[next] < stage[observation.phase]) return;
      observation.phase = next;
      observation.sealed = terminal.has(next);
      if (observation.sealed &&
          (next === "completed" ? !observation.endSeen : this.text.length > 0)) {
        observation.incomplete = true;
      }
    }
    this.paint();
  }

  private applyEvent(observation: Observation, value: unknown): void {
    if (this.observation !== observation || observation.sealed ||
        observation.phase !== "running" || observation.incomplete) return;
    if (!value || typeof value !== "object" || Array.isArray(value)) {
      observation.incomplete = true;
    } else {
      const event = value as Record<string, unknown>;
      if (event.kind === "chunk" && !observation.finalSeen &&
          typeof event.content === "string" &&
          event.content.length <= maxDisplayUnits - this.text.length) {
        this.text.appendData(event.content);
      } else if (event.kind === "final_observed" && !observation.finalSeen) {
        observation.finalSeen = true;
      } else if (event.kind === "end_marker" && observation.finalSeen && !observation.endSeen) {
        observation.endSeen = true;
      } else {
        observation.incomplete = true;
      }
    }
    // A final event or end marker never means completion or cleanup.
    this.paint();
  }

  private canStop(observation: Observation | null): observation is Observation {
    return observation !== null && observation.phase !== null && !observation.sealed &&
      stoppable.has(observation.phase) && !observation.cancelPending;
  }

  private async requestStop(): Promise<void> {
    const observation = this.observation;
    if (!this.canStop(observation)) return;
    observation.cancelPending = true;
    observation.cancelFailed = false;
    this.paint();
    try {
      await observation.cancel();
    } catch {
      if (this.observation === observation && !observation.sealed) {
        observation.cancelPending = false;
        observation.cancelFailed = true;
        this.paint();
      }
    }
    // No acknowledgement of a completed stop here. Only native phase
    // observations can establish cancellation and cleanup.
  }

  private paint(): void {
    const copy = labels[this.language];
    // The app may show another language; the response itself has no known language.
    for (const node of [this.status, this.detail, this.stop]) node.lang = this.language;
    const observation = this.observation;
    const phase = observation?.phase;
    const status = copy[phase ?? (observation?.sealed ? "status_unknown" : "unavailable")];
    if (this.status.textContent !== status) this.status.textContent = status;
    const details: string[] = [];
    if (phase && stoppable.has(phase) && observation?.cancelPending) details.push(copy.cancel_pending);
    if (phase && stoppable.has(phase) && observation?.cancelFailed) details.push(copy.cancel_failed);
    if (observation?.incomplete) details.push(copy.incomplete);
    const detail = details.join(" ");
    if (this.detail.textContent !== detail) this.detail.textContent = detail;
    this.response.hidden = this.text.length === 0;
    this.response.setAttribute("aria-label", copy.response);
    if (this.stop.textContent !== copy.stop) this.stop.textContent = copy.stop;
    this.stop.hidden = !observation;
    this.stop.disabled = !this.canStop(observation);
  }
}
