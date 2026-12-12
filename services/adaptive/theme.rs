//! Change this module and the painter to replace the first visual system.
//! Nothing in the input, editor or persistence layers consumes these values.
#![forbid(unsafe_code)]
use super::{font::Face,ui::{Ink,Preferences,Theme}};

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Palette{
    pub paper:Ink,pub pane:Ink,pub ink:Ink,pub muted:Ink,pub rule:Ink,
    pub accent:Ink,pub selected:Ink,pub on_accent:Ink,pub warning:Ink,
    pub tint:Ink,pub dock:Ink,pub dock_selected:Ink,pub on_dock:Ink,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Style{
    pub color:Palette,
    pub title:Face, pub heading:Face, pub body:Face,pub label:Face,pub meta:Face,
    pub corner:i32, pub item_corner:i32, pub gap:i32,pub inset:i32, pub large:bool,
    pub motion:bool, pub cover:bool, pub high_contrast:bool,
}
impl Style{
    pub fn from(p:Preferences)->Self{
        let color=match p.theme{
            Theme::Paper=>Palette{
                paper:0xfffefa,pane:0xf2f2eb,ink:0x182d32,muted:0x54696c,rule:0xd9ded8,
                accent:0x006e65,selected:0xd1eae1,on_accent:0xffffff,warning:0xac3d24,
                tint:0x327b75,dock:0xe9efe9,dock_selected:0xfdfefb,on_dock:0x20383c,
            },
            Theme::Ink=>Palette{
                paper:0x152128,pane:0x1e2d34,ink:0xf7f8f2,muted:0xb1c3c4,rule:0x37484e,
                accent:0x77e2c9,selected:0x204c49,on_accent:0x102e30,warning:0xffb49e,
                tint:0x71c2b9,dock:0x122127,dock_selected:0x2a444b,on_dock:0xebf9f8,
            },
            Theme::Contrast=>Palette{
                paper:0,pane:0,ink:0xffffff,muted:0xffffff,rule:0xffffff,
                accent:0xfff149,selected:0x173e64,on_accent:0,warning:0xffb8b8,
                tint:0xffffff,dock:0,dock_selected:0x173e64,on_dock:0xffffff,
            },
        };
        let large=p.large_text;
        Self{color,title:Face::strong(if large{29}else{25}),
             heading:Face::strong(if large{21}else{17}),
             body:Face::regular(if large{18}else{14}),
             label:Face::strong(if large{16}else{13}),
             meta:Face::regular(if large{14}else{12}),corner:18,item_corner:11,
             gap:8,inset:20,large,motion:!p.reduced_motion,
             cover:p.show_art && p.theme!=Theme::Contrast,high_contrast:p.theme==Theme::Contrast}
    }
}
