# R06.1 — external runtime authority boundary (first portable slice)

Status covers the portable policy and explicit Linux metadata inspection.
Provider execution, physical compatibility and production acceptance remain open.

## Linux desktop selection

The Local AI page can request a native dialog for a single endpoint. Only the
language flag crosses from the main WebView. The user chooses a provider and
types a numeric socket address in GTK. The dialog shows the fixed GET paths
and warns about forwarding. Cancel is the default. Consent applies once to
that provider and address. The dialog accepts only canonical `127.0.0.1:port`
or `[::1]:port` with a nonzero port. It never accepts a URL or credentials.

The shared inspection permit covers the dialog and blocking worker. The
worker consumes the existing one-use selection after the external metadata
policy check. It uses the same provider parser, saved-needs shortlist and
negative authority flags as default discovery. A selected response must
contain one service. It cannot replace a default scan in flight. Refresh
invalidates pending results. A new check clears the earlier list and
shortlist. A selected snapshot expires in the active view after 30 seconds.
The address is neither saved nor returned to the WebView.

The isolated keyboard test serves a generated OpenAI-compatible model list
on one owned ephemeral IPv4 loopback listener. It requires one approved
metadata request without credentials. Default refusal and an invalid path
must produce no request. This is software evidence only. A loopback service
can itself forward requests.

## Portable policy and original evidence

Ollama, LM Studio and generic local OpenAI-compatible inventory remain H-owned read-only metadata adapters. The R-side portable policy strictly projects their existing canonical Provider::id values (ollama, lm_studio, openai_compatible), without introducing another transport, URL parser, endpoint scanner or dependency. The trusted native adapter supplies an observational endpoint classification; a canonical loopback address does not establish actual local execution, backend/model identity or authority to manage an external process. Provider metadata never upgrades locality or control authority. The classification is not trusted proof and no decision can grant execution.

An explicitly affirmative metadata intent can return only a routing hint requiring fresh exact native AuthorizedLoopbackInspection. The existing H adapter retains its one-use numeric-loopback authorization, fixed bounded no-proxy/no-redirect transport, stale-state invalidation and privacy boundaries. This policy does not send requests, accept arbitrary addresses or replace those checks. Known remote/proxied or unverified endpoints refuse. No option is currently reviewed/mapped. Chat and optimization always abstain: even an independently verified local observation cannot enable an unimplemented adapter. External start, stop, kill, restart, configuration and model mutation all refuse; never terminate, change, load or unload a process/model owned by another application.

The policy has no data transmission, credentials, renderer authority, persistent identifiers, prompts, arbitrary process control or OS-wide policy enforcement. R06.2 requires actual reviewed adapters and authorized physical evidence separately. The user may continue using existing external applications independently; no restrictions or participation enforcement are introduced.

R01.1 #64 is merged; expanded Rust CodeQL merge-group SARIF publication failed after temporary ref deletion, so fresh scan reconciliation remains open. H05.1 #58 merged the initial approved custom loopback metadata slice, but its own handover explicitly leaves trusted custom model roots/runtime paths and UI binding outstanding. The existing decentralized workflow permits this separately reviewed non-actuating policy/fixture slice before full integration; neither prerequisite is declared accepted here. No shared register edit or score change. Coordinate future H/R integration through trusted native contracts; avoid duplicating endpoint validation or adding a model crate dependency to portable core.

Four synthetic tests cover exact provider IDs, fresh affirmative intent, metadata-only non-upgrade, remote/proxy and unknown locality refusal, even independently asserted local evidence lacking implementation, unknown options and all listed external mutations. No physical or live provider call, no local Rust toolchain; exact-head CI required.
