// Offline C02.2 request-boundary fixture. Never import into a live Worker,
// closed ingestion, storage, training, or recommendation path. The returned
// record is an unverified declaration, not an admission result.
import { boundedBytes, need, Refusal } from "../closed/contracts.mjs";
import { parseCanonical } from "./contract.mjs";

export async function readUnverifiedPreview(request) {
  const encoding = request.headers.get("content-encoding");
  need(encoding === null || encoding.trim().toLowerCase() === "identity",
    "unsupported_preview_encoding", 415);
  const length = request.headers.get("content-length");
  let bytes;
  try {
    bytes = await boundedBytes(request);
  } catch (error) {
    if (error instanceof Refusal) throw error;
    // Do not surface arbitrary stream exceptions or request content.
    throw new Refusal("invalid_preview_body");
  }
  need(length === null || Number(length) === bytes.byteLength, "preview_length_mismatch");
  return parseCanonical(bytes);
}
