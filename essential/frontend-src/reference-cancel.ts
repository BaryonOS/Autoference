/** One measurement. Only its final result can confirm that it stopped. */
export class ReferenceCancel {
  private state: "open" | "sent" | "early" | "closed" = "open";
  private pending = Promise.resolve();

  constructor(private readonly send: () => Promise<unknown>) {}

  get requested(): boolean { return this.state !== "open"; }

  request(): void {
    if (!this.requested) this.pending = this.stop();
  }

  /** Reuse the progress tick. True suppresses progress during cancellation or after completion. */
  poll(): boolean {
    if (this.state === "early") this.pending = this.stop();
    return this.requested;
  }

  /** A delayed stop must never reach the next measurement. */
  finish(): Promise<void> {
    this.state = "closed";
    return this.pending;
  }

  private async stop(): Promise<void> {
    this.state = "sent";
    try {
      const reply = await this.send();
      // A synchronous stop can arrive before the async start. Publication also refuses a stop,
      // but reports running=true and must not trigger a retry.
      if (this.state === "sent" && reply && typeof reply === "object" &&
          "running" in reply && reply.running === false &&
          "cancel_requested" in reply && reply.cancel_requested === false) this.state = "early";
    } catch {
      if (this.state === "sent") this.state = "open";
    }
  }
}
