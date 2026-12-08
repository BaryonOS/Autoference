//! R06.1 external runtime integration policy: metadata is not execution proof.
//! No I/O, arbitrary endpoint, process, provider flag or activation authority.
//! The H-owned numeric-loopback inspection adapter remains the actual
//! metadata-transport and fresh native-authorization boundary.

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExternalProvider {
    Ollama,
    LmStudio,
    OpenAiCompatible,
}

impl ExternalProvider {
    /// Strict projection of the existing model inventory Provider::id values.
    /// No URLs, executable names or unknown provider identifiers.
    pub fn from_inventory_id(id: &str) -> Result<Self, ExternalRefusal> {
        match id {
            "ollama" => Ok(Self::Ollama),
            "lm_studio" => Ok(Self::LmStudio),
            "openai_compatible" => Ok(Self::OpenAiCompatible),
            _ => Err(ExternalRefusal::UnknownProvider),
        }
    }

    pub fn inventory_id(self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::LmStudio => "lm_studio",
            Self::OpenAiCompatible => "openai_compatible",
        }
    }
}

/// Classification supplied by the existing trusted selection boundary, not
/// inferred here from a hostname, provider name, metadata or renderer claim.
/// Canonical loopback is an endpoint property, not execution locality.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EndpointObservation {
    Unknown,
    CanonicalLoopback,
    RemoteOrProxied,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReportedMetadata {
    NotObserved,
    Unavailable,
    Responded,
}

/// Independent locality evidence is a future native obligation. Even the
/// positive variant is deliberately insufficient to enable execution here.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExecutionLocality {
    Unverified,
    RemoteOrProxied,
    IndependentlyVerifiedLocal,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ControlAuthority {
    ExternalOwner,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExternalObservation {
    pub provider: ExternalProvider,
    pub endpoint: EndpointObservation,
    pub metadata: ReportedMetadata,
    pub locality: ExecutionLocality,
}

impl ExternalObservation {
    /// Provider-reported metadata alone can never upgrade execution locality.
    pub fn from_metadata(
        provider: ExternalProvider,
        endpoint: EndpointObservation,
        metadata: ReportedMetadata,
    ) -> Self {
        Self {
            provider,
            endpoint,
            metadata,
            locality: if endpoint == EndpointObservation::RemoteOrProxied {
                ExecutionLocality::RemoteOrProxied
            } else {
                ExecutionLocality::Unverified
            },
        }
    }

    pub fn control_authority(&self) -> ControlAuthority {
        ControlAuthority::ExternalOwner
    }

    /// This is a conservative planning/refusal contract, never a transport
    /// token. Even a metadata decision requires a separately fresh, exact
    /// native AuthorizedLoopbackInspection; no request is sent here.
    pub fn decide(
        &self,
        affirmative: bool,
        action: &str,
        options: &[&str],
    ) -> Result<ExternalDecision, ExternalRefusal> {
        if !affirmative {
            return Err(ExternalRefusal::NotAuthorized);
        }
        let intent = match action {
            "inspect_metadata" => Intent::Metadata,
            "chat" => Intent::Chat,
            "optimize" => Intent::Optimize,
            "start" | "stop" | "kill" | "restart" | "configure" |
            "load_model" | "unload_model" | "download_model" | "delete_model" => {
                return Err(ExternalRefusal::ExternalOwnership);
            }
            _ => return Err(ExternalRefusal::UnknownAction),
        };
        // No provider options have been independently reviewed or mapped.
        // Do not retain, interpret or reflect unknown names or values.
        if !options.is_empty() {
            return Err(ExternalRefusal::UnsupportedOptions);
        }
        if self.endpoint == EndpointObservation::RemoteOrProxied
            || self.locality == ExecutionLocality::RemoteOrProxied
        {
            return Err(ExternalRefusal::RemoteOrProxied);
        }
        if self.endpoint != EndpointObservation::CanonicalLoopback {
            return Err(ExternalRefusal::UnverifiedEndpoint);
        }
        match intent {
            Intent::Metadata => Ok(ExternalDecision::RequiresFreshNativeMetadataApproval(self.provider)),
            Intent::Chat | Intent::Optimize => {
                if self.locality != ExecutionLocality::IndependentlyVerifiedLocal {
                    Err(ExternalRefusal::UnverifiedExecutionLocality)
                } else {
                    Err(ExternalRefusal::ExecutionNotImplemented)
                }
            }
        }
    }
}

enum Intent {
    Metadata,
    Chat,
    Optimize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExternalDecision {
    /// A routing hint only. The H-owned authorization and actual transport
    /// are still required; no capability, endpoint or execution grant.
    RequiresFreshNativeMetadataApproval(ExternalProvider),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExternalRefusal {
    UnknownProvider,
    NotAuthorized,
    UnknownAction,
    UnsupportedOptions,
    ExternalOwnership,
    RemoteOrProxied,
    UnverifiedEndpoint,
    UnverifiedExecutionLocality,
    ExecutionNotImplemented,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn providers() -> [ExternalProvider; 3] {
        [ExternalProvider::Ollama, ExternalProvider::LmStudio, ExternalProvider::OpenAiCompatible]
    }

    fn observed(provider: ExternalProvider) -> ExternalObservation {
        ExternalObservation::from_metadata(
            provider, EndpointObservation::CanonicalLoopback, ReportedMetadata::Responded,
        )
    }

    #[test]
    fn exact_existing_inventory_ids_only() {
        for provider in providers() {
            assert_eq!(ExternalProvider::from_inventory_id(provider.inventory_id()), Ok(provider));
        }
        for unknown in ["", "Ollama", "http://127.0.0.1:11434", "llama-server", "other"] {
            assert_eq!(ExternalProvider::from_inventory_id(unknown), Err(ExternalRefusal::UnknownProvider));
        }
    }

    #[test]
    fn metadata_never_upgrades_locality_or_control_authority() {
        for provider in providers() {
            let item = observed(provider);
            assert_eq!(item.locality, ExecutionLocality::Unverified);
            assert_eq!(item.control_authority(), ControlAuthority::ExternalOwner);
            assert_eq!(item.decide(false, "inspect_metadata", &[]), Err(ExternalRefusal::NotAuthorized));
            assert_eq!(item.decide(true, "inspect_metadata", &[]),
                Ok(ExternalDecision::RequiresFreshNativeMetadataApproval(provider)));
            for action in ["chat", "optimize"] {
                assert_eq!(item.decide(true, action, &[]), Err(ExternalRefusal::UnverifiedExecutionLocality));
            }
        }
    }

    #[test]
    fn remote_proxy_unknown_and_even_independent_locality_cannot_execute() {
        for provider in providers() {
            let mut item = observed(provider);
            item.endpoint = EndpointObservation::RemoteOrProxied;
            assert_eq!(item.decide(true, "chat", &[]), Err(ExternalRefusal::RemoteOrProxied));
            assert_eq!(item.decide(true, "inspect_metadata", &[]), Err(ExternalRefusal::RemoteOrProxied));
            item.endpoint = EndpointObservation::CanonicalLoopback;
            item.locality = ExecutionLocality::RemoteOrProxied;
            assert_eq!(item.decide(true, "optimize", &[]), Err(ExternalRefusal::RemoteOrProxied));
            item.endpoint = EndpointObservation::Unknown;
            item.locality = ExecutionLocality::IndependentlyVerifiedLocal;
            assert_eq!(item.decide(true, "chat", &[]), Err(ExternalRefusal::UnverifiedEndpoint));
            item.endpoint = EndpointObservation::CanonicalLoopback;
            assert_eq!(item.decide(true, "chat", &[]), Err(ExternalRefusal::ExecutionNotImplemented));
            assert_eq!(item.decide(true, "optimize", &[]), Err(ExternalRefusal::ExecutionNotImplemented));
        }
    }

    #[test]
    fn all_external_mutation_and_unknown_options_are_refused() {
        for provider in providers() {
            let mut item = observed(provider);
            item.locality = ExecutionLocality::IndependentlyVerifiedLocal;
            for action in ["start", "stop", "kill", "restart", "configure",
                "load_model", "unload_model", "download_model", "delete_model"] {
                assert_eq!(item.decide(true, action, &[]), Err(ExternalRefusal::ExternalOwnership));
            }
            assert_eq!(item.decide(true, "shell", &[]), Err(ExternalRefusal::UnknownAction));
            for action in ["inspect_metadata", "chat", "optimize"] {
                assert_eq!(item.decide(true, action, &["--unknown"]), Err(ExternalRefusal::UnsupportedOptions));
                assert_eq!(item.decide(true, action, &["temperature"]), Err(ExternalRefusal::UnsupportedOptions));
            }
        }
    }
}
