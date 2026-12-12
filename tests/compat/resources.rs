//! End-to-end checks for genuine signed resource lookup. Compare the
//! interpreted and translated activity, including original work counts.
use super::{
    Cpu, Error, Rights, Text,
    android::{Activity, Costs, Limits, Plan, Program},
    archive::Archive,
    bridge::{Preference, Route, Unsupported},
    bytes, digest,
    host::Host,
    view::{
        Input,
        Orientation::{self, Landscape, Portrait},
        Phase, Role, Surface,
    },
};
use core::cell::Cell;
const CPUS: [Cpu; 2] = [Cpu::Arm64, Cpu::X64];
const ROUTES: [Preference; 2] = [Preference::Automatic, Preference::Direct];
const SOURCE: &str = include_str!("postcard.hex");
const UPDATE: &str = include_str!("postcard2.hex");

fn inspect<R>(source: &str, cpu: Cpu, run: impl FnOnce(&Program<'_>) -> R) -> R {
    let raw = bytes(source);
    let pin = bytes(include_str!("pinned.hex")).try_into().unwrap();
    let mut code = [0; 16384];
    let mut scratch = [0; 16384];
    let app = Program::admit(&raw, &pin, cpu, &mut code, &mut scratch).unwrap();
    assert_eq!(app.original(), raw);
    assert_eq!(app.release().source, digest(&[&raw]));
    assert_eq!(app.release().name.as_str(), "org.example.postcard");
    assert_eq!(app.release().request, Rights::DOCUMENT.with(Rights::VIEW));
    assert_eq!(app.code().classes().len(), 2);
    assert!(app.resources().is_some());
    run(&app)
}
fn text<'a>(a: &'a Activity<'_>, i: usize) -> &'a str {
    a.view().nodes()[i].text.as_str()
}
fn status<'a>(a: &'a Activity<'_>) -> &'a str {
    text(a, a.view().nodes().len() - 1)
}
fn button(a: &Activity<'_>, n: usize) -> u32 {
    a.view()
        .nodes()
        .iter()
        .filter(|n| n.role == Role::Button)
        .nth(n)
        .unwrap()
        .id
}
fn edit(a: &mut Activity<'_>, s: &str) {
    let id = a.view().nodes()[2].id;
    assert_eq!(a.view().nodes()[2].role, Role::Edit);
    if a.view().focus != id {
        a.deliver(a.view().event(Input::Focus(id))).unwrap();
    }
    a.deliver(a.view().event(Input::Replace(id, Text::new(s).unwrap())))
        .unwrap();
}
fn tap(a: &mut Activity<'_>, n: usize) {
    a.deliver(a.view().event(Input::Activate(button(a, n))))
        .unwrap();
}
fn record(a: &Activity<'_>) -> (Surface, Costs) {
    let mut work = a.costs();
    assert_eq!(a.route().original(), work.plan_operations == 0);
    work.plan_operations = 0;
    (a.view().clone(), work)
}

fn run(app: &Program<'_>, pref: Preference) -> Vec<(Surface, Costs)> {
    let permission = Cell::new(Rights::ALL);
    let mut host = Host::new(&permission);
    let mut plan = Plan::EMPTY;
    let mut views = vec![];
    {
        let mut a = app
            .start(pref, &mut host, &mut [], &mut plan, Limits::MAX)
            .unwrap();
        assert_eq!(a.orientation(), Portrait);
        let wrapped = app.original() == bytes(include_str!("postwide.hex"));
        assert_eq!(
            a.view().nodes()[0].height == super::view::Extent::Fill,
            wrapped
        );
        assert_eq!(
            a.view().nodes()[3].width == super::view::Extent::Wrap,
            wrapped
        );
        assert_eq!(text(&a, 1), "A note from home");
        assert_eq!(a.view().nodes()[2].hint.as_str(), "Your message");
        assert_eq!(status(&a), "Private · café");
        assert_eq!(a.route(), app.route(pref).unwrap());
        let ids = a.view().nodes().iter().map(|n| n.id).collect::<Vec<_>>();
        assert!(ids.iter().all(|&id| id > 0 && id < 0x7f000000));
        views.push(record(&a));
        let draft = "At the pier · 9";
        edit(&mut a, draft);
        let stale = a.view().event(Input::Activate(button(&a, 0)));
        let focus = a.view().focus;
        let before = a.costs();
        a.resize_to(Landscape).unwrap();
        assert_eq!(a.view().focus, focus);
        assert!(
            a.view()
                .nodes()
                .iter()
                .map(|n| n.id)
                .eq(ids.iter().copied())
        );
        assert_eq!(text(&a, 2), draft);
        assert_eq!(text(&a, 1), "Postcard studio");
        assert_eq!(status(&a), "Only on this device");
        assert_eq!(a.view().nodes()[2].hint.as_str(), "Write your message here");
        assert_eq!(a.costs().allocations, before.allocations);
        assert_eq!(a.costs().timeline.callbacks, 0);
        assert_eq!(a.costs().instructions, before.instructions);
        assert_eq!(a.deliver(stale), Err(Error::Stale));
        views.push(record(&a));
        tap(&mut a, 0);
        assert_eq!(a.costs().timeline.pending, Some(37));
        assert_eq!(text(&a, 1), "Preview postcard");
        let child = a.view().focus;
        assert_ne!(focus, child);
        assert_eq!(text(&a, 2), draft);
        assert_eq!(
            a.deliver(a.view().event(Input::Activate(ids[3]))),
            Err(Error::Denied)
        );
        assert_eq!(
            a.view()
                .nodes()
                .iter()
                .any(|n| n.role == Role::Busy && n.value == 0 && n.maximum == 0),
            app.release().version == 2
        );
        edit(&mut a, "Discard me");
        let callbacks = a.costs().lifecycle;
        a.resize_to(Portrait).unwrap();
        assert_eq!(a.view().focus, child);
        assert_eq!(a.costs().timeline.pending, Some(37));
        assert_eq!(a.costs().lifecycle, callbacks);
        assert_eq!(text(&a, 1), "Your postcard");
        assert_eq!(text(&a, 2), "Discard me");
        views.push(record(&a));
        a.deliver(a.view().event(Input::Back)).unwrap();
        assert_eq!(a.costs().timeline.delivered, Some((37, 0)));
        assert_eq!(a.costs().timeline.returns, 1);
        assert_eq!(text(&a, 1), "A note from home");
        assert_eq!(text(&a, 2), draft);
        assert_eq!(status(&a), "Draft unchanged");
        assert_eq!(a.view().focus, ids[3]);
        assert_eq!(a.costs().writes, 0);
        tap(&mut a, 0);
        edit(&mut a, "Málaga 🌅");
        let c = a.view().focus;
        a.pause().unwrap();
        a.stop().unwrap();
        a.resume_on(Landscape).unwrap();
        assert_eq!(a.view().focus, c);
        assert_eq!(a.orientation(), Landscape);
        assert_eq!(text(&a, 2), "Málaga 🌅");
        assert_eq!(text(&a, 1), "Preview postcard");
        tap(&mut a, 0);
        assert_eq!(a.costs().timeline.delivered, Some((37, -1)));
        assert_eq!(a.costs().timeline.returns, 2);
        assert_eq!(text(&a, 1), "Postcard studio");
        assert_eq!(text(&a, 2), "Málaga 🌅");
        assert_eq!(status(&a), "Changes kept");
        assert_eq!(a.costs().writes, 0);
        views.push(record(&a));
        tap(&mut a, 1);
        assert_eq!(status(&a), "Saved on this device");
        assert_eq!(a.costs().writes, 1);
        a.resize_to(Portrait).unwrap();
        assert_eq!(text(&a, 1), "A note from home");
        assert_eq!(status(&a), "Saved on this device");
        assert_eq!(a.costs().writes, 1);
        views.push(record(&a));
        a.finish().unwrap();
        assert_eq!(a.phase(), Phase::Destroyed);
    }
    {
        let a = app
            .start_in(pref, &mut host, &mut [], &mut plan, Limits::MAX, Landscape)
            .unwrap();
        assert_eq!(text(&a, 1), "Postcard studio");
        assert_eq!(text(&a, 2), "Málaga 🌅");
        assert_eq!(status(&a), "Only on this device");
        assert_eq!(a.costs().timeline.returns, 0);
        views.push(record(&a));
    }
    assert_eq!(host.closed, vec![1, 2]);
    assert_eq!(host.opened.len(), 2);
    assert_eq!(host.writes.len(), 1);
    assert!(host.notices.is_empty() && host.locations == 0);
    views
}
#[test]
fn direct_and_adapted_resources_preserve_two_activity_stacks() {
    assert_eq!(Orientation::from_size(320, 480), Portrait);
    assert_eq!(Orientation::from_size(480, 480), Portrait);
    assert_eq!(Orientation::from_size(512, 384), Landscape);
    for src in [
        SOURCE,
        UPDATE,
        include_str!("postwide.hex"),
        include_str!("postowner.hex"),
    ] {
        for cpu in CPUS {
            inspect(src, cpu, |app| {
                let fallback = app.release().version == 2;
                assert_eq!(
                    app.route(Preference::Automatic),
                    Ok(if fallback {
                        Route::Fallback(Unsupported::ProgressIndicator)
                    } else {
                        Route::Adapted
                    })
                );
                if fallback {
                    assert_eq!(
                        app.route(Preference::RequireAdaptation),
                        Err(Error::Unsupported)
                    );
                }
                let direct = run(app, Preference::Direct);
                assert_eq!(direct, run(app, Preference::Automatic));
            });
        }
    }
}

#[test]
fn only_signed_resources_control_xml_strings_and_lookup() {
    let mut dex = None;
    for (source, title) in [
        (SOURCE, "A note from home"),
        (include_str!("poststring.hex"), "A note from Rome"),
        (include_str!("postxml.hex"), "A day at sea"),
    ] {
        inspect(source, Cpu::Arm64, |app| {
            let pin = bytes(include_str!("pinned.hex")).try_into().unwrap();
            let mut scratch = [0; 16384];
            let signed = Archive::open(app.original(), &pin, &mut scratch).unwrap();
            let expected = signed
                .extract("classes.dex", &mut scratch)
                .unwrap()
                .to_vec();
            assert_eq!(dex.get_or_insert(expected.clone()), &expected);
            for pref in ROUTES {
                let rights = Cell::new(Rights::VIEW);
                let mut host = Host::new(&rights);
                let mut plan = Plan::EMPTY;
                {
                    let mut a = app
                        .start(pref, &mut host, &mut [], &mut plan, Limits::MAX)
                        .unwrap();
                    assert_eq!(text(&a, 1), title);
                    edit(&mut a, "Hold");
                    tap(&mut a, 1);
                    assert_eq!(text(&a, 2), "Hold");
                    assert_eq!(status(&a), "Storage is off");
                    a.resize_to(Landscape).unwrap();
                    assert_eq!(status(&a), "Storage is off");
                }
                assert!(host.writes.is_empty());
                assert_eq!(host.opened.len(), 1);
            }
        })
    }
}

#[test]
fn checking_cast_targets_and_arguments_with_no_effect_replay() {
    for src in [
        include_str!("postcast.hex"),
        include_str!("posttype.hex"),
        include_str!("postmissing.hex"),
        include_str!("postbadtext.hex"),
        include_str!("postnull.hex"),
    ] {
        inspect(src, Cpu::X64, |app| {
            for pref in ROUTES {
                let grant = Cell::new(Rights::ALL);
                let mut h = Host::new(&grant);
                let mut plan = Plan::EMPTY;
                assert!(
                    app.start(pref, &mut h, &mut [], &mut plan, Limits::MAX)
                        .is_err()
                );
                assert_eq!(h.opened.len(), 1);
                assert_eq!(h.closed, vec![1]);
                assert!(h.writes.is_empty());
            }
        })
    }
    for src in [
        include_str!("postclear.hex"),
        include_str!("postsecond.hex"),
    ] {
        inspect(src, Cpu::Arm64, |app| {
            for pref in ROUTES {
                let grant = Cell::new(Rights::ALL);
                let mut h = Host::new(&grant);
                let mut plan = Plan::EMPTY;
                let mut a = app
                    .start(pref, &mut h, &mut [], &mut plan, Limits::MAX)
                    .unwrap();
                let action = button(&a, 0);
                assert!(!a.view().find(action).unwrap().clickable);
                assert_eq!(
                    a.deliver(a.view().event(Input::Activate(action))),
                    Err(Error::Denied)
                );
                assert_eq!(a.costs().writes, 0);
                if src == include_str!("postsecond.hex") {
                    assert!(action > 6);
                    assert_eq!(
                        a.deliver(a.view().event(Input::Activate(4))),
                        Err(Error::Denied)
                    );
                }
            }
        })
    }
}

#[test]
fn clicking_an_edit_field_delivers_the_listener_once_and_keeps_the_draft() {
    for cpu in CPUS {
        inspect(include_str!("posttouch.hex"), cpu, |app| {
            for pref in ROUTES {
                let permission = Cell::new(Rights::ALL);
                let mut host = Host::new(&permission);
                let mut plan = Plan::EMPTY;
                let mut a = app
                    .start(pref, &mut host, &mut [], &mut plan, Limits::MAX)
                    .unwrap();
                edit(&mut a, "Draft");
                let id = a.view().nodes()[2].id;
                let event = a.view().event(Input::Activate(id));
                assert!(a.view().nodes()[2].clickable);
                assert_eq!(status(&a), "Private · café");
                let before = a.costs();
                a.deliver(event).unwrap();
                // Exactly one callback with getText, toString, getId and setText.
                assert_eq!(a.costs().services - before.services, 4);
                assert_eq!(a.costs().events - before.events, 1);
                assert_eq!(a.view().focus, id);
                assert_eq!(text(&a, 2), "Draft");
                assert_eq!(status(&a), "A day at sea");
                let after = record(&a);
                assert_eq!(a.deliver(event), Err(Error::Stale));
                assert_eq!(record(&a), after);
            }
        });
    }
}

#[test]
fn authentic_but_invalid_resources_and_code_are_rejected_during_admission() {
    let pin = bytes(include_str!("pinned.hex")).try_into().unwrap();
    let mut code = [0; 16384];
    let mut scratch = [0; 16384];
    for (name, src) in [
        ("postdesc", include_str!("postdesc.hex")),
        ("postdispatch", include_str!("postdispatch.hex")),
        ("postinteger", include_str!("postinteger.hex")),
        ("postprimitive", include_str!("postprimitive.hex")),
        ("postindex", include_str!("postindex.hex")),
        ("postuninit", include_str!("postuninit.hex")),
        ("postjoin", include_str!("postjoin.hex")),
        ("postsplit", include_str!("postsplit.hex")),
        ("resdefault", include_str!("resdefault.hex")),
        ("resvalue", include_str!("resvalue.hex")),
        ("resindex", include_str!("resindex.hex")),
        ("resbool", include_str!("resbool.hex")),
        ("reskey", include_str!("reskey.hex")),
        ("resoverlap", include_str!("resoverlap.hex")),
        ("resoffset", include_str!("resoffset.hex")),
        ("resqual", include_str!("resqual.hex")),
        ("resconfig", include_str!("resconfig.hex")),
        ("rescount", include_str!("rescount.hex")),
        ("resmask", include_str!("resmask.hex")),
        ("respackage", include_str!("respackage.hex")),
        ("respools", include_str!("respools.hex")),
        ("resterm", include_str!("resterm.hex")),
        ("respath", include_str!("respath.hex")),
        ("resduplicate", include_str!("resduplicate.hex")),
        ("resvariant", include_str!("resvariant.hex")),
        ("resforeign", include_str!("resforeign.hex")),
        ("reswrong", include_str!("reswrong.hex")),
        ("resabsent", include_str!("resabsent.hex")),
        ("resraw", include_str!("resraw.hex")),
        ("resattr", include_str!("resattr.hex")),
        ("resnsattr", include_str!("resnsattr.hex")),
        ("resconstant", include_str!("resconstant.hex")),
        ("resposition", include_str!("resposition.hex")),
        ("resnamespace", include_str!("resnamespace.hex")),
        ("resmap", include_str!("resmap.hex")),
        ("rescompressed", include_str!("rescompressed.hex")),
        ("resalign", include_str!("resalign.hex")),
        ("resmissing", include_str!("resmissing.hex")),
        ("resextra", include_str!("resextra.hex")),
        ("resnone", include_str!("resnone.hex")),
    ] {
        let raw = bytes(src);
        Archive::open(&raw, &pin, &mut scratch).unwrap();
        for cpu in CPUS {
            let error = Program::admit(&raw, &pin, cpu, &mut code, &mut scratch).err();
            assert!(
                matches!(
                    error,
                    Some(
                        Error::Format
                            | Error::Bounds
                            | Error::Budget
                            | Error::InvalidCode
                            | Error::Unsupported
                    )
                ),
                "{name} {error:?}"
            );
        }
    }
    let mut changed = bytes(SOURCE);
    let from = b"note from home";
    let at = changed.windows(from.len()).position(|s| s == from).unwrap();
    changed[at] ^= 1;
    assert!(matches!(
        Archive::open(&changed, &pin, &mut scratch),
        Err(Error::Integrity | Error::Signature)
    ));
}

#[test]
fn alternating_orientation_never_reallocates_edits_or_dispatches_callbacks() {
    inspect(SOURCE, Cpu::Arm64, |app| {
        for pref in ROUTES {
            let rights = Cell::new(Rights::ALL);
            let mut host = Host::new(&rights);
            let mut plan = Plan::EMPTY;
            let mut a = app
                .start(pref, &mut host, &mut [], &mut plan, Limits::MAX)
                .unwrap();
            tap(&mut a, 0);
            let draft = "北".repeat(128);
            edit(&mut a, &draft);
            let before = a.costs();
            let focused = a.view().focus;
            for i in 0..500 {
                a.resize_to(if i % 2 == 0 { Landscape } else { Portrait })
                    .unwrap();
                assert_eq!(a.view().focus, focused);
                assert_eq!(text(&a, 2), draft);
                assert_eq!(a.costs().timeline.pending, Some(37));
                assert_eq!(a.costs().timeline.returns, 0);
                assert_eq!(a.costs().allocations, before.allocations);
                assert_eq!(a.costs().services, before.services);
                assert_eq!(a.costs().instructions, before.instructions);
                assert_eq!(a.costs().lifecycle, before.lifecycle);
                assert_eq!(a.costs().writes, 0);
            }
            rights.set(Rights::NONE);
            assert!(a.resize_to(Landscape).is_err());
            assert_eq!(a.phase(), Phase::Destroyed);
            assert!(a.view().nodes().is_empty());
        }
    })
}
