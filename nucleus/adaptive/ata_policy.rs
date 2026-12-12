//! One active ATA command. Validate the entire sequence before issuing the
//! hardware command. Never accept CHS data transfers or an implicit count.
#![forbid(unsafe_code)]
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum Phase {
    Idle,
    Address { identify:bool, next:u8 },
    Read,
    Write,
}
impl Phase {
    pub fn next(self,op:u64,value:u8)->Option<Self>{
        use Phase::*;
        match (self,op,value) {
            (p,1,0)=>Some(p),
            (Idle,6,0xa0|0xe0)=>Some(Address{identify:value==0xa0,next:2}),
            (Address{identify,next},2..=5,_) if op==u64::from(next)=>{
                let valid=if identify {value==0} else {match op {
                    2=>value==1,3=>true,4=>value<64,5=>value==0,_=>false,
                }};
                valid.then_some(Address{identify,next:next+1})
            }
            (Address{identify:true,next:6},7,0xec)|
            (Address{identify:false,next:6},7,0x20)=>Some(Read),
            (Address{identify:false,next:6},7,0x30)=>Some(Write),
            (Idle,7,0xe7)|(Read,8,0)|(Write,9,0)=>Some(Idle),
            _=>None,
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn full_address_is_mandatory(){
        let mut p=Phase::Idle;
        for (op,v) in [(6,0xe0),(2,1),(3,255),(4,63),(5,0)]{
            assert_eq!(p.next(7,0x30),None);
            assert_eq!(p.next(9,0),None);
            p=p.next(op,v).unwrap();
        }
        let write=p.next(7,0x30).unwrap();
        assert_eq!(write.next(8,0),None);
        assert_eq!(write.next(7,0xe7),None);
        assert_eq!(write.next(9,0),Some(Phase::Idle));
        let p=Phase::Idle.next(6,0xe0).unwrap();
        assert_eq!(p.next(2,0),None);
        assert_eq!(p.next(2,1).unwrap().next(3,0).unwrap().next(4,64),None);
    }
    #[test]
    fn identify_cannot_write(){
        let mut p=Phase::Idle.next(6,0xa0).unwrap();
        for n in 2..6 {
            assert_eq!(p.next(n,1),None);
            p=p.next(n,0).unwrap();
        }
        assert_eq!(p.next(7,0x30),None);
        assert_eq!(p.next(7,0xec).unwrap().next(8,0),Some(Phase::Idle));
    }
}
