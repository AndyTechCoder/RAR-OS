//! Host-only cross-language known-answer reader.
#[allow(dead_code,unused_attributes)]
#[path="../../services/connected/lib.rs"] pub mod connected;
use connected::{agreement,keys};
use std::io::{self,Read};

fn main(){
    let mut stream=io::stdin().lock();
    let mut bytes=[0;160];
    for case in 0..512{
        stream.read_exact(&mut bytes).unwrap();
        let k:&[u8;32]=bytes[..32].try_into().unwrap();
        let p:&[u8;32]=bytes[32..64].try_into().unwrap();
        let expected:&[u8;32]=bytes[64..96].try_into().unwrap();
        let actual=agreement::shared(k,p);
        assert_eq!(actual.is_none(),*expected==[0;32],"case {case}");
        assert_eq!(actual.unwrap_or_default(),*expected,"case {case}");
        assert_eq!(keys::hmac(k,&[p,expected]),bytes[96..128],"case {case}");
        let mut result=[0;32];
        assert!(keys::expand(k,&bytes[32..128],&mut result));
        assert_eq!(result,bytes[128..],"case {case}");
    }
    assert_eq!(stream.read(&mut bytes).unwrap(),0);
    println!("Verified 512 independent X25519, HMAC and HKDF reference cases");
}
