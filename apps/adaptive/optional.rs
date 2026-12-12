//! Board integration of the optional application profile. This shell has
//! only the neutral SDK and the trusted catalog, never either foreign VM.
#![forbid(unsafe_code)]
use crate::{
    appdata::Private,
    catalog::{Catalog, Store},
    connected::{broker::Broker, keys::digest, mobile::Position},
    contract::{
        bridge::Preference,
        protocol::{Action, Channel, Item, LIMIT, Link, Start},
        types::{Cpu, Error, Rights},
        view::{Input, Role},
    },
    launch::{Change, Front, Retained},
    library,
    mailport::{self, Mailport},
    monitor::Monitor,
    native::{self, abi::*, call, line, ticks},
    portal::{Delivery, Portal},
    services::{
        connector::{self, Frame},
        font::Cache,
        render,
        terminal::Text,
        tree::Tree,
        ui::App,
        workspace::Workspace,
    },
    storage, video,
};
use core::fmt::Write;

fn signal(args: core::fmt::Arguments<'_>) {
    let mut text = Text::<320>::new();
    text.write_fmt(args).unwrap();
    line(text.as_str().as_bytes());
}

fn fix<S: Store>(gate: &mut Catalog<S>) {
    gate.fix(Some(Position {
        lat_e7: 512700001,
        lon_e7: -1050001,
        accuracy_m: 42,
        measured: ticks(),
    }))
    .unwrap();
}

/// All negative publications run under another synthetic account. None of
/// the checks may install a release in the interactive account.
#[inline(never)]
fn rejection<S: Store, C: Channel>(p: &mut Portal<S, C>, cpu: Cpu) {
    p.catalog().account(1).unwrap();
    let s = Start {
        item: Item::Trail,
        cpu,
        preference: Preference::Automatic,
    };
    for (item, error) in [
        (Item::Corrupt, Error::Signature),
        (Item::Unsupported, Error::Unsupported),
        (Item::Denied, Error::Policy),
    ] {
        assert_eq!(p.examine(Start { item, ..s }), Ok(Delivery::Refused(error)));
        assert_eq!(p.catalog().invocation(), None);
    }
    line(b"RAR-CHECK:ADMISSION");
    for (item, error) in [(Item::Fault, Error::Address), (Item::Spin, Error::Budget)] {
        assert_eq!(
            p.start(Start { item, ..s }, Rights::VIEW, ticks() + 5000, 2),
            Ok(Delivery::Refused(error))
        );
        assert_eq!(p.catalog().invocation(), None);
    }
    let both = Rights::VIEW.with(Rights::DOCUMENT);
    assert_eq!(
        p.start(
            Start {
                item: Item::Divide,
                ..s
            },
            both,
            ticks() + 5000,
            2
        ),
        Ok(Delivery::Visible)
    );
    let id = p
        .picture()
        .unwrap()
        .controls
        .nodes()
        .iter()
        .find(|n| n.role == Role::Button)
        .unwrap()
        .id;
    assert_eq!(
        p.act(Action::Event(Input::Activate(id))),
        Ok(Delivery::Refused(Error::Execute))
    );
    assert_eq!(p.catalog().invocation(), None);
    line(b"RAR-CHECK:BOUNDS");
    assert_eq!(p.start(s, both, ticks() + 5000, 2), Ok(Delivery::Visible));
    let old = p.command(Action::Finish);
    assert!(matches!(p.act(Action::Pause), Ok(Delivery::Hidden(_))));
    assert!(p.picture().is_err());
    assert!(matches!(p.act(Action::Stop), Ok(Delivery::Hidden(_))));
    assert_eq!(p.act(Action::Resume), Ok(Delivery::Visible));
    assert_eq!(p.deliver(old), Err(Error::Stale));
    p.catalog().revoke(old.invocation, Rights::VIEW).unwrap();
    assert!(p.picture().is_err());
    assert!(p.tick(ticks()).unwrap());
    p.catalog().account(0).unwrap();
    assert_eq!(p.catalog().installed(library::review(s).unwrap()), Ok(None));
    line(b"RAR-CHECK:REVOKED");
}

fn display<S: Store, C: Channel>(
    ui: &mut Front<'_, '_, S, C>,
    buffer: &mut Retained<'_>,
    cost: &mut Costs,
) {
    let start = ticks();
    let mut change = match ui.refresh(buffer) {
        Ok(value) => value,
        Err(e) => {
            ui.problem(e);
            ui.refresh(buffer).unwrap()
        }
    };
    if ui.tick(ticks()).unwrap() {
        buffer.invalidate();
        change = ui.refresh(buffer).unwrap();
    }
    let before = ticks();
    for &area in change.regions() {
        video::scan(ui.workspace.seat.active(), buffer.pixels(), area);
    }
    let end = ticks();
    cost.compose_ticks += before - start;
    cost.scan_ticks += end - before;
    let s = ui.screen();
    let total = (s.w * s.h) as u64;
    let submitted = change.pixels() as u64;
    cost.all_pixels += total;
    cost.pixels += submitted;
    if submitted == 0 {
        cost.skipped += 1;
    } else if submitted < total {
        cost.partial += 1;
        cost.max_partial = cost.max_partial.max(end - start);
    } else {
        cost.full += 1;
    }
}

#[inline(never)]
fn read<'a, S: Store, C: Channel>(
    ui: &mut Front<'_, '_, S, C>,
    bytes: &'a mut [u8; 11],
    buffer: &mut Retained<'_>,
    cost: &mut Costs,
) -> Frame<'a> {
    let mut pos = 0;
    loop {
        let now = ticks();
        let retired = ui.tick(now).unwrap();
        let changed = ui.autosave(now, storage::save).unwrap();
        if retired || changed {
            if ui.workspace.save_error.is_some() {
                line(b"RAR-WORK:UNSAVED");
            }
            display(ui, buffer, cost);
        }
        // The shell can remain idle indefinitely. Keep the read bounded,
        // sampling a fresh clock after any synchronous service or redraw.
        // The launcher owns a separate, absolute guest wall-clock bound.
        if let Some(b) = native::read(ticks().saturating_add(2)) {
            bytes[pos] = b;
            pos += 1;
            if connector::expected(&bytes[..pos]).unwrap() == Some(pos) {
                return connector::parse(&bytes[..pos]).unwrap();
            }
        }
    }
}

#[derive(Default)]
struct Costs {
    launch: u64,
    event: u64,
    redraw: u64,
    mode: u64,
    count: u16,
    rejected: u16,
    compose_ticks: u64,
    scan_ticks: u64,
    max_partial: u64,
    full: u32,
    partial: u32,
    skipped: u32,
    pixels: u64,
    all_pixels: u64,
}
#[inline(never)]
fn interact<S: Store, C: Channel>(ui: &mut Front<'_, '_, S, C>) {
    let mut frame = [0; video::MAX_PIXELS];
    let mut font = Cache::new();
    let mut packet = [0; 11];
    let mut monitoring = Monitor::new();
    let mut cost = Costs::default();
    let mut buffer = Retained::new(&mut frame, &mut font);
    video::mode(ui.workspace.seat.active().width);
    display(ui, &mut buffer, &mut cost);
    monitoring.observe(ui).unwrap();
    loop {
        line(b"RAR-LAB:NEXT");
        let event = read(ui, &mut packet, &mut buffer, &mut cost);
        let presented = ui.sequence();
        let before = ui.portal.command(Action::Finish);
        let started = ticks();
        let change = match ui.event(event, started) {
            Ok(change) => change,
            Err(Error::Stale) => {
                // Expiring between the final UART byte and dispatch also
                // invalidates the image. A mere replay keeps the prior image.
                if ui.sequence() != presented {
                    display(ui, &mut buffer, &mut cost);
                }
                cost.rejected += 1;
                continue;
            }
            _ => panic!(),
        };
        cost.count += 1;
        if ui.checkpoint(change, storage::save).is_err() {
            line(b"RAR-WORK:UNSAVED");
            display(ui, &mut buffer, &mut cost);
            continue;
        }
        if change == Change::Finish {
            break;
        }
        if change == Change::Mode {
            video::mode(ui.workspace.seat.active().width);
        }
        let dispatched = ticks() - started;
        let began = ticks();
        display(ui, &mut buffer, &mut cost);
        let paint = ticks() - began;
        let total = ticks() - started;
        cost.redraw = cost.redraw.max(paint);
        let after = ui.portal.command(Action::Finish);
        let (code, stats) = monitoring.observe(ui).unwrap();
        if before.invocation != after.invocation && after.invocation != 0 {
            cost.launch = cost.launch.max(total);
            signal(format_args!(
                "RAR-OPEN:{},{code},{},{dispatched},{paint},{total},{},{},{},{},{},{}",
                cost.count,
                ui.access().bits(),
                stats.instructions,
                stats.native,
                stats.calls,
                stats.translated,
                stats.peak,
                stats.revision
            ));
        } else if change == Change::Mode {
            cost.mode = cost.mode.max(total);
        } else {
            cost.event = cost.event.max(total);
        }
        if before.invocation != 0 && before != after {
            let n = ui.portal.exchanges();
            assert_eq!(ui.portal.deliver(before), Err(Error::Stale));
            assert_eq!(n, ui.portal.exchanges());
        }
    }
    assert_eq!(ui.portal.catalog().invocation(), None);
    assert!(!ui.workspace.dirty() && !ui.portal.failed());
    let (pages, hash) = monitoring.result();
    signal(format_args!("RAR-PAGES:{pages}"));
    let mut result = Text::<80>::new();
    for v in hash {
        write!(&mut result, "{v:02x}").unwrap();
    }
    signal(format_args!("RAR-MODEL:{}", result.as_str()));
    signal(format_args!(
        "RAR-REPAINT:{},{},{},{},{},{},{},{}",
        cost.full,
        cost.partial,
        cost.skipped,
        cost.pixels,
        cost.all_pixels,
        cost.compose_ticks,
        cost.scan_ticks,
        cost.max_partial
    ));
    signal(format_args!(
        "RAR-COST:{},{},{},{},{},{},{},{},{}",
        cost.count,
        cost.rejected,
        monitoring.notifications,
        cost.launch,
        cost.event,
        cost.mode,
        cost.redraw,
        ui.portal.exchanges(),
        core::mem::size_of_val(&frame) + core::mem::size_of_val(&font)
    ));
}

#[inline(never)]
fn native_return(w: &mut Workspace<'_>) {
    let wait = ticks() + 250;
    while call(LIVE, 0, 0) & 16 != 0 {
        assert!(ticks() < wait);
        native::park(5);
    }
    assert_eq!(call(LIVE, 0, 0), 0b1011);
    assert_eq!(call(SEND, 4, 0), DEAD);
    assert_eq!(call(RECV, 4, 0), DEAD);
    assert!(mailport::empty());
    w.app_library = false;
    w.cursor = None;
    w.switch(App::Notes).unwrap();
    let mut frame = [0; video::MAX_PIXELS];
    let mut font = Cache::new();
    let d = w.seat.active();
    let s = crate::services::layout::Scene::new(w).g.screen;
    assert!(render::physical(w, &mut frame, &mut font, s));
    video::scan(d, &frame, s);
    let a = call(STACK_SAMPLE, 0, 0);
    let b = call(STACK_SAMPLE, 4, 0);
    assert!(a > 0 && b > 0 && a < TOP - STACK && b < TOP - STACK);
    signal(format_args!("RAR-SAMPLED:{a},{b}"));
    line(b"RAR-LAB:RETURN");
    assert_eq!(native::read(ticks() + 500), Some(b'Y'));
    line(b"RAR-APP:NATIVE-RESUMED");
}

fn floor<S: Store, C: Channel>(p: &mut Portal<S, C>, cpu: Cpu, item: Item, version: u32) {
    let old = Start {
        item,
        cpu,
        preference: Preference::Direct,
    };
    assert_eq!(
        p.catalog().installed(library::review(old).unwrap()),
        Ok(Some(version))
    );
    assert_eq!(
        p.start(old, Rights::VIEW, ticks() + 5000, 1),
        Ok(Delivery::Refused(Error::Rollback))
    );
    assert_eq!(p.catalog().invocation(), None);
}

struct Journey {
    cpu: Cpu,
    resume: bool,
    detach: bool,
    routes: bool,
}

#[inline(never)]
fn run<'a>(
    journey: Journey,
    token: u32,
    docs: &'a mut [u8],
    size: usize,
    apps: &mut [u8],
    n: usize,
) {
    let Journey {
        cpu,
        resume,
        detach,
        routes,
    } = journey;
    let mut editor = [0; 128 * 1024];
    let session = u64::from(token) + 1;
    let (mut workspace, private) = if resume {
        let t = Tree::open(docs, size).unwrap();
        let id = t.resolve(0, "Journal/Coast path").unwrap();
        let mut w = Workspace::new(session, t, &mut editor, id, false).unwrap();
        w.gallery = id;
        (w, Tree::open(apps, n).unwrap())
    } else {
        let mut w = Workspace::sample(session, docs, &mut editor).unwrap();
        let t = Tree::fresh(apps).unwrap();
        // Commit two healthy banks before the first external action.
        for _ in 0..2 {
            w.save(storage::save).unwrap();
            storage::private(&t).unwrap();
        }
        (w, t)
    };
    let store = Private::open(private, storage::private).unwrap();
    let mut packet = [0; LIMIT];
    let link = Link::new(Mailport::shell(), &mut packet, true);
    let now = ticks();
    let mut broker = Broker::new(
        digest(&[b"RAR synthetic clients", &token.to_be_bytes()]),
        now,
    )
    .unwrap();
    broker.enroll(now, [1; 16]).unwrap();
    broker.enroll(now, [2; 16]).unwrap();
    // Slot 1 is reserved for lab refusal tests. Only 0 and 2 are visible.
    assert_eq!(broker.enroll(now, [3; 16]).unwrap(), 2);
    broker.activate(now, 0).unwrap();
    let mut p = Portal::new(Catalog::new(store, broker, now).with_clock(ticks), link);
    if detach {
        video::proof(&workspace);
        assert!(p.catalog().invocation().is_none());
    } else if !resume {
        rejection(&mut p, cpu);
    }
    fix(p.catalog());
    signal(format_args!("RAR-CPU:{}", cpu.machine()));
    interact(&mut Front::new(&mut workspace, &mut p, cpu));
    if routes {
        floor(&mut p, cpu, Item::Waypoints, if resume { 3 } else { 2 });
        floor(&mut p, cpu, Item::Sum, 2);
        line(b"RAR-CHECK:BOTH-FLOORS");
    } else {
        floor(&mut p, cpu, Item::Trail, 2);
        line(b"RAR-CHECK:ROLLBACK");
    }
    if detach {
        p.shutdown().unwrap();
        assert!(p.retired() && p.session().is_none());
        line(b"RAR-CONTINUE:ACK-RELEASE");
    } else {
        p.isolate().unwrap();
    }
    native_return(&mut workspace);
    workspace.save(storage::save).unwrap();
    if detach {
        video::proof(&workspace);
    }
    line(b"RAR-APP:STORAGE-OK");
}
pub fn session(mode: u8, token: u32) {
    let detach = mode.eq_ignore_ascii_case(&b'E');
    let routes = matches!(mode.to_ascii_uppercase(), b'I' | b'K');
    let cpu = if matches!(mode.to_ascii_uppercase(), b'G' | b'I')
        || (detach && cfg!(target_arch = "x86_64"))
    {
        Cpu::Arm64
    } else {
        Cpu::X64
    };
    let resume = mode.is_ascii_lowercase();
    storage::volumes(resume, |docs, size, apps, n| {
        run(
            Journey {
                cpu,
                resume,
                detach,
                routes,
            },
            token,
            docs,
            size,
            apps,
            n,
        )
    });
}
