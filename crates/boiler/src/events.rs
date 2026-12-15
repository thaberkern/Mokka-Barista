use mokkabarista_core::events::JobEvent;
use reqwest::Client;
use tokio::sync::mpsc;

#[derive(Clone)]
pub struct EventDispatcher {
    client: Client,
    targets: Vec<String>,
    test_sink: Option<mpsc::UnboundedSender<JobEvent>>,
}

impl EventDispatcher {
    pub fn new(ristretto_url: Option<String>, cupping_url: Option<String>) -> Self {
        let mut targets = Vec::new();
        if let Some(url) = ristretto_url {
            targets.push(format!("{}/events", url.trim_end_matches('/')));
        }
        if let Some(url) = cupping_url {
            targets.push(format!("{}/events", url.trim_end_matches('/')));
        }
        Self {
            client: Client::new(),
            targets,
            test_sink: None,
        }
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
        tokio::spawn(async move {
            for target in targets {
                let _ = client.post(&target).json(&event).send().await;
            }
        });
    }
}
