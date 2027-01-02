import {copyResults} from "./messages.js";

/** One measurement. Only its final result can confirm that it stopped. */
export class ReferenceCancel {
  private state: "open" | "sent" | "early" | "closed" = "open";
  private retried = false;
  private pending = Promise.resolve();

  private attempt = 0;
  private timer?: ReturnType<typeof setTimeout>;

  constructor(private readonly send: () => Promise<unknown>,
    private readonly notice?: (result: "unconfirmed" | "refused") => void) {}

  get requested(): boolean { return this.state !== "open"; }

  request(): void {
    if (!this.requested) this.pending = this.stop();
  }

  /** Allow progress checks while waiting for the measurement to start. */
  poll(): boolean {
    return this.state === "sent" || this.state === "closed";
  }

  started(): void {
    if (this.state === "early") {
      this.retried = true;
      this.pending = this.stop();
    }
  }

  /** Allow a short reply to drain. The run ID isolates any later reply. */
  finish(): Promise<void> {
    const draining = this.state === "sent";
    this.state = "closed";
    clearTimeout(this.timer);
    if (!draining) return Promise.resolve();
    return new Promise(resolve => {
      const timer = setTimeout(resolve, 1000);
      this.pending.then(() => {
        clearTimeout(timer);
        resolve();
      });
    });
  }

  private async stop(): Promise<void> {
    this.state = "sent";
    const attempt = ++this.attempt;
    // The run ID isolates measurements. The attempt also isolates explicit retries
    // within this run, including a late reply after a lost acknowledgement.
    const active = () => this.state !== "closed" && attempt === this.attempt;
    const unconfirmed = () => {
      if (!active()) return;
      clearTimeout(this.timer);
      this.attempt++;
      this.state = "open";
      this.notice?.("unconfirmed");
    };
    clearTimeout(this.timer);
    this.timer = setTimeout(unconfirmed, 3000);
    let reply: unknown;
    try {
      reply = await this.send();
    } catch {
      return unconfirmed();
    }
    if (!active()) return;
    if (!reply || typeof reply !== "object" || !("running" in reply) || typeof reply.running !== "boolean" ||
        !("cancel_requested" in reply) || typeof reply.cancel_requested !== "boolean" ||
        (!reply.running && reply.cancel_requested)) return unconfirmed();
    // A synchronous stop can arrive before the async start. Keep the timeout
    // until progress confirms startup, then send the one existing early retry.
    if (!this.retried && !reply.running) {
      this.state = "early";
      return;
    }
    clearTimeout(this.timer);
    if (!reply.cancel_requested) this.notice?.("refused");
  }
}

/** Only the transient correlation ID survives a reload in this window. */
export function parseRunId(raw: string | null): number[] | null {
  if (!raw || raw.length > 23) return null;
  try {
    const id: unknown = JSON.parse(raw);
    return Array.isArray(id) && id.length === 2 &&
      id.every(n => Number.isInteger(n) && n >= 0 && n <= 0xffffffff) ? id : null;
  } catch { return null; }
}

export function recoveryState(reply: unknown): "unknown" | "ended" | "other" | "stopping" | "finishing" | "measuring" {
  if (!reply || typeof reply !== "object" || !("schema" in reply) || reply.schema !== "essential-reference-progress-v1" ||
      !("running" in reply) || typeof reply.running !== "boolean" ||
      !("matches_run" in reply) || typeof reply.matches_run !== "boolean" ||
      !("can_stop" in reply) || typeof reply.can_stop !== "boolean" ||
      !("cancel_requested" in reply) || typeof reply.cancel_requested !== "boolean") return "unknown";
  if (!reply.matches_run) {
    if (reply.can_stop || reply.cancel_requested) return "unknown";
    return reply.running ? "other" : "ended";
  }
  if (!reply.running || (reply.can_stop && reply.cancel_requested)) return "unknown";
  return reply.can_stop ? "measuring" : reply.cancel_requested ? "stopping" : "finishing";
}

// Return a focus target only. Opening a chooser still takes a separate user action.
export function missingInputControl(reason: unknown): "inspect-gguf" | "trust-runtime" | null {
  if (reason === "reference_model_not_selected") return "inspect-gguf";
  if (reason === "reference_runtime_not_selected") return "trust-runtime";
  return null;
}

// Navigation only. Native code rechecks the folder, runtime and model at use.
export function measurementStep(folderRefused: boolean, runtimeSelected: boolean) {
  if (folderRefused) return {control: "runtime-folder-choose", label: "gguf_go_folder"};
  if (!runtimeSelected) return {control: "trust-runtime", label: "gguf_go_runtime"};
  return {control: "reference-limit", label: "gguf_go_measurement"};
}

export function ggufFailure(reason: unknown): string {
  // The native copy dialog already reported the outcome, including any failure.
  if (reason === "copy_result_shown") return "";
  if (typeof reason === "string" && copyResults.includes(reason)) return reason;
  return typeof reason === "string" && ["cancelled","timeout","split","invalid","location","checksum","mismatch"].includes(reason)
    ? "gguf_" + reason : reason === "inspection_busy" ? "inspection_busy" : "unavailable";
}
