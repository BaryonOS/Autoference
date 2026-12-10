# S02.2 — Desktop authority preflight and independent review boundary

**Status:** independent offline adversarial regression slice; not completed S02.2 or independent human review. Source baseline [6a6085dac59801318250c9a41ba43b7d08834bd5](https://github.com/BaryonOS/Autoference/commit/6a6085dac59801318250c9a41ba43b7d08834bd5), 2026-12-09. S02.1 is done; R05.2, M04.3, C05.2 and L04.1 remain open. No production, physical, native interactive, or privilege testing.

## Source and software boundary

The existing [Tauri configuration](https://github.com/BaryonOS/Autoference/blob/6a6085dac59801318250c9a41ba43b7d08834bd5/essential/src-tauri/tauri.conf.json), [main capability](https://github.com/BaryonOS/Autoference/blob/6a6085dac59801318250c9a41ba43b7d08834bd5/essential/src-tauri/capabilities/essential-status.json), [build manifest](https://github.com/BaryonOS/Autoference/blob/6a6085dac59801318250c9a41ba43b7d08834bd5/essential/src-tauri/build.rs), [invoke registration](https://github.com/BaryonOS/Autoference/blob/6a6085dac59801318250c9a41ba43b7d08834bd5/essential/src-tauri/src/lib.rs) and [development packaging overlay](https://github.com/BaryonOS/Autoference/blob/6a6085dac59801318250c9a41ba43b7d08834bd5/essential/src-tauri/tauri.package-dev.conf.json) declare a single main window, nine local commands and a restricted explicit content security policy. The global Tauri API is enabled; renderer code is untrusted. No generic shell, arbitrary filesystem, network, download, research upload or inference permission is in this capability. The local-model command may access explicitly inspected fixed-loopback service metadata; this is not proof of owned runtime or consent for public requests.

The [offline regression](../../tests/test_security_desktop_authority.py) checks these exact declarations together: explicit main-only scope, all three matching reviewed command lists, the CSP directive set, no other capability file, and no package overlay changing application security. Fabricated mutations test extra/unmatched registrations, wildcard/remote capabilities, duplicate keys/directives, relaxed CSP and override of application security. It deliberately refuses changed registration syntax until reviewed rather than pretending to parse arbitrary Rust. The reviewed command list is a change-detection baseline, not a forever allowlist; an authorized new IPC interface requires deliberate S/U/L/R/M review and appropriate runtime/negative evidence. No existing app source, workflow or manifest is changed.

## Independent review obligations

| Boundary | Required evidence beyond this preflight |
| --- | --- |
| Renderer / IPC | Actual target WebView behavior, restricted origins, malformed/oversized input, concurrency and reentrancy, window identity and denial of arbitrary URL/path/SQL/shell. Test actual native commands without personal data, privilege escalation or physical work. |
| Local file and runtime | Verify retained handles, model staging/atomic publication, aliases/symlinks, TOCTOU and crash recovery; independent process containment, deadlines and cleanup under separately authorized platform tests. M/R own implementation. |
| Hosted client and release | Verify actual auth, bounded wire parsing, replay/expiry/withdrawal and key pin/rotation/revocation, abuse and signed update rollback; no production credential in fixtures. C/L/P own implementation. |
| Findings and release | Independent reviewer records pinned source/artifact, scope, threat, impact and reproducible sanitized evidence, remediation or explicitly reviewed residual risk. Critical/high release blockers cannot be self-certified or closed from green CI. Issue #73 remains a separate release-risk review item. |

The fixture does not test Tauri's actual runtime enforcement, prove absence of all network access, validate packaging or satisfy S02.2. Existing independent review and release gates are unchanged. No operational authority or score/register change.
