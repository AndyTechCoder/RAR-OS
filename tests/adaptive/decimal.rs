//! Host-only exact decimal comparison. Each line contains the user's
//! input operations followed by an expected result from a rational oracle.
#![forbid(unsafe_code)]
#[allow(unused_attributes)]
#[path = "calculator.rs"]
mod suite;

use std::io::{self, BufRead};
use suite::{
    calculator::Machine,
    calculator_api::{Calculator, Issue, Key},
    client::{Client, Server},
};

fn main() {
    let mut count = 0;
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let (events, want) = line.split_once(' ').unwrap();
        let mut actor = Machine::default();
        let mut port = Client::<Calculator>::default();
        let mut service = Server::default();
        assert!(events.len() <= 40);
        for b in events.bytes() {
            let event = if b == b'~' {
                Key::Negate
            } else {
                Key::from_byte(b).unwrap()
            };
            port.submit(event, |word| {
                service.serve(word, |code| actor.reply(code)).ok()
            })
            .unwrap();
        }
        let view = *port.view().unwrap();
        assert_eq!(actor.view(), view);
        assert_eq!(port.used(), Some(events.len() as u32));
        assert!(!port.retired());
        if let Some(error) = match view.issue {
            Issue::None => None,
            Issue::DivideByZero => Some("zero"),
            Issue::Range => Some("range"),
            Issue::InputLimit => Some("limit"),
        } {
            assert!(!view.ready());
            assert_eq!(want, error, "{events}");
        } else {
            assert!(view.ready());
            assert_eq!(view.value.to_string(), want, "{events}");
        }
        count += 1;
    }
    assert_eq!(count, 32000);
    println!("{count} exact decimal results and refusals");
}
