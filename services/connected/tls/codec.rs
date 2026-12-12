//! Length-prefixed fields. A child cursor cannot consume sibling data.
use super::{check,Error,Result};

pub(super) struct Reader<'a>(pub &'a[u8]);
impl<'a> Reader<'a>{
    pub fn take(&mut self,n:usize)->Result<&'a[u8]>{
        let (prefix,tail)=self.0.split_at_checked(n).ok_or(Error::Truncated)?;
        self.0=tail;
        Ok(prefix)
    }
    pub fn array<const N:usize>(&mut self)->Result<&'a[u8;N]>{
        self.take(N)?.try_into().map_err(|_|Error::Invalid)
    }
    pub fn byte(&mut self)->Result<u8>{Ok(self.take(1)?[0])}
    pub fn word(&mut self)->Result<u16>{Ok(u16::from_be_bytes(*self.array()?))}
    pub fn short(&mut self)->Result<&'a[u8]>{let n=self.byte()?;self.take(n.into())}
    pub fn long(&mut self)->Result<&'a[u8]>{let n=self.word()?;self.take(n.into())}
    pub fn end(self)->Result<()>{check(self.0.is_empty())}
}

pub(super) struct Writer<'a>{bytes:&'a mut[u8],len:usize}
impl<'a> Writer<'a>{
    pub fn new(bytes:&'a mut[u8])->Self{Self{bytes,len:0}}
    pub fn len(&self)->usize{self.len}
    pub fn filled(&self)->&[u8]{&self.bytes[..self.len]}
    pub fn put(&mut self,src:&[u8])->Result<()>{
        let slot=self.bytes[self.len..].get_mut(..src.len()).ok_or(Error::Bounds)?;
        slot.copy_from_slice(src);
        self.len+=src.len();
        Ok(())
    }
    pub fn byte(&mut self,b:u8)->Result<()>{self.put(&[b])}
    pub fn word(&mut self,v:u16)->Result<()>{self.put(&v.to_be_bytes())}
    pub fn short(&mut self,data:&[u8])->Result<()>{
        self.byte(u8::try_from(data.len()).map_err(|_|Error::Bounds)?)?;
        self.put(data)
    }
    pub fn long(&mut self,data:&[u8])->Result<()>{
        self.word(u16::try_from(data.len()).map_err(|_|Error::Bounds)?)?;
        self.put(data)
    }
    pub fn start(&mut self,id:u16)->Result<usize>{
        self.word(id)?;
        let at=self.len;
        self.word(0)?;
        Ok(at)
    }
    pub fn end(&mut self,at:usize)->Result<()>{
        let n=self.len.checked_sub(at+2).ok_or(Error::Bounds)?;
        self.bytes[at..at+2].copy_from_slice(&u16::try_from(n).map_err(|_|Error::Bounds)?.to_be_bytes());
        Ok(())
    }
    pub fn field(&mut self,id:u16,data:&[u8])->Result<()>{
        self.word(id)?;
        self.long(data)
    }
    pub fn mark(&mut self)->Result<usize>{
        let at=self.len;self.word(0)?;Ok(at)
    }
    pub fn message(&mut self,kind:u8)->Result<usize>{
        self.put(&[kind,0])?;
        self.mark()
    }
    pub fn patch(&mut self,at:usize,src:&[u8])->Result<()>{
        let slot=self.bytes[..self.len].get_mut(at..).and_then(|b|b.get_mut(..src.len())).ok_or(Error::Bounds)?;
        slot.copy_from_slice(src);
        Ok(())
    }
}
