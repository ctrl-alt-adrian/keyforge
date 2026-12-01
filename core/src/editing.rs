//! Contextual binding edits share one parser, metadata model and transaction path.
use crate::{
    Application, BindingDraft, Command, Error, Result, Severity,
    bindings::{self, Form},
    editor, zmk,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindingTarget {
    Key,
    Field { field: String, binding: usize },
    Child { field: String, binding: usize },
    Sensor,
}
#[derive(Debug, Clone)]
pub enum BindingEdit {
    Behavior(String),
    Argument {
        index: usize,
        value: String,
        selected: bool,
    },
    Modifier {
        index: usize,
        modifier: String,
    },
    Expression(String),
}
#[derive(Debug, Clone)]
pub(crate) struct NestedDraft {
    pub target: BindingTarget,
    pub draft: BindingDraft,
}

impl Application {
    pub fn assignment_source(&self, target: &BindingTarget) -> Option<String> {
        if *target == BindingTarget::Key {
            return self.draft.as_ref().map(BindingDraft::source);
        }
        if let Some(active) = &self.nested_draft
            && active.target == *target
        {
            return Some(active.draft.source());
        }
        let draft = self.editor.as_ref()?;
        match target {
            BindingTarget::Field { field, binding } | BindingTarget::Child { field, binding } => {
                let value = draft.get(field);
                let span = zmk::binding_spans(value).ok()?.get(*binding)?.clone();
                Some(value[span].to_owned())
            }
            BindingTarget::Sensor => Some(draft.get("sensor-binding").to_owned()),
            BindingTarget::Key => None,
        }
    }
    pub fn assignment_form(&self, target: &BindingTarget) -> Option<Form> {
        let draft = if *target == BindingTarget::Key {
            self.draft.as_ref()
        } else {
            self.nested_draft
                .as_ref()
                .filter(|d| d.target == *target)
                .map(|d| &d.draft)
        };
        if let Some(draft) = draft {
            return Some(draft.form());
        }
        self.assignment_source(target).map(|source| {
            let (reference, arguments) = bindings::editing_parts(&source);
            Form {
                reference,
                arguments,
            }
        })
    }
    pub fn assignment_catalog(&self, target: &BindingTarget) -> Vec<bindings::BehaviorSpec> {
        if *target == BindingTarget::Sensor {
            bindings::sensor_catalog(self.project.zmk.as_ref())
        } else if matches!(target, BindingTarget::Field { field, .. } if field.starts_with("step-bindings-"))
        {
            bindings::macro_catalog(self.project.zmk.as_ref())
        } else {
            bindings::catalog(self.project.zmk.as_ref())
        }
    }
    pub fn assignment_errors(&self, target: &BindingTarget) -> Vec<String> {
        let Some(source) = self.assignment_source(target) else {
            return vec![];
        };
        if let Err(error) = zmk::binding(&source) {
            return vec![error.to_string()];
        }
        if matches!(target, BindingTarget::Child { .. }) {
            return self
                .assignment_form(target)
                .filter(|form| !form.arguments.is_empty())
                .map(|_| vec!["Child behavior arguments belong to key assignments".into()])
                .unwrap_or_default();
        }
        self.assignment_form(target)
            .map(|form| {
                bindings::validate_form(
                    &form,
                    &self.assignment_catalog(target),
                    self.project.keymap.layers.len(),
                )
            })
            .unwrap_or_default()
    }
    pub fn nested_draft_invalid(&self) -> bool {
        self.nested_draft
            .as_ref()
            .is_some_and(|draft| !self.assignment_errors(&draft.target).is_empty())
    }
    pub(crate) fn edit_assignment(
        &mut self,
        target: BindingTarget,
        edit: BindingEdit,
    ) -> Result<()> {
        if self
            .nested_draft
            .as_ref()
            .is_some_and(|draft| draft.target != target)
            && self.nested_draft_invalid()
        {
            return Err(Error::InvalidDocument(
                "Finish or discard the current invalid action before editing another action".into(),
            ));
        }
        let catalog = self.assignment_catalog(&target);
        let mut form = self
            .assignment_form(&target)
            .ok_or(Error::InvalidSelection)?;
        let draft = match edit {
            BindingEdit::Expression(source) => BindingDraft {
                behavior: crate::Behavior::Custom,
                parameters: vec![source, String::new()],
                reference: None,
            },
            BindingEdit::Behavior(reference) => {
                form.change_behavior(&reference, &catalog)?;
                if matches!(target, BindingTarget::Child { .. }) {
                    form.arguments.clear();
                }
                bindings::draft(&form.reference, &form.arguments)
            }
            BindingEdit::Argument {
                index,
                value,
                selected,
            } => {
                form.set_argument(index, value, selected, &catalog)?;
                bindings::draft(&form.reference, &form.arguments)
            }
            BindingEdit::Modifier { index, modifier } => {
                form.toggle_modifier(index, modifier, &catalog)?;
                bindings::draft(&form.reference, &form.arguments)
            }
        };
        if target == BindingTarget::Key {
            self.draft = Some(draft);
        } else {
            self.nested_draft = Some(NestedDraft {
                target: target.clone(),
                draft,
            });
        }
        if !self.assignment_errors(&target).is_empty() {
            self.status = "Invalid draft retained; the workspace is unchanged".into();
            return Ok(());
        }
        if target == BindingTarget::Key {
            if self
                .draft_diagnostics()
                .iter()
                .any(|d| d.severity == Severity::Error)
            {
                return Ok(());
            }
            self.dispatch(Command::ApplyBinding)?;
            self.status = "Changes staged · Save and build to update firmware".into();
        } else {
            let source = self
                .assignment_source(&target)
                .ok_or(Error::InvalidSelection)?;
            let draft = self.editor.as_mut().ok_or(Error::InvalidSelection)?;
            match target {
                BindingTarget::Sensor => draft.set("sensor-binding", source)?,
                BindingTarget::Field { ref field, binding }
                | BindingTarget::Child { ref field, binding } => {
                    let value = draft.get(field);
                    let span = zmk::binding_spans(value)?
                        .get(binding)
                        .cloned()
                        .ok_or(Error::InvalidSelection)?;
                    let mut value = value.to_owned();
                    value.replace_range(span, &source);
                    draft.set(field, value.clone())?;
                    if field.starts_with("step-bindings-")
                        && zmk::binding_spans(&value)?.len() == 1
                        && value.trim_start().starts_with("&macro_")
                    {
                        draft.set(&field.replace("step-bindings-", "step-mode-"), "Raw".into())?;
                    }
                }
                BindingTarget::Key => unreachable!(),
            }
            self.nested_draft = None;
            self.stage_definition();
        }
        Ok(())
    }
    pub(crate) fn apply_definition(&mut self) -> Result<()> {
        let draft = self.editor.as_ref().ok_or(Error::InvalidSelection)?;
        if !draft.dirty() {
            return Ok(());
        }
        let document = editor::apply(&self.project, draft)?;
        let layers = document.layers()?;
        let mut project = self.project.clone();
        project.keymap.layers = layers;
        project.zmk = Some(document);
        let selected = editor::entries(&project, draft.section, self.active_layer.0)?
            .into_iter()
            .find(|entry| entry.name == draft.get("name").trim())
            .map(|entry| entry.id)
            .or_else(|| draft.node.clone())
            .ok_or(Error::InvalidSelection)?;
        // All fallible work finishes before replacing the staged project.
        let before = std::mem::replace(&mut self.project, project);
        self.record_edit(before);
        if let Some(current) = &mut self.editor {
            current.node = Some(selected);
            for field in &mut current.fields {
                field.initial.clone_from(&field.value);
            }
            current.sequence_changed = false;
            current.error = None;
        }
        self.validate();
        self.reset_draft();
        self.status = "Changes staged · Save and build to update firmware".into();
        Ok(())
    }
    pub(crate) fn stage_definition(&mut self) {
        if self.editor.as_ref().is_none_or(|draft| !draft.dirty()) {
            return;
        }
        if let Err(error) = self.apply_definition() {
            if let Some(current) = &mut self.editor {
                current.error = Some(error.to_string());
            }
            self.status = "Complete or discard the invalid draft before leaving this editor".into();
        }
    }
}
