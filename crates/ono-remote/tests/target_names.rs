//! The target names a peer advertises, and what a client keeps of them (#335, ADR-1442).
//!
//! A client mounts one provider per target the agent's `Accept` lists, and the name of each is
//! kept for the life of the process. The agent is the other party, so what it advertises is not
//! trusted to be small: a client keeps only target words, and only a bounded number of distinct
//! names, however many handshakes with however many novel names it goes through.
//!
//! Everything here runs in one test, because the names a process keeps are the process's: this
//! file is its own test binary, so filling that table here touches no other suite.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test states its preconditions directly (AGENTS.md section 16)"
)]

mod common;

use std::sync::Arc;

use async_trait::async_trait;
use common::{client_config, within};
use ono_core::ErrorCode;
use ono_pipeline::ValueStream;
use ono_protocol::{Identity, UnauthenticatedTransport};
use ono_provider_api::{
    Availability, Capability, ObjectRef, Provider, ProviderRegistry, Query, Selector,
};
use ono_remote::{AgentConfig, RemoteLink, serve_registry};
use ono_value::{ErrorValue, Schema};

/// A far-side provider that advertises whatever target names the test gives it, and answers
/// nothing: the names are the whole point.
#[derive(Debug)]
struct Advertising {
    targets: Vec<&'static str>,
}

#[async_trait]
impl Provider for Advertising {
    fn id(&self) -> &str {
        "fixture.advertising"
    }

    fn targets(&self) -> &[&str] {
        &self.targets
    }

    fn schemas(&self) -> Vec<Arc<Schema>> {
        Vec::new()
    }

    fn capabilities(&self) -> Vec<Capability> {
        Vec::new()
    }

    fn availability(&self) -> Availability {
        Availability::unavailable("this fixture only advertises names")
    }

    fn snapshot(&self, _query: &Query) -> Result<ValueStream, ErrorValue> {
        Err(ErrorValue::new(
            ErrorCode::ProviderUnavailable,
            "this fixture only advertises names",
        ))
    }

    async fn resolve(&self, _selector: &Selector) -> Result<Vec<ObjectRef>, ErrorValue> {
        Err(ErrorValue::new(
            ErrorCode::ProviderUnavailable,
            "this fixture only advertises names",
        ))
    }
}

/// Links to an agent advertising `names`, and answers the target names the client mounted.
async fn mounted_after_advertising(names: Vec<String>) -> Vec<String> {
    let targets: Vec<&'static str> = names
        .into_iter()
        .map(|name| &*Box::leak(name.into_boxed_str()))
        .collect();
    let mut registry = ProviderRegistry::new();
    registry.register(Arc::new(Advertising { targets }));
    let (near, far) = tokio::io::duplex(1 << 20);
    let config = AgentConfig::new(Arc::new(registry)).with_identity(Identity::new("remote-user"));
    tokio::spawn(async move { serve_registry(UnauthenticatedTransport::new(far), config).await });
    let link = within(RemoteLink::connect(
        UnauthenticatedTransport::new(near),
        client_config(),
    ))
    .await
    .expect("the handshake succeeds whatever names are advertised");
    let mounted = link
        .providers()
        .iter()
        .flat_map(|provider| provider.targets().iter().map(|name| (*name).to_owned()))
        .collect();
    link.hangup();
    mounted
}

#[tokio::test]
async fn should_keep_a_bounded_set_of_target_words_whatever_peers_advertise() {
    // Not a target word: too long, a space, a newline, an upper-case letter, empty. None is mounted.
    let malformed = vec![
        "a".repeat(65),
        "two words".to_owned(),
        "line\nbreak".to_owned(),
        "Process".to_owned(),
        String::new(),
        "fine-word".to_owned(),
    ];
    let mounted = mounted_after_advertising(malformed).await;
    assert_eq!(
        mounted,
        ["fine-word"],
        "only the target word among the advertised names is mounted"
    );

    // Far more novel names than any machine's vocabulary, over several handshakes.
    let mut first_seen = 0;
    for round in 0..4 {
        let names: Vec<String> = (0..500).map(|i| format!("novel-{round}-{i}")).collect();
        first_seen += mounted_after_advertising(names).await.len();
    }
    assert!(
        first_seen < 2_000,
        "a client mounted all {first_seen} novel names it was offered, so what it keeps grows \
         with whatever its peers advertise"
    );

    // Once the bound is reached, a further handshake with novel names mounts none of them …
    let fresh: Vec<String> = (0..100).map(|i| format!("fresh-{i}")).collect();
    let mounted = mounted_after_advertising(fresh).await;
    assert!(
        mounted.is_empty(),
        "more novel names were kept after the bound was reached: {mounted:?}"
    );

    // … while a name the process already holds still mounts, so targets in use keep working.
    let mounted = mounted_after_advertising(vec!["fine-word".to_owned()]).await;
    assert_eq!(
        mounted,
        ["fine-word"],
        "a name the client already held stopped mounting once the bound was reached"
    );
}
