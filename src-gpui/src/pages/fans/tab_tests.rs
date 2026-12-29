//! Moving with Tab keeps the focused control on screen, both ways, in a short
//! window with four fans and a curve with many points.

use std::sync::Arc;

use alien_backend::{MockBackend, MockScenario};
use gpui_kit::prelude::*;
use gpui_kit::{Entity, TestAppContext, VisualTestContext, px, size};

use super::Page;
use super::draft::Command;
use crate::service::{self, Request};

/// More steps than there are controls, so that every one is visited.
const STEPS: usize = 120;
/// The page's share of a 640 px window, under the bars and one banner.
const PAGE_HEIGHT: f32 = 480.;

fn page(cx: &mut TestAppContext) -> (Entity<Page>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(cx);
        let backend = Arc::new(MockBackend::new(MockScenario::FourFans));
        crate::backend::init_with(backend, cx);
        crate::service::init(None, cx);
    });
    let mut page = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Page::new(window, cx));
        page = Some(view.clone());
        gpui_kit::component::Root::new(view, window, cx)
    });
    cx.run_until_parked();
    let Some(page) = page else {
        panic!("no page");
    };
    page.update(cx, |page, cx| page.open_custom(cx));
    cx.run_until_parked();
    (page, cx)
}

#[gpui_kit::test]
fn tab_keeps_the_focused_control_in_view_with_four_fans(cx: &mut TestAppContext) {
    let (page, cx) = page(cx);
    cx.simulate_resize(size(px(1024.), px(PAGE_HEIGHT)));
    page.update_in(cx, |page, window, cx| {
        window.activate_window();
        page.sensors_open = true;
        page.draft.set_active(0, true);
        for _ in 0..6 {
            let result = page.draft.run(Command::Insert);
            page.after_edit(result, window, cx);
        }
    });
    cx.run_until_parked();
    // A key press makes the focus changes keyboard ones.
    cx.simulate_keystrokes("a");

    let mut outside = Vec::new();
    for backwards in [false, true] {
        for step in 0..STEPS {
            // A reading turns old by the wall clock, and this run takes longer
            // than that. Read again, as the running app does, so that the page
            // does not change under the test.
            cx.update(|_, cx| service::send(Request::Refresh, cx));
            cx.run_until_parked();
            page.update(cx, |page, _| page.reveal.focused_block.set(None));
            cx.update(|window, cx| {
                if backwards {
                    window.focus_prev(cx);
                } else {
                    window.focus_next(cx);
                }
            });
            cx.run_until_parked();
            // Draw again, at the position the page scrolled to.
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();

            let (block, view) = page.update(cx, |page, _| {
                let reveal = &page.reveal;
                (reveal.focused_block.get(), reveal.scroll.bounds())
            });
            let shown = block.is_some_and(|block| {
                block.top() >= view.top() - px(1.) && block.bottom() <= view.bottom() + px(1.)
            });
            if !shown {
                outside.push((backwards, step, block, view));
            }
        }
    }
    assert!(outside.is_empty(), "{} stops: {outside:#?}", outside.len());
}
