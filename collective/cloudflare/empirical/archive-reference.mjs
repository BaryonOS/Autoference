// Prospective production-role namespace only. A key is not admission or authority.
// Do not import from the deployed deny-all Worker or the closed fixture service.
import {isDigest,need} from "../closed/contracts.mjs";

const kinds = Object.freeze(["evidence","dataset","model","manifest"]);

export function archiveObjectKey(kind,digest) {
  need(kinds.includes(kind),"unknown_archive_kind");
  need(isDigest(digest)&&digest.length===64,"invalid_archive_digest");
  return `empirical-v1/${kind}/${digest}`;
}
