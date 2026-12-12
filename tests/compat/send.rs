//! The shares in these tests are plain return data. The application
//! receives neither a reference to Notes nor an acknowledgement.
use super::{
    super::{Text, view::ShareText},
    *,
};

#[test]
fn shared_text_is_an_exact_bounded_utf8_value() {
    for valid in [
        " ",
        "\n",
        "a\n\nb\n",
        "A\u{301} ß 한 🌠",
        "https://example.test",
        "<go>",
    ] {
        assert_eq!(
            ShareText::new(valid).unwrap().as_str().as_bytes(),
            valid.as_bytes()
        );
    }
    for invalid in [
        "",
        "\0",
        "a\r\nb",
        "\r",
        "\t",
        "a\u{202e}b",
        "\u{200d}",
        "\u{0084}",
        "\u{2067}",
        "\u{feff}",
    ] {
        assert_eq!(ShareText::new(invalid), Err(Error::Policy));
    }
    let boundary = "🌠".repeat(64);
    assert_eq!(ShareText::new(&boundary).unwrap().as_str(), boundary);
    assert_eq!(ShareText::new(&(boundary + "a")), Err(Error::Policy));
    assert!(!format!("{:?}", ShareText::new("sensitive")).contains("sensitive"));
}

fn run(sample: &str, value: &str, scenario: impl Fn(&mut Activity<'_>, &Cell<Rights>)) {
    let raw = bytes(sample);
    let mut plan = Plan::EMPTY;
    for cpu in CPUS {
        let mut dex = [0; 8192];
        let mut scratch = [0; 8192];
        let app = Program::admit(&raw, &pin(), cpu, &mut dex, &mut scratch).unwrap();
        assert_eq!(app.manifest().version, 2);
        for preference in [Preference::Automatic, Preference::Direct] {
            let grants = Cell::new(Rights::ALL);
            let mut host = Host::new(&grants);
            let mut a = app
                .start(preference, &mut host, &mut [], &mut plan, Limits::MAX)
                .unwrap();
            assert_eq!(
                a.route(),
                if preference == Preference::Direct {
                    Route::Direct
                } else {
                    Route::Adapted
                }
            );
            assert_eq!(a.take_share(), Ok(None));
            a.deliver(
                a.view()
                    .event(Input::Replace(a.view().focus, Text::new(value).unwrap())),
            )
            .unwrap();
            assert_eq!(a.take_share(), Ok(None));
            click(&mut a).unwrap();
            assert_eq!(
                texts(&a),
                ["Saved card", value, "Back to edit", "Share card"]
            );
            assert_eq!(a.take_share(), Ok(None));
            scenario(&mut a, &grants);
            drop(a);
            assert_eq!(host.writes.len(), 1);
            assert_eq!(host.opened.len(), 1);
            assert_eq!(host.closed, vec![1]);
            assert!(host.notices.is_empty());
            assert_eq!(host.locations, 0);
        }
    }
}

#[test]
fn send_and_chooser_capture_at_dispatch_and_return_once() {
    let value = "  Train · e\u{301} · 🌠";
    for (sample, expected) in [
        (include_str!("pocket2.hex"), value),
        (include_str!("senddirect.hex"), value),
        (include_str!("sendcontext.hex"), value),
        (include_str!("sendstored.hex"), "Ready"),
        (include_str!("sendline.hex"), "North\nSouth"),
    ] {
        run(sample, value, |a, _| {
            // Includes a chooser kept alive in a field across several GCs.
            for _ in 0..3 {
                let stale = a.view().event(Input::Activate(a.view().focus));
                click(a).unwrap();
                assert_eq!(a.stop(), Err(Error::State));
                assert_eq!(click(a), Err(Error::State));
                assert_eq!(a.take_share(), Ok(Some(ShareText::new(expected).unwrap())));
                assert_eq!(a.take_share(), Ok(None));
                a.stop().unwrap();
                assert_eq!(a.phase(), Phase::Stopped);
                assert_eq!(a.costs().timeline.callbacks, (4 << 5) | 5);
                a.resume().unwrap();
                assert_eq!(a.costs().timeline.callbacks, (7 << 10) | (2 << 5) | 3);
                assert_eq!(a.costs().timeline.returns, 0);
                assert_eq!(a.deliver(stale), Err(Error::Stale));
                assert_eq!(a.take_share(), Ok(None));
                assert_eq!(texts(a)[1], value);
            }
            a.deliver(a.view().event(Input::Back)).unwrap();
            assert_eq!(texts(a)[1], value);
            a.finish().unwrap();
        });
    }
}

#[test]
fn unsupported_or_failed_callbacks_never_publish_a_request() {
    for sample in [
        include_str!("sendmime.hex"),
        include_str!("sendaction.hex"),
        include_str!("sendkey.hex"),
        include_str!("sendsurplus.hex"),
        include_str!("sendnested.hex"),
        include_str!("sendtwice.hex"),
        include_str!("sendfault.hex"),
        include_str!("sendmutable.hex"),
        include_str!("sendnone.hex"),
        include_str!("sendnull.hex"),
        include_str!("sendfinish.hex"),
    ] {
        run(sample, "test", |a, _| {
            assert!(click(a).is_err());
            assert_eq!(a.take_share(), Ok(None));
            assert_eq!(a.phase(), Phase::Destroyed);
            assert_eq!(a.costs().live_objects, 0);
        });
    }
    let limit = "🌠".repeat(64);
    run(include_str!("pocket2.hex"), &limit, |a, _| {
        click(a).unwrap();
        assert_eq!(a.take_share().unwrap().unwrap().as_str(), limit);
    });
    for bad in ["", &(limit + "?")] {
        run(include_str!("pocket2.hex"), bad, |a, _| {
            assert_eq!(click(a), Err(Error::Policy));
            assert_eq!(a.take_share(), Ok(None));
        });
    }
    run(include_str!("pocket2.hex"), "private", |a, grants| {
        click(a).unwrap();
        grants.set(Rights::NONE);
        assert!(a.take_share().is_err());
        assert_eq!(a.phase(), Phase::Destroyed);
        assert_eq!(a.take_share(), Ok(None));
    });
}

#[test]
fn only_a_real_action_can_send() {
    for cpu in CPUS {
        let mut dex = [0; 8192];
        let mut scratch = [0; 8192];
        for source in [include_str!("sendowner.hex"), include_str!("sendkind.hex")] {
            assert!(Program::admit(&bytes(source), &pin(), cpu, &mut dex, &mut scratch).is_err());
        }
        let raw = bytes(include_str!("sendboot.hex"));
        let app = Program::admit(&raw, &pin(), cpu, &mut dex, &mut scratch).unwrap();
        for preference in [Preference::Automatic, Preference::Direct] {
            let grants = Cell::new(Rights::ALL);
            let mut host = Host::new(&grants);
            let mut plan = Plan::EMPTY;
            assert_eq!(
                app.start(preference, &mut host, &mut [], &mut plan, Limits::MAX)
                    .err(),
                Some(Error::Execute)
            );
            assert_eq!(host.opened.len(), 1);
            assert_eq!(host.closed, vec![1]);
            assert!(host.writes.is_empty());
        }
    }
}
