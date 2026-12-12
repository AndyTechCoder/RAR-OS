//! RAR experimental stroke type. Original, proportional outlines on a
//! 16-unit grid. Coordinate pairs follow each pen lift (.), a colon starts
//! a quadratic arc. Coverage is calculated in sixteenths of a pixel.
#![forbid(unsafe_code)]
use super::editor::{cluster_len,extending};

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct Face { size:u8, heavy:bool }
impl Face {
    pub const fn regular(px:u8)->Self{assert!(px>=9&&px<=32);Self{size:px,heavy:false}}
    pub const fn strong(px:u8)->Self{assert!(px>=9&&px<=32);Self{size:px,heavy:true}}
    pub fn height(self)->i32{i32::from(self.size)}
    /// Raster-only size. Wrapping and advances always use the original face.
    pub(super) fn at_density(self,scale:i32)->Self{
        debug_assert!(matches!(scale,100|110|125));
        Self{size:((self.height()*scale+50)/100).min(40)as u8,..self}
    }
    pub fn line(self)->i32{self.height()+self.height()/3+3}
    pub fn advance(self,c:char)->i32{
        if extending(c)||c=='\u{200d}'||c=='\r'||c=='\n'{return 0;}
        let (w,_)=shape(base(c).0);
        ((w*self.height()+8)/16).max(1)
    }
    pub fn measure(self,s:&str)->i32{
        let mut result=0i32;
        let mut rest=s;
        while let Some(c)=rest.chars().next(){
            result=result.saturating_add(self.advance(c));
            rest=&rest[cluster_len(rest)..];
        }
        result
    }
    pub fn hit(self,s:&str,x:i32)->usize{
        let mut tail=s;
        let mut left=0i32;
        while let Some(c)=tail.chars().next(){
            let w=self.advance(c);
            if x<left.saturating_add((w+1)/2){break;}
            left=left.saturating_add(w);
            tail=&tail[cluster_len(tail)..];
        }
        s.len()-tail.len()
    }
}

fn base(c:char)->(char,char){
    match c{
        'á'=>('a','´'),'à'=>('a','\x60'),'â'=>('a','^'),'ä'=>('a','¨'),'ã'=>('a','~'),'å'=>('a','°'),
        'é'=>('e','´'),'è'=>('e','\x60'),'ê'=>('e','^'),'ë'=>('e','¨'),
        'í'=>('ı','´'),'ì'=>('ı','\x60'),'î'=>('ı','^'),'ï'=>('ı','¨'),
        'ó'=>('o','´'),'ò'=>('o','\x60'),'ô'=>('o','^'),'ö'=>('o','¨'),'õ'=>('o','~'),
        'ú'=>('u','´'),'ù'=>('u','\x60'),'û'=>('u','^'),'ü'=>('u','¨'),
        'ç'=>('c','¸'),'ñ'=>('n','~'),'ý'=>('y','´'),'ÿ'=>('y','¨'),
        'č'=>('c','ˇ'),'š'=>('s','ˇ'),'ž'=>('z','ˇ'),'ř'=>('r','ˇ'),'ł'=>('l','/'),
        'ά'=>('α','´'),'έ'=>('ε','´'),'ή'=>('η','´'),'ί'=>('ι','´'),'ό'=>('ο','´'),
        'ύ'=>('υ','´'),'ώ'=>('ω','´'),'ё'=>('е','¨'),'й'=>('и','ˇ'),
        _=>(c,' '),
    }
}
/// Left and right side bearings are included in each advance.
fn shape(c:char)->(i32,&'static [u8]){
    match c {
        ' ' | '\u{a0}' =>(6,b""),
        '\t'=>(24,b""),
        'a'=>(12,b"26:4555:a5a9af.a9:191c:1f5f:9faa"),
        'b'=>(13,b"212f.28:4565:b5ba:bf6f:4f2c"),
        'c'|'с'=>(12,b"a7:8565:252a:2f6f:8fae"),
        'd'=>(13,b"b1bf.b8:9565:252a:2f6f:9fbb"),
        'e'|'е'=>(12,b"2aaa:a565:252a:2f7f:9fae"),
        'f'=>(8,b"3f34:3071.1666"),
        'g'=>(13,b"a5af:aj6j:3j2i.a8:8565:252a:2f6f:9faa"),
        'h'=>(13,b"212f.29:3565:a5a9af"),
        'i'|'і'=>(5,b"252f.2122"),
        'ı'=>(5,b"252f"),
        'j'=>(6,b"353g:3k0j.3132"),
        'k'|'к'=>(12,b"212f.2ba5.68bf"),
        'l'=>(6,b"212d:2f4f"),
        'm'=>(19,b"252f.28:3555:85898f.98:a5c5:g5g9gf"),
        'n'=>(13,b"252f.29:3565:a5a9af"),
        'o'|'ο'|'о'=>(13,b"65:252a:2f6f:bfb9:b565"),
        'p'|'ρ'|'р'=>(13,b"252j.28:4565:b5ba:bf6f:4f2c"),
        'q'=>(13,b"b5bj.b8:9565:252a:2f6f:9fbb"),
        'r'=>(9,b"252f.2a:3575"),
        's'=>(11,b"96:7545:1518:193a7b:ac9d:8f5f:3f1e"),
        't'=>(8,b"323c:3f6f.1666"),
        'u'|'υ'=>(13,b"252b:2f6f:9fab.a5af"),
        'v'|'ν'=>(12,b"156fb5"),
        'w'=>(17,b"154f85cfg5"),
        'x'|'χ'|'х'=>(12,b"25af.a52f"),
        'y'|'у'=>(12,b"156f.b55h:4j2j"),
        'z'=>(11,b"25951f9f"),
        'A'|'Α'|'А'=>(15,b"1f71df.4bab"),
        'B'|'Β'|'В'=>(14,b"2f2171:b1b4:b87828.2888:c8cb:cf8f2f"),
        'C'|'С'=>(15,b"d3:a171:2128:2f7f:bfdd"),
        'D'=>(16,b"212f6f:dfd8:d16121"),
        'E'|'Ε'|'Е'=>(13,b"b1212fbf.2898"),
        'F'=>(13,b"b1212f.2898"),
        'G'=>(16,b"d3:a171:2128:2f7f:afddd9.89d9"),
        'H'|'Η'|'Н'=>(16,b"212f.d1df.28d8"),
        'I'|'Ι'|'І'=>(6,b"313f"),
        'J'=>(12,b"919a:9f5f:2f1d"),
        'K'|'Κ'|'К'=>(15,b"212f.c12b.67df"),
        'L'=>(13,b"212fbf"),
        'M'|'Μ'|'М'=>(19,b"2f219df1ff"),
        'N'|'Ν'=>(16,b"2f21dfd1"),
        'O'|'Ο'|'О'=>(17,b"81:2128:2f8f:efe8:e181"),
        'P'|'Ρ'|'Р'=>(14,b"2f2171:c1c5:c97929"),
        'Q'=>(17,b"81:2128:2f8f:efe8:e181.abeh"),
        'R'=>(15,b"2f2171:c1c5:c97929.79df"),
        'S'=>(14,b"c3:9171:2125:2637a9:cbcc:bf6f:3f1d"),
        'T'|'Τ'|'Т'=>(14,b"11d1.717f"),
        'U'=>(16,b"212a:2f7f:dfdad1"),
        'V'=>(15,b"117fd1"),
        'W'=>(20,b"114f91efj1"),
        'X'|'Χ'|'Х'=>(15,b"21df.d12f"),
        'Y'|'Υ'=>(14,b"1179d1.797f"),
        'Z'|'Ζ'=>(14,b"21c12fcf"),
        '0'=>(13,b"61:2128:2f6f:bfb8:b161"),
        '1'=>(10,b"24616f.2f9f"),
        '2'=>(13,b"24:2161:b1b5:b78a2fbf"),
        '3'=>(13,b"23:4161:b1a5:a868.68:b8bc:bf6f:3f2d"),
        '4'=>(14,b"9f911bcb"),
        '5'=>(13,b"a13127:4767:b7bb:bf6f:3f1d"),
        '6'=>(13,b"a2:8171:2129:2f6f:bfbb:b767:372b"),
        '7'=>(13,b"21b15f"),
        '8'=>(13,b"68:2825:2161:a1a5:a868:182c:2f6f:bfbb:b868"),
        '9'=>(13,b"3e:5f6f:bfba:b161:2125:2969:a9b5"),
        '.'=>(5,b"2e2f"),','=>(5,b"3e1h"),':'=>(6,b"3637.3d3e"),';'=>(6,b"3637.3d1h"),
        '!'=>(6,b"313a.3e3f"),'?'=>(12,b"23:4161:a1a4:a678:6a6b.6e6f"),
        '·'=>(7,b"383a.2949"),'•'=>(10,b"2847:675a:4c2b:1a28.2948:594a:3929.374b.574b"),'…'=>(15,b"2e2f.7e7f.cecf"),
        '-'|'−'=>(9,b"2979"),'–'|'—'=>(15,b"19d9"),'_'=>(12,b"1hbh"),
        '+'=>(13,b"19b9.646e"),'='=>(13,b"27b7.2bbb"),'~'=>(12,b"19:35a9:abb7"),
        '|'=>(6,b"303i"),'/'=>(10,b"911g"),'\\'=>(10,b"119g"),
        '('=>(8,b"60:2829:2d6i"),')'=>(8,b"20:687b:6e2i"),
        '['=>(8,b"60202h6h"),']'=>(8,b"20606h2h"),
        '<'=>(12,b"a329af"),'>'=>(12,b"23b92f"),
        '\''=>(5,b"3135"),'’'=>(7,b"4133:3526"),'‘'=>(7,b"2534:3241"),'"'|'“'|'”'=>(9,b"3125.7165"),
        '*'=>(10,b"255589.855529.5159"),'#'=>(14,b"611f.c17f.26c6.1bbb"),
        '@'=>(19,b"ba:85a7:666a:6fbe.c6bb:ccfc:gag8:g191:1119:1i9i:cieh"),
        '$'=>(13,b"b4:9363:2336:2768a9:cbba:befd:4f1d.606i"),
        '%'=>(18,b"3fe1.51:2124:2757:8774:7151.cb:9b9d:9fcf:fffd:fbcb"),
        '&'=>(16,b"dd:afa9.ef57:3434:3171:9184:86682a:0e5f:bfee"),
        '^'=>(12,b"1661b6"),
        '↑'=>(13,b"1761b7.616f"),'↓'=>(13,b"196fb9.616f"),
        '←'=>(16,b"73187d.18e8"),'→'=>(16,b"83e88d.18e8"),
        '✓'=>(14,b"195ed3"),'×'=>(12,b"24ae.a42e"),
        #[cfg(rar_pad)] '÷'=>(14,b"18d8.7273.7d7e"),
        'ß'=>(14,b"2f25:2161:b1a5:a878.78:cbcc:cf7f"),
        'æ'=>(19,b"26:4545:858a8f.89:191b:1f4f:7f8a.8afa:f5c5:858a:8fcf:efee"),
        'ø'=>(13,b"65:252a:2f6f:bfb9:b565.b42g"),
        '¡'=>(5,b"2526.292j"),'¿'=>(12,b"6a:6c5e:1g2h:2j6j:9jae.6566"),
        'α'=>(13,b"b5:8f5f:2f2a:2555:858a:9fbf"),
        'β'=>(13,b"2j25:2161:a1a4:a868.68:b8bc:bf7f:4f2c"),
        'γ'=>(12,b"15:666f6j.6f:a8b5"),
        'δ'=>(12,b"a2:8141:1223:2486:b7ba:bf6f:1f1b:2766"),
        'ε'=>(11,b"96:8545:2527:2a5a7a.5a:1a1c:1f5f:8f9e"),
        'ζ'=>(11,b"159586:2a2d:2f8f:bfaibj"),
        'η'=>(13,b"252f.28:3565:a5a9aj"),
        'θ'=>(13,b"61:2128:2f6f:bfb8:b161.28b8"),
        'ι'=>(6,b"252c:2f4f"),'κ'=>(12,b"252f.2ba5.68bf"),
        'λ'=>(13,b"21:5155bf.65691f"),
        'μ'=>(13,b"252j.2a:2f6f:afa9.a5af"),
        'ξ'=>(11,b"1595.95:2728:195a8a.5a:1b2c:2f8f:bfai"),
        'π'|'п'=>(13,b"15c5.353f.a5af"),
        'σ'=>(14,b"65:252a:2f6f:bfb9:b565c5"),
        'ς'=>(11,b"a7:8655:252a:2f7f:ag8j"),
        'τ'=>(12,b"15b5.656c:6f9f"),
        'φ'=>(17,b"85:252a:2f8f:efe9:e5858j"),
        'ψ'=>(17,b"252a:2f8f:efeae5.858j"),
        'ω'=>(17,b"35:162a:2f5f:8f89.89:8fbf:efea:e8d5"),
        'Г'|'Γ'=>(13,b"2f21b1"),'Δ'=>(15,b"1f71df1f"),
        'Π'|'П'=>(16,b"2f21d1df"),'Λ'|'Л'=>(15,b"1f71df"),
        'Σ'=>(14,b"c121882fcf"),'Ω'=>(16,b"1f5f:2c28:2181:e1e8:ecbfef"),
        'а'=>(12,b"36:5475:a5a9af.a9:191b:1f5f:9faa"),
        'б'=>(13,b"b1:9494:232a:2f6f:bfba:b565:252a"),
        'в'=>(12,b"252f7f:afac:aa6a2a.252565:9597:9a6a"),
        'г'=>(10,b"2f2595"),'д'=>(14,b"1h1fcfch.2f:4545a5af"),
        'ж'=>(18,b"158agf.1f8ag5.8f85"),
        'з'=>(11,b"26:4545:9597:9a5a.5a:aaac:af5f:3f1e"),
        'и'=>(13,b"252fa5af"),'л'=>(13,b"1f:4545a5af"),
        'м'=>(15,b"2f257db5bf"),'н'=>(13,b"252f.a5af.2aaa"),
        'т'=>(12,b"15b5.656f"),'ф'=>(17,b"85:252a:2f8f:efe9:e585.818j"),
        'ц'=>(13,b"252faf.a5afbfbi"),'ч'=>(13,b"2529:2c6c:8caa.a5af"),
        'ш'=>(17,b"252fefe5.858f"),'щ'=>(18,b"252fefe5.858f.efgfgj"),
        'ъ'=>(14,b"15454f8f:cfcc:ca8a4a"),'ы'=>(16,b"252f7f:afac:aa7a2a.d5df"),
        'ь'=>(12,b"252f7f:afac:aa7a2a"),'э'=>(12,b"25:4565:a5aa:af6f:3f2e.5aaa"),
        'ю'=>(18,b"252f.2a6a.b5:656a:6fbf:gfg9:g5b5"),
        'я'=>(12,b"a5af.a565:2528:2b6bab.6b2f"),
        _=>(17,b""),
    }
}

// The furthest control point is at (20/16) em. Include the full
// antialiased stroke on both sides, even for a 40 px heavy face.
pub const ORIGIN:i32=4;
pub const EDGE:usize=58;
const SMALL:usize=32;
const SMALL_PX:u8=20;
#[derive(Clone,Copy)]
struct Entry<const N:usize> {
    key:(Face,char,char),
    width:usize,height:usize,
    pixels:[[u8;N];N],
}
pub struct Glyph<'a>{
    pub width:usize, pub height:usize, pub stride:usize,
    pub mask:&'a [u8],
}
impl<const N:usize> Entry<N> {
    const EMPTY:Self=Self{key:(Face::regular(9),'\0','\0'),width:0,height:0,pixels:[[0;N];N]};
    fn segment(&mut self,a:(i32,i32),b:(i32,i32),radius:i32){
        let size=self.key.0.height();
        let (x0,y0)=(a.0*size/16+16*ORIGIN,a.1*size/16+16*ORIGIN);
        let (x1,y1)=(b.0*size/16+16*ORIGIN,b.1*size/16+16*ORIGIN);
        let dx=x1-x0;
        let dy=y1-y0;
        let sq=dx*dx+dy*dy;
        let reach=radius+8;
        debug_assert!(x0.min(x1)>=reach && y0.min(y1)>=reach);
        let left=((x0.min(x1)-reach).max(0)/16)as usize;
        let top=((y0.min(y1)-reach).max(0)/16)as usize;
        let right=((x0.max(x1)+reach+15)/16)as usize;
        let bottom=((y0.max(y1)+reach+15)/16)as usize;
        debug_assert!(right<=N&&bottom<=N,"glyph bounds {:?} {right} {bottom}",self.key);
        let (right,bottom)=(right.min(N),bottom.min(N));
        self.width=self.width.max(right);
        self.height=self.height.max(bottom);
        for y in top..bottom {
            let py=y as i32*16+8-y0;
            for x in left..right{
                let px=x as i32*16+8-x0;
                let d=px*dx+py*dy;
                let r2=if d<=0{px*px+py*py}
                    else if d>=sq{(px-dx)*(px-dx)+(py-dy)*(py-dy)}
                    else {
                        let cross=i64::from(px*dy-py*dx);
                        (cross*cross/i64::from(sq))as i32
                    };
                if r2>=reach*reach{continue;}
                let alpha=((reach-r2.isqrt())*16).min(255)as u8;
                self.pixels[y][x]=self.pixels[y][x].max(alpha);
            }
        }
    }
    fn path(&mut self,mut points:&[u8],radius:i32){
        fn point(path:&[u8])->(i32,i32){
            let num=|n:u8|16*i32::from(if n<=b'9'{n-b'0'}else{n-b'a'+10});
            (num(path[0]),num(path[1]))
        }
        let mut pen:Option<(i32,i32)>=None;
        while !points.is_empty(){
            match points[0]{
                b'.'=>{points=&points[1..];pen=None;}
                b':'=>{
                    let start=pen.unwrap();
                    let mid=point(&points[1..]);
                    let end=point(&points[3..]);
                    points=&points[5..];
                    let mut last=start;
                    for k in 1..=5{
                        let n=5-k;
                        let component=|a:i32,b:i32,c:i32|(n*n*a+2*n*k*b+k*k*c+12)/25;
                        let next=(component(start.0,mid.0,end.0),component(start.1,mid.1,end.1));
                        self.segment(last,next,radius);
                        last=next;
                    }
                    pen=Some(end);
                }
                _=>{
                    let next=point(points);
                    if let Some(last)=pen{self.segment(last,next,radius);}
                    points=&points[2..];
                    pen=Some(next);
                }
            }
        }
    }
    /// Preserve different identities even for code points outside this
    /// small face. A compact hexadecimal label is preferable to a blank.
    fn fallback(&mut self,c:char){
        let code=c as u32;
        let cols=if code>65535{3}else{2};
        let digit=|n:u32|[0x3f,6,0x5b,0x4f,0x66,0x6d,0x7d,7,0x7f,0x6f,0x77,0x7c,0x39,0x5e,0x79,0x71][n as usize];
        for i in 0..cols*2{
            let mask=digit((code>>(4*(2*cols-i-1)))&15);
            let x=(i%cols)*(16/cols)+(if cols==2{2}else{1});
            let y=i/cols*9;
            for (j,(a,b,c,d)) in [(0,0,3,0),(3,0,3,3),(3,3,3,6),(0,6,3,6),(0,3,0,6),
                                   (0,0,0,3),(0,3,3,3)].into_iter().enumerate(){
                if mask&(1<<j)!=0 {self.segment(((x+a)*16,(y+b)*16),((x+c)*16,(y+d)*16),6);}
            }
        }
    }
    fn draw(&mut self,key:(Face,char,char)){
        self.pixels[..self.height].fill([0;N]);
        self.width=0;
        self.height=0;
        self.key=key;
        let (face,c,accent)=key;
        let r=((face.height()*(if face.heavy{112}else{76})+50)/100).max(7);
        let path=shape(c).1;
        if path.is_empty() && !c.is_whitespace() && !extending(c) {self.fallback(c);}
        self.path(path,r);
        let mark:&[u8]=match accent{
            '´'|'\u{301}'=>b"5380",'\x60'|'\u{300}'=>b"4370",
            '^'|'\u{302}'=>b"336093",'¨'|'\u{308}'=>b"3132.8182",
            '~'|'\u{303}'=>b"33:5162:8391",'°'|'\u{30a}'=>b"61:4142:4363:8382:8161",
            '¸'|'\u{327}'=>b"6f8i5j",'ˇ'|'\u{30c}'=>b"306390",'/'=>b"0966",_=>b"",
        };
        self.path(mark,r*4/5);
    }
    fn get(&mut self,key:(Face,char,char))->Glyph<'_>{
        if self.key!=key{self.draw(key);}
        Glyph{width:self.width,height:self.height,stride:N,mask:self.pixels.as_flattened()}
    }
}

pub struct Cache { small:[Entry<SMALL>;96], large:[Entry<EDGE>;24] }
// Keep within the previous single-size cache on both 64-bit targets.
const _:()=assert!(core::mem::size_of::<Cache>()<=80*core::mem::size_of::<Entry<48>>());
impl Cache {
    pub const fn new()->Self{Self{small:[Entry::EMPTY;96],large:[Entry::EMPTY;24]}}
    pub fn glyph(&mut self,face:Face,c:char,mark:char)->Glyph<'_>{
        let (letter,component)=base(c);
        let key=(face,letter,if component==' '{mark}else{component});
        let i=letter as usize+face.size as usize*17+usize::from(face.heavy)*23;
        if face.size<=SMALL_PX{self.small[i%self.small.len()].get(key)}
        else{self.large[i%self.large.len()].get(key)}
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn punctuation_keys_are_visually_distinct(){
        let mut cache=Cache::new();
        for face in [Face::regular(10),Face::regular(14),Face::regular(18)]{
            for (a,b) in [('.','·'),('·','•'),('\'','’'),('’','‘'),('-','—')]{
                let first=cache.glyph(face,a,' ').mask.to_vec();
                let second=cache.glyph(face,b,' ');
                assert!(first!=second.mask,"{a} {b} at {face:?}");
            }
        }
    }
    #[test]
    fn overshoots_fit_and_fast_entries_match_the_unrestricted_mask(){
        let mut cache=Cache::new();
        let mut reference=Entry::<64>::EMPTY;
        for size in [9,14,20,21,29,32]{
            for scale in [100,110,125]{
                for face in [Face::regular(size),Face::strong(size)]{
                    let f=face.at_density(scale);
                    for c in ['W','y','j','щ','Q','g','É','ç','č','\u{1f680}']{
                        let (base,accent)=base(c);
                        let g=cache.glyph(f,c,' ');
                        let independent=reference.get((f,base,accent));
                        assert_eq!((g.width,g.height),(independent.width,independent.height));
                        for y in 0..independent.height{
                            let (a,b)=(y*g.stride,y*independent.stride);
                            assert_eq!(&g.mask[a..a+g.width],&independent.mask[b..b+g.width]);
                        }
                    }
                }
            }
        }
        let large=Face::strong(32).at_density(125);
        assert!(cache.glyph(large,'W',' ').width>48+ORIGIN as usize-1);
        assert!(cache.glyph(large,'y',' ').height>48+ORIGIN as usize-1);
    }
    #[test]
    fn outlines_are_bounded_and_usable(){
        let mut cache=Cache::new();
        for n in (33..127).chain(160..560).chain(880..1120).chain([0x1f680,0x9eca,0x10ffff]){
            let c=char::from_u32(n).unwrap();
            for scale in [100,110,125]{
                let g=cache.glyph(Face::strong(32).at_density(scale),c,' ');
                if !c.is_whitespace(){assert!(g.width>0&&g.height>0,"{c}");}
                assert!(g.height<=EDGE&&g.width<=EDGE);
            }
        }
        let face=Face::regular(14);
        assert!(face.measure("iiii")<face.measure("wide"));
        assert_eq!(face.measure("a\u{301}"),face.measure("á"));
        assert_eq!(face.hit("é👩‍🚀",1000),"é👩‍🚀".len());
    }
}
