//! Native view vocabulary. Units are logical pixels. A backend can replace
//! all of the styling without changing the app model or action identifiers.
#![forbid(unsafe_code)]
pub type Ink=u32; // 0x00RRGGBB

#[derive(Clone,Copy,Debug,Eq,PartialEq,Default)]
pub struct Rect{pub x:i32,pub y:i32,pub w:i32,pub h:i32}
impl Rect{
    pub const fn new(x:i32,y:i32,w:i32,h:i32)->Self{Self{x,y,w,h}}
    pub fn right(self)->i32{self.x.saturating_add(self.w)}
    pub fn bottom(self)->i32{self.y.saturating_add(self.h)}
    pub fn center(self)->(i32,i32){(self.x.saturating_add(self.w/2),self.y.saturating_add(self.h/2))}
    pub fn inset(self,x:i32,y:i32)->Self{
        Self::new(self.x.saturating_add(x),self.y.saturating_add(y),
                  self.w.saturating_sub(x.saturating_mul(2)),self.h.saturating_sub(y.saturating_mul(2)))
    }
    pub fn contains(self,x:i32,y:i32)->bool{
        x>=self.x && x<self.right() && y>=self.y && y<self.bottom()
    }
    pub fn clip(self,limit:Self)->Self {
        let x=self.x.max(limit.x);
        let y=self.y.max(limit.y);
        Self::new(x,y,self.right().min(limit.right()).saturating_sub(x).max(0),
                  self.bottom().min(limit.bottom()).saturating_sub(y).max(0))
    }
    pub fn empty(self)->bool{self.w<=0 || self.h<=0}
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Theme{Paper,Ink,Contrast}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Preferences {
    pub theme:Theme, pub large_text:bool, pub reduced_motion:bool, pub show_art:bool,
}
impl Preferences{
    pub const STANDARD:Self=Self{theme:Theme::Paper,large_text:false,reduced_motion:false,show_art:true};
    pub fn encode(self)->[u8;4]{
        [1,match self.theme{Theme::Paper=>0,Theme::Ink=>1,Theme::Contrast=>2},
         u8::from(self.large_text)|u8::from(self.reduced_motion)<<1|u8::from(self.show_art)<<2,0]
    }
    pub fn decode(bytes:&[u8])->Option<Self>{
        let &[1,theme,flags,0]=bytes else{return None;};
        if flags&!7!=0{return None;}
        Some(Self{theme:match theme{0=>Theme::Paper,1=>Theme::Ink,2=>Theme::Contrast,_=>return None},
                  large_text:flags&1!=0,reduced_motion:flags&2!=0,show_art:flags&4!=0})
    }
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Role {
    Heading, Button, Toggle, Document, Text, TextField, Item, Status, Illustration,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum App { Notes, Files, Terminal, Settings, #[cfg(rar_pad)] Calculator }
impl App {
    pub const ALL:[Self;4]=[Self::Notes,Self::Files,Self::Terminal,Self::Settings];
    #[cfg(rar_pad)]
    pub const INSTALLED:[Self;5]=[Self::Notes,Self::Files,Self::Terminal,Self::Settings,Self::Calculator];
    #[cfg(not(rar_pad))]
    pub const INSTALLED:[Self;4]=Self::ALL;
    pub fn caption(self,width:i32)->&'static str{
        #[cfg(rar_pad)]
        if width<72 {return match self{
            Self::Calculator=>"Calc",Self::Settings if width<64=>"Prefs",
            Self::Terminal if width<64=>"Term",_=>self.name(),
        };}
        let _=width;
        self.name()
    }
    pub fn name(self)->&'static str{match self{
        Self::Notes=>"Notes",Self::Files=>"Files",Self::Terminal=>"Terminal",Self::Settings=>"Settings",
        #[cfg(rar_pad)] Self::Calculator=>"Calculator",
    }}
    pub const fn index(self)->usize{match self{Self::Notes=>0,Self::Files=>1,Self::Terminal=>2,Self::Settings=>3,
        #[cfg(rar_pad)] Self::Calculator=>4}}
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Action {
    Applications, Nearby, Switch(App), Open(u32), Select(u32), Back, New, NewFolder, Save, Copy, Rename, Trash, Restore(u32),
    ToggleTrash, Up, Down, ToggleTheme, ToggleContrast, ToggleSize, ToggleMotion, ToggleArt,
    #[cfg(rar_pad)] Calculate(super::calculator_api::Key), #[cfg(rar_pad)] InsertResult,
    CutText, CopyText, PasteText, SelectText, EndSelection,
    Undo, Redo, Edit, FocusCommand, FocusField, Submit, Dismiss, Key(char), Erase, Keyboard, Shift, Layer, Recall, More, None,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Node<'a>{
    pub name:&'a str,
    pub role:Role,
    pub bounds:Rect,
    pub action:Action,
    pub enabled:bool,
    pub selected:bool,
}
impl<'a> Node<'a>{
    pub const fn new(name:&'a str,role:Role,bounds:Rect,action:Action)->Self{
        Self{name,role,bounds,action,enabled:true,selected:false}
    }
    pub fn selected(self,yes:bool)->Self{Self{selected:yes,..self}}
    pub fn enabled(self,yes:bool)->Self{Self{enabled:yes,..self}}
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn stable_preferences(){
        for theme in [Theme::Paper,Theme::Ink,Theme::Contrast]{
            for flags in 0..8 {
                let bytes=[1,theme as u8,flags,0];
                assert_eq!(Preferences::decode(&bytes).unwrap().encode(),bytes);
            }
        }
        for bad in [[0,0,0,0],[1,3,0,0],[1,1,16,0],[1,0,0,1]]{assert_eq!(Preferences::decode(&bad),None);}
    }
    #[test]
    fn clipping_is_saturating(){
        let screen=Rect::new(0,0,320,480);
        assert!(Rect::new(i32::MAX,0,900,20).clip(screen).empty());
        assert_eq!(Rect::new(-8,-2,99,4).clip(screen),Rect::new(0,0,91,2));
        assert!(!screen.contains(320,8));
    }
}
