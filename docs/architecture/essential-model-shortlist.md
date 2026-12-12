# M06.1 — Cold-start catalogue hypotheses

Status: portable Rust software slice proposed for protected review. No live provider request, runtime/quality evidence, download or execution is claimed.

The existing bounded public Hub preview has five closed GGUF page scopes (general, text generation, image-to-text, speech recognition and speech synthesis); every request requires its own explicit preview/affirmation. The native app must not derive a remote request from saved preferences, local hardware or inventory. Each request remains a single HTTPS GET, limited to 32 entries and 256 KiB; no pagination, redirects, credentials or arbitrary URL. The provider can observe the network address and chosen public page. The response adds bounded model-card language/license tokens and whole-repository storage only. Raw card content, links, authors, popularity and unrelated fields are not retained; missing, malformed or oversized fields remain unknown. See [Hub model cards](https://huggingface.co/docs/hub/model-cards) and [list_models expanded properties](https://huggingface.co/docs/huggingface_hub/package_reference/hf_api). Wire behavior of the new fixed pages remains to be verified; the existing transport is not exposed through IPC.

The portable shortlist combines up to three bounded local provider inventories and one public page. Metadata from all sources is explicitly unverified. It normalizes reported task/modality, languages, format/quantization, license, local model bytes, repository bytes, and available context. Local bytes are not additional storage; entire repository bytes are not a model variant or memory estimate. Only a unique selected, revision-bound pinned manifest supplies expected artifact bytes, compared to an explicitly normalized local byte budget. Neither manifest nor provider metadata proves runtime memory, quality, rights, installation or activation. No task-specific quality is inferred from a generic generative tag. Missing language declarations are not negative evidence; separate speech recognition/synthesis are not a complete voice assistant.

The local presentation contract distinguishes plausible hypotheses, unknown/insufficient evidence, and explicitly reported mismatches; every row remains not_verified. It never selects a recommendation, authorizes a download or execution, or claims license verification. Ambiguous choices stay ambiguous; stable source/name sorting is not a ranking. The existing independent qualified advisor is unchanged. M06.2 must supply actual model identity, runtime and current resource evidence, and M06.3 must connect qualified recommendation and explanation. The user-facing rendering remains coordinated with U, not a new IPC authority in this slice.

Seven added source regression cases cover scope-bound previews, card projection, mixed local/public ambiguity, pinned artifact size semantics, unknown/no match, reported incompatibility, and invalid/duplicate/bounded input. No new dependency or lockfile. Local compilation unavailable; actual-head CI and central acceptance required.

Post-integration M06.1 projection hardening: the native shortlist also accepts public hint structs, which can be constructed outside the bounded JSON parser. Reuse the parser's revision/task/token/language/repository-size validators at this boundary before copying optional metadata. Invalid or oversized optional fields remain unknown; a malformed revision cannot identify a selected manifest. Local revision reporting requires the existing Ollama digest format rather than arbitrary nonempty metadata. These checks do not prove provider provenance or qualify a recommendation. Two focused source regression tests exercise malformed and oversized directly constructed hints and equivalent valid normalization. No remote request, new authority, dependency, shared progress change or additional acceptance point.

## Refresh and service metadata integrity

Device refresh clears the local service cards and hypotheses immediately,
including on failure. An outstanding inspection keeps its pending status and
blocks a second inspection until it finishes. Its reply cannot repopulate a
newer inventory. Only an explicit check with a valid native status can query
the fixed loopback services again. Preference edits independently invalidate
the previous shortlist.

The renderer checks provider uniqueness, response states, model limits and
reported fields before displaying cards. It rejects an available shortlist
without a responding service, mismatched identities or a summary inconsistent
with the native hypothesis counts. Invalid hypotheses confer no authority.
The browser regression uses synthetic IPC replies, including a delayed one
across failed and successful refreshes. It makes no actual service requests.
