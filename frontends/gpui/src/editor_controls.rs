//! GPUI control entities mirror the core's drafts; they never own documents.
use crate::app::{BindingDisplay, DefinitionControl, Keyforge};
use gpui::*;
use gpui_component::{
    WindowExt,
    input::{InputEvent, InputState},
    select::{SearchableVec, SelectEvent},
};
use keyforge_core::{Command, editor::Kind};

#[derive(Clone)]
pub(crate) enum PathAction {
    Open,
    OpenFolder,
    ExportArtifact { build: u64, name: String },
    SaveLocal { build: bool },
    LocalKeymapDirectory,
}

#[derive(Clone, Copy, Default)]
pub(crate) enum CloseAction {
    #[default]
    Quit,
    InstallUpdate,
}

impl Keyforge {
    pub(crate) fn install_live_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._subscriptions.push(cx.subscribe_in(
            &self.layer_name_input,
            window,
            |this: &mut Self, input, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    let value = input.read(cx).value().to_string();
                    if this
                        .core
                        .layer_name_draft
                        .as_ref()
                        .is_some_and(|d| d.name != value)
                    {
                        this.command(Command::SetLayerName(value), window, cx);
                    }
                }
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.command(Command::ApplyLayerRename, window, cx);
                    if this.core.layer_name_draft.is_none() {
                        this.canvas_focus.focus(window);
                    }
                }
            },
        ));
        self._subscriptions.push(cx.subscribe_in(
            &self.repository_input,
            window,
            |this: &mut Self, input, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    let value = input.read(cx).value().to_string();
                    if this.core.connection.repository != value {
                        this.command(
                            Command::SetConnection {
                                field: "repository".into(),
                                value,
                            },
                            window,
                            cx,
                        );
                    }
                }
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.command(Command::BrowseRepository, window, cx);
                }
            },
        ));
        for (index, state) in self.repository_choices.iter().enumerate() {
            self._subscriptions.push(cx.subscribe_in(
                state,
                window,
                move |this: &mut Self, _, event, window, cx| {
                    if let SelectEvent::Confirm(Some(value)) = event {
                        let command = match index {
                            0 if this.core.connection.repository != *value => {
                                Some(Command::SetConnection {
                                    field: "repository".into(),
                                    value: value.clone(),
                                })
                            }
                            1 if this.core.connection.branch != *value => {
                                Some(Command::BrowseBranch(value.clone()))
                            }
                            2 if this.core.connection.file != *value => {
                                Some(Command::SetConnection {
                                    field: "file".into(),
                                    value: value.clone(),
                                })
                            }
                            3 if this.core.connection.workflow != *value => {
                                Some(Command::SetConnection {
                                    field: "workflow".into(),
                                    value: value.clone(),
                                })
                            }
                            _ => None,
                        };
                        if let Some(command) = command {
                            this.command(command, window, cx);
                            if index == 0 {
                                this.command(Command::BrowseRepository, window, cx);
                            }
                        }
                    }
                },
            ));
        }
    }
    pub(crate) fn sync_live_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Read-only projections refresh with the editing context, not with
        // streamed build-output frames. The core remains the state owner.
        let section = keyforge_core::live::section(self.core.destination);
        self.definition_records = section
            .and_then(|section| {
                keyforge_core::editor::entries(
                    &self.core.project,
                    section,
                    self.core.active_layer.0,
                )
                .ok()
            })
            .unwrap_or_default();
        self.definition_kind.clear();
        self.definition_bindings.clear();
        if let Some(draft) = &self.core.editor
            && section == Some(draft.section)
        {
            let document = self.core.project.zmk.as_ref();
            self.definition_kind = draft
                .node
                .as_ref()
                .and_then(|path| {
                    let document = document?;
                    let tree = document.tree().ok()?;
                    tree.find(path)?
                        .value(&document.source, "compatible")
                        .map(keyforge_core::zmk::unquote)
                })
                .unwrap_or_else(|| draft.get("behavior-type").into());
            let catalog = keyforge_core::bindings::macro_catalog(document);
            let mut bindings = std::collections::BTreeMap::new();
            for field in &draft.fields {
                if field.id != "bindings" && !field.id.starts_with("step-bindings-") {
                    continue;
                }
                let spans = keyforge_core::zmk::binding_spans(&field.value).unwrap_or_default();
                for span in &spans {
                    let source = &field.value[span.clone()];
                    bindings
                        .entry(source.to_string())
                        .or_insert_with(|| BindingDisplay {
                            summary: self.summarize_binding(source, &catalog),
                            spans: std::iter::once(0..source.len()).collect(),
                        });
                }
                bindings.insert(
                    field.value.clone(),
                    BindingDisplay {
                        summary: self.summarize_binding(&field.value, &catalog),
                        spans,
                    },
                );
            }
            self.definition_bindings = bindings;
        }

        let name = self
            .core
            .layer_name_draft
            .as_ref()
            .map(|d| d.name.as_str())
            .unwrap_or_default();
        if self.layer_name_input.read(cx).value().as_ref() != name {
            let name = name.to_string();
            self.layer_name_input
                .update(cx, |state, cx| state.set_value(name, window, cx));
        }
        let connection = &self.core.connection;
        if self.repository_input.read(cx).value().as_ref() != connection.repository {
            let value = connection.repository.clone();
            self.repository_input
                .update(cx, |state, cx| state.set_value(value, window, cx));
        }
        for (index, (mut items, value)) in [
            (
                connection.repositories.clone(),
                connection.repository.clone(),
            ),
            (connection.branches.clone(), connection.branch.clone()),
            (connection.files.clone(), connection.file.clone()),
            (
                connection
                    .workflows
                    .iter()
                    .map(|w| w.path.clone())
                    .collect(),
                connection.workflow.clone(),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            if !value.is_empty() && !items.contains(&value) {
                items.push(value.clone());
            }
            let state = &self.repository_choices[index];
            state.update(cx, |state, cx| {
                state.set_items(SearchableVec::new(items), window, cx);
                if !value.is_empty() {
                    state.set_selected_value(&value, window, cx);
                }
            });
        }
        let fields = self
            .core
            .editor
            .as_ref()
            .map(|draft| draft.fields.clone())
            .unwrap_or_default();
        self.definition_inputs
            .retain(|id, _| fields.iter().any(|field| field.id == *id));
        self.definition_choices
            .retain(|id, _| fields.iter().any(|field| field.id == *id));
        for mut field in fields {
            if self.definition_source
                && let Some(index) = field
                    .id
                    .strip_prefix("step-bindings-")
                    .and_then(|index| index.parse::<usize>().ok())
                && self.expanded_step == Some(index)
                && let Some(draft) = &self.core.editor
            {
                field.value = draft.sequence_group(index);
            }
            let choices = match &field.kind {
                Kind::Choice(values) => Some(
                    values
                        .iter()
                        .map(|value| crate::binding_controls::BindingChoice::new(value, ""))
                        .collect::<Vec<_>>(),
                ),
                Kind::Layer | Kind::Layers => Some(
                    self.core
                        .project
                        .keymap
                        .layers
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| {
                            field.kind != Kind::Layers
                                || !field
                                    .value
                                    .split_whitespace()
                                    .any(|value| value == i.to_string())
                        })
                        .map(|(i, layer)| {
                            crate::binding_controls::BindingChoice::new(i.to_string(), &layer.name)
                                .with_label(format!("{i} — {}", layer.name))
                        })
                        .collect(),
                ),
                _ => None,
            };
            if let Some(choices) = choices {
                if !self.definition_choices.contains_key(&field.id) {
                    let state = crate::binding_controls::new_choices(window, cx);
                    let id = field.id.clone();
                    let subscription =
                        cx.subscribe_in(&state, window, move |_, _, event, window, cx| {
                            if let SelectEvent::Confirm(Some(value)) = event {
                                let value = value.clone();
                                let id = id.clone();
                                cx.defer_in(window, move |this, window, cx| {
                                    if this
                                        .core
                                        .editor
                                        .as_ref()
                                        .and_then(|draft| {
                                            draft.fields.iter().find(|field| field.id == id)
                                        })
                                        .is_some_and(|field| field.kind == Kind::Layers)
                                    {
                                        if let Ok(layer) = value.parse::<usize>() {
                                            this.command(
                                                Command::ToggleEditorLayer {
                                                    field: id,
                                                    layer: keyforge_core::LayerId(layer),
                                                },
                                                window,
                                                cx,
                                            );
                                        }
                                    } else if this
                                        .core
                                        .editor
                                        .as_ref()
                                        .is_some_and(|draft| draft.get(&id) != value)
                                    {
                                        this.command(
                                            Command::SetEditorField { field: id, value },
                                            window,
                                            cx,
                                        );
                                    }
                                });
                            }
                        });
                    self.definition_choices.insert(
                        field.id.clone(),
                        DefinitionControl {
                            state,
                            _subscription: subscription,
                        },
                    );
                }
                self.definition_choices[&field.id]
                    .state
                    .update(cx, |state, cx| {
                        state.set_items(
                            crate::binding_controls::BindingOptions::new(choices),
                            window,
                            cx,
                        );
                        if field.kind == Kind::Layers {
                            state.set_selected_index(None, window, cx);
                        } else {
                            state.set_selected_value(&field.value, window, cx);
                        }
                    });
            } else {
                if !self.definition_inputs.contains_key(&field.id) {
                    let state = cx.new(|cx| InputState::new(window, cx));
                    let id = field.id.clone();
                    let subscription =
                        cx.subscribe_in(&state, window, move |this, input, event, window, cx| {
                            if matches!(event, InputEvent::Change) {
                                let value = input.read(cx).value().to_string();
                                let group = id
                                    .strip_prefix("step-bindings-")
                                    .and_then(|index| index.parse::<usize>().ok())
                                    .filter(|index| {
                                        this.definition_source && this.expanded_step == Some(*index)
                                    });
                                let current = this.core.editor.as_ref().map(|draft| {
                                    group
                                        .map(|index| draft.sequence_group(index))
                                        .unwrap_or_else(|| draft.get(&id).to_string())
                                });
                                if current.is_some_and(|current| current != value) {
                                    let command = if let Some(index) = group {
                                        Command::SetMacroExpression {
                                            index,
                                            source: value,
                                        }
                                    } else {
                                        Command::SetEditorField {
                                            field: id.clone(),
                                            value,
                                        }
                                    };
                                    this.command(command, window, cx);
                                }
                            }
                        });
                    self.definition_inputs.insert(
                        field.id.clone(),
                        DefinitionControl {
                            state,
                            _subscription: subscription,
                        },
                    );
                }
                if self.definition_inputs[&field.id]
                    .state
                    .read(cx)
                    .value()
                    .as_ref()
                    != field.value
                {
                    self.definition_inputs[&field.id]
                        .state
                        .update(cx, |state, cx| state.set_value(field.value, window, cx));
                }
            }
        }
    }

    pub(crate) fn browse_path(
        &mut self,
        action: PathAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.update_locks_editor() {
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: matches!(action, PathAction::Open),
            directories: !matches!(action, PathAction::Open),
            multiple: false,
            prompt: Some(
                match action {
                    PathAction::ExportArtifact { .. } => "Choose firmware export folder",
                    PathAction::SaveLocal { .. } => {
                        "Choose parent folder for a new local configuration copy"
                    }
                    PathAction::Open => "Open ZMK keymap file",
                    PathAction::OpenFolder => "Open ZMK configuration folder",
                    PathAction::LocalKeymapDirectory => "Choose local keymap save folder",
                }
                .into(),
            ),
        });
        cx.spawn_in(window, async move |weak, cx| {
            let result = receiver.await;
            let _ = weak.update_in(cx, |this, window, cx| match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        this.command(
                            match action {
                                PathAction::ExportArtifact { build, name } => {
                                    Command::ExportArtifact {
                                        build,
                                        name,
                                        directory: path,
                                    }
                                }
                                PathAction::SaveLocal { build } => Command::SaveLocalCopy {
                                    directory: path,
                                    build,
                                },
                                PathAction::LocalKeymapDirectory => {
                                    Command::SetLocalKeymapDirectory(Some(path))
                                }
                                PathAction::Open | PathAction::OpenFolder => {
                                    Command::OpenLocal(path)
                                }
                            },
                            window,
                            cx,
                        );
                    }
                }
                Ok(Err(error)) => {
                    this.core.status = format!("File picker: {error}");
                    cx.notify();
                }
                _ => {}
            });
        })
        .detach();
    }
    pub(crate) fn save_primary(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.update_locks_editor() {
            return;
        }
        self.build_setup_prompted = false;
        if self
            .core
            .project
            .zmk
            .as_ref()
            .is_some_and(|d| matches!(d.origin, keyforge_core::zmk::Origin::GitHub { .. }))
            && self
                .core
                .workspace
                .preferences
                .local_keymap_directory
                .is_none()
        {
            self.browse_path(PathAction::SaveLocal { build: true }, window, cx);
        } else {
            self.command(Command::SaveAndBuild, window, cx);
        }
    }
    pub(crate) fn begin_layer_rename(
        &mut self,
        layer: keyforge_core::LayerId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.show_pane(keyforge_core::Pane::Left, window, cx);
        self.command(Command::BeginLayerRename(layer), window, cx);
        if self
            .core
            .layer_name_draft
            .as_ref()
            .is_some_and(|d| d.layer == layer)
        {
            self.layer_name_input
                .update(cx, |state, cx| state.focus(window, cx));
            window.dispatch_action(Box::new(gpui_component::input::SelectAll), cx);
        }
    }
}

impl Keyforge {
    pub(crate) fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.core.updates.installing() {
            self.core.status = "Wait for the application update to finish before closing.".into();
            cx.notify();
            return false;
        }
        if self.closing_prompt || self.closing_storage {
            return false;
        }
        if self.core.connection.busy {
            self.close_action = CloseAction::Quit;
            self.core.status = "Wait for the current repository operation before closing.".into();
            cx.notify();
            return false;
        }
        if matches!(
            self.core.build_environment,
            keyforge_core::build_environment::State::Installing { .. }
        ) {
            self.close_action = CloseAction::Quit;
            self.core.status = "Wait for build environment setup before closing.".into();
            cx.notify();
            return false;
        }
        if self.core.build.status.active() {
            self.close_action = CloseAction::Quit;
            self.core.status = "Cancel the running build before closing Keyforge.".into();
            cx.notify();
            return false;
        }
        self.core.poll();
        let mut storage_error = self.core.session_cache_error().map(str::to_string);
        match self.core.finish_pending_storage() {
            Ok(Some(completion)) => {
                self.closing_storage = true;
                self.core.status = "Remembering your keymap before closing…".into();
                cx.notify();
                let finished = cx
                    .background_executor()
                    .spawn(async move { completion.recv() });
                cx.spawn_in(window, async move |weak, cx| {
                    let _ = finished.await;
                    let _ = weak.update_in(cx, |this, window, cx| {
                        this.closing_storage = false;
                        this.core.poll();
                        if this.request_close(window, cx) {
                            let action = std::mem::take(&mut this.close_action);
                            this.complete_close(action, window, cx);
                        } else {
                            cx.notify();
                        }
                    });
                })
                .detach();
                return false;
            }
            Err(error) => storage_error = Some(error.to_string()),
            Ok(None) => {}
        }
        let unsaved = self.core.has_changes() || self.core.has_unapplied_draft();
        if !unsaved && storage_error.is_none() {
            return true;
        }
        self.closing_prompt = true;
        let detail = if let Some(error) = &storage_error {
            format!(
                "{error}\n\nYou may need to open your configuration again after restarting.{}",
                if unsaved {
                    " Unsaved edits will also be discarded."
                } else {
                    ""
                }
            )
        } else {
            "Keep editing to save your changes, or discard them and close Keyforge.".into()
        };
        let title = if storage_error.is_some() {
            "Keymap could not be remembered"
        } else {
            "Discard unsaved changes?"
        };
        let updating = matches!(self.close_action, CloseAction::InstallUpdate);
        let confirm_label = if updating {
            "Discard and update"
        } else if storage_error.is_some() {
            "Close anyway"
        } else {
            "Discard and close"
        };
        let confirm_view = cx.entity().downgrade();
        let close_view = confirm_view.clone();
        let dismiss_prompt = move |window: &mut Window, cx: &mut App| {
            let _ = close_view.update(cx, |this, cx| {
                this.closing_prompt = false;
                this.close_action = CloseAction::Quit;
                this.focus.focus(window);
                cx.notify();
            });
        };
        let cancel_focus = cx.focus_handle().tab_stop(false);
        let dialog_focus = cancel_focus.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            let confirm_view = confirm_view.clone();
            let dismiss_prompt = dismiss_prompt.clone();
            let cancel_prompt = dismiss_prompt.clone();
            let cancel_focus = cancel_focus.clone();
            crate::components::confirmation(
                dialog,
                crate::components::Confirmation {
                    title,
                    detail: &detail,
                    confirm: confirm_label,
                    cancel: "Keep editing",
                    destructive: true,
                },
                cx,
            )
            .footer(move |ok, cancel, window, cx| {
                let cancel_focus = cancel_focus.clone();
                let cancel_prompt = cancel_prompt.clone();
                vec![
                    crate::components::confirmation_actions(cancel_focus, cancel_prompt)
                        .child(cancel(window, cx))
                        .child(ok(window, cx)),
                ]
            })
            .on_ok(move |_, window, cx| {
                let _ = confirm_view.update(cx, |this, cx| {
                    this.closing_prompt = false;
                    let action = std::mem::take(&mut this.close_action);
                    let view = cx.entity().downgrade();
                    cx.defer_in(window, move |_, window, cx| {
                        let _ = view.update(cx, |this, cx| this.complete_close(action, window, cx));
                    });
                });
                true
            })
            .on_close(move |_, window, cx| dismiss_prompt(window, cx))
        });
        window.on_next_frame(move |window, _| dialog_focus.focus(window));
        false
    }
    pub(crate) fn complete_close(
        &mut self,
        action: CloseAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            CloseAction::Quit => window.remove_window(),
            CloseAction::InstallUpdate => {
                self.focus.focus(window);
                self.core.updates.install();
                self.schedule_poll(window, cx);
                cx.notify();
            }
        }
    }
}
