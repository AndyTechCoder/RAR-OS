//! RFC 2104, RFC 5869, RFC 8446 section 7.1. No random generator or
//! ambient data source. Pairing inputs must be unique, independent secrets.
#![forbid(unsafe_code)]
use super::sha256::Sha256;

pub type Hash=[u8;32];

/// Best effort only. Register contents, copies and spills require a separate
/// compiled-code review. No guarantee that the compiler erases every copy.
pub fn clear(b:&mut[u8]){
    b.fill(0);
    core::hint::black_box(b);
    core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
}

pub fn equal(a:&[u8],b:&[u8])->bool{
    a.len()==b.len()&&a.iter().zip(b).fold(0u8,|d,(&x,&y)|d|(x^y))==0
}

pub fn digest(pieces:&[&[u8]])->Hash{
    let mut sha=Sha256::new();
    for piece in pieces{sha.update(piece).expect("bounded message");}
    sha.finalize()
}

pub fn hmac(key:&[u8],pieces:&[&[u8]])->Hash{
    let mut pad=[0;64];
    if key.len()>64{pad[..32].copy_from_slice(&digest(&[key]));}
    else{pad[..key.len()].copy_from_slice(key);}
    for b in &mut pad{*b^=0x36;}
    let mut sha=Sha256::new();
    sha.update(&pad).unwrap();
    for piece in pieces{sha.update(piece).expect("bounded message");}
    let mut inner=sha.finalize();
    for b in &mut pad{*b^=0x36^0x5c;}
    let result=digest(&[&pad,&inner]);
    clear(&mut pad);
    clear(&mut inner);
    result
}

pub fn extract(salt:&[u8],ikm:&[u8])->Hash{hmac(salt,&[ikm])}

pub fn expand(prk:&Hash,info:&[u8],out:&mut[u8])->bool{
    if out.len()>255*32{return false;}
    let mut block=[0;32];
    let mut previous=0;
    for (i,piece) in out.chunks_mut(32).enumerate(){
        block=hmac(prk,&[&block[..previous],info,&[i as u8+1]]);
        previous=32;
        piece.copy_from_slice(&block[..piece.len()]);
    }
    clear(&mut block);
    true
}

/// TLS-specific label and context. Only constant, short protocol labels.
pub(super) fn label<const N:usize>(secret:&Hash,name:&[u8],context:&[u8])->[u8;N]{
    assert!(N<=32&&name.len()<=32&&context.len()<=32);
    let mut block=hmac(secret,&[&[0,N as u8,(6+name.len())as u8],b"tls13 ",name,
                                  &[context.len()as u8],context,&[1]]);
    let result=block[..N].try_into().unwrap();
    clear(&mut block);
    result
}
pub(super) fn derive(secret:&Hash,name:&[u8],transcript:&Hash)->Hash{
    label(secret,name,transcript)
}

#[cfg(test)]
mod tests{
    use super::*;
    use super::super::hex;
    #[test]
    fn published_hmac(){
        assert_eq!(hmac(&[0x0b;20],&[b"Hi ",b"There"]),
            hex("b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"));
        assert_eq!(hmac(&[0xaa;131],&[b"Test Using Larger Than Block-Size Key - Hash Key First"]),
            hex("60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"));
    }
    #[test]
    fn hkdf_reference(){
        let prk=extract(&hex::<13>("000102030405060708090a0b0c"),&[0x0b;22]);
        assert_eq!(prk,hex("077709362c2e32df0ddc3f0dc47bba6390b6c73bb50f9c3122ec844ad7c2b3e5"));
        let mut out=[0;42];
        assert!(expand(&prk,&hex::<10>("f0f1f2f3f4f5f6f7f8f9"),&mut out));
        assert_eq!(out,hex("3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"));
        let mut oversized=[4;255*32+1];
        assert!(!expand(&prk,&[],&mut oversized));
        assert!(oversized.iter().all(|&b|b==4));
        assert!(expand(&prk,&[],&mut oversized[1..]));
    }
    #[test]
    fn single_block_label_matches_generic_expansion(){
        let mut result=[0;12];
        assert!(expand(&[53;32],b"\x00\x0c\x08tls13 iv\x00",&mut result));
        assert_eq!(result,label(&[53;32],b"iv",b""));
    }
}
