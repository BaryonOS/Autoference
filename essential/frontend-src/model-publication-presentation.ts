// U02.2 publication recovery observation only. No operation, action, path,
// IPC, storage, model selection or readiness claim.
type Language = "en" | "nl";
const copy = {
  en: {
    source_observed: "The complete staged set was observed at its source. Publication is not recorded. A new native authorization and verification are required.",
    destination_observed: "The complete set was observed at its destination, but publication is not recorded. A new native authorization and verification are required.",
    recorded_and_observed: "Publication is recorded and matching contents were observed. Model compatibility and execution readiness are not established.",
    blocked: "Recovery is blocked because the native observation is inconclusive or conflicting. No safe recovery action is established.",
    missing: "No publication record was found. Installation and recovery status are unknown.",
    authorization_required: "Fresh native authorization is required to inspect recovery.",
    changed: "Publication state changed. A fresh native observation is needed.",
    unavailable: "Publication recovery status is unavailable or invalid.",
  },
  nl: {
    source_observed: "De volledige voorbereide modelset is waargenomen op de bronlocatie. Publicatie is niet geregistreerd. Nieuwe native toestemming en verificatie zijn nodig.",
    destination_observed: "De volledige modelset is waargenomen op de doellocatie, maar publicatie is niet geregistreerd. Nieuwe native toestemming en verificatie zijn nodig.",
    recorded_and_observed: "Publicatie is geregistreerd en overeenkomende inhoud is waargenomen. Modelcompatibiliteit en gereedheid voor uitvoering zijn niet vastgesteld.",
    blocked: "Herstel is geblokkeerd omdat de native waarneming onduidelijk of tegenstrijdig is. Er is geen veilige herstelactie vastgesteld.",
    missing: "Geen publicatierecord gevonden. De installatie- en herstelstatus zijn onbekend.",
    authorization_required: "Nieuwe native toestemming is nodig om herstel te inspecteren.",
    changed: "De publicatiestatus is gewijzigd. Een nieuwe native waarneming is nodig.",
    unavailable: "De publicatieherstelstatus is niet beschikbaar of ongeldig.",
  },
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
/** Native caller owns exact identity binding and observation freshness.
 * No recovery control is offered, even for an apparently complete set. */
export function renderPublicationRecovery(root: HTMLElement, raw: unknown, language: Language): void {
  const status = document.createElement("p");
  status.setAttribute("role", "status");
  status.textContent = copy[language][readState(raw)];
  root.replaceChildren(status);
}
