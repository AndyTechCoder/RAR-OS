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

const EXTENDED:u8=0x80;
pub const GENERATION_MAX:u64=u32::MAX as u64;
/// Longest header, length byte and an eight-byte text commit. Fits in
/// the smallest virtual UART's FIFO, even with a four-byte generation.
pub const MAX_PACKET:usize=14;

/// One packet has one absolute deadline. Even a successful native read
/// can return after the caller was descheduled at the deadline.
#[derive(Default)]
pub struct PacketClock(Option<u64>);
impl PacketClock{
    pub fn until(&self,now:u64)->Option<u64>{
        let limit=self.0.unwrap_or(u64::MAX);
        (now<limit).then_some(now.saturating_add(2).min(limit))
    }
    pub fn received(&mut self,now:u64)->bool{
        now<*self.0.get_or_insert_with(||now.saturating_add(500))
    }
}

/// Reserve the final 1408 bytes of the boot-wide 4096 byte channel for
/// setup, settlement and summary. Every printed line includes a newline.
/// Entering quiet mode never retires a task or disables the input port.
#[derive(Default)]
pub struct Reports{
    prompts:u16,
    extra:usize,
}
impl Reports{
    pub fn prompt(&mut self)->Option<&'static [u8]>{
        let line:&[u8]=match self.prompts {
            0..=95=>b"RAR-LAB:NEXT",
            96..=575=>b">",
            _=>return None,
        };
        self.prompts+=1;
        Some(line)
    }
    pub fn admit(&mut self,line:&[u8])->bool{
        if line.len()>=480-self.extra{return false;}
        self.extra+=line.len()+1;
        true
    }
}
fn header(op:u8)->usize{if op&EXTENDED==0{2}else{5}}
fn generation(frame:&[u8])->Result<u64,Invalid>{
    let size=header(frame[0]);
    if frame.len()<size{return Err(Invalid::Length);}
    let value=if size==2 { u64::from(frame[1]) }else{
        let n=u32::from_le_bytes(frame[1..5].try_into().map_err(|_|Invalid::Length)?);
        if n<=255{return Err(Invalid::Epoch);}
        u64::from(n)
    };
    if value==0{return Err(Invalid::Epoch);}
    Ok(value)
}
pub fn expected(prefix:&[u8])->Result<Option<usize>,Invalid>{
    let Some(&op)=prefix.first()else{return Ok(None);};
    let base=header(op);
    let payload=match op&!EXTENDED{
        b'T'|b'P'|b'B'=>4,
        b'Z'|b'C'=>1,
        b'I'|b'K'=>match prefix.get(base) {
            Some(&n @ 1..=8)=>1+usize::from(n),
            Some(_)=>return Err(Invalid::Length),
            None=>return Ok(None),
        },
        b'G'=>7,
        b'D'=>6,
        b'U'=>2,
        b'S'=>0,
        _=>return Err(Invalid::Opcode),
    };
    let size=base+payload;
    if size>MAX_PACKET||prefix.len()>size{return Err(Invalid::Length);}
    Ok(Some(size))
}
pub fn parse(input:&[u8])->Result<Frame<'_>,Invalid>{
    if expected(input)?!=Some(input.len()){return Err(Invalid::Length);}
    let epoch=generation(input)?;
    let data=&input[header(input[0])..];
    let number=|i:usize|u16::from_le_bytes([data[i],data[i+1]]);
    let event=match input[0]&!EXTENDED{
        b'T' if number(0)<PANEL.width && number(2)<PANEL.height=>Event::Touch(number(0),number(2)),
        b'P' if number(0)<EXTERNAL.width && number(2)<EXTERNAL.height=>Event::Pointer(number(0),number(2)),
        b'B' if number(0)<EXTERNAL.width && number(2)<EXTERNAL.height=>Event::Click(number(0),number(2)),
        b'G'=>{
            let (device,slot)=(data[0],data[1]);
            let bounds=match (device,slot){
                (TOUCH,0..=9)=>PANEL,
                (POINTER,0)=>EXTERNAL,
                _=>return Err(Invalid::Mode),
            };
            let phase=match data[2]{
                0=>Phase::Down,1=>Phase::Move,2=>Phase::Up,3=>Phase::Cancel,
                _=>return Err(Invalid::Mode),
            };
            let position=Point{x:number(3),y:number(5)};
            if position.x>=bounds.width||position.y>=bounds.height{return Err(Invalid::Mode);}
            Event::Contact{device,slot,phase,position}
        }
        b'C' if matches!(data[0],1..=34)=>Event::Key(data[0]),
        #[cfg(rar_pad)] b'C' if data[0]==35=>Event::Key(35),
        b'Z' if matches!(data[0],100|110|125)=>Event::Scale(u16::from(data[0])),
        b'I'|b'K'=>{
            let text=str::from_utf8(&data[1..]).map_err(|_|Invalid::Encoding)?;
            if text.chars().any(|c|c.is_control()){return Err(Invalid::Encoding);}
            Event::Text(if input[0]&!EXTENDED==b'I'{TOUCH}else{KEYBOARD},text)
        }
        b'D' if u32::from(data[0])==EXTERNAL.id && number(1)==EXTERNAL.width &&
                 number(3)==EXTERNAL.height && data[5]==KEYBOARD|POINTER=>
            Event::Change(Change::Dock(EXTERNAL,KEYBOARD|POINTER)),
        b'U' if u32::from(data[0])==EXTERNAL.id && data[1]==TOUCH=>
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
    fn terminal_logs_leave_space_for_setup_and_shutdown(){
        let mut reports=Reports::default();
        let mut used=0;
        let mut count=0;
        for i in 0..10000{
            if let Some(line)=reports.prompt(){
                if i<96 {assert_eq!(line,b"RAR-LAB:NEXT");} else {assert_eq!(line,b">");}
                used+=line.len()+1;
                count+=1;
            }
            let message=[b'X';47];
            if reports.admit(&message){used+=message.len()+1;}
        }
        assert_eq!(count,576);
        assert_eq!(used,2688);
        assert_eq!(4096-used,1408);
    }
    #[test]
    fn late_final_byte_cannot_complete_a_packet(){
        let mut clock=PacketClock::default();
        assert_eq!(clock.until(5000),Some(5002));
        assert!(clock.received(7000));
        assert!(clock.received(7400));
        assert_eq!(clock.until(7499),Some(7500));
        assert!(clock.received(7499));
        assert_eq!(clock.until(7500),None);
        assert!(!clock.received(7500));
        assert!(!clock.received(8000));
        let mut end=PacketClock::default();
        assert!(end.received(u64::MAX-1));
        assert_eq!(end.until(u64::MAX-1),Some(u64::MAX));
        assert!(!end.received(u64::MAX));
    }

    #[test]
    fn exact_framing(){
        let good:&[&[u8]]=&[b"D\x01\x02\x80\x02\xe0\x01\x06",b"T\x01\x01\x00\x02\x00",
                         b"I\x01\x03\xe2\x82\xac",b"P\x02\x01\x00\x02\x00",b"K\x02\x01x",
                         b"U\x02\x02\x01",b"C\x04\x14",b"G\x01\x01\x09\x02\x3f\x01\xdf\x01",
                         b"G\x02\x02\0\x03\x7f\x02\xdf\x01",b"C\x04\x1b",b"S\x03"];
        assert_eq!(parse(b"C\x04\x23").is_ok(),cfg!(rar_pad));
        for &frame in good{
            assert!(parse(frame).is_ok());
            for n in 0..frame.len(){assert!(parse(&frame[..n]).is_err());}
            let mut long=frame.to_vec();
            long.push(0);
            assert!(parse(&long).is_err());
        }
        for &bad in &[&b"U\x02\x01\x01"[..],b"I\x01\x01\xff",b"T\0\0\0\0\0",b"K\x01\x01\n",b"S\0",
                      b"D\x01\x02\x80\x02\xe0\x01\x08",b"I\x01\xff",b"I\x01\0",b"C\x04\x24",
                      b"G\x01\x01\x0a\0\0\0\0\0",b"G\x02\x02\x01\x03\0\0\0\0",
                      b"G\x02\x01\x01\x04\0\0\0\0",b"G\x01\x01\0\x01\x40\x01\0\0",
                      b"G\x02\x02\0\x02\0\0\xe0\x01",b"G\x02\x04\0\0\0\0\0\0",b"P\x03\x80\x02\0\0"]{
            assert!(parse(bad).is_err());
        }
    }

    #[test]
    fn canonical_extended_generation_and_bounded_fifo(){
        for frame in [
            &b"D\xff\x02\x80\x02\xe0\x01\x06"[..],b"U\xff\x02\x01",
            b"T\xff\x3f\x01\xdf\x01",b"P\xff\x7f\x02\xdf\x01",
            b"B\xff\x7f\x02\xdf\x01",b"C\xff\x03",b"Z\xff\x6e",b"S\xff",
            b"I\xff\x08abcdefgh",b"K\xff\x05\xc3\x9cbel",
            b"G\xff\x01\x09\x02\x3f\x01\xdf\x01",
        ]{
            let short=parse(frame).unwrap();
            for n in [0,1,254,255,256,257,511,65535,65536,0x7fffffff,u32::MAX] {
                let mut bytes=vec![frame[0]|EXTENDED];
                bytes.extend_from_slice(&n.to_le_bytes());
                bytes.extend_from_slice(&frame[2..]);
                assert!(bytes.len()<=MAX_PACKET);
                for k in 0..bytes.len(){
                    assert!(parse(&bytes[..k]).is_err());
                    if let Some(want)=expected(&bytes[..k]).unwrap(){assert_eq!(want,bytes.len());}
                }
                assert_eq!(expected(&bytes),Ok(Some(bytes.len())));
                if n<=255 {assert_eq!(parse(&bytes),Err(Invalid::Epoch));}
                else{assert_eq!(parse(&bytes),Ok(Frame{epoch:n.into(),event:short.event}));}
                bytes.push(0);
                assert_eq!(parse(&bytes),Err(Invalid::Length));
            }
        }
    }

    #[test]
    fn every_lead_byte_and_length_is_total(){
        for op in 0..=255{
            for fill in [0,1,8,9,34,255]{
                let mut frame=[fill;MAX_PACKET+1];
                frame[0]=op;
                for n in 0..frame.len(){
                    if let Ok(Some(bound))=expected(&frame[..n]){assert!((n..=MAX_PACKET).contains(&bound));}
                    if parse(&frame[..n]).is_ok(){
                        assert_eq!(expected(&frame[..n]),Ok(Some(n)));
                        assert!(n<=MAX_PACKET);
                    }
                }
            }
        }
    }
}
