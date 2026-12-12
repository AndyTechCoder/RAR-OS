//! First-party procedural artwork. No stored screenshots or foreign assets.
#![forbid(unsafe_code)]
use super::{ui::{App,Ink,Rect},paint::{Canvas,mix}};

fn grain(x:i32,y:i32)->i32{
    let n=(x as u32).wrapping_mul(0x85ebca77) ^ (y as u32).wrapping_mul(0x9e3779b9);
    ((n.wrapping_mul(n|1)>>27)&7)as i32-3
}

#[derive(Clone,Copy,Default)]
struct Arcs {u:i32,a:i32,b:i32,d:i32,e:i32}
fn arcs(x:i32,width:i32)->Arcs{
    let u=x*1024/width;
    Arcs{u,a:260+(u-900)*(u-900)/1200,b:1050-(u-20)*(u-20)/1560,
         d:750+(u-400)*(u-400)/820,e:974-(u-830)*(u-830)/1230}
}

/// Precompute the four boundaries once per column. All layers are
/// opaque, so evaluate only the last layer covering a given pixel.
pub fn backdrop(c:&mut Canvas<'_>,r:Rect,contrast:bool){
    if contrast {c.fill(r,0);return;}
    let clip=r.clip(c.limit());
    if clip.empty()||r.w>65535||r.h>65535{return;}
    let mut limit=[Arcs::default();640];
    let left=clip.x-r.x;
    for (i,value) in limit.iter_mut().take(clip.w as usize).enumerate(){
        *value=arcs(left+i as i32,r.w);
    }
    let (mut previous,mut v)=(-1,0);
    c.shade(r,0,255,|x,y|{
        if previous!=y{v=y*1024/r.h;previous=y;}
        let column=limit.get((x-left)as usize).copied().unwrap_or_else(||arcs(x,r.w));
        let Arcs{u,a,b,d,e}=column;
        let (first,second,t)=if v>e{(0x103044,0x257982,(v-e)/2)}
            else if v>d{(0x255e71,0x173252,v-d)}
            else if v>b{(0x49b8aa,0x136475,(v-b)*2)}
            else if v<a{(0x2d6876,0x152941,(a-v)/2+70)}
            else{(0x101e3d,0x337f88,(1024-u+v)/6)};
        mix(first,second,(t+grain(x,y)).clamp(0,255)as u32)
    });
}

/// The middle section of a rounded panel covers the layers behind it.
pub fn behind(c:&mut Canvas<'_>,screen:Rect,panel:Rect,corner:i32,contrast:bool){
    c.behind_round(panel,corner,|c|{
        backdrop(c,screen,contrast);
        for (dy,r,alpha) in [(7,6,16),(5,3,24),(3,1,30)]{
            c.shade(Rect{y:panel.y+dy,..panel}.inset(-r,-r),corner+r,alpha,|_,_|0x071429);
        }
    });
}

fn linear(x:i32,points:&[(i32,i32)])->i32{
    let mut last=points[0];
    for &p in &points[1..]{
        if x<=p.0{return last.1+(p.1-last.1)*(x-last.0)/(p.0-last.0);}
        last=p;
    }
    last.1
}

pub fn coast(c:&mut Canvas<'_>,r:Rect,radius:i32){
    let sun=(r.w*67/100,r.h*38/100,r.h*19/100);
    c.shade(r,radius,255,|x,y|{
        let u=x*360/r.w;
        let v=y*100/r.h;
        let n=grain(x,y);
        let shade=|a,b,t:i32|mix(a,b,(t+n*2).clamp(0,255)as u32);
        let mut color=shade(0xf19a74,0xffdb9f,v*4+10);
        let d2=(x-sun.0)*(x-sun.0)+(y-sun.1)*(y-sun.1);
        if d2<(sun.2+1).pow(2) {color=shade(0xffedb5,0xfff4c8,(sun.2*sun.2-d2)*9);}
        if v>linear(u,&[(0,42),(57,21),(101,41),(150,35),(189,48),(250,54),(333,35),(360,39)]) {
            color=shade(0xb17971,0xde8f6c,u/2+v);
        }
        if v>=56{
            color=shade(0x689d99,0x235773,(v-56)*4);
            let reflection=(u-242).abs()<(7+(v-55)/3+n);
            if v==56||reflection&&v%4<=1||n>0&&(u*2+v*21)%139<22&&v%7==0 {
                color=shade(color,0xffdca0,if reflection{195}else{76});
            }
        }
        if v>=linear(u,&[(0,22),(46,34),(92,47),(122,48),(145,56),(158,59),(161,66),(169,68),(170,111),(360,111)]) {
            color=shade(0x425c65,0x799181,u+v);
        }
        if v>=linear(u,&[(0,103),(205,103),(206,93),(240,88),(263,68),(293,63),(300,56),(333,53),(360,37)]){
            color=shade(0x284952,0x497169,2*(u-211));
        }
        if v>=linear(u,&[(0,39),(19,46),(55,50),(88,55),(93,61),(106,62),(111,78),(125,80),(131,102),(360,111)]){
            color=shade(0x183a49,0x386962,u*2-v/2);
        }
        if v>=linear(u,&[(0,71),(22,74),(57,83),(102,88),(144,99),(184,109),(238,101),(292,82),(315,77),(360,66)]){
            color=shade(0x132f42,0x184d50,u/2+v/3);
        }
        color
    });
    if r.w<124||r.h<40{return;}
    // Lighthouse on the western headland.
    let x=r.x+r.w*22/100;
    let y=r.y+r.h*53/100;
    let height=(r.h/4).clamp(12,48);
    let half=(height/5).max(3);
    for i in 0..height {
        let w=half-1+i/(height/2);
        let ink=if i<2||i>height/3&&i<height/3+height/5 {0xbf543b}else{0xffedcf};
        c.fill(Rect::new(x-w,y-height+i,w+1,1),mix(ink,0x1b4159,53));
        c.fill(Rect::new(x,y-height+i,w,1),ink);
    }
    let top=y-height;
    c.fill(Rect::new(x-half-1,top-2,2*half+2,2),0x293f4d);
    c.fill(Rect::new(x-half+1,top-half-2,2*half-2,half),0x304353);
    c.fill(Rect::new(x,top-half-1,half-2,half-1),0xffcf6c);
    for i in 0..half {c.fill(Rect::new(x-i-1,top-2*half-2+i,2*i+2,1),0xb14a3a);}
    c.fill(Rect::new(x-1,y-height/4,2,height/4),0x2a4551);
    // Small hand-drawn gulls.
    for (a,b,w) in [(45,24,5),(50,20,3),(53,30,3),(80,38,4)] {
        c.path((r.x+a*r.w/100,r.y+b*r.h/100),&[(-w,-2),(-2,-2),(0,0),(2,-2),(w,-3)],1,0x5b4941);
    }
}

pub fn monogram(c:&mut Canvas<'_>,x:i32,y:i32,ink:Ink){
    c.path((x,y),&[(0,13),(6,1),(13,1),(16,4),(14,7),(9,7),(14,13)],3,ink);
    c.line((x+5,y+13),(x+8,y+7),2,ink);
}

pub fn icon(c:&mut Canvas<'_>,app:App,r:Rect){
    let (a,b)=r.center();
    let x=a-16;
    let y=b-16;
    let (start,end)=match app {
        App::Notes=>(0xffd169,0xf49439),App::Files=>(0x5fb9ff,0x2466db),
        #[cfg(rar_pad)] App::Calculator=>(0x258a87,0x134f60),
        App::Terminal=>(0x344653,0x101d29),App::Settings=>(0xb5c6cf,0x617688),
    };
    c.shade(Rect::new(x,y,32,32),9,255,|_,v|mix(start,end,(v*8)as u32));
    match app {
        App::Notes=>{
            c.rounded(Rect::new(x+6,y+5,20,22),4,0xfffdf5);
            c.fill(Rect::new(x+6,y+10,20,2),0xf5b455);
            for (v,w) in [(14,14),(18,14),(22,9)]{c.fill(Rect::new(x+9,y+v,w,1),0x9a8b71);}
        }
        App::Files=>{
            c.rounded(Rect::new(x+4,y+7,12,10),3,0xe3f6ff);
            c.rounded(Rect::new(x+4,y+10,24,15),3,0xc0e6ff);
            c.shade(Rect::new(x+4,y+13,24,12),3,255,|_,v|mix(0xffffff,0x8bd8ff,(v*13)as u32));
        }
        App::Terminal=>{
            c.path((x,y),&[(8,10),(14,16),(8,22)],2,0xffffff);
            c.line((x+16,y+22),(x+23,y+22),2,0x99f2cd);
        }
        #[cfg(rar_pad)]
        App::Calculator=>{
            c.rounded(Rect::new(x+6,y+6,20,5),2,0xc1f9e5);
            c.rounded(Rect::new(x+21,y+14,5,12),2,0xffc55a);
            for i in [8,15]{for j in [16,23]{c.disc(x+i,y+j,2,0xffffff);}}
        }
        App::Settings=>{
            for (dx,dy) in [(0,10),(7,7),(10,0),(7,-7)]{
                c.line((a+dx,b+dy),(a-dx,b-dy),4,0xf2f7fa);
            }
            c.disc(a,b,10,0xf2f7fa);
            c.disc(a,b,6,0x536d82);
            c.disc(a,b,3,0xc9d9e3);
        }
    }
}

pub fn cursor(c:&mut Canvas<'_>,x:i32,y:i32){
    for (w,ink) in [(3,0xffffff),(1,0x142132)]{
        c.path((x,y),&[(0,0),(1,15),(5,11),(8,17),(10,16),(7,10),(13,10),(0,0)],w,ink);
    }
    for i in 2..10 {c.line((x+1,y+i),(x+i,y+i),1,0x142132);}
}


#[cfg(test)]
mod tests{
    use super::*;
    use super::super::font::Cache;
fn direct_background(c:&mut Canvas<'_>,r:Rect,contrast:bool){
    if contrast {c.fill(r,0);return;}
    // Intersecting long arcs in a shared 1024-unit coordinate space.
    c.shade(r,0,255,|x,y|{
        let u=x*1024/r.w;
        let v=y*1024/r.h;
        let n=grain(x,y);
        let layer=|a,b,t:i32|mix(a,b,(t+n).clamp(0,255)as u32);
        let mut ink=layer(0x101e3d,0x337f88,(1024-u+v)/6);
        let a=260+(u-900)*(u-900)/1200;
        if v<a{ink=layer(0x2d6876,0x152941,(a-v)/2+70);}
        let b=1050-(u-20)*(u-20)/1560;
        if v>b{ink=layer(0x49b8aa,0x136475,(v-b)*2);}
        let d=750+(u-400)*(u-400)/820;
        if v>d{ink=layer(0x255e71,0x173252,v-d);}
        let e=974-(u-830)*(u-830)/1230;
        if v>e{ink=layer(0x103044,0x257982,(v-e)/2);}
        ink
    });
}

    #[test]
    fn optimized_arc_color_matches_direct_layers_including_a_clipped_origin(){
        let mut cache=Cache::new();
        for (w,h) in [(320,480),(640,480),(581,436),(256,384),(651,123)] {
            for r in [Rect::new(0,0,w,h),Rect::new(-20,-21,w+28,h+10)]{
                let mut a=vec![0;(w*h)as usize];
                let mut b=a.clone();
                let mut c=Canvas::new(&mut a,w as u16,h as u16,&mut cache).unwrap();
                direct_background(&mut c,r,false);
                let mut c=Canvas::new(&mut b,w as u16,h as u16,&mut cache).unwrap();
                backdrop(&mut c,r,false);
                assert!(a==b);
                let dirty=Rect::new(69,17,90,h);
                let mut c=Canvas::new(&mut b,w as u16,h as u16,&mut cache).unwrap();
                c.fill(dirty,0);
                c.clip(dirty,|c|backdrop(c,r,false));
                assert!(a==b);
            }
        }
    }
}
