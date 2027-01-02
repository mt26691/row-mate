//! Tells a screen reader that a run has ended in a tab that the person does not see.

use super::marks::Mark;
use crate::strings::tabs as text;
use gpui_kit::{
    Context, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Task, TestSupportExt, Window,
    component::live_region::LiveRegion, div,
};
use std::time::Duration;

/// Between two sentences. What happens meanwhile becomes one.
const QUIET: Duration = Duration::from_secs(5);

#[derive(Default)]
pub struct News {
    waiting: Vec<(SharedString, Mark, String)>,
    /// The sentence that stands there, and its number: a region whose id is new is read, also if the words are the same.
    told: Option<(usize, SharedString)>,
    number: usize,
    quiet: Option<Task<()>>,
}

impl News {
    pub fn tell(&mut self, name: SharedString, mark: Mark, how: String, cx: &mut Context<Self>) {
        self.waiting.push((name, mark, how));
        if self.quiet.is_none() {
            self.speak(cx);
        }
    }

    fn speak(&mut self, cx: &mut Context<Self>) {
        let all = std::mem::take(&mut self.waiting);
        let count = |mark| all.iter().filter(|(_, one, _)| *one == mark).count();
        let words = match &all[..] {
            [] => None,
            [(name, _, how)] => Some(text::ended(name, how)),
            _ => Some(text::ended_together(
                count(Mark::Done),
                count(Mark::Failed),
                count(Mark::NoAnswer),
            )),
        };
        self.quiet = words.is_some().then(|| {
            cx.spawn(async move |news, cx| {
                cx.background_executor().timer(QUIET).await;
                // The only error is that the window is gone.
                let _ = news.update(cx, Self::speak);
            })
        });
        self.number += 1;
        self.told = words.map(|words| (self.number, words.into()));
        cx.notify();
    }
}

impl Render for News {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let told = self.told.clone().map(|(number, words)| {
            div()
                .id("tabs-announced")
                .aria_label(words.clone())
                .test_support()
                .child(LiveRegion::new(("tabs-announced", number), words))
        });
        div().absolute().size_0().overflow_hidden().children(told)
    }
}
