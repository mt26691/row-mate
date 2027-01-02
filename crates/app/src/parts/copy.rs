//! A button that puts words on the clipboard and says for a moment that it has.

use super::button;
use crate::strings::errors::COPIED;
use gpui_kit::{
    App, ClipboardItem, ElementId, FocusHandle, IntoElement, RenderOnce, SharedString, Task, Window,
};
use std::time::Duration;

const SAID_FOR: Duration = Duration::from_secs(2);

#[derive(IntoElement)]
pub(crate) struct Copy {
    id: ElementId,
    label: &'static str,
    words: SharedString,
    focus: FocusHandle,
}

impl Copy {
    pub fn new(
        id: impl Into<ElementId>,
        label: &'static str,
        words: impl Into<SharedString>,
        focus: &FocusHandle,
    ) -> Self {
        Self {
            id: id.into(),
            label,
            words: words.into(),
            focus: focus.clone(),
        }
    }
}

impl RenderOnce for Copy {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let copied =
            window.use_keyed_state((self.id.clone(), "copied"), cx, |_, _| None::<Task<()>>);
        let label = match copied.read(cx) {
            Some(_) => COPIED,
            None => self.label,
        };
        let words = self.words;
        button(self.id, label)
            .track_focus(&self.focus)
            .on_click(move |_, _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(words.to_string()));
                copied.update(cx, |copied, cx| {
                    *copied = Some(cx.spawn(async move |copied, cx| {
                        cx.background_executor().timer(SAID_FOR).await;
                        // The only error is that the button is gone.
                        let _ = copied.update(cx, |copied, cx| {
                            *copied = None;
                            cx.notify();
                        });
                    }));
                    cx.notify();
                });
            })
    }
}
