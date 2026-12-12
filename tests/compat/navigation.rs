//! Tests observe framework calls, both guest routes, surfaces and service
//! effects. None of the expected navigation is performed by the host.
use super::{
    Cpu, Error, Result, Rights, Text,
    android::{Activity, Costs, Limits, Plan, Program},
    bridge::{Preference, Route, Unsupported},
    bytes, digest,
    host::Host,
    view::{Input, Phase, Role, Surface},
};
use core::cell::Cell;

const CPUS: [Cpu; 2] = [Cpu::Arm64, Cpu::X64];
const ROUTES: [Preference; 2] = [Preference::Automatic, Preference::Direct];
const V1: &str = include_str!("waypoints.hex");
const V2: &str = include_str!("waypoints2.hex");
const V3: &str = include_str!("waypoints3.hex");

fn inspect<R>(src: &str, cpu: Cpu, run: impl FnOnce(&Program<'_>) -> R) -> R {
    let raw = bytes(src);
    let pin = bytes(include_str!("pinned.hex")).try_into().unwrap();
    let mut dex = [0; 16384];
    let mut other = [0; 16384];
    let app = Program::admit(&raw, &pin, cpu, &mut dex, &mut other).unwrap();
    assert_eq!(app.original(), raw);
    assert_eq!(app.release().source, digest(&[&raw]));
    assert_eq!(
        app.manifest().descriptor.as_str(),
        "Lorg/example/waypoints/Home;"
    );
    assert_eq!(
        app.manifest().detail.unwrap().as_str(),
        "Lorg/example/waypoints/Detail;"
    );
    assert_eq!(app.code().classes().len(), 2);
    assert_eq!(app.manifest().target, 28);
    run(&app)
}
fn id(a: &Activity<'_>, role: Role, index: usize) -> u32 {
    a.view()
        .nodes()
        .iter()
        .filter(|n| n.role == role)
        .nth(index)
        .unwrap()
        .id
}
fn field<'a>(a: &'a Activity<'_>) -> &'a str {
    a.view().find(id(a, Role::Edit, 0)).unwrap().text.as_str()
}
fn status<'a>(a: &'a Activity<'_>) -> &'a str {
    a.view().nodes().last().unwrap().text.as_str()
}
fn edit(a: &mut Activity<'_>, text: &str) {
    let field = id(a, Role::Edit, 0);
    if a.view().focus != field {
        a.deliver(a.view().event(Input::Focus(field))).unwrap();
    }
    a.deliver(
        a.view()
            .event(Input::Replace(field, Text::new(text).unwrap())),
    )
    .unwrap()
}
fn tap(a: &mut Activity<'_>, index: usize) -> Result<()> {
    a.deliver(a.view().event(Input::Activate(id(a, Role::Button, index))))
}
fn history(code: &[u64]) -> u64 {
    code.iter().fold(0, |bits, x| (bits << 5) | x)
}
#[test]
fn unsupported_child_influences_fallback_but_cannot_mask_invalid_code() {
    for cpu in CPUS {
        inspect(V3, cpu, |app| {
            assert_eq!(
                app.route(Preference::Automatic),
                Ok(Route::Fallback(Unsupported::ProgressIndicator))
            );
            assert_eq!(
                app.route(Preference::RequireAdaptation),
                Err(Error::Unsupported)
            );
            let permission = Cell::new(Rights::ALL);
            let mut host = Host::new(&permission);
            let mut plan = Plan::EMPTY;
            assert_eq!(
                app.start(
                    Preference::RequireAdaptation,
                    &mut host,
                    &mut [],
                    &mut plan,
                    Limits::MAX
                )
                .err(),
                Some(Error::Unsupported)
            );
            assert!(host.opened.is_empty());
        });
        for (src, expected) in [
            (include_str!("wayinvalid.hex"), Error::InvalidCode),
            (include_str!("waytarget.hex"), Error::InvalidCode),
            (include_str!("waysend.hex"), Error::Unsupported),
            (include_str!("wayabsent.hex"), Error::InvalidCode),
            (include_str!("wayalias.hex"), Error::Format),
            (include_str!("wayextra.hex"), Error::Format),
            (include_str!("wayremote.hex"), Error::Format),
            (include_str!("waypublic.hex"), Error::Format),
            (include_str!("wayfilter.hex"), Error::Unsupported),
        ] {
            let package = bytes(src);
            let mut scratch = [0; 16384];
            let mut dex = [0; 16384];
            let pin = bytes(include_str!("pinned.hex")).try_into().unwrap();
            super::archive::Archive::open(&package, &pin, &mut scratch).unwrap();
            assert_eq!(
                Program::admit(&package, &pin, cpu, &mut dex, &mut scratch).err(),
                Some(expected)
            );
        }
    }
}
fn journey(app: &Program<'_>, pref: Preference, request: u16) -> (Vec<Surface>, Costs, Vec<u8>) {
    let rights = Cell::new(Rights::ALL);
    let mut host = Host::new(&rights);
    let mut plan = Plan::EMPTY;
    let mut a = app
        .start(pref, &mut host, &mut [], &mut plan, Limits::MAX)
        .unwrap();
    let mut views = Vec::new();
    let initial = a.costs();
    assert_eq!(initial.timeline.callbacks, history(&[1, 2, 3]));
    assert_eq!(a.route(), app.route(pref).unwrap());
    assert_eq!(a.route().original(), initial.plan_operations == 0);
    assert_eq!(field(&a), "");
    let caller = a.view().focus;
    assert_eq!(caller, id(&a, Role::Edit, 0));
    let draft = "Málaga · quay 5";
    edit(&mut a, draft);
    let change = id(&a, Role::Button, 0);
    let opening = a.view().event(Input::Activate(change));
    views.push(a.view().clone());
    a.deliver(opening).unwrap();
    let detail = a.view().focus;
    assert_ne!(caller, detail);
    assert_eq!(field(&a), draft);
    assert_eq!(a.costs().timeline.callbacks, history(&[4, 17, 18, 19, 5]));
    assert_eq!(a.costs().timeline.pending, Some(request));
    assert_eq!(
        a.view().nodes().iter().any(|n| n.role == Role::Progress),
        app.release().version == 3
    );
    assert_eq!(a.deliver(opening), Err(Error::Stale));
    assert_eq!(
        a.deliver(a.view().event(Input::Activate(change))),
        Err(Error::Denied)
    );
    edit(&mut a, "Discard this");
    views.push(a.view().clone());
    a.resize().unwrap();
    a.pause().unwrap();
    a.stop().unwrap();
    assert_eq!(a.deliver(a.view().event(Input::Back)), Err(Error::Stale));
    a.resume().unwrap();
    assert_eq!(a.costs().timeline.callbacks, history(&[23, 18, 19]));
    assert_eq!(a.view().focus, detail);
    assert_eq!(field(&a), "Discard this");
    let cancel = a.view().event(Input::Back);
    a.deliver(cancel).unwrap();
    let log = a.costs().timeline;
    assert_eq!(log.callbacks, history(&[24, 20, 7, 2, 9, 3, 21, 22]));
    assert_eq!(log.pending, None);
    assert_eq!(log.delivered, Some((request, 0)));
    assert_eq!(log.returns, 1);
    assert_eq!(a.deliver(cancel), Err(Error::Stale));
    assert_eq!(field(&a), draft);
    assert_eq!(status(&a), "Kept your draft");
    assert_eq!(a.view().focus, change);
    assert_eq!(a.costs().writes, 0);
    views.push(a.view().clone());
    tap(&mut a, 0).unwrap();
    assert_eq!(field(&a), draft);
    assert_ne!(a.view().focus, detail);
    assert_eq!(a.costs().timeline.delivered, None);
    let changed = "Éire / harbour";
    edit(&mut a, changed);
    let done = a.view().event(Input::Activate(id(&a, Role::Button, 0)));
    a.deliver(done).unwrap();
    let log = a.costs().timeline;
    assert_eq!(log.callbacks, history(&[20, 7, 2, 9, 3, 21, 22]));
    assert_eq!(log.delivered, Some((request, -1)));
    assert_eq!(log.returns, 2);
    assert_eq!(a.deliver(done), Err(Error::Stale));
    assert_eq!(a.costs().writes, 0);
    assert_eq!(a.view().focus, change);
    assert_eq!(field(&a), changed);
    assert_eq!(
        status(&a),
        if app.release().version == 1 {
            "Stop updated"
        } else {
            "Stop confirmed"
        }
    );
    tap(&mut a, 1).unwrap();
    assert_eq!(a.costs().writes, 1);
    assert_eq!(status(&a), "Trip saved");
    views.push(a.view().clone());
    a.deliver(a.view().event(Input::Back)).unwrap();
    assert_eq!(a.phase(), Phase::Destroyed);
    let mut costs = a.costs();
    assert_eq!(costs.live_objects, 0);
    assert!(costs.peak_objects < 40);
    costs.plan_operations = 0;
    drop(a);
    let mut a = app
        .start(pref, &mut host, &mut [], &mut plan, Limits::MAX)
        .unwrap();
    assert_eq!(field(&a), changed);
    assert_eq!(a.costs().timeline.returns, 0);
    assert_eq!(a.deliver(done), Err(Error::Stale));
    views.push(a.view().clone());
    a.finish().unwrap();
    drop(a);
    assert_eq!(host.writes, [(1, 1)]);
    assert_eq!(host.closed, [1, 2]);
    assert_eq!(host.files.len(), 1);
    let mut data = vec![0; host.files.length()];
    host.files.encode(&mut data).unwrap();
    (views, costs, data)
}

#[test]
fn local_result_cancel_save_and_reopen_match_both_routes() {
    for (src, request) in [
        (V1, 37),
        (V2, 37),
        (V3, 37),
        (include_str!("waycopy.hex"), 37),
        (include_str!("wayzero.hex"), 0),
        (include_str!("waymax.hex"), 65535),
    ] {
        let mut expected = None;
        for cpu in CPUS {
            inspect(src, cpu, |app| {
                for route in ROUTES {
                    let sample = journey(app, route, request);
                    if let Some(ref prior) = expected {
                        assert_eq!(&sample, prior);
                    } else {
                        expected = Some(sample);
                    }
                }
            });
        }
    }
}

#[test]
fn rejection_after_open_retires_both_instances_and_never_retries() {
    for (src, child, bad) in [
        (include_str!("wayempty.hex"), false, Error::Execute),
        (include_str!("waylong.hex"), false, Error::Bounds),
        (include_str!("waytwo.hex"), false, Error::Budget),
        (include_str!("wayrepeat.hex"), false, Error::Execute),
        (include_str!("waybig.hex"), false, Error::Bounds),
        (include_str!("wayneg.hex"), false, Error::Bounds),
        (include_str!("wayresult.hex"), true, Error::Execute),
        (include_str!("wayexhaust.hex"), true, Error::Budget),
    ] {
        for cpu in CPUS {
            inspect(src, cpu, |app| {
                for pref in ROUTES {
                    let rights = Cell::new(Rights::ALL);
                    let mut host = Host::new(&rights);
                    let mut plan = Plan::EMPTY;
                    let mut a = app
                        .start(pref, &mut host, &mut [], &mut plan, Limits::MAX)
                        .unwrap();
                    let route = a.route();
                    if child {
                        tap(&mut a, 0).unwrap();
                    }
                    let trigger = a.view().event(Input::Activate(id(&a, Role::Button, 0)));
                    assert_eq!(a.deliver(trigger), Err(bad));
                    let cost = a.costs();
                    assert_eq!(a.phase(), Phase::Destroyed);
                    assert_eq!(cost.live_objects, 0);
                    assert_eq!(cost.timeline.returns, 0);
                    assert_eq!(cost.timeline.pending, None);
                    assert_eq!(cost.writes, 0);
                    assert!(cost.peak_objects <= 80);
                    assert_eq!(a.deliver(trigger), Err(Error::Stale));
                    assert_eq!(a.costs(), cost);
                    drop(a);
                    assert_eq!(host.opened, [(app.release(), route)]);
                    assert_eq!(host.closed, [1]);
                    assert!(host.writes.is_empty());
                }
            });
        }
    }
}

#[test]
fn staged_values_and_namespaces_do_not_cross_the_back_stack() {
    for cpu in CPUS {
        inspect(include_str!("wayprivate.hex"), cpu, |app| {
            for pref in ROUTES {
                let rights = Cell::new(Rights::ALL);
                let mut host = Host::new(&rights);
                let mut plan = Plan::EMPTY;
                let mut a = app
                    .start(pref, &mut host, &mut [], &mut plan, Limits::MAX)
                    .unwrap();
                edit(&mut a, "home only");
                tap(&mut a, 1).unwrap();
                tap(&mut a, 0).unwrap();
                assert_eq!(field(&a), "home only");
                assert_eq!(a.costs().writes, 2);
                a.finish().unwrap();
                assert_eq!(a.phase(), Phase::Destroyed);
                assert_eq!(a.costs().timeline.returns, 0);
                drop(a);
                assert_eq!(host.files.len(), 2);
                let home = host.files.open(0).unwrap();
                let child = host.files.open(1).unwrap();
                assert_ne!(home.name(), child.name());
                assert!(home.data().ends_with(b"home only"));
                assert!(child.data().ends_with(b"child only"));
                let a = app
                    .start(pref, &mut host, &mut [], &mut plan, Limits::MAX)
                    .unwrap();
                assert_eq!(field(&a), "home only");
            }
        });
    }
}

#[test]
fn service_denial_quiescence_and_uncertain_write_do_not_promote_the_route() {
    for cpu in CPUS {
        for src in [V1, V3] {
            inspect(src, cpu, |app| {
                for pref in ROUTES {
                    for scenario in 0..6 {
                        let rights = Cell::new(if scenario == 0 {
                            Rights::VIEW
                        } else {
                            Rights::ALL
                        });
                        let mut host = Host::new(&rights);
                        if scenario == 1 {
                            host.fault = Some(Err(Error::Uncertain));
                        }
                        let mut plan = Plan::EMPTY;
                        let mut a = app
                            .start(pref, &mut host, &mut [], &mut plan, Limits::MAX)
                            .unwrap();
                        let route = a.route();
                        tap(&mut a, 0).unwrap();
                        edit(&mut a, "draft");
                        match scenario {
                            0 | 1 => {
                                tap(&mut a, 0).unwrap();
                                if scenario == 0 {
                                    tap(&mut a, 1).unwrap();
                                    assert_eq!(status(&a), "Storage is off");
                                    assert_eq!(field(&a), "draft");
                                    assert_eq!(a.costs().writes, 0);
                                } else {
                                    assert_eq!(tap(&mut a, 1), Err(Error::Uncertain));
                                    assert_eq!(a.phase(), Phase::Destroyed);
                                }
                            }
                            2 => {
                                rights.set(Rights::NONE);
                                assert_eq!(tap(&mut a, 0), Err(Error::Revoked));
                                assert_eq!(a.phase(), Phase::Destroyed);
                            }
                            3 => {
                                a.stop().unwrap();
                                rights.set(Rights::NONE);
                                assert_eq!(a.resume(), Err(Error::Revoked));
                                assert_eq!(a.phase(), Phase::Destroyed);
                            }
                            4 => a.finish().unwrap(),
                            _ => (), // forced quiescence is drop with no callback
                        }
                        if scenario >= 2 {
                            assert_eq!(a.costs().timeline.returns, 0);
                        }
                        drop(a);
                        assert_eq!(host.opened, [(app.release(), route)]);
                        assert_eq!(host.closed, [1]);
                        assert_eq!(host.writes.len(), usize::from(scenario == 1));
                        assert!(host.files.is_empty());
                    }
                }
            });
        }
    }
}

#[test]
fn repeating_navigation_recycles_detail_but_preserves_suspended_roots() {
    for cpu in CPUS {
        inspect(V2, cpu, |app| {
            for pref in ROUTES {
                let rights = Cell::new(Rights::ALL);
                let mut host = Host::new(&rights);
                let mut plan = Plan::EMPTY;
                let mut a = app
                    .start(pref, &mut host, &mut [], &mut plan, Limits::MAX)
                    .unwrap();
                let max = "é".repeat(192);
                edit(&mut a, &max);
                let base = a.costs().live_objects;
                let mut last = 0;
                for i in 0..180 {
                    tap(&mut a, 0).unwrap();
                    let detail = id(&a, Role::Edit, 0);
                    assert!(detail > last);
                    last = detail;
                    assert_eq!(field(&a), max);
                    if i % 2 == 0 {
                        edit(&mut a, "abandoned");
                        a.deliver(a.view().event(Input::Back)).unwrap();
                    } else {
                        tap(&mut a, 0).unwrap();
                    }
                    assert_eq!(a.costs().timeline.returns, i + 1);
                    assert_eq!(a.costs().live_objects, base);
                    assert_eq!(field(&a), max);
                }
                assert!(a.costs().allocations > 2000);
                assert!(a.costs().peak_objects < 40);
                assert_eq!(a.costs().writes, 0);
            }
        });
    }
}

#[test]
fn a_transition_shares_one_dispatch_and_instruction_budget() {
    for cpu in CPUS {
        inspect(V1, cpu, |app| {
            let rights = Cell::new(Rights::ALL);
            let mut plan = Plan::EMPTY;
            let (initial, opened, total) = {
                let mut host = Host::new(&rights);
                let mut a = app
                    .start(
                        Preference::Direct,
                        &mut host,
                        &mut [],
                        &mut plan,
                        Limits::MAX,
                    )
                    .unwrap();
                let initial = a.costs().instructions;
                tap(&mut a, 0).unwrap();
                let opened = a.costs().instructions;
                tap(&mut a, 0).unwrap();
                (initial, opened, a.costs().instructions)
            };
            for instructions in initial..=total {
                let mut expected = None;
                for route in ROUTES {
                    let mut host = Host::new(&rights);
                    let limits = Limits {
                        instructions,
                        ..Limits::MAX
                    };
                    let mut a = app
                        .start(route, &mut host, &mut [], &mut plan, limits)
                        .unwrap();
                    let open = tap(&mut a, 0);
                    let outcome = if instructions < opened {
                        assert_eq!(open, Err(Error::Budget));
                        open
                    } else {
                        open.unwrap();
                        tap(&mut a, 0)
                    };
                    let mut cost = a.costs();
                    assert_eq!(cost.instructions, instructions);
                    assert_eq!(cost.writes, 0);
                    if instructions < total {
                        assert_eq!(outcome, Err(Error::Budget));
                        assert_eq!(a.phase(), Phase::Destroyed);
                        assert_eq!(cost.live_objects, 0);
                        assert_eq!(cost.timeline.pending, None);
                        assert_eq!(cost.timeline.delivered, None);
                        assert_eq!(cost.timeline.returns, 0);
                        assert_eq!(cost.timeline.callbacks, 0);
                        assert_eq!(a.resize(), Err(Error::Closed));
                    } else {
                        outcome.unwrap();
                        assert_eq!(cost.timeline.returns, 1);
                    }
                    cost.plan_operations = 0;
                    if let Some(prior) = expected {
                        assert_eq!(cost, prior);
                    } else {
                        expected = Some(cost);
                    }
                    drop(a);
                    assert_eq!(host.opened.len(), 1);
                    assert_eq!(host.closed, [1]);
                }
            }
        });
    }
}

#[test]
fn the_last_instruction_of_a_second_return_cannot_publish_a_partial_result() {
    for cpu in CPUS {
        inspect(V1, cpu, |app| {
            for route in ROUTES {
                let rights = Cell::new(Rights::ALL);
                let mut plan = Plan::EMPTY;
                let total = {
                    let mut host = Host::new(&rights);
                    let mut a = app
                        .start(route, &mut host, &mut [], &mut plan, Limits::MAX)
                        .unwrap();
                    for _ in 0..4 {
                        tap(&mut a, 0).unwrap();
                    }
                    assert_eq!(a.costs().timeline.returns, 2);
                    a.costs().instructions
                };
                let mut host = Host::new(&rights);
                let limits = Limits {
                    instructions: total - 1,
                    ..Limits::MAX
                };
                let mut a = app
                    .start(route, &mut host, &mut [], &mut plan, limits)
                    .unwrap();
                for _ in 0..3 {
                    tap(&mut a, 0).unwrap();
                }
                let prior = a.costs();
                assert_eq!(prior.timeline.returns, 1);
                assert_eq!(tap(&mut a, 0), Err(Error::Budget));
                assert_eq!(a.phase(), Phase::Destroyed);
                let cost = a.costs();
                assert_eq!(cost.lifecycle, prior.lifecycle);
                assert_eq!(cost.timeline.returns, 1);
                assert_eq!(cost.timeline.callbacks, 0);
                assert_eq!(cost.timeline.pending, None);
                assert_eq!(cost.timeline.delivered, None);
                assert_eq!(cost.live_objects, 0);
            }
        });
    }
}

#[test]
fn staged_parent_editor_survives_while_abandoned_child_editors_are_reclaimed() {
    for cpu in CPUS {
        inspect(include_str!("waystaged.hex"), cpu, |app| {
            for pref in ROUTES {
                let rights = Cell::new(Rights::ALL);
                let mut host = Host::new(&rights);
                let mut plan = Plan::EMPTY;
                let mut a = app
                    .start(pref, &mut host, &mut [], &mut plan, Limits::MAX)
                    .unwrap();
                // More cycles than the entire shared uncommitted pair budget.
                for i in 0..24 {
                    let value = format!("held {i}");
                    edit(&mut a, &value);
                    tap(&mut a, 0).unwrap();
                    assert_eq!(field(&a), value);
                    assert_eq!(a.costs().writes, i * 2 + 1);
                    a.stop().unwrap();
                    a.resume().unwrap();
                    if i % 2 == 0 {
                        a.deliver(a.view().event(Input::Back)).unwrap();
                    } else {
                        edit(&mut a, "child reply");
                        tap(&mut a, 0).unwrap();
                    }
                    edit(&mut a, "not staged");
                    tap(&mut a, 1).unwrap();
                    assert_eq!(a.costs().writes, i * 2 + 2);
                    // Reusing an already consumed editor is a no-op.
                    tap(&mut a, 1).unwrap();
                    assert_eq!(a.costs().writes, i * 2 + 2);
                }
                a.finish().unwrap();
                drop(a);
                assert_eq!(host.files.len(), 2);
                let child = host.files.open(0).unwrap();
                let parent = host.files.open(1).unwrap();
                assert_ne!(child.name(), parent.name());
                assert!(child.data().ends_with(b"child only"));
                assert!(parent.data().ends_with(b"held 23"));
                let a = app
                    .start(pref, &mut host, &mut [], &mut plan, Limits::MAX)
                    .unwrap();
                assert_eq!(field(&a), "held 23");
            }
        });
    }
}

#[test]
fn mixed_send_refuses_before_activation_and_the_next_release_still_opens() {
    for cpu in CPUS {
        let pin = bytes(include_str!("pinned.hex")).try_into().unwrap();
        let mut dex = [0; 16384];
        let mut scratch = [0; 16384];
        let rights = Cell::new(Rights::ALL);
        let mut host = Host::new(&rights);
        let mut plan = Plan::EMPTY;
        for (index, pref) in ROUTES.into_iter().enumerate() {
            let bad = bytes(include_str!("waysend.hex"));
            assert_eq!(
                Program::admit(&bad, &pin, cpu, &mut dex, &mut scratch).err(),
                Some(Error::Unsupported)
            );
            assert_eq!(host.opened.len(), index);
            let good = bytes(include_str!("pocket2.hex"));
            let p = Program::admit(&good, &pin, cpu, &mut dex, &mut scratch).unwrap();
            let mut a = p
                .start(pref, &mut host, &mut [], &mut plan, Limits::MAX)
                .unwrap();
            assert_eq!(a.view().title.as_str(), "Pocket card");
            a.finish().unwrap();
            drop(a);
            assert_eq!(host.closed.len(), index + 1);
        }
    }
}
