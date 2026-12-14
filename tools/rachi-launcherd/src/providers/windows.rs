//! Open windows (`@`, and in the default mode): read from `wm.windows` of `rachi-wmd` at every query,
//! so the rows are the windows of the moment. The compositor is behind [`WindowSource`].

use std::path::PathBuf;
use std::time::Duration;

use rachi_ipc::client::Client;
use rachi_launcher_core::{Item, ItemKind, Mode, Provider, ProviderError, Query};
use rachi_wm::Window;

/// The topic of the list of windows.
const WINDOWS_TOPIC: &str = "wm.windows";
/// How long one read of `rachi-wmd` may stay silent.
const SILENCE: Duration = Duration::from_secs(2);

/// Where the list of windows comes from.
pub trait WindowSource: Send + Sync {
    fn windows(&self) -> Result<Vec<Window>, ProviderError>;
}

/// `rachi-wmd` over its socket; a new connection per read, so a restarted daemon is found again.
pub struct WmSocket {
    path: Option<PathBuf>,
}

impl WmSocket {
    pub fn new(path: Option<PathBuf>) -> Self {
        Self { path }
    }
}

impl WindowSource for WmSocket {
    fn windows(&self) -> Result<Vec<Window>, ProviderError> {
        let path = self.path.as_deref().ok_or_else(|| {
            ProviderError::Unavailable("there is no runtime directory".to_owned())
        })?;
        let unavailable = |cause: &dyn std::fmt::Display| {
            ProviderError::Unavailable(format!("{}: {cause}", path.display()))
        };
        let mut client = Client::connect(path).map_err(|cause| unavailable(&cause))?;
        client.set_silence_limit(Some(SILENCE));
        let answer = client
            .request(WINDOWS_TOPIC, serde_json::Value::Null)
            .map_err(|cause| unavailable(&cause))?;
        serde_json::from_value(answer).map_err(|cause| ProviderError::Failed(cause.to_string()))
    }
}

pub struct WindowsProvider<Source> {
    source: Source,
}

impl<Source: WindowSource> WindowsProvider<Source> {
    pub fn new(source: Source) -> Self {
        Self { source }
    }
}

fn row(window: &Window) -> Item {
    let app = window.app_id.clone().unwrap_or_default();
    let title = window
        .title
        .clone()
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| app.clone());
    Item {
        kind: ItemKind::Window,
        title,
        icon_name: app.clone(),
        subtitle: app,
        action_id: format!("window:{}", window.id.0),
    }
}

impl<Source: WindowSource> Provider for WindowsProvider<Source> {
    fn name(&self) -> &str {
        "windows"
    }

    fn modes(&self) -> &[Mode] {
        &[Mode::Default, Mode::Windows]
    }

    fn query(&self, _query: &Query) -> Result<Vec<Item>, ProviderError> {
        Ok(self.source.windows()?.iter().map(row).collect())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use rachi_wm::{Compositor, MemCompositor};

    use super::*;

    struct Mem(Arc<MemCompositor>);

    impl WindowSource for Mem {
        fn windows(&self) -> Result<Vec<Window>, ProviderError> {
            self.0
                .windows()
                .map_err(|cause| ProviderError::Failed(cause.to_string()))
        }
    }

    fn ids(provider: &WindowsProvider<Mem>) -> Vec<String> {
        provider
            .query(&Query::parse("@"))
            .unwrap()
            .into_iter()
            .map(|row| row.action_id)
            .collect()
    }

    #[test]
    fn windows_provider_follows_wm_state() {
        let mem = Arc::new(MemCompositor::new());
        let provider = WindowsProvider::new(Mem(Arc::clone(&mem)));
        assert!(ids(&provider).is_empty());
        let first = mem.spawn_window("org.example.term", "shell");
        let second = mem.spawn_window("org.example.fox", "");
        assert_eq!(
            ids(&provider),
            [
                format!("window:{}", first.0),
                format!("window:{}", second.0)
            ]
        );
        let rows = provider.query(&Query::parse("@")).unwrap();
        assert_eq!(
            (rows[0].title.as_str(), rows[0].subtitle.as_str()),
            ("shell", "org.example.term")
        );
        assert_eq!(rows[1].title, "org.example.fox");
        mem.close_window(first);
        assert_eq!(ids(&provider), [format!("window:{}", second.0)]);
    }

    #[test]
    fn a_missing_socket_makes_the_provider_unavailable() {
        let provider = WindowsProvider::new(WmSocket::new(None));
        assert!(matches!(
            provider.query(&Query::parse("@")),
            Err(ProviderError::Unavailable(_))
        ));
        let gone = WindowsProvider::new(WmSocket::new(Some(PathBuf::from(
            "/nonexistent-for-test/wm.sock",
        ))));
        assert!(matches!(
            gone.query(&Query::parse("@")),
            Err(ProviderError::Unavailable(_))
        ));
    }
}
