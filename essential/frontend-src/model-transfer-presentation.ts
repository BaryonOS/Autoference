// U02.2 read-only, artifact-level journal presentation. No native command,
// selected model, transfer authority, live worker state or persistent storage.
type Language = "en" | "nl";
const text = {
  en: {
    pending: "A durable staging checkpoint exists. This does not show a running transfer or establish safe resume.",
    verified_bytes: "The journal records verified artifact bytes. Installation and current file integrity are not established.",
    discarded: "The staging record was discarded. Files may still remain; no deletion is established.",
    missing: "No staging record for this artifact. Transfer and file state are unknown.",
    authorization_required: "Fresh native authorization is required to inspect recovery.",
    changed: "Staging state changed. Fresh native status is needed.",
    unavailable: "Staging status is unavailable or invalid.",
    durable: "Durable staged artifact bytes",
    expected: "Expected artifact bytes",
    checkpoint: "Durable artifact checkpoint (not live transfer progress)",
  },
  nl: {
    pending: "Er is een duurzaam opslagcheckpoint. Dit bewijst geen actieve overdracht of veilig hervatten.",
    verified_bytes: "Het journaal vermeldt geverifieerde bestandsbytes. Installatie en actuele bestandsintegriteit zijn niet vastgesteld.",
    discarded: "Het opslagrecord is verworpen. Bestanden kunnen nog aanwezig zijn; verwijdering is niet vastgesteld.",
    missing: "Geen opslagrecord voor dit bestand. De overdrachts- en bestandsstatus zijn onbekend.",
    authorization_required: "Nieuwe native toestemming is nodig om herstel te inspecteren.",
    changed: "De opslagstatus is gewijzigd. Nieuwe native statusinformatie is nodig.",
    unavailable: "De opslagstatus is niet beschikbaar of ongeldig.",
    durable: "Duurzaam opgeslagen bestandsbytes",
    expected: "Verwachte bestandsbytes",
    checkpoint: "Duurzaam bestandscheckpoint (geen live overdrachtsvoortgang)",
  },
} as const;
type State = "pending" | "verified_bytes" | "discarded" | "missing" |
  "authorization_required" | "changed" | "unavailable";
type Report = {state: State; durable?: bigint; expected?: bigint};
const maxBytes = 9223372036854775807n;
const bytes = (value: unknown): bigint | null => {
  if (typeof value !== "string" || !/^(0|[1-9][0-9]{0,18})$/.test(value)) return null;
  const n = BigInt(value);
  return n <= maxBytes ? n : null;
};
function readReport(raw: unknown): Report {
  const unknown: Report = {state: "unavailable"};
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return unknown;
  const row = raw as Record<string, unknown>;
  const keys = Object.keys(row);
  if (row.state === "pending" || row.state === "verified_bytes") {
    if (keys.length !== 3 || !keys.includes("state") ||
        !keys.includes("durable_bytes") || !keys.includes("expected_bytes")) return unknown;
    const durable = bytes(row.durable_bytes);
    const expected = bytes(row.expected_bytes);
    if (durable === null || expected === null || expected === 0n ||
        (row.state === "pending" ? durable >= expected : durable !== expected)) return unknown;
    return {state: row.state, durable, expected};
  }
  if (keys.length === 1 && keys[0] === "state" &&
      (row.state === "discarded" || row.state === "missing" ||
       row.state === "authorization_required" || row.state === "changed" || row.state === "unavailable")) {
    return {state: row.state};
  }
  return unknown;
}

/** Render only the latest caller-supplied native record; the caller owns
 *  exact artifact binding and freshness. No actions are offered here. */
export function renderTransferRecord(root: HTMLElement, raw: unknown, language: Language): void {
  const report = readReport(raw);
  const copy = text[language];
  const status = document.createElement("p");
  status.setAttribute("role", "status");
  status.textContent = copy[report.state];
  root.replaceChildren(status);
  if (report.durable === undefined || report.expected === undefined) return;
  const format = new Intl.NumberFormat(language);
  const details = document.createElement("dl");
  for (const [label, value] of [[copy.durable, report.durable], [copy.expected, report.expected]] as const) {
    const term = document.createElement("dt");
    term.textContent = label;
    const description = document.createElement("dd");
    description.textContent = format.format(value);
    details.append(term, description);
  }
  root.append(details);
  if (report.state === "pending") {
    const progress = document.createElement("progress");
    progress.max = 100;
    progress.value = Number(report.durable * 100n / report.expected);
    progress.setAttribute("aria-label", copy.checkpoint);
    root.append(progress);
  }
}
