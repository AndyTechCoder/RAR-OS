//! Streaming virtual connector. One exact frame per request.
#![forbid(unsafe_code)]
use super::{display::{Change,Phase,Point,KEYBOARD,POINTER,TOUCH},
            workspace::{PANEL,EXTERNAL}};
use core::str;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Frame<'a>{
    pub epoch:u64,
    pub event:Event<'a>,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Event<'a>{
    Contact{device:u8,slot:u8,phase:Phase,position:Point},
    Touch(u16,u16), Pointer(u16,u16), Click(u16,u16), Key(u8), Scale(u16), Text(u8,&'a str), Change(Change), Stop,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Invalid{Length,Encoding,Opcode,Mode,Epoch}

pub fn expected(prefix:&[u8])->Result<Option<usize>,Invalid>{
    let Some(&op)=prefix.first()else{return Ok(None);};
    let size=match op{
        b'T'|b'P'|b'B'=>6,
        b'Z'|b'C'=>3,
        b'I'|b'K'=>match prefix.get(2) {
            Some(&n @ 1..=8)=>3+usize::from(n),
            Some(_)=>return Err(Invalid::Length),
            None=>return Ok(None),
        },
        b'G'=>9,
        b'D'=>8,
        b'U'=>4,
        b'S'=>2,
        _=>return Err(Invalid::Opcode),
    };
    if prefix.len()>size{return Err(Invalid::Length);}
    Ok(Some(size))
}
pub fn parse(input:&[u8])->Result<Frame<'_>,Invalid>{
    if expected(input)?!=Some(input.len()){return Err(Invalid::Length);}
    let epoch=u64::from(input[1]);
    if epoch==0{return Err(Invalid::Epoch);}
    let number=|i:usize|u16::from_le_bytes([input[i],input[i+1]]);
    let event=match input[0]{
        b'T' if number(2)<PANEL.width && number(4)<PANEL.height=>Event::Touch(number(2),number(4)),
        b'P' if number(2)<EXTERNAL.width && number(4)<EXTERNAL.height=>Event::Pointer(number(2),number(4)),
        b'B' if number(2)<EXTERNAL.width && number(4)<EXTERNAL.height=>Event::Click(number(2),number(4)),
        b'G'=>{
            let (device,slot)=(input[2],input[3]);
            let bounds=match (device,slot){
                (TOUCH,0..=9)=>PANEL,
                (POINTER,0)=>EXTERNAL,
                _=>return Err(Invalid::Mode),
            };
            let phase=match input[4]{
                0=>Phase::Down,1=>Phase::Move,2=>Phase::Up,3=>Phase::Cancel,
                _=>return Err(Invalid::Mode),
            };
            let position=Point{x:number(5),y:number(7)};
            if position.x>=bounds.width||position.y>=bounds.height{return Err(Invalid::Mode);}
            Event::Contact{device,slot,phase,position}
        }
        b'C' if matches!(input[2],1..=27|31..=34)=>Event::Key(input[2]),
        b'Z' if matches!(input[2],100|110|125)=>Event::Scale(u16::from(input[2])),
        b'I'|b'K'=>{
            let text=str::from_utf8(&input[3..]).map_err(|_|Invalid::Encoding)?;
            if text.chars().any(|c|c.is_control()){return Err(Invalid::Encoding);}
            Event::Text(if input[0]==b'I'{TOUCH}else{KEYBOARD},text)
        }
        b'D' if u32::from(input[2])==EXTERNAL.id && number(3)==EXTERNAL.width &&
                 number(5)==EXTERNAL.height && input[7]==KEYBOARD|POINTER=>
            Event::Change(Change::Dock(EXTERNAL,KEYBOARD|POINTER)),
        b'U' if u32::from(input[2])==EXTERNAL.id && input[3]==TOUCH=>
            Event::Change(Change::Undock(EXTERNAL.id,TOUCH)),
        b'S'=>Event::Stop,
        _=>return Err(Invalid::Mode),
    };
    Ok(Frame{epoch,event})
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn exact_framing(){
        let good:&[&[u8]]=&[b"D\x01\x02\x80\x02\xe0\x01\x06",b"T\x01\x01\x00\x02\x00",
                         b"I\x01\x03\xe2\x82\xac",b"P\x02\x01\x00\x02\x00",b"K\x02\x01x",
                         b"U\x02\x02\x01",b"C\x04\x14",b"G\x01\x01\x09\x02\x3f\x01\xdf\x01",
                         b"G\x02\x02\0\x03\x7f\x02\xdf\x01",b"C\x04\x1b",b"S\x03"];
        for &frame in good{
            assert!(parse(frame).is_ok());
            for n in 0..frame.len(){assert!(parse(&frame[..n]).is_err());}
            let mut long=frame.to_vec();
            long.push(0);
            assert!(parse(&long).is_err());
        }
        for &bad in &[&b"U\x02\x01\x01"[..],b"I\x01\x01\xff",b"T\0\0\0\0\0",b"K\x01\x01\n",b"S\0",
                      b"D\x01\x02\x80\x02\xe0\x01\x08",b"I\x01\xff",b"I\x01\0",b"C\x04\x1c",
                      b"G\x01\x01\x0a\0\0\0\0\0",b"G\x02\x02\x01\x03\0\0\0\0",
                      b"G\x02\x01\x01\x04\0\0\0\0",b"G\x01\x01\0\x01\x40\x01\0\0",
                      b"G\x02\x02\0\x02\0\0\xe0\x01",b"G\x02\x04\0\0\0\0\0\0",b"P\x03\x80\x02\0\0"]{
            assert!(parse(bad).is_err());
        }
    }
}
