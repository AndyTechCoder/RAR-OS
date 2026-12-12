use super::{
    Cpu, Digest, Error,
    android::Program,
    bridge::{Preference, Route, Unsupported},
    bytes, digest,
};
fn pin() -> Digest {
    bytes(include_str!("pinned.hex")).try_into().unwrap()
}
const CPUS: [Cpu; 2] = [Cpu::Arm64, Cpu::X64];
const APPS: [&str; 4] = [
    include_str!("trail.hex"),
    include_str!("trail2.hex"),
    include_str!("trail3.hex"),
    include_str!("pages.hex"),
];

#[test]
fn an_authenticated_program_links_before_any_effect() {
    for (i, source) in APPS.into_iter().enumerate() {
        let raw = bytes(source);
        for cpu in CPUS {
            let mut dex = [0; 8192];
            let mut scratch = [0; 8192];
            let app = Program::admit(&raw, &pin(), cpu, &mut dex, &mut scratch).unwrap();
            assert_eq!(app.original(), raw);
            assert_eq!(app.release().source, digest(&[&raw]));
            assert_eq!(app.code().classes().len(), 1);
            assert_eq!(app.route(Preference::Direct), Ok(Route::Direct));
            if i < 3 {
                assert_eq!(app.library().unwrap().architecture(), cpu);
                assert_eq!(app.manifest().version, (i + 1) as u32);
                assert_eq!(app.route(Preference::Automatic), Ok(Route::Adapted));
            } else {
                assert!(app.library().is_none());
                assert_eq!(
                    app.route(Preference::Automatic),
                    Ok(Route::Fallback(Unsupported::ProgressIndicator))
                );
                assert_eq!(
                    app.route(Preference::RequireAdaptation),
                    Err(Error::Unsupported)
                );
            }
        }
    }
}

#[test]
fn signatures_and_checksums_do_not_replace_linkage_checks() {
    use super::archive::Archive;
    for (input, error) in [
        (include_str!("badface.hex"), Error::InvalidCode),
        (include_str!("badkind.hex"), Error::InvalidCode),
        (include_str!("badsig.hex"), Error::Unsupported),
        (include_str!("narrow.hex"), Error::Unsupported),
        (include_str!("nosuper.hex"), Error::InvalidCode),
        (include_str!("nosymbol.hex"), Error::Unsupported),
        (include_str!("dormant.hex"), Error::Unsupported),
    ] {
        let package = bytes(input);
        let mut dex = [0; 8192];
        let mut other = [0; 8192];
        let zip = Archive::open(&package, &pin(), &mut other).unwrap();
        let code = zip.extract("classes.dex", &mut dex).unwrap();
        if error == Error::InvalidCode {
            super::dex::File::parse(code).unwrap();
        }
        for cpu in CPUS {
            assert_eq!(
                Program::admit(&package, &pin(), cpu, &mut dex, &mut other).err(),
                Some(error)
            );
        }
    }
}

use super::{
    Result, Rights,
    android::{Activity, Limits, Plan},
    host::Host,
    view::{Input, Phase, Role, Surface},
};
use core::cell::Cell;

fn click(a: &mut Activity<'_>) -> Result<()> {
    let id = a
        .view()
        .nodes()
        .iter()
        .find(|n| n.role == Role::Button && n.enabled)
        .unwrap()
        .id;
    a.deliver(a.view().event(Input::Activate(id)))
}
fn texts(a: &Activity<'_>) -> Vec<String> {
    a.view()
        .nodes()
        .iter()
        .filter(|n| !n.group() && n.visible)
        .map(|n| n.text.as_str().to_owned())
        .collect()
}

fn trail(cpu: Cpu, pref: Preference) -> (Surface, Vec<u8>, Vec<(u32, String, String)>, u64) {
    let src = bytes(APPS[0]);
    let mut dex = [0; 8192];
    let mut scratch = [0; 8192];
    let mut space = vec![0; 90000];
    let mut cache = Plan::EMPTY;
    let rights = Cell::new(Rights::ALL);
    let mut host = Host::new(&rights);
    let program = Program::admit(&src, &pin(), cpu, &mut dex, &mut scratch).unwrap();
    let mut a = program
        .start(pref, &mut host, &mut space, &mut cache, Limits::MAX)
        .unwrap();
    let adapted = pref != Preference::Direct;
    assert_eq!(
        a.route(),
        if adapted {
            Route::Adapted
        } else {
            Route::Direct
        }
    );
    assert_eq!(a.phase(), Phase::Foreground);
    assert_eq!(a.costs().plan_operations > 0, adapted);
    assert_eq!(
        texts(&a),
        [
            "Miles this week",
            "0",
            "Add a mile",
            "Approximate location available"
        ]
    );
    assert_eq!(a.view().focused().unwrap().role, Role::Button);
    let event = a.view().event(Input::Activate(a.view().focus));
    let initial = a.costs().instructions;
    a.deliver(event).unwrap();
    let one = a.costs().instructions - initial;
    assert_eq!(
        a.costs().native_instructions,
        if cpu == Cpu::Arm64 { 2 } else { 3 }
    );
    assert_eq!(a.revision(), 2);
    assert_eq!(texts(&a)[1], "1");
    assert_eq!(a.deliver(event), Err(Error::Stale));
    assert_eq!(a.revision(), 2);
    let old = a.view().event(Input::Next);
    a.resize().unwrap();
    assert_eq!(a.deliver(old), Err(Error::Stale));
    a.pause().unwrap();
    assert_eq!(a.phase(), Phase::Paused);
    assert_eq!(click(&mut a), Err(Error::Stale));
    a.stop().unwrap();
    a.resume().unwrap();
    assert_eq!(a.phase(), Phase::Foreground);
    assert_eq!(texts(&a)[1], "1");
    click(&mut a).unwrap();
    assert_eq!(a.costs().instructions - initial, 2 * one + 8);
    rights.set(Rights::VIEW.with(Rights::DOCUMENT));
    click(&mut a).unwrap();
    assert_eq!(texts(&a)[1], "3");
    let model = a.view().clone();
    let steps = a.costs().instructions;
    let back = a.view().event(Input::Back);
    a.deliver(back).unwrap();
    assert_eq!(a.phase(), Phase::Destroyed);
    assert_eq!(a.costs().live_objects, 0);
    drop(a);
    assert!(space.iter().all(|&x| x == 0));
    assert_eq!(host.locations, 1);
    assert_eq!(
        host.notices,
        vec![(7, "Walking log".into(), "Distance saved".into()); 2]
    );
    assert_eq!(host.writes.len(), 3);
    assert_eq!(host.closed, [1]);
    let mut a = program
        .start(pref, &mut host, &mut space, &mut cache, Limits::MAX)
        .unwrap();
    assert_eq!(
        texts(&a),
        ["Miles this week", "3", "Add a mile", "Location off"]
    );
    assert_eq!(a.deliver(event), Err(Error::Stale));
    a.finish().unwrap();
    drop(a);
    assert_eq!(host.locations, 1);
    (
        model,
        host.files.open(0).unwrap().data().to_vec(),
        host.notices,
        steps,
    )
}

#[test]
fn direct_and_adapted_activity_effects_and_budgets_match() {
    for cpu in CPUS {
        assert_eq!(
            trail(cpu, Preference::Direct),
            trail(cpu, Preference::Automatic)
        );
    }
}

#[test]
fn changed_callbacks_and_changed_native_code_change_the_outcome() {
    let rights = Cell::new(Rights::ALL);
    let mut cache = Plan::EMPTY;
    let mut native = vec![0; 80000];
    for cpu in CPUS {
        for pref in [Preference::Automatic, Preference::Direct] {
            let mut host = Host::new(&rights);
            host.offline = true;
            for (i, want) in ["1", "3", "6"].into_iter().enumerate() {
                let src = bytes(APPS[i]);
                let mut dex = [0; 8192];
                let mut scratch = [0; 8192];
                let app = Program::admit(&src, &pin(), cpu, &mut dex, &mut scratch).unwrap();
                let mut a = app
                    .start(pref, &mut host, &mut native, &mut cache, Limits::MAX)
                    .unwrap();
                assert_eq!(texts(&a)[3], "Location off");
                assert_eq!(
                    texts(&a)[2],
                    if i == 1 { "Add 2 miles" } else { "Add a mile" }
                );
                click(&mut a).unwrap();
                assert_eq!(texts(&a)[1], want);
                a.finish().unwrap();
            }
            assert_eq!(host.notices.len(), 3);
            assert_eq!(host.writes.len(), 3);
        }
    }
}

#[test]
fn fallback_progress_state_survives_hundreds_of_real_callbacks() {
    let rights = Cell::new(Rights::ALL);
    let src = bytes(APPS[3]);
    let mut cache = Plan::EMPTY;
    for cpu in CPUS {
        let mut dex = [0; 8192];
        let mut scratch = [0; 8192];
        let app = Program::admit(&src, &pin(), cpu, &mut dex, &mut scratch).unwrap();
        let mut host = Host::new(&rights);
        for pref in [Preference::Automatic, Preference::Direct] {
            let mut a = app
                .start(pref, &mut host, &mut [], &mut cache, Limits::MAX)
                .unwrap();
            assert_eq!(a.costs().plan_operations, 0);
            assert_eq!(
                a.route(),
                if pref == Preference::Direct {
                    Route::Direct
                } else {
                    Route::Fallback(Unsupported::ProgressIndicator)
                }
            );
            let base = if pref == Preference::Direct { 1500 } else { 0 };
            let live = a.costs().live_objects;
            for j in 1..=300 {
                click(&mut a).unwrap();
                let current = base + 5 * j;
                assert_eq!(texts(&a)[1], current.to_string());
                let bar = a
                    .view()
                    .nodes()
                    .iter()
                    .find(|n| n.role == Role::Progress)
                    .unwrap();
                assert_eq!((bar.value, bar.maximum), (current.min(100), 100));
                assert_eq!(a.costs().live_objects, live);
            }
            assert!(a.costs().allocations > 1000);
            assert!(a.costs().peak_objects < 40);
        }
        assert_eq!(host.writes.len(), 600);
        assert!(host.notices.is_empty());
    }
}

#[test]
fn failed_callbacks_cannot_switch_route_or_replay_actions() {
    let rights = Cell::new(Rights::ALL);
    let mut cache = Plan::EMPTY;
    for cpu in CPUS {
        for (s, expected) in [
            (include_str!("divide.hex"), Error::Execute),
            (include_str!("exhaust.hex"), Error::Budget),
        ] {
            let mut host = Host::new(&rights);
            let src = bytes(s);
            let mut dex = [0; 8192];
            let mut scratch = [0; 8192];
            let app = Program::admit(&src, &pin(), cpu, &mut dex, &mut scratch).unwrap();
            let mut a = app
                .start(
                    Preference::Automatic,
                    &mut host,
                    &mut [],
                    &mut cache,
                    Limits::MAX,
                )
                .unwrap();
            let event = a.view().event(Input::Activate(a.view().focus));
            assert_eq!(a.deliver(event), Err(expected));
            assert_eq!(a.phase(), Phase::Destroyed);
            assert_eq!(a.deliver(event), Err(Error::Stale));
            assert_eq!(a.costs().live_objects, 0);
            drop(a);
            assert_eq!(host.opened.len(), 1);
            assert!(host.writes.is_empty());
        }
    }
}

#[test]
fn editing_navigation_denial_and_fresh_launch_are_defined_by_the_package() {
    let raw = bytes(include_str!("pocket.hex"));
    let mut plan = Plan::EMPTY;
    for cpu in CPUS {
        let mut dex = [0; 8192];
        let mut buf = [0; 8192];
        let p = Program::admit(&raw, &pin(), cpu, &mut dex, &mut buf).unwrap();
        for pref in [Preference::Direct, Preference::Automatic] {
            let rights = Cell::new(Rights::ALL);
            let mut host = Host::new(&rights);
            let mut a = p
                .start(pref, &mut host, &mut [], &mut plan, Limits::MAX)
                .unwrap();
            let edit = a.view().focus;
            assert_eq!(a.view().focused().unwrap().role, Role::Edit);
            let value = "Café · 漢字 · 🌊";
            let text = super::Text::new(value).unwrap();
            a.deliver(a.view().event(Input::Replace(edit, text)))
                .unwrap();
            assert_eq!(texts(&a)[1], value);
            let cached = a.view().event(Input::Next);
            click(&mut a).unwrap();
            assert_eq!(texts(&a), ["Saved card", value, "Back to edit"]);
            assert_eq!(a.view().focus, 0);
            assert_eq!(a.deliver(cached), Err(Error::Stale));
            assert_eq!(
                a.deliver(a.view().event(Input::Replace(edit, text))),
                Err(Error::Denied)
            );
            a.deliver(a.view().event(Input::Back)).unwrap();
            assert_eq!(texts(&a)[1], value);
            a.deliver(a.view().event(Input::Next)).unwrap();
            assert_eq!(a.view().focused().unwrap().role, Role::Button);
            a.deliver(a.view().event(Input::Previous)).unwrap();
            assert_eq!(a.view().focus, edit);
            a.deliver(a.view().event(Input::Back)).unwrap();
            assert_eq!(a.phase(), Phase::Destroyed);
            drop(a);
            let mut a = p
                .start(pref, &mut host, &mut [], &mut plan, Limits::MAX)
                .unwrap();
            assert_eq!(texts(&a)[1], value);
            rights.set(Rights::VIEW);
            click(&mut a).unwrap();
            assert_eq!(texts(&a)[3], "Storage is off");
            assert_eq!(a.revision(), 2);
            a.finish().unwrap();
            drop(a);
            assert_eq!(host.writes.len(), 1);
        }
    }
}

#[test]
fn very_small_budgets_and_ambiguous_writes_stay_on_the_selected_route() {
    let rights = Cell::new(Rights::ALL);
    let mut plan = Plan::EMPTY;
    let mut native = vec![0; 80000];
    for cpu in CPUS {
        let mut dex = [0; 8192];
        let mut buf = [0; 8192];
        let src = bytes(APPS[0]);
        let program = Program::admit(&src, &pin(), cpu, &mut dex, &mut buf).unwrap();
        let (start, end) = {
            let mut host = Host::new(&rights);
            let mut activity = program
                .start(
                    Preference::Automatic,
                    &mut host,
                    &mut native,
                    &mut plan,
                    Limits::MAX,
                )
                .unwrap();
            let start = activity.costs().instructions;
            click(&mut activity).unwrap();
            (start, activity.costs().instructions)
        };
        for cost in start..=end {
            let mut evidence = None;
            for preference in [Preference::Automatic, Preference::Direct] {
                let mut host = Host::new(&rights);
                let limits = Limits {
                    instructions: cost,
                    ..Limits::MAX
                };
                let mut a = program
                    .start(preference, &mut host, &mut native, &mut plan, limits)
                    .unwrap();
                assert_eq!(
                    click(&mut a),
                    if cost < end {
                        Err(Error::Budget)
                    } else {
                        Ok(())
                    }
                );
                let used = a.costs().instructions;
                drop(a);
                let outcome = (host.writes.len(), host.notices.len(), used);
                assert_eq!(outcome, *evidence.get_or_insert(outcome));
                assert_eq!(host.opened.len(), 1);
                assert_eq!(host.closed, [1]);
            }
        }
        let mut host = Host::new(&rights);
        host.fault = Some(Err(Error::Uncertain));
        let mut a = program
            .start(
                Preference::Automatic,
                &mut host,
                &mut native,
                &mut plan,
                Limits::MAX,
            )
            .unwrap();
        assert_eq!(click(&mut a), Err(Error::Uncertain));
        assert_eq!(a.phase(), Phase::Destroyed);
        drop(a);
        assert_eq!(host.writes, [(1, 1)]);
        assert_eq!(host.opened.len(), 1);
        assert!(host.notices.is_empty());
        let altered = bytes(include_str!("badload.hex"));
        let bad = Program::admit(&altered, &pin(), cpu, &mut dex, &mut buf).unwrap();
        assert!(matches!(
            bad.start(
                Preference::Automatic,
                &mut host,
                &mut native,
                &mut plan,
                Limits::MAX
            ),
            Err(Error::Execute)
        ));
        assert_eq!(host.opened.len(), 2);
        assert_eq!(host.closed, [1, 2]);
    }
}

#[test]
fn calls_and_storage_are_bounded_before_work_on_both_routes() {
    let rights = Cell::new(Rights::ALL);
    let mut plan = Plan::EMPTY;
    for (source, calls, writes) in [
        (include_str!("jniloop.hex"), 8, 0),
        (include_str!("commitloop.hex"), 1, 2),
    ] {
        let raw = bytes(source);
        for cpu in CPUS {
            let mut dex = [0; 8192];
            let mut scratch = [0; 8192];
            let app = Program::admit(&raw, &pin(), cpu, &mut dex, &mut scratch).unwrap();
            for pref in [Preference::Automatic, Preference::Direct] {
                let mut host = Host::new(&rights);
                let mut space = vec![0; 80000];
                let mut a = app
                    .start(pref, &mut host, &mut space, &mut plan, Limits::MAX)
                    .unwrap();
                assert_eq!(click(&mut a), Err(Error::Budget));
                let costs = a.costs();
                assert_eq!(costs.native_calls, calls);
                assert_eq!(costs.writes, writes);
                assert!(costs.native_bytes <= 4 << 20);
                assert!(costs.instructions < 1024);
                assert_eq!(a.phase(), Phase::Destroyed);
                drop(a);
                assert_eq!(host.writes.len(), writes as usize);
                assert_eq!(host.closed.len(), 1);
                assert!(host.notices.is_empty());
                assert!(space.iter().all(|&v| v == 0));
            }
        }
    }
}

#[test]
fn activity_initiated_finish_restricts_mobile_while_destroying() {
    let rights = Cell::new(Rights::ALL);
    let raw = bytes(include_str!("afterpause.hex"));
    let mut plan = Plan::EMPTY;
    for cpu in CPUS {
        let mut dex = [0; 8192];
        let mut scratch = [0; 8192];
        let app = Program::admit(&raw, &pin(), cpu, &mut dex, &mut scratch).unwrap();
        for pref in [Preference::Automatic, Preference::Direct] {
            let mut host = Host::new(&rights);
            let mut space = vec![0; 80000];
            let mut a = app
                .start(pref, &mut host, &mut space, &mut plan, Limits::MAX)
                .unwrap();
            a.pause().unwrap();
            a.stop().unwrap();
            a.resume().unwrap();
            a.deliver(a.view().event(Input::Back)).unwrap();
            assert_eq!(a.phase(), Phase::Destroyed);
            drop(a);
            assert_eq!(host.locations, 1);
        }
    }
}

#[path = "send.rs"]
mod sending;

#[path = "permissions.rs"]
mod permissions;
