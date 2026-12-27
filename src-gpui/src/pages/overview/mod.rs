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
use gpui_kit::{Context, Subscription, Task, Window};

use self::data::{History, Reading};
use crate::backend::backend;
use crate::components::reveal::Reveal;

const POLL_INTERVAL: Duration = Duration::from_secs(5);

pub struct Page {
    backend: Arc<dyn ReadBackend>,
    /// `None` until the first read returns.
    reading: Option<Reading>,
    history: History,
    reveal: Reveal,
    /// Dropping it stops the polling.
    polling: Task<()>,
    _visibility: Subscription,
}

impl Page {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::with_backend(backend(cx), window, cx)
    }

    fn with_backend(
        backend: Arc<dyn ReadBackend>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let visibility = cx.observe_window_visibility(window, |page, visibility, _, cx| {
            page.set_visible(visibility.is_visible(), cx)
        });
        Self {
            _visibility: visibility,
            polling: Self::poll(backend.clone(), cx),
            backend,
            reading: None,
            history: History::default(),
            reveal: Reveal::default(),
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

    /// Nothing is read while the window is hidden or minimised. This app only
    /// reads, so it holds no manual mode that would need watching.
    fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        if visible {
            self.retry(cx);
        } else {
            self.polling = Task::ready(());
        }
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
    use gpui_kit::{Entity, TestAppContext, VisualTestContext, px, size};
    /// Past the tiles, the chart and the two summary cards.
    const TAB_STOPS_TO_THE_POWER_MODES: usize = 16;

    fn page(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(cx);
        });
        cx.add_window_view(|window, cx| {
            let backend = Arc::new(MockBackend::new(MockScenario::Normal));
            Page::with_backend(backend, window, cx)
        })
    }

    fn samples(page: &Page) -> usize {
        page.history.slots[0].series.known().len()
    }

    #[gpui_kit::test]
    fn the_first_read_fills_the_page(cx: &mut TestAppContext) {
        let (page, cx) = page(cx);

        cx.run_until_parked();

        page.read_with(cx, |page, _| {
            assert!(
                page.reading
                    .as_ref()
                    .is_some_and(|read| read.thermal.is_ok())
            );
        });
    }

    #[gpui_kit::test]
    fn a_hidden_window_is_not_read(cx: &mut TestAppContext) {
        let (page, cx) = page(cx);
        cx.run_until_parked();

        page.update(cx, |page, cx| page.set_visible(false, cx));
        cx.executor().advance_clock(POLL_INTERVAL * 3);
        cx.run_until_parked();
        page.read_with(cx, |page, _| assert_eq!(samples(page), 1));

        page.update(cx, |page, cx| page.set_visible(true, cx));
        cx.run_until_parked();
        page.read_with(cx, |page, _| assert_eq!(samples(page), 2));
    }

    #[gpui_kit::test]
    fn tabbing_to_a_control_below_the_fold_scrolls_it_into_view(cx: &mut TestAppContext) {
        let (page, cx) = page(cx);
        cx.simulate_resize(size(px(1024.), px(528.)));
        cx.run_until_parked();

        for _ in 0..TAB_STOPS_TO_THE_POWER_MODES {
            // A key press makes the next focus change a keyboard one.
            cx.simulate_keystrokes("a");
            cx.update(|window, cx| window.focus_next(cx));
            cx.run_until_parked();
        }

        page.read_with(cx, |page, _| {
            assert!(page.reveal.scroll.offset().y < px(0.));
        });
    }
}
