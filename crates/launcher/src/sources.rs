//! Lookups that need a key: through the linked Depot when its owner set the
//! key there, else with the person's own from the system keyring. What they
//! find is saved on this computer like any other metadata, so the library
//! keeps it when neither is reachable.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use patina_core::sources::{DepotSources, Service, SourceAnswer, SourceRequest};
use patina_metadata::MetadataError;
use patina_metadata::source::{Keys, Source, ask_direct};

use crate::depot::DepotClient;
use crate::error::{CommandResult, ErrorCode};
use crate::secrets;
use crate::state::AppState;

/// How long the Depot's list of services is trusted.
const KNOWN_FOR: Duration = Duration::from_secs(10 * 60);
/// After a Depot did not answer, it is asked again this much later.
const RETRY_AFTER: Duration = Duration::from_secs(60);

/// What each Depot can look up, by address, and until when that holds.
static KNOWN: LazyLock<Mutex<HashMap<String, (Instant, DepotSources)>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

pub struct Sources {
    http: reqwest::Client,
    keys: Keys,
    depot: Option<(DepotClient, DepotSources)>,
}

/// The linked Depot and what it can look up; `None` without a Depot.
async fn depot(state: &AppState) -> CommandResult<Option<(DepotClient, DepotSources)>> {
    let link = match crate::depot::link_details(&state.pool, &state.profile_id()).await {
        Ok(link) => link,
        Err(error) if error.code == ErrorCode::NotLinked => return Ok(None),
        Err(error) => return Err(error),
    };
    let client = DepotClient::new(&link.url, &link.key, link.fingerprint.as_deref())?;
    let known = KNOWN
        .lock()
        .expect("sources lock is never poisoned")
        .get(&link.url)
        .filter(|(until, _)| Instant::now() < *until)
        .map(|(_, sources)| *sources);
    if let Some(sources) = known {
        return Ok(Some((client, sources)));
    }
    let (sources, lasts) = match client.sources().await {
        Ok(sources) => (sources, KNOWN_FOR),
        // A Depot from before this had no such list.
        Err(error) if error.code == ErrorCode::NotFound => (DepotSources::default(), KNOWN_FOR),
        Err(error) => {
            tracing::info!(%error, "the Depot did not say what it can look up");
            (DepotSources::default(), RETRY_AFTER)
        }
    };
    KNOWN
        .lock()
        .expect("sources lock is never poisoned")
        .insert(link.url, (Instant::now() + lasts, sources));
    Ok(Some((client, sources)))
}

/// Asks the Depot for its list again at the next lookup.
pub fn forget_depots() {
    KNOWN
        .lock()
        .expect("sources lock is never poisoned")
        .clear();
}

fn answer_to_result(answer: SourceAnswer) -> patina_metadata::Result<String> {
    match answer {
        SourceAnswer::Found { body } => Ok(body),
        SourceAnswer::NotFound => Err(MetadataError::NotFound),
        SourceAnswer::Private => Err(MetadataError::Private),
        SourceAnswer::Refused | SourceAnswer::NotConfigured => Err(MetadataError::Unauthorized),
        SourceAnswer::Unavailable => Err(MetadataError::RateLimited),
    }
}

/// Whether the person's own key could do better than the Depot did.
fn is_worth_retrying(error: &MetadataError) -> bool {
    match error {
        MetadataError::Unauthorized
        | MetadataError::RateLimited
        | MetadataError::Network(_)
        | MetadataError::Depot(_) => true,
        MetadataError::NotFound | MetadataError::Private | MetadataError::Format(_) => false,
    }
}

impl Sources {
    pub async fn load(state: &AppState) -> CommandResult<Self> {
        let keys = tokio::task::spawn_blocking(secrets::source_keys).await?;
        let depot = depot(state).await.unwrap_or_else(|error| {
            tracing::warn!(?error, "could not use the Depot for lookups");
            None
        });
        Ok(Self {
            http: state.http.clone(),
            keys,
            depot,
        })
    }

    pub fn depot_sources(&self) -> Option<DepotSources> {
        self.depot.as_ref().map(|(_, sources)| *sources)
    }

    /// Whether anyone can look things up at `service`.
    pub fn has(&self, service: Service) -> bool {
        self.keys.has(service)
            || self
                .depot
                .as_ref()
                .is_some_and(|(_, sources)| sources.has(service))
    }
}

impl Source for Sources {
    async fn ask(&self, request: &SourceRequest) -> patina_metadata::Result<String> {
        // The Depot would refuse it anyway, and a key is not needed to know.
        if let Some(problem) = request.problem() {
            return Err(MetadataError::Format(problem.to_owned()));
        }
        let service = request.service();
        if let Some((client, sources)) = &self.depot
            && sources.has(service)
        {
            let answer = match client.lookup(request).await {
                Ok(answer) => answer_to_result(answer),
                Err(error) => Err(MetadataError::Depot(error.to_string())),
            };
            match answer {
                Err(error) if is_worth_retrying(&error) && self.keys.has(service) => {
                    tracing::info!(?service, %error, "the Depot's lookup failed, using this computer's key");
                }
                answer => return answer,
            }
        }
        ask_direct(&self.http, &self.keys, request).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_failures_of_the_depot_fall_back_to_the_own_key() {
        let retries = |answer| is_worth_retrying(&answer_to_result(answer).unwrap_err());
        assert!(retries(SourceAnswer::Refused));
        assert!(retries(SourceAnswer::Unavailable));
        assert!(!retries(SourceAnswer::NotFound));
        assert!(!retries(SourceAnswer::Private));
        assert_eq!(
            answer_to_result(SourceAnswer::Found {
                body: "[]".to_owned()
            })
            .unwrap(),
            "[]"
        );
    }
}
