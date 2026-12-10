// U02.2 native staging failure observation only. No path, action or authority.
type Language = "en" | "nl";
const copy = {
  "en": {
    "invalid_manifest": "The model file plan is invalid. A new verified plan is needed.",
    "authorization_required": "Fresh native authorization is required. No transfer permission is established.",
    "storage_unknown": "Available storage is unknown. A new native storage check is needed.",
    "insufficient_storage": "Available space or the approved storage budget is insufficient. Review the required size and storage budget before requesting a fresh check.",
    "invalid_staging_file": "The staging file is invalid. Ownership and recovery must be verified before any further action.",
    "resume_mismatch": "The resume checkpoint does not match the retained file or plan. Safe resume has not been established.",
    "checkpoint_rejected": "The durable checkpoint was rejected. Further staging stopped; retained bytes need fresh verification.",
    "source_length_mismatch": "The received length does not match the expected file. Installation is not established.",
    "hash_mismatch": "The file digest does not match the expected content. Installation is not established.",
    "changed": "The file or staging state changed. A fresh native observation is required.",
    "cancelled": "Staging reported cancellation. Retained bytes and safe resume are not established.",
    "deadline": "The staging deadline was reached. A new native check is needed before continuing.",
    "unavailable": "Transfer failure information is unavailable or invalid. No safe next action is established."
  },
  "nl": {
    "invalid_manifest": "Het modelbestandsplan is ongeldig. Een nieuw geverifieerd plan is nodig.",
    "authorization_required": "Nieuwe native toestemming is nodig. Er is geen overdrachtstoestemming vastgesteld.",
    "storage_unknown": "De beschikbare opslagruimte is onbekend. Een nieuwe native opslagcontrole is nodig.",
    "insufficient_storage": "De beschikbare ruimte of het goedgekeurde opslagbudget is onvoldoende. Controleer de benodigde omvang en het opslagbudget voordat je een nieuwe controle aanvraagt.",
    "invalid_staging_file": "Het voorbereide bestand is ongeldig. Eigendom en herstel moeten voor een volgende actie worden geverifieerd.",
    "resume_mismatch": "Het hervattingscheckpoint komt niet overeen met het bewaarde bestand of plan. Veilig hervatten is niet vastgesteld.",
    "checkpoint_rejected": "Het duurzame checkpoint is geweigerd. De verdere voorbereiding is gestopt; bewaarde bytes moeten opnieuw worden geverifieerd.",
    "source_length_mismatch": "De ontvangen lengte wijkt af van het verwachte bestand. Installatie is niet vastgesteld.",
    "hash_mismatch": "De bestandsdigest komt niet overeen met de verwachte inhoud. Installatie is niet vastgesteld.",
    "changed": "Het bestand of de voorbereidingsstatus is gewijzigd. Een nieuwe native waarneming is nodig.",
    "cancelled": "De voorbereiding meldt annulering. Bewaarde bytes en veilig hervatten zijn niet vastgesteld.",
    "deadline": "De voorbereidingstermijn is bereikt. Een nieuwe native controle is nodig voordat je verdergaat.",
    "unavailable": "Informatie over de overdrachtsfout is niet beschikbaar of ongeldig. Er is geen veilige vervolgactie vastgesteld."
  }
} as const;
type State = keyof typeof copy.en;
function readState(raw: unknown): State {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return "unavailable";
  const record = raw as Record<string, unknown>;
  if (Object.keys(record).length !== 1 || !Object.prototype.hasOwnProperty.call(record, "state") ||
      typeof record.state !== "string" ||
      !Object.prototype.hasOwnProperty.call(copy.en, record.state)) return "unavailable";
  return record.state as State;
}
export function renderTransferFailure(root: HTMLElement, raw: unknown, language: Language): void {
  const status = document.createElement("p");
  status.setAttribute("role", "status");
  status.textContent = copy[language][readState(raw)];
  root.replaceChildren(status);
}
