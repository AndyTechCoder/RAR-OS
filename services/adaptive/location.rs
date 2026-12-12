//! A trusted, one-reading location prompt. The worker supplies neither
//! layout nor labels and receives no input while the prompt is visible.
#![forbid(unsafe_code)]
use super::{
    super::{catalog::REQUEST, contract::view::Answer, services::ui::Ink},
    Action, Canvas, Channel, Error, Face, Front, Item, Page, Phase, Profile, Rect, Result, Rights,
    Start, Store, Style, appview, art, library,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Target {
    Area,
    Exact,
    Decline,
    Allow,
    Close,
}
const ORDER: [Target; 5] = [
    Target::Area,
    Target::Exact,
    Target::Decline,
    Target::Allow,
    Target::Close,
];

#[derive(Clone, Copy)]
pub(super) struct Decision {
    source: Start,
    account: (usize, u64),
    invocation: u64,
    epoch: u64,
    deadline: u64,
    choice: Option<Answer>,
    focus: Option<Target>,
}
impl Decision {
    fn enabled(self, t: Target) -> bool {
        t != Target::Allow || self.choice.is_some()
    }
    fn cycle(self, forward: bool) -> Target {
        let current = ORDER.iter().position(|&t| Some(t) == self.focus);
        let n = ORDER.len();
        let at = current.unwrap_or(if forward { n - 1 } else { 0 });
        for i in 1..=n {
            let next = ORDER[(at + if forward { i } else { n - i }) % n];
            if self.enabled(next) {
                return next;
            }
        }
        Target::Close
    }
}

struct Layout {
    screen: Rect,
    panel: Rect,
    controls: [Rect; 5],
    style: Style,
}
impl Layout {
    fn new(screen: Rect, style: Style) -> Result<Self> {
        if screen.w < 256 || screen.h < 384 {
            return Err(Error::Bounds);
        }
        let width = (screen.w - 24).min(384);
        let height = (screen.h - 24).min(388);
        let panel = Rect::new(
            (screen.w - width) / 2,
            (screen.h - height) / 2,
            width,
            height,
        );
        let x = panel.x + 14;
        let w = width - 28;
        let base = panel.bottom() - 62;
        let half = (w - 8) / 2;
        let top = panel.y + 134;
        let option = (base - top - 24) / 2;
        let controls = [
            Rect::new(x, top, w, option),
            Rect::new(x, top + option + 8, w, option),
            Rect::new(x, base, half, 48),
            Rect::new(x + half + 8, base, w - 8 - half, 48),
            Rect::new(panel.right() - 54, panel.y + 8, 46, 46),
        ];
        Ok(Self {
            screen,
            panel,
            controls,
            style,
        })
    }
    fn hit(&self, x: i32, y: i32) -> Option<Target> {
        self.controls
            .iter()
            .position(|r| r.contains(x, y))
            .map(|i| ORDER[i])
    }
    fn text(
        &self,
        c: &mut Canvas<'_>,
        r: Rect,
        text: &str,
        mut face: Face,
        ink: Ink,
        center: bool,
    ) -> Result<()> {
        while face.measure(text) + 2 > r.w {
            if face.height() <= 12 {
                return Err(Error::Bounds);
            }
            face = Face::regular((face.height() - 1) as u8);
        }
        if face.height() + 2 > r.h || r.clip(self.panel) != r {
            return Err(Error::Bounds);
        }
        c.label(r, text, face, ink, center);
        Ok(())
    }
    fn draw(&self, c: &mut Canvas<'_>, decision: Decision, profile: Profile) -> Result<()> {
        let b = self.panel;
        let st = self.style;
        let p = st.color;
        art::behind(c, self.screen, b, st.corner, st.high_contrast);
        c.rounded(b, st.corner, p.paper);
        let top = |y, h| Rect::new(b.x + 16, b.y + y, b.w - 32, h);
        let icon = Rect::new(b.x + 16, b.y + 14, 36, 36);
        appview::icon(c, Item::Lookout, icon);
        let id = |y, h| Rect::new(icon.right() + 10, b.y + y, b.w - 120, h);
        self.text(c, id(9, 24), "Lookout", st.label, p.ink, false)?;
        self.text(
            c,
            id(31, 22),
            match profile {
                Profile::Personal => "Personal",
                Profile::Work => "Work",
            },
            st.meta,
            p.muted,
            false,
        )?;
        self.text(c, top(59, 40), "Use location?", st.title, p.ink, false)?;
        self.text(
            c,
            top(100, 24),
            "Check accuracy once",
            st.body,
            p.muted,
            false,
        )?;
        let corner = st.item_corner;
        for (target, r) in ORDER.into_iter().zip(self.controls) {
            if decision.focus == Some(target) {
                c.rounded(r.inset(-3, -3), corner + 3, p.ink);
                c.rounded(r.inset(-1, -1), corner + 1, p.paper);
            }
            match target {
                Target::Close => {
                    let (x, y) = r.center();
                    c.disc(x, y, 15, p.pane);
                    for dy in [-5, 5] {
                        c.line((x - 5, y + dy), (x + 5, y - dy), 2, p.ink);
                    }
                }
                Target::Area | Target::Exact => {
                    let (scope, title, detail) = if target == Target::Area {
                        (Answer::Approximate, "Approximate", "Area only")
                    } else {
                        (Answer::Precise, "Precise", "Includes area")
                    };
                    let active = decision.choice == Some(scope);
                    let base = if active { p.selected } else { p.pane };
                    c.rounded(r, corner, if active { p.accent } else { p.rule });
                    c.rounded(r.inset(2, 2), corner - 2, base);
                    let (_, y) = r.center();
                    let x = r.x + 24;
                    c.disc(x, y, 10, if active { p.accent } else { p.muted });
                    c.disc(x, y, 8, base);
                    if active {
                        c.disc(x, y, 5, p.accent);
                    }
                    let label = |y, h| Rect::new(r.x + 46, y, r.w - 56, h);
                    self.text(c, label(y - 24, 25), title, st.heading, p.ink, false)?;
                    self.text(c, label(y + 2, 21), detail, st.meta, p.muted, false)?;
                }
                Target::Decline | Target::Allow => {
                    let (title, bg, ink) = match target {
                        Target::Decline => ("Decline", p.selected, p.accent),
                        _ if decision.enabled(target) => ("Allow once", p.accent, p.on_accent),
                        _ => ("Allow once", p.pane, p.muted),
                    };
                    c.rounded(r, corner, bg);
                    self.text(c, r.inset(4, 0), title, st.label, ink, true)?;
                }
            }
        }
        Ok(())
    }
}

impl<S: Store, C: Channel> Front<'_, '_, S, C> {
    pub(super) fn begin_location(&mut self, deadline: u64) -> Result<()> {
        let source = self.active.ok_or(Error::Closed)?;
        if self.page != Page::Application
            || source.item != Item::Lookout
            || self.unsaved()
            || self.location.is_some()
            || self.portal.phase() != Phase::Paused
            || self.grants != Rights::VIEW
        {
            return Err(Error::State);
        }
        let account = self.portal.session().ok_or(Error::Stale)?;
        let cmd = self.portal.command(Action::Finish);
        self.show(Page::Location);
        self.location = Some(Decision {
            source,
            account,
            invocation: cmd.invocation,
            epoch: cmd.epoch,
            deadline,
            choice: None,
            focus: None,
        });
        self.validate_location()
    }
    pub(super) fn validate_location(&mut self) -> Result<()> {
        let d = self.location.ok_or(Error::Stale)?;
        let cmd = self.portal.command(Action::Finish);
        if self.page != Page::Location
            || Some(d.source) != self.active
            || Some(d.account) != self.portal.session()
            || self.profile().is_none()
            || cmd.invocation != d.invocation
            || cmd.epoch != d.epoch
            || self.portal.selected()? != library::review(d.source)?
        {
            return Err(Error::Revoked);
        }
        self.portal.awaiting_location(d.deadline)
    }
    pub(super) fn reflow_location(&mut self) {
        if let Some(d) = &mut self.location {
            d.choice = None;
            d.focus = None;
        }
    }
    pub(super) fn expired_location(&self, now: u64) -> bool {
        self.location.is_some_and(|d| now >= d.deadline)
    }
    fn layout_location(&self) -> Result<Layout> {
        Layout::new(self.screen(), Style::from(self.workspace.preferences))
    }
    pub(super) fn paint_location(&self, c: &mut Canvas<'_>) -> Result<()> {
        self.layout_location()?.draw(
            c,
            self.location.ok_or(Error::State)?,
            self.profile().ok_or(Error::Revoked)?,
        )
    }
    pub(super) fn tap_location(&mut self, x: i32, y: i32) -> Result<()> {
        let hit = self.layout_location()?.hit(x, y);
        self.location.as_mut().ok_or(Error::State)?.focus = None;
        if let Some(t) = hit {
            self.pick_location(t)?;
        }
        Ok(())
    }
    pub(super) fn key_location(&mut self, key: u8) -> Result<()> {
        let d = self.location.as_mut().ok_or(Error::State)?;
        let target = match key {
            1 => d.focus,
            2 => Some(Target::Close),
            3 | 4 | 10..=13 => {
                d.focus = Some(d.cycle(matches!(key, 3 | 11 | 13)));
                None
            }
            _ => None,
        };
        if let Some(t) = target {
            self.pick_location(t)?;
        }
        Ok(())
    }
    fn pick_location(&mut self, t: Target) -> Result<()> {
        let d = self.location.as_mut().ok_or(Error::State)?;
        match t {
            Target::Area => d.choice = Some(Answer::Approximate),
            Target::Exact => d.choice = Some(Answer::Precise),
            Target::Decline => return self.answer_location(Answer::Deny),
            Target::Close => return self.answer_location(Answer::Cancel),
            Target::Allow => {
                if let Some(chosen) = d.choice {
                    return self.answer_location(chosen);
                }
            }
        }
        Ok(())
    }
    pub(super) fn answer_location(&mut self, answer: Answer) -> Result<()> {
        self.validate_location()?;
        self.show(Page::Application);
        self.invoke(Action::Answer(REQUEST, answer, self.orientation()))
    }
    /// Bounded lab observations exclude clock values and internal handles.
    pub(crate) fn location_status(&self) -> Result<[u8; 2]> {
        let d = self.location.ok_or(Error::State)?;
        let chosen = match d.choice {
            None => 0,
            Some(Answer::Approximate) => 1,
            Some(Answer::Precise) => 2,
            _ => return Err(Error::State),
        };
        let focus = ORDER
            .iter()
            .position(|&t| Some(t) == d.focus)
            .map_or(0, |i| i as u8 + 1);
        Ok([chosen, focus])
    }
}
