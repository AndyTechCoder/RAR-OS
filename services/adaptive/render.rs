//! First native renderer. Render any damaged rectangle from immutable state.
//! A different style, painter or backend can consume layout::Scene directly.
#![forbid(unsafe_code)]
use super::{
    art, font::{Cache,Face},layout::{Cell,Look,Rows,Scene},paint::{Canvas,mix},
    ui::{Action,App,Rect,Ink},workspace::{Focus,Workspace},
};

fn outline(c:&mut Canvas<'_>,r:Rect,radius:i32,ink:Ink,back:Ink){
    c.rounded(r,radius,ink);
    c.rounded(r.inset(1,1),radius-1,back);
}

fn symbol(c:&mut Canvas<'_>,r:Rect,action:Action,ink:Ink){
    let (a,b)=r.center();
    let path=|c:&mut Canvas<'_>,points:&[(i32,i32)]|c.path((a,b),points,2,ink);
    match action {
        Action::Up=>path(c,&[(-6,2),(0,-4),(6,2)]),
        Action::Down=>path(c,&[(-6,-2),(0,4),(6,-2)]),
        Action::Open(_)=>path(c,&[(-2,-6),(4,0),(-2,6)]),
        Action::Back=>path(c,&[(3,-6),(-3,0),(3,6)]),
        Action::Undo|Action::Redo=>{
            let s=if action==Action::Undo{1}else{-1};
            path(c,&[(-2*s,-8),(-7*s,-3),(-2*s,2)]);
            path(c,&[(-7*s,-3),(3*s,-3),(6*s,-2),(8*s,1),(8*s,3),(6*s,6),(3*s,7),(0,7)]);
        }
        Action::Save=>{
            c.disc(a,b,13,ink);
            c.path((a,b),&[(-5,0),(-1,4),(6,-4)],2,if ink<0x666666{0xffffff}else{0x102e30});
        }
        Action::Recall=>{
            path(c,&[(-8,-2),(-6,-6),(-2,-8),(3,-8),(7,-5),(8,-2),(8,3),(5,7),(0,8),(-5,6)]);
            path(c,&[(-9,-6),(-8,-1),(-3,-2)]);
            path(c,&[(0,-4),(0,1),(3,3)]);
        }
        Action::Keyboard=>{
            path(c,&[(-9,-6),(9,-6),(9,6),(-9,6),(-9,-6)]);
            for i in -1..=1{c.fill(Rect::new(a+4*i-1,b-3,2,2),ink);}
            c.fill(Rect::new(a-5,b+2,11,2),ink);
        }
        Action::New|Action::NewFolder=>{
            if matches!(action,Action::NewFolder){
                c.path((a,b),&[(-10,6),(-10,-8),(-4,-8),(-2,-6),(10,-6),(10,7),(-10,7)],1,ink);
            }
            let length=if action==Action::New{7}else{4};
            path(c,&[(-length,0),(length,0)]);
            path(c,&[(0,-length),(0,length)]);
        }
        Action::Rename=>{
            path(c,&[(-7,7),(-6,3),(4,-7),(7,-4),(-3,6),(-7,7)]);
            path(c,&[(3,-5),(5,-3)]);
        }
        Action::Trash|Action::ToggleTrash=>{
            path(c,&[(-8,-5),(8,-5)]);
            path(c,&[(-2,-8),(2,-8)]);
            path(c,&[(-6,-4),(-5,7),(5,7),(6,-4)]);
            for x in [-2,2]{c.line((a+x,b-2),(a+x,b+4),1,ink);}
        }
        Action::Copy=>{
            path(c,&[(-6,2),(-6,-7),(2,-7)]);
            path(c,&[(-2,-3),(6,-3),(6,7),(-2,7),(-2,-3)]);
        }
        Action::Submit=>{
            path(c,&[(-6,0),(6,0)]);
            path(c,&[(1,-5),(6,0),(1,5)]);
        }
        _=>(),
    }
}

fn base(c:&mut Canvas<'_>,s:&Scene<'_,'_>){
    let g=s.g;
    let st=s.style;
    let p=st.color;
    if g.wide {
        // Skip the covered area when refreshing the document on its own.
        let clip=c.limit();
        let inner=g.window.inset(st.corner,st.corner);
        if clip.clip(inner)!=clip{
            art::behind(c,g.screen,g.window,st.corner,st.high_contrast);
            art::monogram(c,17,11,0xf1fffb);
            c.text(43,11,"RAR OS",Face::strong(13),0xf1fffb);
            let right=g.screen.w-19;
            let name=s.w.app().name();
            c.text(118,11,name,Face::regular(13),0xd6e8e9);
            let hint="On device";
            let width=st.meta.measure(hint);
            c.text(right-width,11,hint,st.meta,0xe3f5f1);
            let icon=Rect::new(right-width-35,3,28,28);
            symbol(c,icon,Action::Keyboard,0xf4fdfa);
        }
        c.rounded(g.window,st.corner,p.paper);
        c.clip(g.pane,|c|c.rounded(g.window,st.corner,p.pane));
        c.fill(Rect::new(g.pane.right(),g.pane.y+1,1,g.pane.h-2),p.rule);
        if st.high_contrast{
            let r=g.window;
            for x in [r.x,r.right()-1]{c.fill(Rect::new(x,r.y+st.corner,1,r.h-st.corner*2),p.rule);}
        }
        if !g.nav.empty(){
            c.shade(g.nav.inset(-1,-1),21,90,|_,_|0xffffff);
            c.shade(g.nav,20,if st.high_contrast{255}else{222},|_,_|p.dock);
        }
    }else{
        c.fill(g.screen,p.paper);
        if !g.nav.empty(){
            c.fill(g.nav,p.pane);
            c.fill(Rect::new(g.nav.x,g.nav.y,g.nav.w,1),p.rule);
        }
    }
    if !g.keyboard.empty(){c.fill(g.keyboard,p.pane);}
    if !g.footer.empty()&&matches!(s.w.app(),App::Notes|App::Files|App::Terminal){
        c.fill(Rect::new(g.body.x,g.footer.y,g.body.w,1),p.rule);
    }
}

fn document(c:&mut Canvas<'_>,s:&Scene<'_,'_>){
    let w=s.w;
    let st=s.style;
    let p=st.color;
    let r=s.g.body;
    let text=w.note.text();
    let pos=w.note.position();
    let selection=pos.selection();
    let face=st.body;
    let mut y=r.y;
    c.clip(r,|c|{
        let mut rows=s.rows().peekable();
        while let Some(range)=rows.next(){
            let row=&text[range.clone()];
            let start=range.start.max(selection.start);
            let end=range.end.min(selection.end);
            if start<end{
                let x=r.x+face.measure(&text[range.start..start]);
                let width=face.measure(&text[start..end]);
                c.fill(Rect::new(x,y-1,width,face.height()+5),p.selected);
            }
            c.text(r.x,y,row,face,p.ink);
            let at=pos.caret;
            let last=at==range.end && rows.peek().is_none_or(|next|next.start!=at);
            if w.focus==Focus::Editor && (range.contains(&at)||last) && !w.read_only(){
                let x=r.x+face.measure(&text[range.start..at]);
                c.fill(Rect::new(x,y-1,2,face.height()+5),p.accent);
            }
            y+=face.line();
        }
    });
}

// Keep both ends of long names visible. Suffixes often carry the
// extension, revision number or the only difference between two copies.
fn filename(c:&mut Canvas<'_>,r:Rect,name:&str,face:Face,ink:Ink){
    if face.measure(name)<=r.w{
        c.label(r,name,face,ink,false);
        return;
    }
    let mut budget=r.w-face.advance('…');
    let mut right=0;
    let mut end=name;
    while !end.is_empty(){
        let before=super::editor::without_last(end);
        let width=face.measure(&end[before.len()..]);
        if right+width>(budget*3)/5{break;}
        right+=width;
        end=before;
    }
    let tail=&name[end.len()..];
    budget-=right;
    let mut rest=end;
    while let Some(ch)=rest.chars().next(){
        let width=face.advance(ch);
        if width>budget{break;}
        budget-=width;
        rest=&rest[super::editor::cluster_len(rest)..];
    }
    let prefix=&end[..end.len()-rest.len()];
    let y=r.y+(r.h-face.height())/2;
    c.clip(r,|c|{
        let x=c.text(r.x,y,prefix,face,ink);
        let x=c.text(x,y,"…",face,ink);
        c.text(x,y,tail,face,ink);
    });
}

fn draw(c:&mut Canvas<'_>,s:&Scene<'_,'_>,cell:Cell<'_>,focused:bool){
    let node=cell.node;
    let r=node.bounds;
    if r.clip(c.limit()).empty(){return;}
    let st=s.style;
    let p=st.color;
    let name=node.name;
    let (x,y)=r.center();
    let active=node.enabled||s.w.dialog.is_some()&&!matches!(cell.look,Look::Button);
    let muted=if active{p.muted}else{mix(p.muted,p.paper,145)};
    let ink=if active{p.ink}else{muted};
    let accent=if active{p.accent}else{mix(p.accent,p.paper,139)};
    if focused{outline(c,r.inset(1,1),st.item_corner,p.accent,p.paper);}
    match cell.look{
        #[cfg(rar_pad)] Look::Pad=>super::keypad::draw(c,s,node,focused),
        Look::Title=>c.label(r,name,st.title,p.ink,false),
        Look::Side=>{
            let mut face=st.heading;
            while face.measure(name)>r.w && face.height()>12{
                face=Face::strong(face.height()as u8-1);
            }
            c.label(r,name,face,p.ink,false);
        }
        Look::Label=>{
            if s.w.app()==App::Notes{
                let f=if s.g.wide{st.meta}else{st.label};
                let tx=r.x+if s.g.wide{17}else{12};
                if !s.g.wide{c.path((tx,y),&[(4,-5),(-1,0),(4,5)],2,p.accent);}
                if s.g.wide || f.measure(name)<=r.w-27{
                    c.label(Rect::new(tx+if s.g.wide{0}else{13},r.y,r.w-27,r.h),name,f,
                        if s.g.wide{p.muted}else{p.accent},false);
                }
            }else{
                let area=r.inset(14,0);
                let label=if s.w.app()==App::Terminal && st.label.measure(name)>area.w{"Local"}else{name};
                c.label(area,label,st.label,p.accent,false);
            }
        }
        Look::Icon=>{
            if node.selected{c.rounded(r.inset(3,3),st.item_corner,p.selected);}
            symbol(c,r,node.action,if matches!(node.action,Action::New|Action::Save|Action::Submit){accent}else{muted});
        }
        Look::Library=>{
            let v=if s.g.wide{y}else{y-6};
            for dx in [-1,1]{for dy in [-1,1]{c.rounded(
                Rect::new(x+dx*7-6,v+dy*7-6,12,12),3,p.accent);}}
            if !s.g.wide{c.label(Rect::new(r.x,r.bottom()-21,r.w,18),name,
                if st.large{Face::strong(12)}else{Face::regular(11)},p.ink,true);}
        }
        Look::Tab(app)=>{
            let wide=s.g.wide;
            let icon_y=if wide{y}else{y-6};
            if wide && node.selected {c.rounded(r.inset(2,2),14,p.dock_selected);}
            if !wide && node.selected {c.rounded(r.inset(4,4),16,p.selected);}
            art::icon(c,app,Rect::new(x-16,icon_y-16,32,32));
            if wide{
                if node.selected{c.disc(x,r.bottom()-3,2,p.accent);}
            }else{
                let name=app.caption(r.w);
                let mut face=if st.large{Face::strong(12)}else{Face::regular(11)};
                for px in [11,10,9]{
                    if face.measure(name)<=r.w-2{break;}
                    face=if st.large{Face::strong(px)}else{Face::regular(px)};
                }
                c.label(Rect::new(r.x+1,r.bottom()-21,r.w-2,18),name,face,if node.selected{p.accent}else{p.ink},true);
            }
        }
        Look::SideItem=>{
            if node.selected{c.rounded(r,st.item_corner,p.selected);}
            let color=if node.selected{p.accent}else{p.ink};
            if let Action::Open(_)=node.action{
                let a=r.x+17;
                c.path((a,y),&[(-5,-7),(2,-7),(6,-3),(6,7),(-5,7),(-5,-7)],1,color);
                c.line((a-2,y),(a+3,y),1,color);
                c.line((a-2,y+3),(a+1,y+3),1,color);
            }
            let left=if matches!(node.action,Action::Open(_)){32}else{10};
            let area=Rect::new(r.x+left,r.y,r.w-left-5,r.h);
            let mut face=if node.selected{st.label}else{st.body};
            if matches!(node.action,Action::Switch(_)){
                while face.measure(name)>area.w && face.height()>12{
                    let size=face.height()as u8-1;
                    face=if node.selected{Face::strong(size)}else{Face::regular(size)};
                }
            }
            c.label(area,name,face,color,false);
        }
        Look::Selection=>{
            let pill=r.inset(3,6);
            if node.action==Action::EndSelection{
                c.rounded(pill,st.item_corner,p.accent);
                c.path((x,y),&[(-6,0),(-1,5),(7,-5)],2,p.on_accent);
            }else{
                if active&&matches!(node.action,Action::PasteText|Action::Nearby){c.rounded(pill,st.item_corner,p.selected);}
                let name=if node.action==Action::SelectText{"All"}else{name};
                let width=r.w-if node.action==Action::PasteText{10}else{4};
                let face=if st.label.measure(name)<=width{st.label}
                    else if st.meta.measure(name)<=width{st.meta}else{Face::strong(12)};
                c.label(r,name,face,if node.action==Action::CutText&&active{p.warning}else{accent},true);
            }
        }
        Look::Button=>{
            if node.action==Action::Submit{
                if node.enabled{
                    c.rounded(r.inset(2,3),st.item_corner,accent);
                    c.label(r,name,st.label,p.on_accent,true);
                }else{
                    outline(c,r.inset(2,3),st.item_corner,p.rule,p.pane);
                    c.label(r,name,st.label,p.muted,true);
                }
            }else if node.action==Action::New{
                symbol(c,Rect::new(r.x+2,r.y,24,r.h),Action::New,accent);
                c.label(Rect::new(r.x+29,r.y,r.w-29,r.h),name,st.label,accent,false);
            }else{c.label(r,name,st.label,accent,true);}
        }
        Look::Picture=>art::coast(c,r,st.item_corner),
        Look::Editor=>document(c,s),
        Look::Status=>{
            c.disc(r.x+5,y,4,if s.w.error.is_some()||s.w.save_error.is_some(){p.warning}else if s.w.dirty(){p.tint}else{p.muted});
            c.label(Rect::new(r.x+16,r.y,r.w-16,r.h),name,st.meta,p.muted,false);
        }
        Look::Switch=>{
            c.fill(Rect::new(r.x,r.bottom()-1,r.w,1),p.rule);
            c.label(Rect::new(r.x,r.y,r.w-55,r.h),name,st.body,ink,false);
            c.rounded(Rect::new(r.right()-45,y-12,44,24),12,if node.selected{accent}else{p.muted});
            c.disc(r.right()-if node.selected{13}else{33},y,9,if node.selected{p.on_accent}else{p.paper});
        }
        Look::Item=>{
            if node.selected {c.rounded(r,st.item_corner,p.selected);}
            let a=r.x+18;
            let dir=if let Action::Select(id)=node.action{s.w.docs().get(id).is_ok_and(|i|i.directory)}else{false};
            if dir {
                c.rounded(Rect::new(a-10,y-7,10,8),2,p.accent);
                c.rounded(Rect::new(a-10,y-5,20,13),2,p.accent);
            }else{
                c.rounded(Rect::new(a-7,y-9,14,18),3,p.accent);
                for i in [-4,0,4]{c.fill(Rect::new(a-4,y+i,8,1),p.on_accent);}
            }
            let restore=matches!(node.action,Action::Restore(_));
            filename(c,Rect::new(r.x+38,r.y,r.w-if restore{116}else{44},r.h),name,st.body,ink);
            if restore{c.label(Rect::new(r.right()-78,r.y,78,r.h),"Restore",st.label,accent,true);}
        }
        Look::Output=>{
            let text=if name.is_empty(){"Type help for file commands."}else{name};
            c.clip(r,|c|for (i,line) in Rows::new(text,0,r,st.body).enumerate(){
                c.text(r.x,r.y+i as i32*st.body.line(),&text[line],st.body,ink);
            });
        }
        Look::Command|Look::TextField=>{
            c.rounded(r.inset(1,3),8,p.pane);
            let area=r.inset(10,4);
            c.clip(area,|c|{
                let mut start=area.x;
                let width=st.body.measure(name)+3;
                let line=y-st.body.height()/2;
                if cell.look==Look::Command && width+st.body.measure("> ")<=area.w{
                    start=c.text(start,line,"> ",st.body,accent);
                }
                let mut tail=name;
                if width>area.w{
                    start=c.text(start,line,"…",st.body,muted);
                    let mut remaining=width;
                    while remaining>area.right()-start && !tail.is_empty(){
                        let n=super::editor::cluster_len(tail);
                        remaining-=st.body.measure(&tail[..n]);
                        tail=&tail[n..];
                    }
                }
                let end=c.text(start,line,tail,st.body,ink);
                c.fill(Rect::new(end+1,line,2,st.body.height()+1),accent);
            });
        }
        Look::Hint=>c.label(r,name,st.meta,if s.w.field.as_str().is_empty(){p.muted}else{p.warning},false),
        Look::Key=>s.w.keys.draw_key(c,node,st),
        Look::Dialog=>{
            c.shade(s.g.screen,0,108,|_,_|0x0b1626);
            c.rounded(r,st.corner,p.paper);
            c.label(Rect::new(r.x+16,r.y+3,r.w-32,34),name,st.label,ink,false);
        }
        Look::Paper=>(),
    }
}

pub fn render(w:&Workspace<'_>,pixels:&mut[u32],cache:&mut Cache,damage:Rect)->bool{
    let scene=Scene::new(w);
    let screen=scene.g.screen;
    let Some(mut c)=Canvas::new(pixels,screen.w as u16,screen.h as u16,cache)else{return false;};
    compose(w,scene,&mut c,damage);
    true
}

/// Use physical glyph masks without altering layout, input or hit testing.
pub fn physical(w:&Workspace<'_>,pixels:&mut[u32],cache:&mut Cache,damage:Rect)->bool{
    let Some(mut c)=Canvas::physical(pixels,w.seat.active(),cache)else{return false;};
    let scene=Scene::new(w);
    if c.limit()!=scene.g.screen{return false;}
    compose(w,scene,&mut c,damage);
    true
}

fn compose(w:&Workspace<'_>,scene:Scene<'_,'_>,c:&mut Canvas<'_>,damage:Rect){
    c.clip(damage,|c|{
        base(c,&scene);
        scene.visit(|cell|{
            let focused=cell.interactive()&&w.focus==Focus::Control(cell.node.action);
            draw(c,&scene,cell,focused);
        });
        if w.save_error.is_some() && matches!(w.app(),App::Files|App::Terminal|App::Settings) && w.dialog.is_none(){
            let r=scene.g.body;
            let alert=Rect::new(r.x,r.bottom()-34,r.w,32);
            c.rounded(alert,9,scene.style.color.warning);
            c.label(alert,"Storage error · Unsaved",scene.style.label,scene.style.color.paper,true);
        }
        if let Some(p)=w.cursor {art::cursor(c,p.x.into(),p.y.into());}
    });
}

/// A delivered status for the current document. Uses the same semantic
/// surface and style tokens as Notes and never draws into the system dock.
pub fn delivery(w:&Workspace<'_>,pixels:&mut[u32],cache:&mut Cache,body:&str)->bool{
    let scene=Scene::new(w);
    let g=scene.g;
    let st=scene.style;
    let p=st.color;
    let Some(mut c)=Canvas::physical(pixels,w.seat.active(),cache)else{return false;};
    if c.limit()!=g.screen{return false;}
    let r=g.footer;
    if r.w<72||r.h<40{return false;}
    c.fill(r,p.paper);
    let banner=r.inset(st.gap,2);
    c.rounded(banner,st.item_corner,p.accent);
    let x=banner.x+22;
    let y=banner.center().1;
    c.disc(x,y,10,p.on_accent);
    c.path((x,y),&[(-5,0),(-1,4),(5,-4)],2,p.accent);
    c.label(Rect::new(x+20,banner.y,banner.w-48,banner.h),body,st.label,p.on_accent,false);
    true
}
