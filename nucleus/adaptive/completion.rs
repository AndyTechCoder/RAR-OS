//! Single outstanding request, keyed by operation and sector. No time-based
//! resubmission. A timeout retires the device until the next boot.
#![forbid(unsafe_code)]
pub struct Completion {
    request:Option<(u64,u64)>,
    end:u64,
    last:u64,
    attempts:u32,
    failed:bool,
}

impl Completion {
    pub const fn new()->Self{
        Self{request:None,end:0,last:0,attempts:0,failed:false}
    }
    pub fn retired(&self)->bool{self.failed}
    /// True submits a new request. False polls only.
    pub fn begin(&mut self,operation:u64,lba:u64,now:u64,hz:u64)->Option<bool>{
        if self.failed{return None;}
        self.failed=true;
        if now<self.last||!(100..=u32::MAX as u64).contains(&hz)||
            operation>2||lba>=16384||operation==2&&lba!=0{return None;}
        self.last=now;
        if let Some(key)=self.request{
            if key!=(operation,lba)||now>=self.end||self.attempts>=65536{return None;}
            self.attempts+=1;
            return Some(false);
        }
        self.end=now.checked_add(hz.div_ceil(2))?;
        self.request=Some((operation,lba));
        self.attempts=0;
        Some(true)
    }
    /// Call exactly once on a successful submit or poll. Unexpected
    /// control flow leaves failed set, including all validation failures.
    pub fn accepted(&mut self,complete:bool){
        if complete{self.request=None;}
        self.failed=false;
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn one_submission_until_valid_completion(){
        let mut c=Completion::new();
        assert_eq!(c.begin(1,7,0,100),Some(true));
        for tick in 1..50{
            c.accepted(false);
            assert_eq!(c.begin(1,7,tick,100),Some(false));
        }
        c.accepted(true);
        assert_eq!(c.begin(2,0,90,100),Some(true));
        // A validation failure never calls accepted.
        assert_eq!(c.begin(2,0,91,100),None);
        assert!(c.retired());
    }
    #[test]
    fn confusion_stalled_or_reversing_clock_quarantines_the_queue(){
        for (op,lba,tick) in [(0,1,1),(1,0,1),(1,1,0),(1,1,51)]{
            let mut c=Completion::new();
            assert_eq!(c.begin(1,1,1,100),Some(true));
            c.accepted(false);
            assert_eq!(c.begin(op,lba,tick,100),None);
            assert_eq!(c.begin(1,1,2,100),None);
        }
        let mut c=Completion::new();
        for n in 0..=65536{
            assert_eq!(c.begin(0,0,1,100),Some(n==0));
            c.accepted(false);
        }
        assert_eq!(c.begin(0,0,1,100),None);
    }
}
