//! Below the tree: what the rows cannot say. There is one thing at a time, the most urgent one.

use super::{
    Tree,
    message::{Act, Button},
    rows::{Branch, What},
};
use crate::{
    commands::schema::CONTEXT,
    errors::foreign,
    strings::{form::Words, removing, schema as text},
    tabs::ago,
    theme::{self, tokens},
};
use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement, IntoElement, ParentElement, Role,
    SharedString, StatefulInteractiveElement, Styled, Task, TestSupportExt,
    component::{ActiveTheme, v_flex},
    div,
    prelude::FluentBuilder,
    px, relative,
};
use std::time::Duration;
use tandem_core::{Removal, Workspace};

/// Mostly nobody is asked, and words that are gone at once only disturb.
const SAYS_SO_AFTER: Duration = Duration::from_millis(300);

/// Whether a source is removed. The system has a question of its own then, and it can come up without saying why.
#[derive(Default)]
pub(super) enum Going {
    #[default]
    Nothing,
    Waits {
        _for: Task<()>,
    },
    Says,
}

#[derive(Default)]
pub(super) struct Foot {
    pub title: Option<SharedString>,
    pub text: Vec<SharedString>,
    /// A statement to copy.
    pub code: Option<SharedString>,
    pub buttons: Vec<Button>,
}

impl Foot {
    fn new((title, then): Words) -> Self {
        Self {
            title: Some(title.into()),
            text: vec![then.into()],
            ..Self::default()
        }
    }
}

impl Tree {
    pub(super) fn follow_removals(&mut self, cx: &mut Context<Self>) {
        let goes = is_something_going(self.desk.read(cx).workspace());
        match self.going {
            _ if !goes => self.going = Going::Nothing,
            Going::Nothing => {
                let patience = cx.background_executor().timer(SAYS_SO_AFTER);
                self.going = Going::Waits {
                    _for: cx.spawn(async move |tree, cx| {
                        patience.await;
                        // The only error is that the window is gone.
                        let _ = tree.update(cx, |tree, cx| {
                            tree.going = Going::Says;
                            tree.tell(removing::keychain_may_ask(), false, cx);
                        });
                    }),
                };
            }
            Going::Waits { .. } | Going::Says => {}
        }
    }

    pub(super) fn foot(&self) -> Option<Foot> {
        if let Going::Says = self.going {
            return Some(Foot {
                text: vec![removing::keychain_may_ask().into()],
                ..Foot::default()
            });
        }
        if let Some(foot) = self.foot_of_groups() {
            return Some(foot);
        }
        if self.is_filtering() {
            return self.foot_of_filter();
        }
        let selected = self.selected.and_then(|at| self.rows.get(at));
        if let Some(What::Schema(schema)) = selected.map(|row| &row.what)
            && let Some(no_access) = &schema.no_access
        {
            let name = foreign::name(&schema.name);
            let words = text::no_access(
                &foreign::name(&no_access.role),
                &name,
                &foreign::name(&no_access.owner),
            );
            let remedy = SharedString::from((*no_access.remedy).clone());
            return Some(Foot {
                code: Some(remedy.clone()),
                buttons: vec![Button::new(
                    if self.has_copied() {
                        text::COPIED
                    } else {
                        text::COPY
                    },
                    Act::Copy(remedy),
                )],
                ..Foot::new(words)
            });
        }
        let branch = selected.and_then(|row| self.branch_of(row));
        if let Some(branch) = branch.filter(|branch| branch.is_lost()) {
            return Some(lost(branch, selected.and_then(|row| row.schema())));
        }
        let nothing = self.turned.is_empty()
            && !self.has_run
            && self.branches.iter().all(Branch::was_never_opened);
        nothing.then(|| Foot {
            text: vec![text::NOTHING_CONNECTS.into()],
            ..Foot::default()
        })
    }

    pub(super) fn draw_foot(&self, foot: &Foot, cx: &Context<Self>) -> AnyElement {
        let palette = theme::palette(cx);
        let title = foot.title.iter().map(|title| format!("{title}."));
        let words = foot.text.iter().chain(&foot.code).map(ToString::to_string);
        let says: Vec<_> = title.chain(words).collect();
        v_flex()
            .id("schema-foot")
            // For the keys of what its button does.
            .key_context(CONTEXT)
            .role(Role::Note)
            .aria_label(says.join(" "))
            .test_support()
            .flex_none()
            .max_h(relative(0.5))
            .overflow_y_scroll()
            .items_start()
            .gap(px(4.))
            .pt(px(9.))
            .px(px(12.))
            .pb(px(10.))
            .border_t_1()
            .border_color(palette.line)
            .bg(palette.canvas)
            .text_size(tokens::size::BODY)
            .line_height(relative(tokens::line::UI))
            .children(foot.title.clone().map(|title| {
                div()
                    .w_full()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title)
            }))
            .children(foot.text.iter().map(|words| {
                div()
                    .w_full()
                    .text_color(palette.text_2)
                    .child(words.clone())
            }))
            .children(foot.code.clone().map(|code| {
                div()
                    .w_full()
                    .px(px(8.))
                    .py(px(5.))
                    .rounded(tokens::radius::CONTROL)
                    .bg(palette.hover)
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_size(tokens::size::META)
                    .child(code)
            }))
            .when(!foot.buttons.is_empty(), |element| {
                let buttons = self.draw_buttons("schema-foot", &foot.buttons, cx);
                element.child(div().mt(px(4.)).children(buttons))
            })
            .into_any_element()
    }
}

fn is_something_going(workspace: &Workspace) -> bool {
    let readable = workspace.sources().map(|source| source.id);
    let others = workspace.unreadable_sources().iter().map(|one| one.id);
    let mut all = readable.chain(others);
    all.any(|source| workspace.removal(source) == Some(Removal::UnderWay))
}

fn lost(branch: &Branch, schema: Option<&str>) -> Foot {
    let view = &branch.view;
    let of_schema = schema.and_then(|schema| view.contents.get(schema)?.known.as_ref());
    let at = of_schema.map(|known| known.at);
    let at = at.or(view.schemas.known.as_ref().map(|known| known.at));
    let name = foreign::name(&branch.source.name);
    let again = Act::ReadAll(vec![branch.source.clone()]);
    Foot {
        buttons: vec![Button::new(text::CONNECT_AGAIN, again)],
        ..Foot::new(text::lost(&name, at.map(ago).unwrap_or_default()))
    }
}
