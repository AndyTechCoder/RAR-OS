//! One-use lab driver. UART is only the compact panel and dock cable in
//! this build. A report is polled, checked and presented before the next.
#![forbid(unsafe_code)]
use super::*;
use crate::{
    contract::types::Result,
    launch::AppSeat,
    services::{
        connector::Event,
        display::{Change as Device, KEYBOARD, POINTER, TOUCH},
        workspace::{EXTERNAL, PANEL},
    },
};

const MAX: usize = 81;

pub fn panel<S: Store, C: Channel>(ui: &Front<'_, '_, S, C>, event: Event<'_>, used: bool) -> bool {
    let display = ui.workspace.seat.active();
    match event {
        Event::Change(Device::Dock(d, flags)) => {
            !used
                && display == PANEL
                && d == EXTERNAL
                && flags == KEYBOARD | POINTER
                && ui.active().is_some()
        }
        Event::Change(Device::Undock(id, TOUCH)) => {
            used && display == EXTERNAL && id == EXTERNAL.id
        }
        Event::Touch(..) | Event::Text(TOUCH, _) => display == PANEL,
        Event::Stop => used && display == PANEL,
        _ => false,
    }
}

fn wait<S: Store, C: Channel>(seat: &mut AppSeat, ui: &mut Front<'_, '_, S, C>) -> Result<()> {
    let now = ticks();
    seat.tick(ui, now)?;
    if ui.autosave(now, storage::save)? || ui.exhausted() {
        return Err(Error::Stale);
    }
    Ok(())
}

#[inline(never)]
pub fn run<S: Store, C: Channel>(
    ui: &mut Front<'_, '_, S, C>,
    buffer: &mut Retained<'_>,
    cost: &mut Costs,
    monitoring: &mut Monitor,
    count: usize,
) -> Result<()> {
    if !(1..=MAX).contains(&count) {
        return Err(Error::Budget);
    }
    let mut seat = AppSeat::bind(ui, ticks())?;
    let first = ui.portal.picture()?.stats.revision;
    let before = ui.portal.exchanges();
    if call(SEAT, 1, 0) != 0 {
        return Err(Error::Denied);
    }
    let start = ticks();
    let idle = call(IDLE, 0, 0);
    for _ in 0..12 {
        wait(&mut seat, ui)?;
        if call(SEAT, 2, 0) != RETRY {
            return Err(Error::Stale);
        }
        native::park(1);
    }
    let idle = call(IDLE, 0, 0) - idle;
    let span = ticks() - start;
    if idle == 0 || idle > span || span < 12 {
        return Err(Error::State);
    }
    let mut polls = 0;
    let mut samples = [0u64; MAX];
    let mut used = 0;
    for _ in 0..count {
        line(b"RAR-LAB:INPUT");
        let deadline = ticks().checked_add(300).ok_or(Error::Budget)?;
        let (began, word) = loop {
            wait(&mut seat, ui)?;
            let now = ticks();
            if now >= deadline {
                return Err(Error::Interrupted);
            }
            let value = call(SEAT, 2, 0);
            if value == DENIED {
                return Err(Error::Closed);
            }
            if value != RETRY {
                break (now, value);
            }
            polls += 1;
            native::park(1);
        };
        let now = ticks();
        if now >= deadline {
            return Err(Error::Interrupted);
        }
        let old = ui.portal.command(Action::Finish);
        let Some(change) = seat.submit(ui, word, now)? else {
            continue;
        };
        if change != Change::View || ui.checkpoint(change, storage::save).is_err() {
            return Err(Error::State);
        }
        cost.count += 1;
        let paint = ticks();
        display(ui, buffer, cost);
        let end = ticks();
        cost.redraw = cost.redraw.max(end - paint);
        cost.event = cost.event.max(end - began);
        samples[used] = end - began;
        used += 1;
        monitoring.observe(ui)?;
        let new = ui.portal.command(Action::Finish);
        if new.invocation != old.invocation {
            return Err(Error::Stale);
        }
        if old != new {
            let n = ui.portal.exchanges();
            if ui.portal.deliver(old) != Err(Error::Stale) || ui.portal.exchanges() != n {
                return Err(Error::State);
            }
        }
    }
    wait(&mut seat, ui)?;
    let last = ui.portal.picture()?.stats.revision;
    let exchanges = ui.portal.exchanges() - before;
    let peak = call(SEAT, 3, 0);
    seat.retire(ui);
    if !(1..=32).contains(&peak)
        || used == 0
        || exchanges == 0
        || last <= first
        || call(SEAT, 0, 0) != 0
        || ui.workspace.cursor.is_some()
    {
        return Err(Error::State);
    }
    for op in [2, 3, 1, 0] {
        if call(SEAT, op, 0) != DENIED {
            return Err(Error::Denied);
        }
    }
    samples[..used].sort_unstable();
    signal(format_args!(
        "RAR-DEVICE:{count},{used},{},{first},{last},{exchanges},{peak},{polls},{idle},{span},{},{},{}",
        seat.cancellations(),
        samples[(used - 1) / 2],
        samples[(used * 95).div_ceil(100) - 1],
        samples[used - 1]
    ));
    Ok(())
}
