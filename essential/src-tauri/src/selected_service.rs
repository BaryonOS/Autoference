//! Native approval for one metadata inspection. No endpoint enters IPC.
use autoference_core::runtime::external::{
    EndpointObservation, ExternalDecision, ExternalObservation, ExternalProvider, ReportedMetadata,
};
use autoference_models::{custom_discovery::AuthorizedLoopbackInspection, Provider};
use gtk::{prelude::*, ComboBoxText, Dialog, DialogFlags, ResponseType};
use serde_json::Value;
use std::net::SocketAddr;

const SERVICES: [(Provider, &str); 3] = [
    (
        Provider::OpenAiCompatible,
        "OpenAI-compatible  ·  GET /v1/models",
    ),
    (Provider::Ollama, "Ollama  ·  GET /api/tags + /api/ps"),
    (Provider::LmStudio, "LM Studio  ·  GET /api/v1/models"),
];

fn selection(provider: Provider, text: &str) -> Option<AuthorizedLoopbackInspection> {
    let endpoint: SocketAddr = text.parse().ok()?;
    if endpoint.to_string() != text {
        return None;
    }
    let approved = AuthorizedLoopbackInspection::from_selection(true, provider, endpoint).ok()?;
    let external = ExternalProvider::from_inventory_id(provider.id()).ok()?;
    let intent = ExternalObservation::from_metadata(
        external,
        EndpointObservation::CanonicalLoopback,
        ReportedMetadata::NotObserved,
    );
    match intent.decide(true, "inspect_metadata", &[]).ok()? {
        ExternalDecision::RequiresFreshNativeMetadataApproval(id) if id == external => {
            Some(approved)
        }
        _ => None,
    }
}

pub(super) async fn choose(
    parent: &gtk::ApplicationWindow,
    app: tauri::AppHandle,
    dutch: bool,
    permit: super::InspectionPermit,
) -> Result<Value, &'static str> {
    let dialog = Dialog::with_buttons(
        Some(if dutch {
            "Lokale dienst controleren"
        } else {
            "Check one local service"
        }),
        Some(parent),
        DialogFlags::MODAL | DialogFlags::DESTROY_WITH_PARENT,
        &[
            (
                if dutch { "Annuleren" } else { "Cancel" },
                ResponseType::Cancel,
            ),
            (
                if dutch {
                    "Metadata opvragen"
                } else {
                    "Request metadata"
                },
                ResponseType::Accept,
            ),
        ],
    );
    let area = dialog.content_area();
    area.set_border_width(16);
    area.set_spacing(10);
    let list = ComboBoxText::new();
    for (_, name) in SERVICES {
        list.append_text(name);
    }
    list.set_active(Some(0));
    let service = gtk::Label::with_mnemonic(if dutch {
        "_Dienst en HTTP-verzoeken"
    } else {
        "_Service and HTTP requests"
    });
    service.set_mnemonic_widget(Some(&list));
    area.add(&service);
    area.add(&list);
    let prompt = gtk::Label::with_mnemonic(if dutch {
        "Exact _adres met poort op 127.0.0.1 of [::1]\nDe dienst kan verzoeken doorsturen. Gebruik alleen een vertrouwde dienst."
    } else {
        "Exact _address and port on 127.0.0.1 or [::1]\nServices can forward requests. Only use a service you trust."
    });
    let entry = gtk::Entry::new();
    entry.set_width_chars(32);
    // Leave room beyond every canonical endpoint so a truncated paste cannot match.
    entry.set_max_length(64);
    entry.set_truncate_multiline(false);
    entry.set_placeholder_text(Some("127.0.0.1:8080"));
    entry.set_activates_default(true);
    prompt.set_mnemonic_widget(Some(&entry));
    area.add(&prompt);
    area.add(&entry);
    area.show_all();
    dialog.set_default_response(ResponseType::Cancel);
    entry.grab_focus();
    let accepted = dialog.run_future().await == ResponseType::Accept;
    let provider = list
        .active()
        .and_then(|i| SERVICES.get(i as usize).map(|p| p.0));
    let text = entry.text();
    entry.set_text("");
    dialog.hide();
    dialog.close();
    if !accepted {
        return Err("cancelled");
    }
    let approved = provider
        .and_then(|p| selection(p, &text))
        .ok_or("endpoint")?;
    tauri::async_runtime::spawn_blocking(move || {
        let _permit = permit;
        let observation = approved.inspect();
        let report = observation.current().ok_or("timeout")?;
        Ok(super::model_report(
            &app,
            std::slice::from_ref(report),
            "selected_loopback_metadata",
        ))
    })
    .await
    .map_err(|_| "inspection_unavailable")?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_loopback_spelling_only_and_no_requests_during_validation() {
        for (provider, _) in SERVICES {
            for text in ["127.0.0.1:8080", "[::1]:65535"] {
                assert!(selection(provider, text).is_some());
            }
            for text in [
                "",
                "127.0.0.1:0",
                "[::1]:0",
                "127.0.0.1:65536",
                "127.0.0.2:80",
                "localhost:8080",
                "http://127.0.0.1:80",
                "192.0.2.1:8080",
                "127.0.0.1:8080/path",
                "127.0.0.1:00080",
                "[::1%1]:80",
                "[::ffff:127.0.0.1]:80",
                "127.0.0.1:80\n",
                "127.0.0.1:80@localhost",
                "127.0.0.1:80?query",
            ] {
                assert!(selection(provider, text).is_none());
            }
        }
    }
}
