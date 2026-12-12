//! Every reference is a generation-specific object number, never an
//! address or service handle. Reclaim only between complete callbacks.
#![forbid(unsafe_code)]
use super::super::{
    Error, Result, Text,
    bridge::Fix,
    dex::File,
    view::{CONTROLS, Node, Role, Surface},
};
use super::navigation::Instance;

const OBJECTS: usize = 80;
#[derive(Clone, Copy)]
pub struct Widget {
    pub node: Node,
    pub listener: i32,
    pub id: i32,
    pub visibility: i32,
    pub bind_text: bool,
    pub bind_hint: bool,
    pub bind_group: bool,
    parent: i32,
    ordinal: usize,
    children: usize,
}
#[derive(Clone, Copy)]
pub struct Notification {
    pub channel: Text<64>,
    pub title: Text<64>,
    pub body: Text<192>,
    pub icon: i32,
}
/// A plain message, never a capability. Empty key means no extra.
/// Local targets and results cannot carry external attributes.
#[derive(Clone, Copy)]
pub struct Intent {
    pub target: Option<u16>,
    pub send: bool,
    pub plain: bool,
    pub key: Text<64>,
    pub value: Text<384>,
}
impl Intent {
    pub const EMPTY: Self = Self {
        target: None,
        send: false,
        plain: false,
        key: Text::EMPTY,
        value: Text::EMPTY,
    };
}

#[derive(Clone, Copy)]
pub enum Body {
    Empty,
    Pending,
    Activity,
    Array(super::array::Array),
    Class(u16),
    Intent(Intent),
    Chooser(i32),
    Text(Text<384>, bool),
    Editable(i32),
    View(Widget),
    Preferences,
    Editor,
    Locator,
    Position(Fix, Text<24>),
    Manager,
    Channel(Text<64>, i32),
    Builder(Notification),
    Notice(Notification),
}
#[derive(Clone, Copy)]
struct Object {
    ty: u16,
    handle: i32,
    body: Body,
    mark: bool,
}
impl Object {
    const EMPTY: Self = Self {
        ty: u16::MAX,
        handle: 0,
        body: Body::Empty,
        mark: false,
    };
}

pub struct Heap {
    objects: [Object; OBJECTS],
    sequence: i32,
    controls: u32,
    used: usize,
    peak: usize,
}

impl Heap {
    pub const EMPTY: Self = Self {
        objects: [Object::EMPTY; OBJECTS],
        sequence: 0,
        controls: 0,
        used: 0,
        peak: 0,
    };
    pub fn count(&self) -> usize {
        self.used
    }
    pub fn high(&self) -> usize {
        self.peak
    }
    pub fn allocated(&self) -> usize {
        self.sequence as usize
    }
    pub fn alloc(&mut self, ty: u16, body: Body) -> Result<i32> {
        let Some(i) = self.objects.iter().position(|o| o.handle == 0) else {
            return Err(Error::Budget);
        };
        let reference = self
            .sequence
            .checked_mul(OBJECTS as i32)
            .and_then(|n| n.checked_add(i as i32 + 1))
            .ok_or(Error::Budget)?;
        self.sequence += 1;
        self.objects[i] = Object {
            ty,
            handle: reference,
            body,
            mark: false,
        };
        self.used += 1;
        self.peak = self.peak.max(self.used);
        Ok(reference)
    }
    pub fn class(&mut self, class_type: u16, component: u16) -> Result<i32> {
        for object in &self.objects {
            if matches!(&object.body,Body::Class(ty) if *ty==component) {
                return Ok(object.handle);
            }
        }
        self.alloc(class_type, Body::Class(component))
    }
    pub fn string(&mut self, ty: u16, value: Text<384>, literal: bool) -> Result<i32> {
        if literal {
            for object in &self.objects {
                if matches!(&object.body,Body::Text(v,true) if *v==value) {
                    return Ok(object.handle);
                }
            }
        }
        self.alloc(ty, Body::Text(value, literal))
    }
    fn index(&self, id: i32) -> Result<usize> {
        if id <= 0 {
            return Err(Error::Execute);
        }
        let index = (id as usize - 1) % OBJECTS;
        if self.objects[index].handle != id {
            return Err(Error::Execute);
        }
        Ok(index)
    }
    pub fn live(&self, id: i32) -> bool {
        self.index(id).is_ok()
    }
    pub fn ty(&self, id: i32) -> Result<u16> {
        Ok(self.objects[self.index(id)?].ty)
    }
    pub fn body(&self, id: i32) -> Result<&Body> {
        Ok(&self.objects[self.index(id)?].body)
    }
    pub fn edit(&mut self, id: i32) -> Result<&mut Body> {
        let index = self.index(id)?;
        Ok(&mut self.objects[index].body)
    }
    pub fn construct(&mut self, id: i32, body: Body) -> Result<()> {
        let slot = self.edit(id)?;
        if !matches!(slot, Body::Pending) {
            return Err(Error::Execute);
        }
        *slot = body;
        Ok(())
    }
    pub fn text(&self, id: i32) -> Result<Text<384>> {
        match self.body(id)? {
            Body::Text(v, _) => Ok(*v),
            Body::Editable(owner) => Ok(self.widget(*owner)?.node.text),
            _ => Err(Error::Execute),
        }
    }
    pub fn widget(&self, id: i32) -> Result<&Widget> {
        match self.body(id)? {
            Body::View(w) => Ok(w),
            _ => Err(Error::Execute),
        }
    }
    pub fn view(&mut self, id: i32) -> Result<&mut Widget> {
        match self.edit(id)? {
            Body::View(w) => Ok(w),
            _ => Err(Error::Execute),
        }
    }
    pub fn control(&self, action: u32) -> Result<i32> {
        self.objects
            .iter()
            .find(|o| matches!(&o.body,Body::View(w) if w.node.id==action))
            .map(|o| o.handle)
            .ok_or(Error::Stale)
    }
    pub fn create_view(&mut self, id: i32, role: Role) -> Result<()> {
        let control = self.controls.checked_add(1).ok_or(Error::Budget)?;
        let maximum = if role == Role::Progress { 100 } else { 0 };
        let node = Node {
            id: control,
            role,
            maximum,
            ..Node::EMPTY
        };
        self.construct(
            id,
            Body::View(Widget {
                node,
                parent: 0,
                id: -1,
                visibility: 0,
                bind_text: false,
                bind_hint: false,
                bind_group: false,
                listener: 0,
                ordinal: 0,
                children: 0,
            }),
        )?;
        self.controls = control;
        Ok(())
    }
    pub fn attach(&mut self, parent: i32, child: i32, root: i32) -> Result<()> {
        if child == root || self.widget(child)?.parent != 0 || !self.widget(parent)?.node.group() {
            return Err(Error::Execute);
        }
        let mut ancestor = parent;
        while ancestor != 0 {
            if ancestor == child {
                return Err(Error::Execute);
            }
            ancestor = self.widget(ancestor)?.parent;
        }
        let group = self.view(parent)?;
        let position = group.children;
        if position >= CONTROLS - 1 {
            return Err(Error::Budget);
        }
        group.children += 1;
        let w = self.view(child)?;
        w.parent = parent;
        w.ordinal = position;
        Ok(())
    }
    // Preorder within this content root only. The object table can
    // contain other activities and detached trees with identical IDs.
    pub fn lookup(&self, root: i32, id: i32) -> Result<i32> {
        if root == 0 || id < 0 {
            return Ok(0);
        }
        self.valid_root(root)?;
        let mut stack = [0; CONTROLS];
        stack[0] = root;
        let (mut len, mut seen) = (1, 1);
        while len != 0 {
            len -= 1;
            let parent = stack[len];
            let entry = self.widget(parent)?;
            if entry.id == id {
                return Ok(parent);
            }
            if entry.children > CONTROLS - seen {
                return Err(Error::Budget);
            }
            seen += entry.children;
            for order in (0..entry.children).rev() {
                let found=self.objects.iter().find(|o|
                    matches!(&o.body, Body::View(v) if v.parent==parent && v.ordinal==order))
                    .ok_or(Error::State)?;
                stack[len] = found.handle;
                len += 1;
            }
        }
        Ok(0)
    }
    pub fn valid_root(&self, root: i32) -> Result<()> {
        if self.widget(root)?.parent != 0 {
            Err(Error::Execute)
        } else {
            Ok(())
        }
    }
    pub fn describe(&self, root: i32, model: &mut Surface) -> Result<()> {
        self.valid_root(root)?;
        let mut queue = [(0, 0); CONTROLS];
        queue[0] = (root, 0);
        let (mut read, mut len) = (0, 1);
        while read < len {
            let (at, parent) = queue[read];
            let w = self.widget(at)?;
            let node = Node {
                parent,
                clickable: w.listener != 0,
                ..w.node
            };
            model.add(node)?;
            if w.children > CONTROLS - len {
                return Err(Error::Budget);
            }
            let mut left = w.children;
            if left != 0 {
                for obj in &self.objects {
                    if let Body::View(child) = &obj.body {
                        if child.parent == at {
                            if child.ordinal >= w.children || queue[len + child.ordinal].0 != 0 {
                                return Err(Error::State);
                            }
                            queue[len + child.ordinal] = (obj.handle, node.id);
                            left = left.checked_sub(1).ok_or(Error::State)?;
                        }
                    }
                }
            }
            if left != 0 {
                return Err(Error::State);
            }
            len += w.children;
            read += 1;
        }
        Ok(())
    }
    fn mark(&mut self, id: i32, queue: &mut [i32; OBJECTS], len: &mut usize) -> Result<()> {
        if id == 0 {
            return Ok(());
        }
        let i = self.index(id)?;
        if !self.objects[i].mark {
            self.objects[i].mark = true;
            queue[*len] = id;
            *len += 1;
        }
        Ok(())
    }
    pub fn collect(
        &mut self,
        d: &File<'_>,
        current: &Instance,
        suspended: Option<&Instance>,
    ) -> Result<()> {
        let mut queue = [0; OBJECTS];
        let (mut len, mut read) = (0, 0);
        // Collection takes place only at the end of a callback. Both
        // activities share these eighty slots and the same quota.
        for screen in core::iter::once(current).chain(suspended) {
            self.mark(screen.main, &mut queue, &mut len)?;
            self.mark(screen.root, &mut queue, &mut len)?;
            self.mark(screen.intent, &mut queue, &mut len)?;
            for (i, f) in d.fields().iter().enumerate() {
                if f.owner == screen.link.class && d.ty(f.kind)?.starts_with(['L', '[']) {
                    self.mark(screen.fields[i], &mut queue, &mut len)?;
                }
            }
        }
        while read < len {
            let id = queue[read];
            match self.body(id)? {
                Body::Array(a) => {
                    let a = *a;
                    for &child in a.roots() {
                        self.mark(child, &mut queue, &mut len)?;
                    }
                }
                Body::Editable(view) | Body::Chooser(view) => {
                    let child = *view;
                    self.mark(child, &mut queue, &mut len)?;
                }
                Body::View(w) => {
                    let (parent, listener, children) = (w.parent, w.listener, w.children);
                    self.mark(parent, &mut queue, &mut len)?;
                    self.mark(listener, &mut queue, &mut len)?;
                    if children > 0 {
                        for i in 0..self.objects.len() {
                            if matches!(&self.objects[i].body,Body::View(child) if child.parent==id)
                            {
                                self.mark(self.objects[i].handle, &mut queue, &mut len)?;
                            }
                        }
                    }
                }
                _ => (),
            }
            read += 1;
        }
        for slot in &mut self.objects {
            if slot.handle != 0 && !slot.mark {
                *slot = Object::EMPTY;
                self.used -= 1;
            }
            slot.mark = false;
        }
        Ok(())
    }
    pub fn clear(&mut self) {
        self.objects.fill(Object::EMPTY);
        self.used = 0;
        core::hint::black_box(&self.objects);
    }
}
