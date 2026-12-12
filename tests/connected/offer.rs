//! Independent framing through a real TLS channel and both TCP queues.
use super::super::{
    keys,
    offer::{Decision, Offer},
};
use super::*;

fn deliver([left, right]: &mut [Device; 2], t: u64) {
    fn pass(from: &mut Device, to: &mut Device, t: u64) {
        let mut f = [0; 1514];
        for _ in 0..8 {
            let Some(n) = from.l.emit(&mut from.b, t, &mut f).unwrap() else {
                break;
            };
            to.l.receive(&mut to.b, t, &f[..n]).unwrap();
        }
    }
    pass(left, right, t);
    pass(right, left, t);
}
fn connected() -> [Device; 2] {
    let mut devices = pair();
    for t in 0..80 {
        deliver(&mut devices, t);
    }
    assert!(devices.iter().all(|d| d.l.ready_for_decision()));
    devices
}
fn packet(data: &[u8], magic: &[u8; 8]) -> Vec<u8> {
    let mut m = magic.to_vec();
    m.extend((data.len() as u32).to_be_bytes());
    m.extend(keys::digest(&[data]));
    m
}
fn write(peer: &mut Device, t: u64, data: &[u8]) {
    assert_eq!(peer.l.write(&mut peer.b, t, data), Ok(data.len()));
}
fn poll(p: &mut Device, offer: &mut Offer, now: u64) -> Result<Decision, Error> {
    offer.poll(&mut p.l, &mut p.b, now, |_, _| panic!("unexpected review"))
}

#[test]
fn review_waits_for_every_byte_and_binds_one_actual_body() {
    for changed in [None, Some(&b"Pine"[..]), Some(&b"Juniper"[..])] {
        let mut d = connected();
        let mut service = Offer::new(&d[1].l, Role::Service, None).unwrap();
        let ask = packet(b"Salt", b"RARASK01");
        for (i, v) in ask.into_iter().enumerate() {
            let t = 80 + i as u64;
            write(&mut d[0], t, &[v]);
            deliver(&mut d, t);
            assert_eq!(poll(&mut d[1], &mut service, t), Ok(Decision::Pending));
        }
        let s = &mut d[1];
        assert_eq!(
            service.poll(&mut s.l, &mut s.b, 124, |n, digest| {
                assert_eq!(n, 4);
                assert_eq!(*digest, keys::digest(&[b"Salt"]));
                Ok(Some(true))
            }),
            Ok(Decision::Pending)
        );
        assert_eq!(poll(s, &mut service, 125), Ok(Decision::Approved));
        let seal = service.take_approval(&s.l).unwrap();
        assert!(service.take_approval(&s.l).is_err());
        assert_eq!(poll(s, &mut service, 125), Err(Error::Cancelled));
        let mut rx = Receive::new(&mut s.l, &mut s.b, 125, SERVICE, [77; 16])
            .unwrap()
            .with_approval(seal);
        deliver(&mut d, 126);
        let c = &mut d[0];
        let mut reply = [0; 44];
        assert_eq!(c.l.read(&mut c.b, 126, &mut reply), Ok(44));
        assert_eq!(reply[..], packet(b"Salt", b"RARYES01"));
        let mut tx = Send::new(
            &mut c.l,
            &mut c.b,
            126,
            c.a,
            c.t,
            SERVICE,
            changed.unwrap_or(b"Salt"),
        )
        .unwrap();
        let mut issuer = Provider::new(SERVICE, [73; 32]).unwrap();
        let mut count = 0;
        let result = (|| {
            for now in 127..600 {
                let [c, s] = &mut d;
                let sent = tx.poll(&mut c.l, &mut c.b, now)?;
                let got = rx.poll(&mut s.l, &mut s.b, now, &mut issuer, |data| {
                    assert_eq!(data, b"Salt");
                    count += 1;
                    Ok(())
                })?;
                if sent && got {
                    return Ok(());
                }
                deliver(&mut d, now);
            }
            Err(Error::Timeout)
        })();
        if changed.is_none() {
            assert_eq!(result, Ok(()));
            assert_eq!(count, 1);
        } else {
            assert_eq!(result, Err(Error::Authentication));
            assert_eq!(count, 0);
        }
    }
}

#[test]
fn extra_bytes_truncation_or_revoke_during_review_retire_the_channel() {
    for scenario in 0..=5 {
        let mut d = connected();
        let mut service = Offer::new(&d[1].l, Role::Service, None).unwrap();
        let mut ask = packet(b"Nearby", b"RARASK01");
        if scenario == 0 {
            ask.push(7);
        }
        if scenario == 1 {
            ask.pop();
        }
        write(&mut d[0], 80, &ask);
        if matches!(scenario, 1 | 2) {
            let c = &mut d[0];
            assert_eq!(c.l.close(&mut c.b, 80), Ok(true));
        }
        deliver(&mut d, 80);
        let initial = poll(&mut d[1], &mut service, 81);
        if scenario <= 2 {
            assert!(initial.is_err(), "{scenario}");
            continue;
        }
        assert_eq!(initial, Ok(Decision::Pending));
        if scenario == 3 {
            write(&mut d[0], 82, b"later");
        } else if scenario == 4 {
            let s = &mut d[1];
            s.b.revoke(82, s.a, Scope::Paired).unwrap();
        } else {
            let s = &mut d[1];
            service
                .poll(&mut s.l, &mut s.b, 82, |_, _| Ok(Some(true)))
                .unwrap();
            write(&mut d[0], 82, b"early");
        }
        if scenario != 4 {
            deliver(&mut d, 82);
        }
        assert!(poll(&mut d[1], &mut service, 83).is_err());
        assert!(service.take_approval(&d[1].l).is_err());
    }
}

#[test]
fn only_matching_complete_responses_allow_dispatch() {
    for fault in 0..5 {
        let mut d = connected();
        let mut client = Offer::new(&d[0].l, Role::Client, Some(b"Oak")).unwrap();
        assert_eq!(poll(&mut d[1], &mut client, 80), Err(Error::Authentication));
        assert_eq!(poll(&mut d[0], &mut client, 80), Ok(Decision::Pending));
        deliver(&mut d, 81);
        let s = &mut d[1];
        let mut ask = [0; 44];
        assert_eq!(s.l.read(&mut s.b, 82, &mut ask), Ok(44));
        assert_eq!(ask[..], packet(b"Oak", b"RARASK01"));
        let mut reply = packet(b"Oak", b"RARYES01");
        match fault {
            1 => reply[40] ^= 1,
            2 => reply.push(5),
            3 => {
                reply.pop();
            }
            4 => reply[3] = b'X',
            _ => {}
        }
        for (i, part) in reply.chunks(9).enumerate() {
            let t = 83 + i as u64;
            write(&mut d[1], t, part);
            if fault == 3 && i == 4 {
                let s = &mut d[1];
                s.l.close(&mut s.b, t).unwrap();
            }
            deliver(&mut d, t);
            let done = poll(&mut d[0], &mut client, t);
            if i < 4 {
                assert_eq!(done, Ok(Decision::Pending));
            } else if fault == 0 {
                assert_eq!(done, Ok(Decision::Approved));
            } else {
                assert!(done.is_err(), "{fault} {done:?}");
            }
        }
    }
}
