//! Same real command parser and file operations through the two task queues.
use super::*;
use crate::contract::{Origin, view::Orientation};
use crate::portal::packing::List;

fn say(p: &mut Shell<'_>, line: &str) -> Result<Delivery> {
    p.act(Action::Keys(Text::new(line)?))
}

fn label(p: &mut Shell<'_>, pref: Preference, item: &str, mark: bool) {
    let pic = p.picture().unwrap();
    assert_eq!(pic.state(), Some(State::Input));
    assert!(pic.image().is_none());
    let text = core::str::from_utf8(pic.stdout()).unwrap();
    assert_eq!(text.matches("Packing\n").count(), 1);
    assert!(text.starts_with(if mark {
        "Packing\n1 [x] Passport"
    } else {
        "Packing\n1 [ ] Passport"
    }));
    assert!(text.contains(&format!("\n2 [ ] {item}")));
    assert!(text.ends_with("toggle N  name N TEXT  show  quit\n> "));
    if pref == Preference::Automatic {
        let list = pic.packing().unwrap();
        assert_eq!(list.rows[1].label.as_str(), item);
        assert_eq!(list.rows[0].checked, mark);
        assert!(list.rows[1..].iter().all(|row| !row.checked));
    } else {
        assert!(pic.packing().is_none());
    }
}

#[test]
fn same_commands_effects_storage_and_rollback_across_both_engines() {
    for cpu in CPUS {
        for pref in PREFS {
            lab(move |p| {
                let start = Start {
                    cpu,
                    item: Item::Packing,
                    preference: pref,
                };
                begin(p, start);
                label(p, pref, "Charger", false);
                let rev = p.picture().unwrap().stats.revision;
                let toggle = Action::Keys(List::command(0, None).unwrap());
                let old = p.command(toggle);
                for line in ["toggle 1\ntoggle 1\n", "toggle 1", "show\nquit\n"] {
                    assert_eq!(say(p, line), Err(Error::Format));
                }
                assert_eq!(say(p, "toggle 4\n"), Ok(Delivery::Visible));
                assert_eq!(p.picture().unwrap().stderr(), b"Invalid command\n");
                assert_eq!(p.deliver(old), Err(Error::Stale));
                assert_eq!(p.act(toggle), Ok(Delivery::Visible));
                label(p, pref, "Charger", true);
                assert_eq!(p.picture().unwrap().stderr(), b"");
                assert_eq!(p.picture().unwrap().stats.revision, rev + 1);
                assert_eq!(p.act(Action::Pause), Ok(Delivery::Hidden(Phase::Paused)));
                assert!(p.picture().is_err());
                assert_eq!(p.act(toggle), Err(Error::State));
                assert_eq!(
                    p.act(Action::Resume(Orientation::Landscape)),
                    Ok(Delivery::Visible)
                );
                label(p, pref, "Charger", true);
                let renamed = Action::Keys(List::command(1, Some("Café")).unwrap());
                let stale = p.command(renamed);
                assert_eq!(
                    p.act(Action::Resize(Orientation::Portrait)),
                    Ok(Delivery::Visible)
                );
                assert_eq!(p.deliver(stale), Err(Error::Stale));
                for _ in 0..2 {
                    assert_eq!(p.act(renamed), Ok(Delivery::Visible));
                    label(p, pref, "Café", true);
                    assert_eq!(p.picture().unwrap().stats.revision, rev + 2);
                }
                let old = p.command(toggle);
                let update = Start {
                    item: Item::PackingUpdate,
                    ..start
                };
                let rights = Rights::VIEW.with(Rights::DOCUMENT);
                assert_eq!(p.update(update, rights), Ok(Delivery::Visible));
                assert_eq!(p.deliver(old), Err(Error::Stale));
                label(p, pref, "Café", true);
                assert_eq!(say(p, "quit\n"), Ok(Delivery::Visible));
                assert_eq!(p.picture().unwrap().state(), Some(State::Exit(0)));
                assert!(p.picture().unwrap().packing().is_none());
                finish(p);
                assert_eq!(
                    p.start(start, rights, 500, 1),
                    Ok(Delivery::Refused(Error::Rollback))
                );
                let other = if pref == Preference::Automatic {
                    Preference::Direct
                } else {
                    Preference::Automatic
                };
                begin(
                    p,
                    Start {
                        preference: other,
                        ..update
                    },
                );
                label(p, other, "Café", true);
                assert_eq!(p.act(Action::Eof), Ok(Delivery::Visible));
                finish(p);
            });
        }
    }
}

#[test]
fn authority_and_profile_do_not_follow_labels_or_a_previous_grant() {
    for cpu in CPUS {
        for preference in PREFS {
            lab(move |p| {
                let s = Start {
                    item: Item::Packing,
                    cpu,
                    preference,
                };
                begin(p, s);
                assert_eq!(say(p, "name 2 Work only\n"), Ok(Delivery::Visible));
                finish(p);
                assert_eq!(p.start(s, Rights::VIEW, 500, 1), Ok(Delivery::Visible));
                let pic = p.picture().unwrap();
                assert_eq!(pic.state(), Some(State::Exit(3)));
                assert!(pic.packing().is_none() && pic.stdout().is_empty());
                assert_eq!(pic.stderr(), b"Cannot read list\n");
                assert_eq!(say(p, "toggle 1\n"), Err(Error::State));
                finish(p);
                p.catalog().account(2).unwrap();
                begin(
                    p,
                    Start {
                        item: Item::PackingUpdate,
                        ..s
                    },
                );
                label(p, preference, "Charger", false);
                assert!(
                    core::str::from_utf8(p.picture().unwrap().stdout())
                        .unwrap()
                        .contains("Bottle")
                );
                finish(p);
                p.catalog().account(0).unwrap();
                begin(p, s);
                label(p, preference, "Work only", false);
                finish(p);
            })
        }
    }
}

#[test]
fn storage_failure_cannot_reopen_under_a_more_permissive_route() {
    for preference in PREFS {
        for problem in [Error::Interrupted, Error::Uncertain] {
            lab(move |p| {
                let s = Start {
                    item: Item::Packing,
                    cpu: Cpu::Arm64,
                    preference,
                };
                begin(p, s);
                p.catalog().store().stop.set(Some(problem));
                assert_eq!(say(p, "toggle 1\n"), Ok(Delivery::Refused(problem)));
                assert!(p.picture().is_err());
                assert_eq!(p.catalog().invocation(), None);
                assert!(say(p, "toggle 1\n").is_err());
                if problem == Error::Uncertain {
                    assert!(p.catalog().frozen());
                    assert_eq!(p.start(s, Rights::VIEW, 500, 1), Err(problem));
                } else {
                    begin(p, s);
                    label(p, preference, "Charger", false);
                    finish(p);
                }
            });
        }
    }
}

#[test]
fn registration_binds_exact_binary_policy_and_cpu() {
    for cpu in CPUS {
        for preference in PREFS {
            for item in [Item::Packing, Item::PackingUpdate] {
                let s = Start {
                    item,
                    cpu,
                    preference,
                };
                let actual = library::review(s).unwrap();
                assert!(library::packing(actual));
                for change in 0..7 {
                    let mut fake = actual;
                    let r = &mut fake.release;
                    match change {
                        0 => r.issuer[0] ^= 1,
                        1 => r.source[31] ^= 1,
                        2 => r.version = 3 - r.version,
                        3 => {
                            r.cpu = if cpu == Cpu::Arm64 {
                                Cpu::X64
                            } else {
                                Cpu::Arm64
                            }
                        }
                        4 => r.origin = Origin::Android,
                        5 => r.request = Rights::ALL,
                        _ => fake.route = Route::Fallback(Unsupported::DeviceControl),
                    }
                    assert!(!library::packing(fake));
                }
            }
        }
    }
}

#[test]
fn live_or_paused_private_labels_cannot_survive_document_withdrawal() {
    for cpu in CPUS {
        for preference in PREFS {
            lab(move |p| {
                let s = Start {
                    cpu,
                    item: Item::Packing,
                    preference,
                };
                for paused in [false, true] {
                    begin(p, s);
                    assert_eq!(say(p, "name 2 Private\n"), Ok(Delivery::Visible));
                    label(p, preference, "Private", false);
                    if paused {
                        assert_eq!(p.act(Action::Pause), Ok(Delivery::Hidden(Phase::Paused)));
                    }
                    let pending = p.command(Action::Keys(Text::new("show\n").unwrap()));
                    let id = pending.invocation;
                    p.catalog().revoke(id, Rights::DOCUMENT).unwrap();
                    assert!(p.picture().is_err());
                    assert_eq!(p.catalog().invocation(), None);
                    assert!(p.deliver(pending).is_err());
                    assert!(p.act(Action::Resize(Orientation::Landscape)).is_err());
                    assert!(p.act(Action::Resume(Orientation::Portrait)).is_err());
                    assert!(p.tick(11).unwrap());
                    assert!(p.picture().is_err());
                    assert_eq!(p.start(s, Rights::VIEW, 500, 1), Ok(Delivery::Visible));
                    let view = p.picture().unwrap();
                    assert!(view.stdout().is_empty() && view.packing().is_none());
                    assert_eq!(view.state(), Some(State::Exit(3)));
                    assert_eq!(p.deliver(pending), Err(Error::Stale));
                    finish(p);
                }
                begin(p, s);
                label(p, preference, "Private", false);
                finish(p);
            });
        }
    }
}

#[test]
fn malformed_application_snapshot_cannot_advance_floor_or_strand_a_worker() {
    use crate::{
        catalog::Consent,
        contract::{bridge::Bridge, storage::Files},
    };
    for preference in PREFS {
        let start = Start {
            cpu: Cpu::X64,
            item: Item::Packing,
            preference,
        };
        let choice = library::review(start).unwrap();
        let rights = choice.release.request;
        // Seed a valid generic record with an application-invalid document.
        // This models storage predating the registered schema.
        let mut gate = Catalog::new(Memory::default(), broker(), 10);
        gate.approve(
            choice,
            Consent::Launch {
                rights,
                until: 500,
                uses: 4,
            },
        )
        .unwrap();
        let lease = gate.open(&choice.release, choice.route).unwrap();
        let mut files = Files::EMPTY;
        files.replace("packing.txt", b"").unwrap();
        gate.commit(lease.invocation, lease.revision, &files)
            .unwrap();
        gate.close(lease.invocation);
        lab_with(gate.into_store(), move |p| {
            let update = Start {
                item: Item::PackingUpdate,
                ..start
            };
            p.catalog().store().stop.set(Some(Error::Interrupted));
            for attempt in [start, update] {
                for access in [rights, Rights::VIEW] {
                    assert_eq!(
                        p.start(attempt, access, 500, 1),
                        Ok(Delivery::Refused(Error::Integrity))
                    );
                    assert!(!p.failed() && p.picture().is_err());
                    assert_eq!(p.catalog().invocation(), None);
                    assert_eq!(p.catalog().installed(choice), Ok(Some(1)));
                }
            }
            // Even an attempted publication would have consumed this fault.
            assert_eq!(p.catalog().store().stop.take(), Some(Error::Interrupted));
            begin(
                p,
                Start {
                    item: Item::Sum,
                    ..start
                },
            );
            finish(p);
        });
    }
}
