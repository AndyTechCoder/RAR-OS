//! Feed the two integer engines identical short syscall results. Observe
//! the original application's behavior before connecting the real broker.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Case {
    New,
    Stored,
    Denied,
    FileRead,
    InputCount,
    Create,
    Seek,
    NoProgress,
    Partial,
    Sync,
    Close,
}

#[test]
fn exact_compiler_steps_and_io_results_before_any_live_service() {
    for cpu in CPUS {
        let (raw, _) = data!("pack", cpu);
        let image = Image::parse(&raw, cpu, Format::Static).unwrap();
        let plan = Plan::<Operation>::compile(&image).unwrap();
        for case in [
            Case::New,
            Case::Stored,
            Case::Denied,
            Case::FileRead,
            Case::InputCount,
            Case::Create,
            Case::Seek,
            Case::NoProgress,
            Case::Partial,
            Case::Sync,
            Case::Close,
        ] {
            let mut m1 = vec![0; 160 * 1024];
            let mut m2 = m1.clone();
            let mut a = Space::load(&image, &mut m1).unwrap();
            let sp = a.process_stack(&image, "org.example.packing").unwrap();
            let mut b = a.copy_to(&mut m2).unwrap();
            let mut original = Registers::new(cpu, image.entry(), sp);
            let mut translated = original;
            let mut x = 100_000;
            let mut y = x;
            let mut bot = Oracle::new(case);
            loop {
                let pc = original.pc();
                let call = plan
                    .original(&mut original, &mut a, &mut x)
                    .unwrap_or_else(|e| panic!("original {case:?} {cpu:?} pc {pc:x} {e:?}"));
                let other = plan
                    .step(&mut translated, &mut b, &mut y)
                    .unwrap_or_else(|e| panic!("translated {case:?} {cpu:?} pc {pc:x} {e:?}"));
                assert_eq!(original, translated, "{case:?} {cpu:?} pc {pc:x}");
                assert_eq!((call, x), (other, y));
                if call.is_some() || x % 64 == 0 {
                    assert!(a.same_bytes(&b), "{case:?} {cpu:?} pc {pc:x}");
                }
                let Some((operation, args)) = call else {
                    continue;
                };
                if operation == Operation::Exit {
                    bot.finish(args[0]);
                    break;
                }
                let n = bot.answer(operation, args, &mut a, &mut b);
                original.result(n);
                translated.result(n);
            }
        }
    }
}

struct Oracle {
    case: Case,
    input: &'static [u8],
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    original: Vec<u8>,
    staging: Vec<u8>,
    fd: Option<bool>,
    cursor: usize,
    save_opens: usize,
    syncs: usize,
    closes: usize,
}
impl Oracle {
    fn new(case: Case) -> Self {
        Self {
            case,
            input: "name 2 Café\nquit\n".as_bytes(),
            stdout: Vec::new(),
            stderr: Vec::new(),
            original: document(FIRST, 4),
            staging: Vec::new(),
            fd: None,
            cursor: 0,
            save_opens: 0,
            syncs: 0,
            closes: 0,
        }
    }
    fn answer(
        &mut self,
        op: Operation,
        args: [u64; 6],
        a: &mut Space<'_>,
        b: &mut Space<'_>,
    ) -> i64 {
        let [fd, ptr, len, fourth, ..] = args;
        let case = self.case;
        match op {
            Operation::OpenAt => {
                assert_eq!(fd as i64, -100);
                assert_eq!(a.read(ptr, 12).unwrap(), b"packing.txt\0");
                assert!(self.fd.is_none());
                assert!(matches!(len, 0 | 66));
                if len == 0 {
                    if case == Case::Denied {
                        return -13;
                    }
                    if !matches!(case, Case::Stored | Case::FileRead) {
                        return -2;
                    }
                } else {
                    assert_eq!(fourth, 0o600);
                    self.save_opens += 1;
                    if case == Case::Create {
                        return -28;
                    }
                }
                self.cursor = 0;
                self.fd = Some(len == 66);
                3
            }
            Operation::Read => {
                assert!(len > 0);
                let byte = if fd == 0 {
                    if case == Case::InputCount {
                        return len as i64 + 1;
                    }
                    let Some((&v, left)) = self.input.split_first() else {
                        return 0;
                    };
                    self.input = left;
                    v
                } else {
                    assert_eq!((fd, self.fd), (3, Some(false)));
                    if case == Case::FileRead && self.cursor == 7 {
                        return -5;
                    }
                    let Some(&v) = self.original.get(self.cursor) else {
                        return 0;
                    };
                    self.cursor += 1;
                    v
                };
                a.put(ptr, 1, byte.into()).unwrap();
                b.put(ptr, 1, byte.into()).unwrap();
                1
            }
            Operation::Write => {
                assert!(len > 0);
                let v = a.read(ptr, len as usize).unwrap()[0];
                match fd {
                    1 => self.stdout.push(v),
                    2 => self.stderr.push(v),
                    3 => {
                        assert_eq!(self.fd, Some(true));
                        if case == Case::NoProgress {
                            return 0;
                        }
                        if case == Case::Partial && self.cursor == 23 {
                            return -28;
                        }
                        self.staging.push(v);
                        self.cursor += 1;
                    }
                    _ => panic!("unexpected fd"),
                }
                1
            }
            Operation::Seek => {
                assert_eq!((fd, ptr, len, self.fd), (3, 0, 0, Some(true)));
                if case == Case::Seek { -22 } else { 0 }
            }
            Operation::Sync => {
                assert_eq!((fd, self.fd, self.cursor), (3, Some(true), 125));
                self.syncs += 1;
                if case == Case::Sync { -5 } else { 0 }
            }
            Operation::Close => {
                assert_eq!(fd, 3);
                let write = self.fd.take().unwrap();
                self.closes += 1;
                if write && case == Case::Close { -5 } else { 0 }
            }
            _ => panic!("unexpected ABI operation {op:?}"),
        }
    }
    fn finish(&self, code: u64) {
        let mask = if self.case == Case::Stored { 4 } else { 0 };
        let first = frame(FIRST, mask);
        let names = ["Passport", "Café", "Water"];
        assert!(self.fd.is_none());
        assert!(self.save_opens <= 1 && self.syncs <= 1 && self.closes <= 2);
        if self.syncs > 0 {
            assert_eq!(self.staging, document(names, mask));
        }
        match self.case {
            Case::New | Case::Stored => {
                assert_eq!((code, self.syncs), (0, 1));
                assert_eq!(self.stdout, [first, frame(names, mask)].concat());
                assert!(self.stderr.is_empty());
            }
            Case::Denied | Case::FileRead => {
                assert_eq!((code, self.save_opens), (3, 0));
                assert!(self.stdout.is_empty());
                assert_eq!(self.stderr, DENIED);
            }
            Case::InputCount => {
                assert_eq!((code, self.save_opens), (5, 0));
                assert_eq!(self.stdout, first);
                assert!(self.stderr.is_empty());
            }
            _ => {
                assert_eq!((code, self.save_opens), (4, 1));
                assert_eq!(self.stdout, first);
                assert_eq!(self.stderr, b"Cannot save list\n");
                let synced = matches!(self.case, Case::Sync | Case::Close);
                assert_eq!(self.syncs, usize::from(synced));
            }
        }
    }
}
