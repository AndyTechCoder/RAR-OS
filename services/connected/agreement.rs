//! RFC 7748 X25519. Fixed public loop bounds and memory indices. This is
//! source-level discipline, not a compiled-code timing or erasure guarantee.
#![forbid(unsafe_code)]
use core::ops::{Add,Mul,Sub};

const BITS:usize=51;
const MASK:u64=(1<<BITS)-1;
const P0:u64=MASK-18;

#[derive(Clone,Copy)]
struct Field([u64;5]);

impl Field{
    const ONE:Self=Self([1,0,0,0,0]);
    const ZERO:Self=Self([0;5]);
    const A24:Self=Self([121665,0,0,0,0]);

    fn read(b:&[u8;32])->Self{
        let at=|i:usize,shift:u32|{
            (u64::from_le_bytes(b[i..i+8].try_into().unwrap())>>shift)&MASK
        };
        // Ignore the high bit and accept noncanonical inputs, per RFC 7748.
        Self([at(0,0),at(6,3),at(12,6),at(19,1),at(24,12)])
    }
    fn bytes(self)->[u8;32]{
        // The carried value is at most 2^255-1. Compare to the modulus by
        // adding 19 and select the wrapped sum only when a carry escapes.
        let mut t=[0u64;5];
        let mut carry=19;
        for (i,&word) in self.0.iter().enumerate(){
            let v=word+carry;
            t[i]=v&MASK;
            carry=v>>BITS;
        }
        let select=0u64.wrapping_sub(carry);
        let mut out=[0;32];
        let mut pending=0u64;
        let mut bits=0;
        let mut cursor=0;
        for (i,&word) in self.0.iter().enumerate(){
            let digit=(t[i]&select)|(word&!select);
            pending|=digit<<bits;
            bits+=BITS;
            while bits>=8{
                out[cursor]=pending as u8;
                cursor+=1;
                pending>>=8;
                bits-=8;
            }
        }
        out[31]=pending as u8;
        out
    }

    fn carry(mut t:[u128;5])->Self{
        // The largest product coefficient is < 77 * 2^102. Fold the
        // overflow of bit 255 with 2^255 ≡ 19. After the first pass only
        // t[0] can exceed the radix. The next carry into t[2] is at most 1.
        // If that wraps, t[4] is zero. A third pass finishes normalization.
        for _ in 0..3{
            for i in 0..4{
                t[i+1]+=t[i]>>BITS;
                t[i]&=MASK as u128;
            }
            t[0]+=(t[4]>>BITS)*19;
            t[4]&=MASK as u128;
        }
        Self(t.map(|v|v as u64))
    }
    fn square(self)->Self{
        let [a,b,c,d,e]=self.0.map(u128::from);
        Self::carry([
            a*a+38*(b*e+c*d),
            2*a*b+19*(2*c*e+d*d),
            2*a*c+b*b+38*d*e,
            2*(a*d+b*c)+19*e*e,
            2*(a*e+b*d)+c*c,
        ])
    }
    fn times_power(mut self,n:usize)->Self{
        for _ in 0..n{self=self.square();}
        self
    }
    fn inverse(self)->Self{
        // Raise to 2^255-21. For zero the same schedule yields zero and
        // the all-zero shared-secret check rejects the exchange.
        let two=self.square();
        let nine=two.times_power(2)*self;
        let eleven=nine*two;
        let f5=eleven.square()*nine;
        let f10=f5.times_power(5)*f5;
        let f20=f10.times_power(10)*f10;
        let f40=f20.times_power(20)*f20;
        let f50=f40.times_power(10)*f10;
        let f100=f50.times_power(50)*f50;
        let f200=f100.times_power(100)*f100;
        let f250=f200.times_power(50)*f50;
        f250.times_power(5)*eleven
    }
    fn swap(&mut self,other:&mut Self,bit:u8){
        let select=0u64.wrapping_sub(u64::from(bit));
        for (a,b) in self.0.iter_mut().zip(&mut other.0){
            let t=(*a^*b)&select;
            *a^=t;
            *b^=t;
        }
    }
}

impl Add for Field{
    type Output=Self;
    fn add(self,rhs:Self)->Self{
        Self::carry(core::array::from_fn(|i|u128::from(self.0[i]+rhs.0[i])))
    }
}
impl Sub for Field{
    type Output=Self;
    fn sub(self,rhs:Self)->Self{
        let p=[P0,MASK,MASK,MASK,MASK];
        Self::carry(core::array::from_fn(|i|u128::from(self.0[i]+2*p[i]-rhs.0[i])))
    }
}
impl Mul for Field{
    type Output=Self;
    fn mul(self,rhs:Self)->Self{
        let [a,b,c,d,e]=self.0.map(u128::from);
        let [f,g,h,i,j]=rhs.0.map(u128::from);
        Self::carry([
            a*f+19*(b*j+c*i+d*h+e*g),
            a*g+b*f+19*(c*j+d*i+e*h),
            a*h+b*g+c*f+19*(d*j+e*i),
            a*i+b*h+c*g+d*f+19*e*j,
            a*j+b*i+c*h+d*g+e*f,
        ])
    }
}

fn ladder(secret:&[u8;32],peer:&[u8;32])->[u8;32]{
    let mut k=*secret;
    k[0]&=248;
    k[31]=(k[31]&127)|64;
    let x=Field::read(peer);
    let (mut u,mut v,mut p,mut q)=(Field::ONE,Field::ZERO,x,Field::ONE);
    let mut previous=0;
    for i in (0..255).rev(){
        let bit=(k[i/8]>>(i&7))&1;
        u.swap(&mut p,bit^previous);
        v.swap(&mut q,bit^previous);
        previous=bit;
        let a=u+v;
        let b=u-v;
        let aa=a.square();
        let bb=b.square();
        let e=aa-bb;
        let da=(p-q)*a;
        let cb=(p+q)*b;
        p=(da+cb).square();
        q=x*(da-cb).square();
        u=aa*bb;
        v=e*(aa+Field::A24*e);
    }
    u.swap(&mut p,previous);
    v.swap(&mut q,previous);
    super::keys::clear(&mut k);
    (u*v.inverse()).bytes()
}

pub fn public(secret:&[u8;32])->[u8;32]{
    let mut base=[0;32];base[0]=9;
    ladder(secret,&base)
}
pub fn shared(secret:&[u8;32],peer:&[u8;32])->Option<[u8;32]>{
    let result=ladder(secret,peer);
    (result.iter().fold(0,|v,b|v|*b)!=0).then_some(result)
}

#[cfg(test)]
mod tests{
    use super::*;
    use super::super::hex;
    #[test]
    fn published_function_vectors(){
        for (s,p,r) in [
            ("a546e36bf0527c9d3b16154b82465edd62144c0ac1fc5a18506a2244ba449ac4",
             "e6db6867583030db3594c1a424b15f7c726624ec26b3353b10a903a6d0ab1c4c",
             "c3da55379de9c6908e94ea4df28d084f32eccf03491c71f754b4075577a28552"),
            ("4b66e9d4d1b4673c5ad22691957d6af5c11b6421e0ea01d42ca4169e7918ba0d",
             "e5210f12786811d3f4b7959d0538ae2c31dbe7106fc03c3efc4cd549c715a493",
             "95cbde9476e8907d7aade45cb4b873f88b595a68799fa152e6f8f7647aac7957")
        ]{assert_eq!(shared(&hex(s),&hex(p)),Some(hex(r)));}
    }
    #[test]
    fn published_exchange(){
        let a=hex("77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a");
        let b=hex("5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb");
        let aa=public(&a);
        let bb=public(&b);
        assert_eq!(aa,hex("8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a"));
        assert_eq!(bb,hex("de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f"));
        assert_eq!(shared(&a,&bb),Some(hex("4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742")));
        assert_eq!(shared(&a,&bb),shared(&b,&aa));
    }
    #[test]
    fn iteration_vector(){
        let mut k=[0;32];k[0]=9;
        let mut u=k;
        for _ in 0..1000{(k,u)=(shared(&k,&u).unwrap(),k);}
        assert_eq!(k,hex("684cf59ba83309552800ef566f2f4d3c1c3887c49360e3875f2eb94d99532c51"));
    }
    #[test]
    fn masked_noncanonical_and_low_order(){
        let mut p=[255;32];p[0]=237;p[31]=127;
        for i in 0..19{
            let mut u=[0;32];u[0]=i;
            let mut n=p;n[0]+=i;
            assert_eq!(Field::read(&n).bytes(),u);
            n[31]|=128;
            assert_eq!(shared(&[17;32],&u),shared(&[17;32],&n));
        }
        for n in [[0;32],{let mut b=[0;32];b[0]=1;b},p]{
            assert_eq!(shared(&[42;32],&n),None);
        }
    }
}
