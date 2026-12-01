//! Presentation and explicit user consent for the core's application updater.
use crate::{
    app::Keyforge,
    components::{caption, disclosure},
    editor_controls::CloseAction,
};
use gpui::{prelude::*, *};
use gpui_component::{
    ActiveTheme, Disableable, WindowExt,
    button::{Button, ButtonVariants},
    text::{TextView, TextViewStyle},
};
use keyforge_core::{
    Command, Destination,
    updates::{State, VERSION},
};

impl Keyforge {
    pub(crate) fn update_locks_editor(&self) -> bool {
        matches!(
            self.core.updates.state(),
            State::Installing { .. } | State::Ready { .. }
        )
    }
    fn request_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.has_active_dialog(cx)
            || self.core.updates.busy()
            || self.core.updates.offer().is_none()
        {
            return;
        }
        self.close_action = CloseAction::InstallUpdate;
        if self.request_close(window, cx) {
            let action = std::mem::take(&mut self.close_action);
            self.complete_close(action, window, cx);
        }
    }
    pub(crate) fn update_notice(&self, cx: &mut Context<Self>) -> Option<Div> {
        let offer = self.core.update_notification()?;
        if self.dismissed_update.as_deref() == Some(&offer.version) {
            return None;
        }
        Some(
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_4()
                .py_2()
                .bg(cx.theme().secondary)
                .border_b_1()
                .border_color(cx.theme().border)
                .child(format!("Keyforge v{} is available", offer.version))
                .child(div().flex_1())
                .child(
                    Button::new("review-app-update")
                        .label("View update")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.command(Command::Navigate(Destination::Settings), window, cx);
                        })),
                )
                .child(
                    Button::new("defer-app-update")
                        .ghost()
                        .label("Later")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.dismissed_update =
                                this.core.updates.offer().map(|offer| offer.version.clone());
                            cx.notify();
                        })),
                ),
        )
    }
    pub(crate) fn update_panel(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let state = self.core.updates.state();
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_3()
            .mt_4()
            .p_4()
            .border_1()
            .border_color(cx.theme().border)
            .rounded_lg()
            .child(caption("APPLICATION UPDATES", cx))
            .child(format!("Keyforge v{VERSION}"));
        let message = match state {
            State::Idle => "Check GitHub Releases for a newer stable version.".into(),
            State::Checking => "Checking for updates…".into(),
            State::Current => "Keyforge is up to date.".into(),
            State::Available(offer) => format!(
                "Version {} is available. Your configuration and preferences stay on this device.",
                offer.version
            ),
            State::Installing { offer, percent } => format!(
                "Updating to {}{}… Keep Keyforge open until it restarts.",
                offer.version,
                percent.map(|p| format!(" · {p}%")).unwrap_or_default()
            ),
            State::Ready {
                error: Some(error), ..
            } => error.clone(),
            State::Ready { version, .. } => format!("Version {version} installed. Restarting…"),
            State::Failed { message, .. } => message.clone(),
        };
        panel = panel.child(
            div()
                .text_size(px(13.))
                .text_color(cx.theme().muted_foreground)
                .child(message),
        );
        if let Some(offer) = self.core.updates.offer() {
            if !offer.notes.is_empty() {
                panel = panel.child(
                    disclosure(
                        "app-update-notes",
                        "Release notes",
                        self.update_notes_expanded,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.update_notes_expanded = !this.update_notes_expanded;
                        cx.notify();
                    })),
                );
            }
            if self.update_notes_expanded && !offer.notes.is_empty() {
                panel = panel.child(
                    div()
                        .id("app-release-notes")
                        .h(px(180.))
                        .text_size(px(13.))
                        .child(
                            TextView::markdown(
                                "app-release-notes-text",
                                offer.notes.clone(),
                                window,
                                cx,
                            )
                            .style(TextViewStyle::default().paragraph_gap(rems(0.3)))
                            .selectable(true)
                            .scrollable(true),
                        ),
                );
            }
            panel = panel.child(
                Button::new("install-app-update")
                    .primary()
                    .label("Update and restart")
                    .disabled(!keyforge_core::updates::INSTALL_SUPPORTED)
                    .on_click(cx.listener(|this, _, window, cx| this.request_update(window, cx))),
            );
            if !keyforge_core::updates::INSTALL_SUPPORTED {
                panel = panel.child("Development builds can check for updates. Install a packaged release to update in place.");
            }
        }
        if matches!(state, State::Ready { error: Some(_), .. }) {
            panel = panel.child(
                Button::new("retry-update-restart")
                    .label("Restart Keyforge")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.core.updates.restart();
                        cx.notify();
                    })),
            );
        } else if !self.update_locks_editor() {
            panel = panel.child(
                Button::new("check-app-updates")
                    .label("Check for updates")
                    .disabled(self.core.updates.busy())
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.core.updates.check(false);
                        this.schedule_poll(window, cx);
                        cx.notify();
                    })),
            );
        }
        panel
    }
    pub(crate) fn present_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !keyforge_core::updates::INSTALL_SUPPORTED
            || self.closing_prompt
            || self.closing_storage
            || self.core.connection.busy
            || self.core.build.status.active()
            || self.core.build_environment.busy()
            || window.has_active_dialog(cx)
        {
            return;
        }
        let Some(offer) = self.core.update_notification().cloned() else {
            return;
        };
        if self.dismissed_update.as_deref() == Some(&offer.version) {
            return;
        }
        // Show this version once per session. Later/Escape/close retain the offer.
        self.dismissed_update = Some(offer.version.clone());
        let changes = compact_changelog(&offer.notes);
        let view = cx.entity().downgrade();
        let later_focus = cx.focus_handle().tab_stop(false);
        let dialog_focus = later_focus.clone();
        window.open_dialog(cx, move |dialog, window, cx| {
            let view = view.clone();
            let install_view = view.clone();
            let focus = later_focus.clone();
            let title = format!("Keyforge v{} is available", offer.version);
            let detail = format!("You are using Keyforge v{VERSION}.");
            crate::components::confirmation(
                dialog,
                crate::components::Confirmation {
                    title: &title,
                    detail: &detail,
                    confirm: "Install",
                    cancel: "Install later",
                    destructive: false,
                },
                cx,
            )
            .when(!changes.is_empty(), |dialog| {
                dialog.child(
                    div()
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("What's new in version {}:", offer.version)),
                )
            })
            .when(!changes.is_empty(), |dialog| {
                dialog.child(
                    div()
                        .id("update-changelog")
                        .max_h(px(180.))
                        .overflow_y_scroll()
                        .text_size(px(13.))
                        .child(
                            TextView::markdown(
                                "update-changelog-text",
                                changes.clone(),
                                window,
                                cx,
                            )
                            .style(TextViewStyle::default().paragraph_gap(rems(0.3)))
                            .selectable(true),
                        ),
                )
            })
            .footer(move |ok, cancel, window, cx| {
                let skip_view = view.clone();
                vec![
                    crate::components::confirmation_actions(focus.clone(), |_, _| {})
                        .w_full()
                        .child(
                            Button::new("skip-update-version")
                                .with_variant(gpui_component::button::ButtonVariant::Secondary)
                                .label("Skip this version")
                                .on_click(move |_, window, cx| {
                                    let skipped = skip_view
                                        .update(cx, |this, cx| {
                                            this.command(
                                                Command::SkipApplicationUpdate,
                                                window,
                                                cx,
                                            );
                                            this.core.update_notification().is_none()
                                        })
                                        .unwrap_or(false);
                                    if skipped {
                                        window.close_dialog(cx);
                                    }
                                }),
                        )
                        .child(cancel(window, cx))
                        .child(ok(window, cx)),
                ]
            })
            .on_ok(move |_, window, cx| {
                let view = install_view.clone();
                window.defer(cx, move |window, cx| {
                    let _ = view.update(cx, |this, cx| this.request_update(window, cx));
                });
                true
            })
        });
        window.on_next_frame(move |window, _| dialog_focus.focus(window));
    }
}

/// Prepare a short release-note list when an offer is presented, not while rendering.
fn compact_changelog(source: &str) -> String {
    let mut changes: Vec<String> = Vec::new();
    let mut fenced = false;
    for line in source.lines() {
        let text = line.trim();
        if text.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            continue;
        }
        if let Some(item) = text
            .strip_prefix("- ")
            .or_else(|| text.strip_prefix("* "))
            .or_else(|| text.strip_prefix("+ "))
        {
            if changes.len() == 5 {
                break;
            }
            changes.push(format!("- {item}"));
        } else if line.starts_with(char::is_whitespace)
            && !text.is_empty()
            && let Some(item) = changes.last_mut()
        {
            item.push(' ');
            item.push_str(text);
        }
    }
    changes.join("\n")
}
