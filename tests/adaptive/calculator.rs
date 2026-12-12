//! Independent native client and application contract checks.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]

#[path = "../../apps/adaptive/calculator.rs"]
pub mod calculator;
#[path = "../../sdk/adaptive/calculator.rs"]
pub mod calculator_api;
#[path = "../../sdk/adaptive/client.rs"]
pub mod client;
#[path = "../../sdk/adaptive/request.rs"]
pub mod request;

#[cfg(test)]
mod tests {
    use super::{
        calculator::Machine,
        calculator_api::{Calculator, Issue, Key, View},
        client::{Client, Server},
    };
    fn run(keys: &str) -> View {
        let mut machine = Machine::default();
        let mut server = Server::default();
        let mut client = Client::<Calculator>::default();
        for b in keys.bytes() {
            let event = match b {
                b'~' => Key::Negate,
                b'<' => Key::Erase,
                b'?' => Key::Read,
                _ => Key::from_byte(b).unwrap(),
            };
            client
                .submit(event, |word| {
                    server.serve(word, |code| machine.reply(code)).ok()
                })
                .unwrap();
            assert_eq!(client.view().copied(), Some(machine.view()));
        }
        *client.view().unwrap()
    }

    #[test]
    fn checked_decimal_editor_and_repeated_operations() {
        for (keys, answer) in [
            ("0.1+0.2=", "0.3"),
            ("8/3=", "2.666667"),
            ("~0.0=", "0"),
            ("8-~2=", "10"),
            ("0003.+.1=", "3.1"),
            ("12+3*4=", "60"),
            ("18+2===", "24"),
            ("72*-2=", "70"),
            ("1/3*3=", "0.999999"),
            ("1/2000000=", "0"),
            ("3/2000000=", "0.000002"),
            ("~5/2000000=", "-0.000002"),
            ("0.000001/2=", "0"),
            ("1.234567*100000=", "123456.7"),
            ("~1+~0.000001=", "-1.000001"),
            ("7*=", "49"),
            ("2*3+4=", "10"),
            ("2+=+4=", "8"),
            ("1+1=8=", "8"),
            ("5+7-8/2=", "2"),
            ("3..8?=", "3.8"),
            ("120+5%=", "126"),
            ("250-20%=", "200"),
            ("220*5%=", "11"),
            ("15/25%=", "60"),
            ("0.1%", "0.001"),
            ("1.05~==", "-1.05"),
            ("4*-3=", "1"),
            ("8*~3=", "-24"),
            ("5/0=6=", "6"),
            ("1/0=~1=", "-1"),
            ("~12.50<<<=?", "-12"),
            ("1.2345678+999<0=", "1.23456"),
            ("999999999999/999999999999=", "1"),
            ("100000000000*0.000001=", "100000"),
            ("0.000001*0.000001=", "0"),
            ("999999999999*2=c2+3=", "5"),
            ("~999999999999=", "-999999999999"),
            ("10+2?0%=", "12"),
            ("1+5.<<3=", "4"),
            ("..02=.2=", "0.2"),
        ] {
            let view = run(keys);
            assert!(view.ready(), "{keys} {view:?}");
            assert_eq!(view.value.to_string(), answer, "{keys}");
        }
        for (keys, label) in [
            ("0.", "0."),
            ("0.100", "0.100"),
            ("~.0", "-0.0"),
            ("~<", "0"),
            ("12,00<", "12.0"),
        ] {
            let v = run(keys);
            assert_eq!(v.value.to_string(), label);
            assert!(!v.ready());
        }
    }
    #[test]
    fn failures_are_never_displayed_as_a_usable_result() {
        for (keys, issue) in [
            ("1/0=", Issue::DivideByZero),
            ("2/0=+=", Issue::DivideByZero),
            ("999999999999+1=", Issue::Range),
            ("~999999999999*1000000=", Issue::Range),
            ("999999999999*999999999999=", Issue::Range),
            ("999999999999+999999999999%=", Issue::Range),
            ("1.2345678=", Issue::InputLimit),
            ("0.0000001?=", Issue::InputLimit),
            ("1000000000000+1==", Issue::InputLimit),
        ] {
            let view = run(keys);
            assert_eq!(view.issue, issue, "{keys}");
            assert!(!view.ready());
        }
        assert_eq!(run("123.456c?"), View::default());
    }
    #[test]
    fn long_uninterrupted_sessions_always_produce_a_canonical_reply() {
        let mut machine = Machine::default();
        let mut server = Server::default();
        let mut client = Client::<Calculator>::default();
        let mut v = 0xcad0_ba5eu32;
        for i in 1..=80_000 {
            v = v.wrapping_mul(1664525).wrapping_add(1013904223);
            let key = Key::decode((v % 21) as u8 + 1).unwrap();
            client
                .submit(key, |word| server.serve(word, |id| machine.reply(id)).ok())
                .unwrap();
            assert_eq!(client.view(), Some(&machine.view()));
            assert_eq!(client.used(), Some(i));
        }
        assert!(machine.reply(22).is_none());
        assert!(machine.reply(0).is_none());
    }
}
