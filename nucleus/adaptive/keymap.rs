//! Public physical positions. For set 2, bit eight marks an E0 prefix.
//! Shift, text, shortcuts and all focus policy stay outside the kernel.
#![forbid(unsafe_code)]
use super::report::*;

// (Virtio event code, PS/2 set 2 make, RAR key)
pub const MAP:[(u16,u16,u8);61]=[
    (1,0x76,ESC),(2,0x16,b'1'),(3,0x1e,b'2'),(4,0x26,b'3'),
    (5,0x25,b'4'),(6,0x2e,b'5'),(7,0x36,b'6'),(8,0x3d,b'7'),
    (9,0x3e,b'8'),(10,0x46,b'9'),(11,0x45,b'0'),(12,0x4e,b'-'),
    (13,0x55,b'='),(14,0x66,BACKSPACE),(15,0x0d,TAB),(16,0x15,b'q'),
    (17,0x1d,b'w'),(18,0x24,b'e'),(19,0x2d,b'r'),(20,0x2c,b't'),
    (21,0x35,b'y'),(22,0x3c,b'u'),(23,0x43,b'i'),(24,0x44,b'o'),
    (25,0x4d,b'p'),(26,0x54,b'['),(27,0x5b,b']'),(28,0x5a,ENTER),
    (29,0x14,CTRL),(30,0x1c,b'a'),(31,0x1b,b's'),(32,0x23,b'd'),
    (33,0x2b,b'f'),(34,0x34,b'g'),(35,0x33,b'h'),(36,0x3b,b'j'),
    (37,0x42,b'k'),(38,0x4b,b'l'),(39,0x4c,b';'),(40,0x52,b'\''),
    (41,0x0e,0x60),(42,0x12,SHIFT),(43,0x5d,b'\\'),(44,0x1a,b'z'),
    (45,0x22,b'x'),(46,0x21,b'c'),(47,0x2a,b'v'),(48,0x32,b'b'),
    (49,0x31,b'n'),(50,0x3a,b'm'),(51,0x41,b','),(52,0x49,b'.'),
    (53,0x4a,b'/'),(54,0x59,SHIFT_R),(57,0x29,b' '),(97,0x114,CTRL_R),
    (103,0x175,UP),(105,0x16b,LEFT),(106,0x174,RIGHT),(108,0x172,DOWN),
    (111,0x171,DELETE),
];

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn both_device_tables_are_bijections(){
        for (i,&(v,p,r)) in MAP.iter().enumerate(){
            assert!(v<128&&p<0x200&&valid(r));
            assert!(!MAP[..i].iter().any(|&(a,b,c)|v==a||p==b||r==c));
        }
        for r in 0..=255{assert_eq!(valid(r),MAP.iter().any(|entry|entry.2==r));}
    }
}
