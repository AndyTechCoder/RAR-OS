//! Allocation-free presentation policy. No hardware addresses or app data.
#![forbid(unsafe_code)]
pub const TOUCH:u8=1;
pub const POINTER:u8=2;
pub const KEYBOARD:u8=4;
const ALL:u8=TOUCH|POINTER|KEYBOARD;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Error { Mode, Unknown, Conflict, Capacity, Stale, Input, OutOfBounds }

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Display {
    pub id:u32, pub width:u16, pub height:u16, pub scale:u16,
}
impl Display {
    fn validate(self)->Result<(),Error>{
        if self.id==0 || !(75..=300).contains(&self.scale) ||
           [self.width,self.height].iter().any(|&v|!(240..=8192).contains(&v)
                || u32::from(v)*100<240*u32::from(self.scale)) {
            return Err(Error::Mode);
        }
        Ok(())
    }
    fn logical(self,x:u16)->u16 { (u32::from(x)*100/u32::from(self.scale)) as u16 }
    pub fn to_pixels(self,x:u16)->u16 {
        (u32::from(x)*u32::from(self.scale)).div_ceil(100).min(u16::MAX as u32)as u16
    }
    fn area(self)->u32 {u32::from(self.width)*u32::from(self.height)}
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Point {pub x:u16,pub y:u16}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Layout {
    pub width:u16, pub height:u16, pub sidebar:u16, pub bottom_actions:bool,
    pub target:u16,
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Change {
    Attach(Display), Detach(u32), Mode(Display), Inputs(u8),
    Dock(Display,u8), Undock(u32,u8),
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Phase { Down, Move, Up, Cancel }
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Contact {
    pub display:u32, pub epoch:u64, pub device:u8, pub slot:u8,
    pub phase:Phase, pub position:Point,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Seat {
    displays:[Option<Display>;4],
    epoch:u64,
    inputs:u8,
    captures:u16,
}

impl Seat {
    pub fn new(panel:Display,inputs:u8)->Result<Self,Error>{
        panel.validate()?;
        if inputs==0 || inputs&!ALL!=0 {return Err(Error::Input);}
        Ok(Self{displays:[Some(panel),None,None,None],epoch:1,inputs,captures:0})
    }
    pub fn epoch(&self)->u64{self.epoch}
    pub fn inputs(&self)->u8{self.inputs}
    pub fn active(&self)->Display {
        self.displays[1..].iter().flatten()
            .max_by_key(|d|(d.area(),core::cmp::Reverse(d.id))).copied()
            .unwrap_or_else(||self.displays[0].unwrap())
    }
    fn slot(&self,id:u32)->Option<usize>{
        self.displays.iter().position(|v|v.is_some_and(|d|d.id==id))
    }
    pub fn layout(&self)->Layout {
        let d=self.active();
        let width=d.logical(d.width);
        let height=d.logical(d.height);
        let touch=self.inputs&TOUCH!=0;
        Layout{width,height,sidebar:if width<560 {0}else{(width/4).clamp(148,264)},
               bottom_actions:touch && width<560,target:if touch{44}else{32}}
    }
    pub fn change(&mut self,expected:u64,change:Change)->Result<(),Error>{
        if expected!=self.epoch {return Err(Error::Stale);}
        let mut next=*self;
        match change {
            Change::Attach(d)|Change::Dock(d,_)=>{
                d.validate()?;
                if self.slot(d.id).is_some(){return Err(Error::Conflict);}
                let i=self.displays.iter().position(Option::is_none).ok_or(Error::Capacity)?;
                next.displays[i]=Some(d);
            }
            Change::Mode(d)=>{
                d.validate()?;
                let i=self.slot(d.id).ok_or(Error::Unknown)?;
                next.displays[i]=Some(d);
            }
            Change::Detach(id)|Change::Undock(id,_)=>{
                let i=self.slot(id).ok_or(Error::Unknown)?;
                if i==0 {return Err(Error::Conflict);}
                next.displays[i]=None;
            }
            Change::Inputs(_)=>(),
        }
        if let Change::Inputs(mask)|Change::Dock(_,mask)|Change::Undock(_,mask)=change {
            if mask==0||mask&!ALL!=0 {return Err(Error::Input);}
            next.inputs=mask;
        }
        next.epoch=self.epoch.checked_add(1).ok_or(Error::Capacity)?;
        next.captures=0;
        *self=next;
        Ok(())
    }

    /// Switching clients retires held buttons. A subsequent release
    /// cannot activate a control belonging to a new client.
    pub fn cancel_contacts(&mut self){self.captures=0;}
    pub fn contact(&mut self,c:Contact)->Result<Option<Point>,Error>{
        let display=self.active();
        if self.epoch!=c.epoch || display.id!=c.display {return Err(Error::Stale);}
        if self.inputs&c.device==0 {return Err(Error::Input);}
        let bit=match (c.device,c.slot) {
            (TOUCH,0..=9)=>1<<c.slot,
            (POINTER,0)=>1<<10,
            _=>return Err(Error::Input),
        };
        let held=self.captures&bit!=0;
        if c.phase==Phase::Cancel {self.captures&=!bit;return Ok(None);}
        let Point{x,y}=c.position;
        if x>=display.width||y>=display.height {
            self.captures&=!bit;
            return Err(Error::OutOfBounds);
        }
        match c.phase {
            Phase::Down if !held=>self.captures|=bit,
            Phase::Move if held||c.device==POINTER=>(),
            Phase::Up if held=>self.captures&=!bit,
            _=>return Err(Error::Input),
        }
        let layout=self.layout();
        Ok(Some(Point{x:display.logical(x).min(layout.width-1),y:display.logical(y).min(layout.height-1)}))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SMALL:Display=Display{id:1,width:360,height:720,scale:100};
    const LARGE:Display=Display{id:2,width:1920,height:1080,scale:150};
    #[test]
    fn roundtrip_cancels_stale_contacts(){
        let mut seat=Seat::new(SMALL,TOUCH).unwrap();
        let before=seat.layout();
        let mut c=Contact{display:1,epoch:1,device:TOUCH,slot:0,phase:Phase::Down,
                          position:Point{x:3,y:9}};
        assert_eq!(seat.contact(c),Ok(Some(c.position)));
        seat.change(1,Change::Dock(LARGE,POINTER|KEYBOARD)).unwrap();
        c.phase=Phase::Up;
        assert_eq!(seat.contact(c),Err(Error::Stale));
        assert_eq!(seat.layout().width,1280);
        assert!(seat.layout().sidebar>0);
        c=Contact{display:2,epoch:2,device:POINTER,phase:Phase::Down,..c};
        assert_eq!(seat.contact(c),Ok(Some(Point{x:2,y:6})));
        seat.change(2,Change::Undock(2,TOUCH)).unwrap();
        assert_eq!(seat.layout(),before);
        assert_eq!(seat.captures,0);
    }
    #[test]
    fn reject_invalid_change_atomically() {
        let mut seat=Seat::new(SMALL,TOUCH).unwrap();
        let before=seat;
        for change in [Change::Attach(SMALL), Change::Dock(LARGE,0),Change::Detach(1),
                       Change::Mode(Display{scale:0,..SMALL}),Change::Inputs(8)]{
            assert!(seat.change(1,change).is_err());
            assert_eq!(seat,before);
        }
        for id in (2..=4).rev() {seat.change(seat.epoch(),Change::Attach(Display{id,..LARGE})).unwrap();}
        assert_eq!(seat.active().id,2);
        assert_eq!(seat.change(seat.epoch(),Change::Attach(Display{id:9,..LARGE})),Err(Error::Capacity));
    }
}
