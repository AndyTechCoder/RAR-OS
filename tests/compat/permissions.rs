//! Real callback behavior comes from the independent signed DEX. The test
//! bridge and the broker tests exercise distinct sides of the decision.
use super::{
    super::view::{Answer, LocationList, Orientation, Question},
    *,
};

const LOOKOUT: &str = include_str!("lookout.hex");

fn both(raw: &str, mut scenario: impl FnMut(&Program<'_>, Preference, &mut Plan)) {
    let apk = bytes(raw);
    let mut plan = Plan::EMPTY;
    for cpu in CPUS {
        let mut dex = [0; 8192];
        let mut scratch = [0; 8192];
        let app = Program::admit(&apk, &pin(), cpu, &mut dex, &mut scratch)
            .unwrap_or_else(|e| panic!("{e:?} for {:02x?}", digest(&[&apk])));
        assert_eq!(app.original(), apk);
        assert_eq!(app.manifest().package.as_str(), "org.example.lookout");
        assert_eq!(app.route(Preference::Automatic), Ok(Route::Adapted));
        for route in [Preference::Automatic, Preference::Direct] {
            scenario(&app, route, &mut plan);
        }
    }
}

#[test]
fn answers_are_deferred_ordered_and_bound_to_the_live_authority() {
    use LocationList::*;
    for (sample, code, names) in [
        (LOOKOUT, 49, CoarseFine),
        (include_str!("askreversed.hex"), 65535, FineCoarse),
        (include_str!("askcoarse.hex"), 0, Coarse),
        (include_str!("askrange.hex"), 49, CoarseFine),
        (include_str!("askfield.hex"), 49, CoarseFine),
        (include_str!("askzeros.hex"), 49, CoarseFine),
        (include_str!("askhigh.hex"), 32768, CoarseFine),
    ] {
        let mut reference = vec![];
        both(sample, |app, pref, plan| {
            let mut observations = vec![];
            for (answer, offline, text) in [
                (Answer::Cancel, false, "Request cancelled"),
                (Answer::Deny, false, "Location declined"),
                (Answer::Approximate, false, "Area · 20000 m"),
                (Answer::Precise, false, "Precise · 20000 m"),
                (Answer::Approximate, true, "No recent fix"),
            ] {
                if names == Coarse && answer == Answer::Precise {
                    assert_eq!(answer.approved(names), Err(Error::Denied));
                    continue;
                }
                let grants = Cell::new(Rights::VIEW);
                let mut host = Host::new(&grants);
                host.offline = offline;
                let mut a = app
                    .start(pref, &mut host, &mut [], plan, Limits::MAX)
                    .unwrap();
                let route = a.route();
                assert_eq!(a.question(), None);
                assert_eq!(
                    texts(&a),
                    [
                        "Location accuracy",
                        "No fix requested",
                        "Check location",
                        "Nothing saved or sent"
                    ]
                );
                assert_eq!(a.view().focus, 4);
                // Trigger collection before using any retained array.
                a.resize().unwrap();
                let old = a.view().event(Input::Activate(4));
                click(&mut a).unwrap();
                assert_eq!(a.costs().timeline.callbacks, 4);
                assert_eq!(a.phase(), Phase::Paused);
                assert_eq!(texts(&a)[1], "No fix requested");
                let q = Question { code, names };
                assert_eq!(a.question(), Some(q));
                assert!(a.deliver(old).is_err());
                assert_eq!(a.resume(), Err(Error::State));
                assert_eq!(a.stop(), Err(Error::State));
                assert_eq!(a.resize(), Err(Error::State));
                assert_eq!(
                    a.answer(
                        Question {
                            code: code ^ 1,
                            names
                        },
                        answer,
                        Orientation::Portrait
                    ),
                    Err(Error::Stale)
                );
                assert_eq!(a.question(), Some(q));
                let rights = answer.approved(names).unwrap();
                grants.set(Rights::VIEW.with(rights));
                a.answer(q, answer, Orientation::Landscape).unwrap();
                assert_eq!(a.question(), None);
                assert_eq!(a.phase(), Phase::Foreground);
                assert_eq!(a.orientation(), Orientation::Landscape);
                assert_eq!(a.costs().timeline.callbacks, (10 << 5) | 3);
                assert_eq!(texts(&a)[1], text);
                assert_eq!(a.route(), route);
                let mut costs = a.costs();
                assert_eq!(costs.plan_operations > 0, pref == Preference::Automatic);
                costs.plan_operations = 0;
                observations.push((a.view().clone(), costs));
                assert_eq!(
                    a.answer(q, answer, Orientation::Landscape),
                    Err(Error::Stale)
                );
                a.finish().unwrap();
                drop(a);
                assert_eq!(host.opened.len(), 1);
                assert_eq!(host.closed, [1]);
                assert!(host.writes.is_empty() && host.notices.is_empty());
                assert_eq!(host.locations, usize::from(rights != Rights::NONE));
            }
            if reference.is_empty() {
                reference = observations;
            } else {
                assert_eq!(reference, observations);
            }
        });
    }
}

#[test]
fn current_access_can_be_checked_again_but_a_reply_cannot_issue_it() {
    both(LOOKOUT, |app, pref, plan| {
        let grants = Cell::new(Rights::VIEW.with(Rights::COARSE));
        let mut host = Host::new(&grants);
        let mut a = app
            .start(pref, &mut host, &mut [], plan, Limits::MAX)
            .unwrap();
        for index in 0..100 {
            click(&mut a).unwrap();
            let q = a.question().unwrap();
            a.answer(q, Answer::Current, Orientation::Portrait).unwrap();
            assert_eq!(
                texts(&a)[1],
                if index == 0 {
                    "Area · 20000 m"
                } else {
                    "Location declined"
                }
            );
            grants.set(Rights::VIEW);
        }
        click(&mut a).unwrap();
        let q = a.question().unwrap();
        assert_eq!(
            a.answer(q, Answer::Precise, Orientation::Portrait),
            Err(Error::Denied)
        );
        assert_eq!(a.phase(), Phase::Destroyed);
        assert_eq!(a.question(), None);
        drop(a);
        assert_eq!(host.locations, 1);
        assert_eq!(host.opened.len(), 1);
        assert_eq!(host.closed, [1]);
    });
}

#[test]
fn type_flow_linkage_and_bad_array_encodings_are_rejected_before_launch() {
    for (name, raw) in [
        ("nullwrite", include_str!("asknullwrite.hex")),
        ("misread", include_str!("askmisread.hex")),
        ("miswrite", include_str!("askmiswrite.hex")),
        ("mistype", include_str!("askmistype.hex")),
        ("misresult", include_str!("askmisresult.hex")),
        ("misplaced", include_str!("askmisplaced.hex")),
        ("misrange", include_str!("askmisrange.hex")),
        ("badcallback", include_str!("askbadcallback.hex")),
        ("nocallback", include_str!("asknocallback.hex")),
        ("badmethod", include_str!("askbadmethod.hex")),
        ("badfloat", include_str!("askbadfloat.hex")),
    ] {
        let apk = bytes(raw);
        for cpu in CPUS {
            let mut dex = [0; 8192];
            let mut scratch = [0; 8192];
            assert!(
                matches!(
                    Program::admit(&apk, &pin(), cpu, &mut dex, &mut scratch).err(),
                    Some(Error::InvalidCode | Error::Unsupported)
                ),
                "{name}"
            );
        }
    }
}

#[test]
fn invalid_lists_codes_and_callback_faults_do_not_publish_or_retry() {
    for (name, raw) in [
        ("denycode", include_str!("askdenycode.hex")),
        ("codebig", include_str!("askcodebig.hex")),
        ("empty", include_str!("askempty.hex")),
        ("nullarray", include_str!("asknullarray.hex")),
        ("nullname", include_str!("asknullname.hex")),
        ("fine", include_str!("askfine.hex")),
        ("undeclared", include_str!("askundeclared.hex")),
        ("unknown", include_str!("askunknown.hex")),
        ("duplicate", include_str!("askduplicate.hex")),
        ("twice", include_str!("asktwice.hex")),
        ("early", include_str!("askearly.hex")),
        ("finish", include_str!("askfinish.hex")),
        ("negative", include_str!("asknegative.hex")),
        ("long", include_str!("asklong.hex")),
        ("bounds", include_str!("askbounds.hex")),
        ("callbackfault", include_str!("askcallbackfault.hex")),
    ] {
        both(raw, |app, pref, plan| {
            let grants = Cell::new(Rights::VIEW);
            let mut host = Host::new(&grants);
            {
                let start = app.start(pref, &mut host, &mut [], plan, Limits::MAX);
                if name == "early" {
                    assert!(matches!(start, Err(Error::State)));
                } else {
                    let mut a = start.unwrap();
                    let route = a.route();
                    if name == "callbackfault" {
                        click(&mut a).unwrap();
                        let q = a.question().unwrap();
                        assert_eq!(
                            a.answer(q, Answer::Deny, Orientation::Portrait),
                            Err(Error::Bounds)
                        );
                    } else {
                        assert!(
                            matches!(
                                click(&mut a),
                                Err(Error::Bounds | Error::State | Error::Denied | Error::Execute)
                            ),
                            "{name}"
                        );
                    }
                    assert_eq!(a.route(), route);
                    assert_eq!(a.phase(), Phase::Destroyed, "{name}");
                    assert_eq!(a.question(), None);
                    assert!(a.view().nodes().is_empty());
                }
            }
            assert_eq!(host.opened.len(), 1);
            assert_eq!(host.closed, [1]);
            assert_eq!(host.locations, 0);
            assert!(host.writes.is_empty() && host.notices.is_empty());
        });
    }
}

#[test]
fn retirement_or_lost_consent_suppresses_the_result() {
    both(LOOKOUT, |app, pref, plan| {
        for end in 0..3 {
            let grants = Cell::new(Rights::VIEW);
            let mut host = Host::new(&grants);
            let mut a = app
                .start(pref, &mut host, &mut [], plan, Limits::MAX)
                .unwrap();
            click(&mut a).unwrap();
            let q = a.question().unwrap();
            match end {
                0 => a.finish().unwrap(),
                1 => {
                    grants.set(Rights::NONE);
                    assert!(a.answer(q, Answer::Cancel, Orientation::Portrait).is_err());
                }
                _ => {
                    grants.set(Rights::VIEW.with(Rights::COARSE));
                    assert_eq!(
                        a.answer(q, Answer::Precise, Orientation::Portrait),
                        Err(Error::Denied)
                    );
                }
            }
            assert_eq!(a.phase(), Phase::Destroyed);
            assert_eq!(a.question(), None);
            assert_eq!(
                a.answer(q, Answer::Approximate, Orientation::Portrait),
                Err(Error::Stale)
            );
            drop(a);
            assert_eq!(host.closed, [1]);
            assert_eq!(host.locations, 0);
        }
    });
}
