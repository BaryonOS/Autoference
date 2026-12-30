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
