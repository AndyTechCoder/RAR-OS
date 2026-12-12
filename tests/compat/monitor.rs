//! Lab-only observations of the trusted presentation. User content never
//! becomes serial text. Reproduce the digest and pixels from the same
//! signed release and input frames in an isolated host test.
#![forbid(unsafe_code)]
use super::{
    catalog::Store,
    contract::{
        bridge::{Route, Unsupported},
        protocol::{Channel, Item, State, Stats},
        types::{Digest, Error, Result, Text},
        view::Phase,
    },
    launch::{Front, Page},
    services::sha256::Sha256,
};

pub struct Monitor {
    hash: Sha256,
    pages: Text<257>,
    pub notifications: usize,
}
fn route(r: Route) -> u8 {
    match r {
        Route::Adapted => b'A',
        Route::Direct => b'D',
        Route::Fallback(Unsupported::ProgressIndicator) => b'P',
        Route::Fallback(Unsupported::DeviceControl) => b'G',
        Route::Native => b'N',
    }
}
fn code(item: Item, r: Route) -> Result<u8> {
    let v = match item {
        Item::Trail => b'T',
        Item::Update => b'U',
        Item::Pages => b'P',
        Item::Card => b'C',
        Item::CardSend => b'K',
        Item::Lookout => b'A',
        Item::Journal => b'J',
        Item::Coast => b'B',
        Item::Family => b'F',
        Item::Sum => b'S',
        Item::SumUpdate => b'H',
        Item::Packing => b'I',
        Item::PackingUpdate => b'O',
        Item::Waypoints => b'W',
        Item::WayUpdate => b'Y',
        Item::WayProgress => b'V',
        Item::Postcard => b'M',
        Item::PostPreview => b'L',
        _ => return Err(Error::Policy),
    };
    Ok(match r {
        Route::Direct => v.to_ascii_lowercase(),
        Route::Fallback(Unsupported::ProgressIndicator) if item == Item::WayProgress => b'Z',
        Route::Fallback(Unsupported::ProgressIndicator) if item == Item::PostPreview => b'Q',
        Route::Fallback(Unsupported::ProgressIndicator) => b'R',
        Route::Fallback(Unsupported::DeviceControl) => b'G',
        _ => v,
    })
}
impl Monitor {
    pub fn new() -> Self {
        Self {
            hash: Sha256::new(),
            pages: Text::EMPTY,
            notifications: 0,
        }
    }
    fn field(&mut self, bytes: &[u8]) {
        self.hash
            .update(&(bytes.len() as u32).to_le_bytes())
            .unwrap();
        self.hash.update(bytes).unwrap();
    }
    fn document(&mut self, item: super::services::tree::Item<'_>) {
        for value in [item.id, item.parent, item.version] {
            self.field(&value.to_le_bytes());
        }
        self.field(item.name.as_bytes());
    }
    pub fn observe<S: Store, C: Channel>(
        &mut self,
        ui: &mut Front<'_, '_, S, C>,
    ) -> Result<(char, Stats)> {
        let display = ui.workspace.seat.active();
        self.field(&ui.sequence().to_le_bytes());
        // Fixed public profile labels only. No account identifier or
        // session value is exported to the semantic transcript.
        use super::drawer::Profile;
        self.field(&[match ui.profile() {
            Some(Profile::Personal) => 1,
            Some(Profile::Work) => 2,
            None => return Err(Error::Denied),
        }]);
        for n in [
            display.width,
            display.height,
            display.scale,
            ui.access().bits(),
        ] {
            self.field(&n.to_le_bytes());
        }
        use super::services::keyboard::{Keys, Return};
        let keyboard = if ui.page() == Page::Native && ui.workspace.keyboard {
            Some((ui.workspace.keys, Return::Enter))
        } else {
            ui.keyboard()
        };
        self.field(&match keyboard {
            None => [0, 0],
            Some((page, action)) => [
                match page {
                    Keys::Letters => 1,
                    Keys::Capitals => 2,
                    Keys::Symbols => 3,
                    Keys::Accents => 4,
                },
                match action {
                    Return::Enter => 1,
                    Return::Done => 2,
                    Return::Send => 3,
                    Return::Save => 4,
                },
            ],
        });
        self.field(ui.draft().as_bytes());
        if let Some((title, body)) = ui.notice() {
            if (title, body) != ("Walking log", "Distance saved") {
                return Err(Error::Integrity);
            }
            self.field(title.as_bytes());
            self.field(body.as_bytes());
            self.notifications += 1;
        }
        if matches!(
            ui.page(),
            Page::Library | Page::Profiles | Page::Access | Page::Discard | Page::Sheet(_)
        ) {
            let (grid, position) = ui.picker()?;
            self.field(&[u8::from(grid), position]);
        }
        let mut stats = Stats::default();
        let page = match ui.page() {
            Page::Native => {
                if let Ok(item) = ui.workspace.docs().get(ui.workspace.note.document()) {
                    self.document(item);
                }
                self.field(ui.workspace.note.text().as_bytes());
                self.field(&ui.workspace.preferences.encode());
                #[cfg(rar_pad)]
                if ui.workspace.app() == super::services::ui::App::Calculator {
                    self.field(ui.workspace.pad.display().as_bytes());
                    self.field(ui.workspace.pad.status().as_bytes());
                    // No valid request can carry this 32-bit sentinel.
                    // Losing a native client cannot take down the shell.
                    let count = ui.workspace.pad.requests().unwrap_or(u32::MAX);
                    self.field(&count.to_le_bytes());
                }
                b'N'
            }
            Page::Library => b'.',
            Page::Profiles => b'%',
            Page::Access => b'&',
            Page::Discard => b'!',
            Page::Location => {
                self.field(&ui.location_status()?);
                b'@'
            }
            Page::Send => {
                let (stage, offset, focus, text) = ui.offer_status()?;
                self.field(&offset.to_le_bytes());
                self.field(&[focus]);
                self.field(text);
                if let Some(id) = ui.approved_document() {
                    self.document(ui.workspace.docs().get(id).map_err(|_| Error::Integrity)?);
                }
                stage
            }
            Page::Problem(e) => return Err(e),
            Page::Sheet(r) => {
                let release = super::library::review(r.start)?.release;
                self.field(&[route(r.selected()), code(r.start.item, Route::Adapted)?]);
                self.field(&release.version.to_le_bytes());
                self.field(&release.source);
                self.field(&r.rights.bits().to_le_bytes());
                if r.update { b'^' } else { b'?' }
            }
            Page::Application if ui.portal.phase() != Phase::Foreground => b'-',
            Page::Application => {
                let item = ui.active().ok_or(Error::State)?.item;
                let selection = ui.portal.selected()?;
                self.field(&[route(selection.route)]);
                self.field(&selection.release.source);
                let w = ui.window()?;
                self.field(&[u8::from(w.upgrade), u8::from(w.unsaved)]);
                self.field(&ui.scroll_offset().to_le_bytes());
                if let Some(selection) = w.selection {
                    self.field(&selection.field.to_le_bytes());
                    self.field(&(selection.span.anchor as u64).to_le_bytes());
                    self.field(&(selection.span.caret as u64).to_le_bytes());
                } else {
                    self.field(&[]);
                }
                if matches!(item, Item::Packing | Item::PackingUpdate) {
                    use super::appview::checklist::Control;
                    let focus = ui.checklist_focus();
                    let control = match focus.control {
                        None => 0,
                        Some(Control::Check(i)) => 1 + i,
                        Some(Control::Rename(i)) => 4 + i,
                        Some(Control::Field) => 7,
                        Some(Control::Save) => 8,
                        Some(Control::Cancel) => 9,
                    };
                    self.field(&[control, focus.editing.unwrap_or(255)]);
                }
                let picture = ui.portal.picture()?;
                stats = picture.stats;
                if let Some(t) = stats.timeline {
                    self.field(&t.callbacks.to_le_bytes());
                    self.field(&t.returns.to_le_bytes());
                    if let Some(code) = t.pending {
                        self.field(&[1]);
                        self.field(&code.to_le_bytes());
                    } else if let Some((code, result)) = t.delivered {
                        self.field(&[2]);
                        self.field(&code.to_le_bytes());
                        self.field(&result.to_le_bytes());
                    } else {
                        self.field(&[0]);
                    }
                }
                self.field(&stats.revision.to_le_bytes());
                if let Some(state) = picture.state() {
                    self.field(&match state {
                        State::Input => [1, 0],
                        State::Output => [2, 0],
                        State::Exit(v) => [3, v],
                        State::Signal(v) => [4, v],
                    });
                    self.field(picture.stdout());
                    self.field(picture.stderr());
                    if let Some(image) = picture.image() {
                        self.field(&picture.frame().to_le_bytes());
                        self.field(image);
                    }
                } else {
                    self.field(picture.controls.title.as_bytes());
                    self.field(&picture.controls.focus.to_le_bytes());
                    for n in picture.controls.nodes() {
                        self.field(&n.id.to_le_bytes());
                        self.field(&n.parent.to_le_bytes());
                        self.field(&[n.role as u8]);
                        self.field(&n.size_word().to_le_bytes());
                        self.field(n.text.as_bytes());
                        self.field(n.hint.as_bytes());
                        self.field(&n.value.to_le_bytes());
                        self.field(&n.maximum.to_le_bytes());
                        self.field(&[n.clickable as u8, n.enabled as u8, n.visible as u8]);
                    }
                }
                code(item, selection.route)?
            }
        };
        let mark = char::from(page);
        // Keep a bounded ASCII preview in the serial log. The digest
        // covers every presentation even after the preview fills up.
        match self.pages.len() {
            0..=255 => self.pages.push(mark.encode_utf8(&mut [0; 4]))?,
            256 => self.pages.push("+")?,
            _ => (),
        }
        self.field(&[page]);
        Ok((mark, stats))
    }
    pub fn result(&self) -> (&str, Digest) {
        (self.pages.as_str(), self.hash.clone().finalize())
    }
}
