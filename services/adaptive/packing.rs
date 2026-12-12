//! Second-party adapter for the measured Linux Packing List releases.
//! Match one observable command, at most one authorized replacement and
//! one complete input-ready transcript. Neither text nor this adapter can
//! issue a storage request. Both routes use the same checkpoint.
#![forbid(unsafe_code)]
use super::super::contract::{
    protocol::{Action, Console, Message, State},
    storage::Files,
    types::{Error, Result, Text},
};

const FILE: &str = "packing.txt";
const HELP: &[u8] = b"toggle N  name N TEXT  show  quit\n> ";
const SIZE: usize = 125;
const NUMBER: [&str; 3] = ["1", "2", "3"];

pub fn valid_label(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 32
        && s.trim() == s
        && !s.chars().any(|ch| {
            ch.is_control()
                || matches!(ch, '\u{061c}' | '\u{200e}'..='\u{200f}'
                | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
        })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Row {
    pub label: Text<32>,
    pub checked: bool,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct List {
    pub rows: [Row; 3],
}

fn invalid() -> Error {
    Error::Integrity
}
fn require(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { Err(invalid()) }
}

impl List {
    fn first(version: u32) -> Result<Self> {
        let third = match version {
            1 => "Water",
            2 => "Bottle",
            _ => return Err(Error::Policy),
        };
        Ok(Self {
            rows: ["Passport", "Charger", third].map(|text| Row {
                label: Text::new(text).expect("bounded defaults"),
                checked: false,
            }),
        })
    }

    fn read(bytes: &[u8]) -> Result<Self> {
        require(bytes.len() == SIZE && bytes.starts_with(b"Packing\n"))?;
        let mut result = Self {
            rows: [Row {
                label: Text::EMPTY,
                checked: false,
            }; 3],
        };
        for (i, record) in bytes[8..].chunks_exact(39).enumerate() {
            require(
                record[0] == b'1' + i as u8
                    && &record[1..3] == b" ["
                    && &record[4..6] == b"] "
                    && record[38] == b'\n',
            )?;
            let name = core::str::from_utf8(&record[6..38])
                .map_err(|_| invalid())?
                .trim_end_matches(' ');
            require(valid_label(name))?;
            result.rows[i] = Row {
                label: Text::new(name)?,
                checked: match record[3] {
                    b'x' => true,
                    b' ' => false,
                    _ => return Err(invalid()),
                },
            };
        }
        Ok(result)
    }

    fn snapshot(files: &Files) -> Result<Self> {
        require(files.len() == 1)?;
        let file = files.open(0)?;
        require(file.name() == FILE)?;
        Self::read(file.data())
    }

    pub fn command(index: usize, name: Option<&str>) -> Result<Text<512>> {
        let digit = NUMBER.get(index).ok_or(Error::Bounds)?;
        let mut line = Text::new(if name.is_some() { "name " } else { "toggle " })?;
        line.push(digit)?;
        if let Some(name) = name {
            if !valid_label(name) {
                return Err(Error::Format);
            }
            line.push(" ")?;
            line.push(name)?;
        }
        line.push("\n")?;
        Ok(line)
    }

    fn apply(&mut self, line: &str) -> bool {
        let Some((verb, arguments)) = line.split_once(' ') else {
            return line == "show";
        };
        let (row, text) = if let Some((row, text)) = arguments.split_once(' ') {
            (row, Some(text))
        } else {
            (arguments, None)
        };
        let Some(i) = NUMBER.iter().position(|n| *n == row) else {
            return false;
        };
        let target = &mut self.rows[i];
        match (verb, text) {
            ("toggle", None) => target.checked = !target.checked,
            ("name", Some(text)) if valid_label(text) => {
                let Ok(label) = Text::new(text) else {
                    return false;
                };
                target.label = label;
            }
            _ => return false,
        }
        true
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Status {
    Starting,
    Input(bool), // Invalid-command diagnostic present.
    Denied,
    End,
}

#[derive(Clone, Copy)]
struct Expected {
    list: Option<List>,
    status: Status,
}
pub(super) struct Monitor {
    current: Expected,
}
impl Drop for Monitor {
    fn drop(&mut self) {
        if let Some(list) = &mut self.current.list {
            for row in &mut list.rows {
                row.label.clear();
                row.checked = false;
            }
        }
        core::hint::black_box(self);
    }
}
impl Monitor {
    pub(super) fn load(version: u32, storage: bool, files: &Files) -> Result<Self> {
        let default = List::first(version)?;
        let list = if !storage {
            require(files.is_empty())?;
            None
        } else if files.is_empty() {
            Some(default)
        } else {
            Some(List::snapshot(files)?)
        };
        Ok(Self {
            current: Expected {
                list,
                status: Status::Starting,
            },
        })
    }
    pub(super) fn list(&self) -> Option<List> {
        if matches!(self.current.status, Status::Input(_)) {
            self.current.list
        } else {
            None
        }
    }

    /// Never accept multiple commands under a single user confirmation.
    pub(super) fn line(raw: &str) -> Result<&str> {
        let text = raw.strip_suffix('\n').ok_or(Error::Format)?;
        if text.contains('\n') {
            return Err(Error::Format);
        }
        Ok(text)
    }

    fn expected(&self, request: &Message<'_>) -> Result<Expected> {
        let mut next = self.current;
        if matches!(request, Message::Start(..)) && next.status == Status::Starting {
            next.status = if next.list.is_some() {
                Status::Input(false)
            } else {
                Status::Denied
            };
            return Ok(next);
        }
        let Message::Command(cmd) = request else {
            return Err(Error::State);
        };
        match cmd.action {
            Action::Resize(_) | Action::Resume(_) if next.status != Status::Starting => (),
            Action::Eof if self.list().is_some() => next.status = Status::End,
            Action::Keys(data) if self.list().is_some() => {
                let line = Self::line(data.as_str())?;
                next.status = if line == "quit" {
                    Status::End
                } else {
                    let list = next.list.as_mut().ok_or(Error::State)?;
                    Status::Input(!list.apply(line))
                };
            }
            _ => return Err(Error::State),
        }
        Ok(next)
    }

    pub(super) fn permits(&self, request: &Message<'_>, files: &Files, count: u32) -> bool {
        if count != 1 {
            return false;
        }
        let Ok(next) = self.expected(request) else {
            return false;
        };
        let Ok(file) = List::snapshot(files) else {
            return false;
        };
        next.status == Status::Input(false)
            && next.list != self.current.list
            && next.list == Some(file)
    }

    pub(super) fn observe(
        &mut self,
        request: &Message<'_>,
        c: Console<'_>,
        count: u32,
    ) -> Result<()> {
        let mut next = self.expected(request)?;
        require(
            c.frame == 0
                && c.screen.is_none()
                && count == u32::from(next.list != self.current.list),
        )?;
        match next.status {
            Status::Input(warning) => {
                require(
                    c.state == State::Input
                        && c.stderr
                            == if warning {
                                &b"Invalid command\n"[..]
                            } else {
                                &[][..]
                            },
                )?;
                let bytes = c.stdout.strip_suffix(HELP).ok_or_else(invalid)?;
                let seen = List::read(bytes)?;
                require(Some(seen) == next.list)?;
                // Expose only the actual complete program output.
                next.list = Some(seen);
            }
            Status::Denied => require(
                c.state == State::Exit(3)
                    && c.stdout.is_empty()
                    && c.stderr == b"Cannot read list\n",
            )?,
            Status::End => {
                require(c.state == State::Exit(0) && c.stdout.is_empty() && c.stderr.is_empty())?
            }
            Status::Starting => return Err(Error::State),
        }
        self.current = next;
        Ok(())
    }
}

#[cfg(test)]
#[path = "../../tests/compat/packing_guard.rs"]
mod tests;
