//! Compatibility v0 vocabulary. Values are semantic and carry no authority.
#![forbid(unsafe_code)]
pub type Digest = [u8; 32];
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    Bounds,
    Format,
    Unsupported,
    Integrity,
    Signature,
    Policy,
    Rollback,
    Budget,
    Memory,
    Address,
    Execute,
    Instruction,
    InvalidCode,
    Denied,
    State,
    Stale,
    Revoked,
    Uncertain,
    Closed,
    Interrupted,
    Offline,
}
pub type Result<T> = core::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cpu {
    X64,
    Arm64,
}
impl Cpu {
    pub fn machine(self) -> u16 {
        match self {
            Self::X64 => 62,
            Self::Arm64 => 183,
        }
    }
    pub fn abi(self) -> &'static str {
        match self {
            Self::X64 => "x86_64",
            Self::Arm64 => "arm64-v8a",
        }
    }
    pub fn parse(machine: u16) -> Result<Self> {
        match machine {
            62 => Ok(Self::X64),
            183 => Ok(Self::Arm64),
            _ => Err(Error::Unsupported),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Origin {
    Native,
    Android,
    Linux,
}
impl Origin {
    pub fn tag(self) -> u8 {
        match self {
            Self::Native => 0,
            Self::Android => 1,
            Self::Linux => 2,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Rights(u16);
impl Rights {
    pub const NONE: Self = Self(0);
    pub const VIEW: Self = Self(1);
    pub const DOCUMENT: Self = Self(2);
    pub const NOTIFY: Self = Self(4);
    pub const COARSE: Self = Self(8);
    pub const PRECISE: Self = Self(16);
    pub const IDENTITY: Self = Self(32);
    pub const PROCESS: Self = Self(64);
    pub const ALL: Self = Self(127);
    pub fn allows(self, requested: Self) -> bool {
        self.0 & requested.0 == requested.0
    }
    pub fn with(self, additional: Self) -> Self {
        Self(self.0 | additional.0)
    }
    pub fn intersect(self, ceiling: Self) -> Self {
        Self(self.0 & ceiling.0)
    }
    pub fn without(self, remove: Self) -> Self {
        Self(self.0 & !remove.0)
    }
    pub fn bits(self) -> u16 {
        self.0
    }
    pub fn parse(bits: u16) -> Result<Self> {
        if !Self::ALL.allows(Self(bits)) {
            Err(Error::Policy)
        } else {
            Ok(Self(bits))
        }
    }
}

/// Human-readable UTF-8 in a fixed buffer, with no allocation on an
/// untrusted length. All modifications either finish or preserve the value.
#[derive(Clone, Copy, Eq, PartialEq)]
pub struct Text<const N: usize> {
    bytes: [u8; N],
    used: usize,
}
impl<const N: usize> core::fmt::Debug for Text<N> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Text").field("bytes", &self.used).finish()
    }
}
impl<const N: usize> Text<N> {
    pub const EMPTY: Self = Self {
        bytes: [0; N],
        used: 0,
    };
    pub fn new(s: &str) -> Result<Self> {
        let mut t = Self::EMPTY;
        t.push(s)?;
        Ok(t)
    }
    pub fn push(&mut self, s: &str) -> Result<()> {
        if s.len() > N - self.used || s.as_bytes().contains(&0) {
            return Err(Error::Bounds);
        }
        self.bytes[self.used..self.used + s.len()].copy_from_slice(s.as_bytes());
        self.used += s.len();
        Ok(())
    }
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.used]
    }
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(self.as_bytes()).expect("text invariant")
    }
    pub fn len(&self) -> usize {
        self.used
    }
    pub fn is_empty(&self) -> bool {
        self.used == 0
    }
    pub fn clear(&mut self) {
        self.bytes[..self.used].fill(0);
        self.used = 0;
    }
}
impl<const N: usize> core::fmt::Write for Text<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        self.push(s).map_err(|_| core::fmt::Error)
    }
}
