//! Optional timing mode for a previously admitted, immutable Coast program.
//! No boot, RSA verification, IPC, presentation or real user data in this test.
use super::*;

#[test]
fn draw_cost() {
    let rounds = if std::env::var("RAR_CPU_CLOCK").as_deref() == Ok("31") {
        31
    } else {
        1
    };
    for cpu in CPUS {
        let (mut mem, grants) = (vec![0; 160 * 1024], Cell::new(Rights::VIEW));
        let sample = data!("coast", cpu);
        let program = check(cpu, &sample);
        let mut times = Vec::new();
        let mut work = None;
        for i in 0..=rounds {
            let mut host = Host::new(&grants);
            let mut p = program
                .start(Preference::Direct, &mut host, &mut mem, None, Limits::MAX)
                .unwrap();
            let start = std::time::Instant::now();
            assert_eq!(run(&mut p, 4096), Ok(INPUT));
            let elapsed = start.elapsed().as_nanos();
            if i > 0 {
                times.push(elapsed);
            }
            let hash = digest(&[p.terminal().screen().unwrap()]);
            assert_eq!(
                hash.as_slice(),
                bytes("fa450580424ce66eb89a1b41ea3e6c0f26c3db1662fd206ee6dbd8015e69a7c0")
            );
            let cost = p.costs();
            assert_eq!(
                cost.instructions,
                if cpu == Cpu::X64 { 53163 } else { 53170 }
            );
            assert_eq!(*work.get_or_insert(cost), cost);
        }
        times.sort();
        println!(
            "COAST {cpu:?} {} {} {} {} {}",
            rounds,
            times[rounds / 2],
            times[rounds * 9 / 10],
            work.unwrap().instructions,
            std::mem::size_of_val(&program)
        );
    }
}
