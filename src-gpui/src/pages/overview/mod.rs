//! Overview page: temperature and fan tiles, temperature history, cooling and
//! lighting summaries and the power modes. It only reads, through
//! [`ReadBackend`], and changes no mode.

mod cards;
mod chart;
mod data;
mod view;

use std::sync::Arc;
use std::time::Duration;

use alien_backend::ReadBackend;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Task, Window};

use self::data::{History, Reading};
use crate::backend::backend;

const POLL_INTERVAL: Duration = Duration::from_secs(5);

pub struct Page {
    backend: Arc<dyn ReadBackend>,
    /// `None` until the first read returns.
    reading: Option<Reading>,
    history: History,
    /// Dropping it stops the polling.
    polling: Task<()>,
}

impl Page {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_backend(backend(cx), cx)
    }

    fn with_backend(backend: Arc<dyn ReadBackend>, cx: &mut Context<Self>) -> Self {
        Self {
            polling: Self::poll(backend.clone(), cx),
            backend,
            reading: None,
            history: History::default(),
        }
    }

    /// Reads now and then every interval. One read at a time.
    fn poll(backend: Arc<dyn ReadBackend>, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |page, cx| {
            loop {
                let source = backend.clone();
                let reading = cx
                    .background_spawn(async move { Reading::take(source.as_ref()) })
                    .await;
                if page.update(cx, |page, cx| page.apply(reading, cx)).is_err() {
                    break;
                }
                cx.background_executor().timer(POLL_INTERVAL).await;
            }
        })
    }

    fn apply(&mut self, reading: Reading, cx: &mut Context<Self>) {
        self.history.record(&reading);
        self.reading = Some(reading);
        cx.notify();
    }

    /// Reads again at once, replacing the running poll.
    fn retry(&mut self, cx: &mut Context<Self>) {
        self.polling = Self::poll(self.backend.clone(), cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alien_backend::{MockBackend, MockScenario};
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn the_first_read_fills_the_page(cx: &mut TestAppContext) {
        let page =
            cx.new(|cx| Page::with_backend(Arc::new(MockBackend::new(MockScenario::Normal)), cx));
        page.read_with(cx, |page, _| assert!(page.reading.is_none()));

        cx.run_until_parked();

        page.read_with(cx, |page, _| {
            assert!(
                page.reading
                    .as_ref()
                    .is_some_and(|read| read.thermal.is_ok())
            );
        });
    }
}
