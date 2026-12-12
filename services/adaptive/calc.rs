//! Trusted side of the Calculator channel. No client strings or draw
//! commands. Only local actions can transfer the displayed decimal to Notes.
#![forbid(unsafe_code)]

use super::{
    calculator_api::{Calculator, Issue, Key, Op, View},
    client::Client,
    terminal::Text,
    workspace::{Failure, Workspace},
};
use core::fmt::Write;

pub type Exchange = fn(u32) -> Option<[u32; 4]>;

pub struct Pad {
    port: Client<Calculator>,
    exchange: Option<Exchange>,
    close: Option<fn()>,
    status: Text<32>,
    value: Text<16>,
}

impl Default for Pad {
    fn default() -> Self {
        Self {
            port: Client::default(),
            exchange: None,
            close: None,
            status: Text::new(),
            value: Text::new(),
        }
    }
}

impl Pad {
    pub fn attach(&mut self, exchange: Exchange) -> Result<(), Failure> {
        self.connect(exchange, || {})
    }
    pub fn connect(&mut self, exchange: Exchange, close: fn()) -> Result<(), Failure> {
        if self.exchange.is_some() || self.port.retired() {
            return Err(Failure::Busy);
        }
        self.exchange = Some(exchange);
        self.close = Some(close);
        Ok(())
    }
    pub fn disconnect(&mut self) {
        self.port.retire();
        if let Some(close) = self.close.take() {
            close();
        }
        self.status.clear();
        self.value.clear();
    }
    pub fn installed(&self) -> bool {
        self.exchange.is_some()
    }
    pub fn live(&self) -> bool {
        self.installed() && !self.port.retired()
    }
    pub fn requests(&self) -> Option<u32> {
        self.port.used()
    }
    pub fn view(&self) -> Option<View> {
        self.port.view().copied()
    }
    pub fn display(&self) -> &str {
        self.value.as_str()
    }
    pub fn status(&self) -> &str {
        if self.live() {
            self.status.as_str()
        } else {
            "Unavailable"
        }
    }
    pub fn result(&self) -> Option<&str> {
        self.view()
            .is_some_and(View::ready)
            .then_some(self.display())
    }
    pub(super) fn open(&mut self) {
        if self.port.used() == Some(0) {
            // A failed initial read leaves a visible, inert screen. The
            // user can always navigate away without a second exchange.
            let _ = self.send(Key::Read);
        }
    }
    pub(super) fn reset(&mut self) {
        if self.live() && self.view().is_some() {
            let _ = self.send(Key::Clear);
        }
    }
    pub(super) fn key(&mut self, key: Key) -> Result<(), Failure> {
        if matches!(key, Key::Read | Key::Digit(10..)) {
            return Err(Failure::Unsupported);
        }
        self.send(key)
    }
    pub(super) fn input(&mut self, text: &str) -> Result<(), Failure> {
        if !(1..=8).contains(&text.len()) || text.bytes().any(|b| Key::from_byte(b).is_none()) {
            return Err(Failure::Unsupported);
        }
        for b in text.bytes() {
            self.key(Key::from_byte(b).unwrap())?;
        }
        Ok(())
    }
    fn send(&mut self, key: Key) -> Result<(), Failure> {
        self.status.clear();
        self.value.clear();
        if self
            .port
            .submit(key, self.exchange.ok_or(Failure::Offline)?)
            .is_err()
        {
            self.disconnect();
            return Err(Failure::Offline);
        }
        let v = self.view().ok_or(Failure::Offline)?;
        // At most a sign, twelve digits and a point, or zero and a
        // fraction with at most six places. Both buffers exceed this.
        write!(self.value, "{}", v.value).unwrap();
        let text = match v.issue {
            Issue::InputLimit => "Digit limit",
            Issue::DivideByZero => "Divide by zero",
            Issue::Range => "Out of range",
            Issue::None if v.pending.is_some() => {
                let op = match v.pending.unwrap() {
                    Op::Add => "+",
                    Op::Subtract => "-",
                    Op::Multiply => "×",
                    Op::Divide => "÷",
                };
                write!(self.status, "{} {op}", v.left).unwrap();
                return Ok(());
            }
            Issue::None if v.ready() => "Result",
            Issue::None => "Calculator",
        };
        self.status.push(text).unwrap();
        Ok(())
    }
}
impl Workspace<'_> {
    pub fn can_insert_result(&self) -> bool {
        self.pad.result().is_some_and(|s| self.note.fits(s.len()))
            && self.may_edit().is_ok()
            && self.save_error.is_none()
    }
}
