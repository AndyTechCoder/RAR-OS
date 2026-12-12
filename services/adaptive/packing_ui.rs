//! Map a completed Packing prompt to one native action. Until activation,
//! drafts, focus and selection remain private to this shell invocation.
#![forbid(unsafe_code)]
use super::super::{
    appview::checklist::{Control, Focus},
    portal::packing::{List, valid_label},
    surface::{Selection, Span},
};
use super::{Action, Channel, Error, Front, Keypad, Keys, Recipient, Result, Store, Text, Window};

impl<S: Store, C: Channel> Front<'_, '_, S, C> {
    fn pack_done(&mut self, index: u8) {
        self.dismiss_keys();
        self.pack = Focus {
            control: Some(Control::Rename(index)),
            editing: None,
        };
        self.entry.selection = None;
        self.draft.clear();
        self.edited = true;
    }

    fn pack_apply(&mut self, control: Control, touch: bool) -> Result<()> {
        // Recheck focus and the foreground snapshot even when a fresh Enter
        // follows a touch. A prior field activation cannot authorize a row.
        let list = self.portal.picture()?.packing().ok_or(Error::Stale)?;
        if self.pack.control != Some(control) {
            return Err(Error::Stale);
        }
        match (self.pack.editing, control) {
            (None, Control::Check(i)) => {
                let text = List::command(i.into(), None)?;
                self.invoke(Action::Keys(text))
            }
            (None, Control::Rename(i)) => {
                let label = list
                    .rows
                    .get(usize::from(i))
                    .ok_or(Error::Bounds)?
                    .label
                    .as_str();
                self.draft = Text::new(label)?;
                self.entry.selection = Some(Selection {
                    field: 0,
                    span: Span {
                        anchor: 0,
                        caret: label.len(),
                    },
                });
                self.pack = Focus {
                    editing: Some(i),
                    control: Some(Control::Field),
                };
                self.edited = true;
                if touch {
                    self.keys = Some(Keypad {
                        recipient: Recipient::Line,
                        page: Keys::Letters,
                    });
                }
                Ok(())
            }
            (Some(i), Control::Cancel) => {
                self.pack_done(i);
                Ok(())
            }
            (Some(i), Control::Save | Control::Field) => {
                if !valid_label(self.draft.as_str()) {
                    self.pack.control = Some(Control::Field);
                    return Ok(());
                }
                let text = List::command(i.into(), Some(self.draft.as_str()))?;
                self.pack_done(i);
                self.invoke(Action::Keys(text))
            }
            _ => Err(Error::State),
        }
    }

    pub(super) fn tap_pack(&mut self, w: Window, x: i32, y: i32, touch: bool) -> Result<()> {
        let Some(control) = self.pack.hit(w, x, y) else {
            return Ok(());
        };
        self.pack.control = Some(control);
        if control == Control::Field {
            if (!touch || self.keys.is_some())
                && let Some((at, text)) = self.hit_caret(Recipient::Line, x)?
            {
                self.position_caret(Recipient::Line, at, text)?;
            }
            if touch && self.keys.is_none() {
                self.keys = Some(Keypad {
                    recipient: Recipient::Line,
                    page: Keys::Letters,
                });
            }
            return Ok(());
        }
        self.pack_apply(control, touch)
    }

    pub(super) fn enter_pack(&mut self) -> Result<()> {
        if let Some(control) = self.pack.control {
            self.pack_apply(control, false)
        } else {
            // A first Enter reveals focus without changing a document.
            self.pack.tab(true);
            Ok(())
        }
    }
}
