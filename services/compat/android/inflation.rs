//! Install a complete private content tree, then retain object identity
//! when only the trusted viewport changes. No callbacks run during reflow.
#![forbid(unsafe_code)]
use super::{
    super::{
        Error, Result, Text,
        dex::File,
        resources::{Bundle, Value, Widget},
        view::{CONTROLS, Orientation, Role},
    },
    Activity, api,
    heap::{Body, Heap},
    navigation::Instance,
};

#[derive(Clone, Copy)]
pub(super) struct Tree {
    resource: u32,
    handles: [i32; CONTROLS],
    count: usize,
}

// Some layout-only classes need not have an entry in type_ids. The
// verifier can ask about only declared targets, so use the most specific
// represented ancestor. Never infer a subclass from its parent.
fn class(dex: &File<'_>, role: Role) -> Result<u16> {
    let candidates: &[&str] = match role {
        Role::Column | Role::Row => &[api::COLUMN, api::VIEW, api::OBJECT],
        Role::Label => &[api::TEXT, api::VIEW, api::OBJECT],
        Role::Button => &[api::BUTTON, api::TEXT, api::VIEW, api::OBJECT],
        Role::Edit => &[api::EDIT, api::TEXT, api::VIEW, api::OBJECT],
        Role::Progress | Role::Busy => &[api::METER, api::VIEW, api::OBJECT],
    };
    candidates
        .iter()
        .find_map(|name| dex.find_type(name))
        .ok_or(Error::Unsupported)
}
impl Bundle {
    pub(super) fn link(&self, dex: &File<'_>) -> Result<()> {
        for layout in self.variants() {
            for w in layout.widgets() {
                class(dex, w.role)?;
            }
        }
        Ok(())
    }
}

fn populate(
    heap: &mut Heap,
    bundle: &Bundle,
    land: bool,
    handle: i32,
    spec: &Widget,
    fresh: bool,
) -> Result<()> {
    let view = heap.view(handle)?;
    if fresh {
        view.id = spec.id;
        view.bind_text = true;
        view.bind_hint = true;
        view.bind_group = true;
    }
    view.node.width = spec.width;
    view.node.height = spec.height;
    if view.bind_text {
        view.node.text = Text::new(bundle.resolve(spec.text, land)?)?;
    }
    if view.bind_hint {
        view.node.hint = Text::new(bundle.resolve(spec.hint, land)?)?;
    }
    if view.bind_group && view.node.group() {
        view.node.role = spec.role;
    }
    Ok(())
}

fn update_tree(instance: &Instance, heap: &mut Heap, bundle: &Bundle, land: bool) -> Result<()> {
    let Some(tree) = instance.layout else {
        return Ok(());
    };
    let items = bundle.layout(tree.resource, land)?.widgets();
    if instance.root != tree.handles[0] || tree.count != items.len() {
        return Err(Error::State);
    }
    for (i, spec) in items.iter().enumerate() {
        populate(heap, bundle, land, tree.handles[i], spec, false)?;
    }
    Ok(())
}

impl Activity<'_> {
    pub(super) fn resource(&self, id: u32) -> Result<Text<384>> {
        let bundle = self.app.resources().ok_or(Error::Execute)?;
        Text::new(bundle.resolve(
            Value::String(id),
            self.orientation == Orientation::Landscape,
        )?)
    }
    pub(super) fn inflate(&mut self, resource: u32) -> Result<()> {
        let bundle = self.app.resources().ok_or(Error::Execute)?;
        let land = self.orientation == Orientation::Landscape;
        let specs = bundle.layout(resource, land)?.widgets();
        let mut tree = Tree {
            resource,
            handles: [0; CONTROLS],
            count: specs.len(),
        };
        // At most twelve lookups and twelve allocations. A failure
        // disposes the entire invocation before publishing anything.
        for (i, spec) in specs.iter().enumerate() {
            let handle = self
                .heap
                .alloc(class(&self.app.dex, spec.role)?, Body::Pending)?;
            self.heap.create_view(handle, spec.role)?;
            populate(&mut self.heap, bundle, land, handle, spec, true)?;
            if i > 0 {
                self.heap
                    .attach(tree.handles[0], handle, self.screen.root)?;
            }
            tree.handles[i] = handle;
        }
        self.heap.valid_root(tree.handles[0])?;
        self.screen.root = tree.handles[0];
        self.screen.layout = Some(tree);
        Ok(())
    }
    pub(super) fn reflow(&mut self, to: Orientation) -> Result<()> {
        if self.orientation == to {
            return Ok(());
        }
        let land = to == Orientation::Landscape;
        if let Some(bundle) = self.app.resources() {
            update_tree(&self.screen, &mut self.heap, bundle, land)?;
            if let Some(other) = self.nav.other.as_ref() {
                update_tree(other, &mut self.heap, bundle, land)?;
            }
        }
        self.orientation = to;
        Ok(())
    }
}
