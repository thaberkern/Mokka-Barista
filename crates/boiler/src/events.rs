use mokkabarista_core::events::JobEvent;
use reqwest::Client;
use tokio::sync::mpsc;

use crate::storage::Storage;

#[derive(Clone)]
pub struct EventDispatcher {
    client: Client,
    targets: Vec<(&'static str, String)>,
    storage: Option<Storage>,
    test_sink: Option<mpsc::UnboundedSender<JobEvent>>,
}

impl EventDispatcher {
    pub fn new(ristretto_url: Option<String>, cupping_url: Option<String>) -> Self {
        let mut targets = Vec::new();
        if let Some(url) = ristretto_url {
            targets.push(("ristretto", format!("{}/events", url.trim_end_matches('/'))));
        }
        if let Some(url) = cupping_url {
            targets.push(("cupping", format!("{}/events", url.trim_end_matches('/'))));
        }
        Self {
            client: Client::new(),
            targets,
            storage: None,
            test_sink: None,
        }
    }

    pub fn with_storage(mut self, storage: Storage) -> Self {
        self.storage = Some(storage);
        self
    }

    pub fn with_test_sink(mut self, sink: mpsc::UnboundedSender<JobEvent>) -> Self {
        self.test_sink = Some(sink);
        self
    }

    pub fn emit(&self, event: JobEvent) {
        if let Some(ref sink) = self.test_sink {
            let _ = sink.send(event.clone());
        }
        if self.targets.is_empty() {
            return;
        }
        let client = self.client.clone();
        let targets = self.targets.clone();
        let storage = self.storage.clone();
        tokio::spawn(async move {
            for (name, target) in targets {
                match client.post(&target).json(&event).send().await {
                    Ok(resp) if resp.status().is_success() => {}
                    Ok(resp) => {
                        if let Some(ref st) = storage {
                            st.record_event_failure(
                                name,
                                &format!("HTTP {}", resp.status().as_u16()),
                            );
                        }
                    }
                    Err(e) => {
                        if let Some(ref st) = storage {
                            st.record_event_failure(name, &e.to_string());
                        }
                    }
                }
            }
        });
    }
}
