/** One measurement. Only its final result can confirm that it stopped. */
export class ReferenceCancel {
  private state: "open" | "sent" | "early" | "closed" = "open";
  private retried = false;
  private pending = Promise.resolve();

  constructor(private readonly send: () => Promise<unknown>) {}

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
    try {
      const reply = await this.send();
      // A synchronous stop can arrive before the async start. Publication also refuses a stop,
      // but reports running=true and must not trigger a retry.
      if (!this.retried && this.state === "sent" && reply && typeof reply === "object" &&
          "running" in reply && reply.running === false &&
          "cancel_requested" in reply && reply.cancel_requested === false) this.state = "early";
    } catch {
      if (this.state === "sent") this.state = "open";
    }
  }
}
