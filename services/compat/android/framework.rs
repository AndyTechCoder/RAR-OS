//! RAR interpretation of the supported public framework contracts.
//! No service authority, device address, palette or button geometry here.
#![forbid(unsafe_code)]
use super::{
    super::{
        Error, Result, Rights, Text,
        view::{Role, legible},
    },
    Activity,
    api::{self, Api, Life},
    heap::{Body, Notification},
    preferences::Value,
};
use core::fmt::Write;

fn check(condition: bool) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(Error::Execute)
    }
}

/// Decode a positive finite IEEE-754 sp value in software, nearest
/// integer. Freestanding kernels do not need an FP context for this.
fn text_size(bits: i32) -> Result<u16> {
    let x = bits as u32;
    if !(0x3f800000..=0x44000000).contains(&x) {
        return Err(Error::Bounds);
    }
    let shift = 150 - (x >> 23);
    let rounded = ((x & 0x7fffff) | 0x800000) + (1 << (shift - 1));
    Ok((rounded >> shift) as u16)
}

impl Activity<'_> {
    pub(super) fn object(&mut self, kind: &str, body: Body) -> Result<i32> {
        let class = self.app.dex.find_type(kind).ok_or(Error::Unsupported)?;
        self.heap.alloc(class, body)
    }
    pub(super) fn receiver(&self, handle: i32) -> Result<()> {
        check(handle == self.screen.main && matches!(self.heap.body(handle)?, Body::Activity))
    }
    fn text_or_empty(&self, handle: i32) -> Result<Text<384>> {
        if handle == 0 {
            Ok(Text::EMPTY)
        } else {
            self.heap.text(handle)
        }
    }
    fn allowed(&mut self, permission: &str) -> Result<i32> {
        let right = match permission {
            "android.permission.POST_NOTIFICATIONS" => Rights::NOTIFY,
            "android.permission.ACCESS_COARSE_LOCATION" => Rights::COARSE,
            "android.permission.ACCESS_FINE_LOCATION" => Rights::PRECISE,
            _ => return Ok(-1),
        };
        Ok(if self.access.allowed(right)? { 0 } else { -1 })
    }
    #[inline(never)]
    pub(super) fn service(&mut self, action: Api, params: &[i32]) -> Result<i32> {
        match (action, params) {
            (Api::Base, &[main]) => {
                check(main == self.screen.main)?;
                self.heap.construct(main, Body::Activity)?;
            }
            (Api::Life(event), [main, ..]) => {
                self.receiver(*main)?;
                check(self.event == Some(event) && !self.called_super)?;
                self.called_super = true;
                if event == Life::Back {
                    self.request_finish()?;
                }
            }
            (Api::Finish, &[main]) => {
                self.receiver(main)?;
                self.request_finish()?;
            }
            (
                Api::Intent
                | Api::LocalIntent
                | Api::ActionIntent
                | Api::Action
                | Api::Mime
                | Api::Chooser
                | Api::Send
                | Api::Open
                | Api::GetIntent
                | Api::GetExtra
                | Api::PutExtra
                | Api::SetResult,
                _,
            ) => return self.intent_service(action, params),
            (Api::Content, &[main, node]) => {
                self.receiver(main)?;
                self.heap.valid_root(node)?;
                self.screen.root = node;
                self.screen.layout = None;
            }
            (Api::Inflate, &[main, id]) => {
                self.receiver(main)?;
                self.inflate(id as u32)?;
            }
            (Api::FindView, &[main, id]) => {
                self.receiver(main)?;
                return self.heap.lookup(self.screen.root, id);
            }
            (Api::ResourceString, &[main, id]) => {
                self.receiver(main)?;
                return self.string(self.resource(id as u32)?, false);
            }
            (Api::ResourceText, &[view, id]) => {
                let text = self.resource(id as u32)?;
                let w = self.heap.view(view)?;
                w.node.text = text;
                w.bind_text = false;
            }
            (Api::Preferences, &[main, mode]) => {
                self.receiver(main)?;
                if mode != 0 {
                    return Err(Error::Denied);
                }
                return self.object(api::PREF, Body::Preferences);
            }
            (Api::Request, &[main, names, code]) => self.request_location(main, names, code)?,
            (Api::Concat, &[left, right]) => {
                let mut text = self.heap.text(left)?;
                let suffix = self.heap.text(right)?;
                if suffix.is_empty() {
                    return Ok(left);
                }
                text.push(suffix.as_str())?;
                return self.string(text, false);
            }
            (Api::StringEquals, &[left, right]) => {
                let Body::Text(text, _) = self.heap.body(left)? else {
                    return Err(Error::Execute);
                };
                return Ok(i32::from(
                    right != 0
                        && matches!(self.heap.body(right)?, Body::Text(other, _) if text == other),
                ));
            }
            (Api::Permission, &[main, key]) => {
                self.receiver(main)?;
                return self.allowed(self.heap.text(key)?.as_str());
            }
            (Api::Service, &[main, key]) => {
                self.receiver(main)?;
                return match self.heap.text(key)?.as_str() {
                    "location" => self.object(api::LOCATOR, Body::Locator),
                    "notification" => self.object(api::NOTIFY, Body::Manager),
                    _ => Ok(0),
                };
            }
            (Api::CreateView, &[obj, context]) => {
                self.receiver(context)?;
                let role = match self.app.dex.ty(self.heap.ty(obj)?)? {
                    api::TEXT => Role::Label,
                    api::BUTTON => Role::Button,
                    api::EDIT => Role::Edit,
                    api::COLUMN => Role::Row,
                    _ => return Err(Error::Execute),
                };
                self.heap.create_view(obj, role)?;
            }
            (Api::HorizontalProgress, &[obj, context, attrs, style]) => {
                self.receiver(context)?;
                if attrs != 0 || style != 0x01010078 {
                    return Err(Error::Unsupported);
                }
                self.heap.create_view(obj, Role::Progress)?;
            }
            (Api::Orientation, &[parent, orientation]) => {
                let group = self.heap.view(parent)?;
                group.bind_group = false;
                group.node.role = match orientation {
                    0 => Role::Row,
                    1 => Role::Column,
                    _ => return Err(Error::Execute),
                };
            }
            (Api::Append, &[parent, child]) => self.heap.attach(parent, child, self.screen.root)?,
            (Api::SetText, &[view, value]) => {
                let text = self.text_or_empty(value)?;
                let w = self.heap.view(view)?;
                w.node.text = text;
                w.bind_text = false;
            }
            (Api::GetText, &[view]) => {
                let w = self.heap.widget(view)?;
                if w.node.role == Role::Edit
                    && self.app.dex.find_type("Landroid/text/Editable;").is_some()
                {
                    return self.object("Landroid/text/Editable;", Body::Editable(view));
                }
                return self.string(w.node.text, false);
            }
            (Api::Hint, &[view, value]) => {
                let hint = Text::new(self.text_or_empty(value)?.as_str())?;
                let w = self.heap.view(view)?;
                w.node.hint = hint;
                w.bind_hint = false;
            }
            (Api::TextSize, &[view, bits]) => self.heap.view(view)?.node.size = text_size(bits)?,
            (Api::Listener, &[view, receiver]) => {
                check(receiver == 0 || receiver == self.screen.main)?;
                self.heap.view(view)?.listener = receiver;
            }
            (Api::Enable, &[view, enabled]) => {
                check(matches!(enabled, 0 | 1))?;
                self.heap.view(view)?.node.enabled = enabled == 1;
            }
            (Api::Enabled, &[view]) => return Ok(self.heap.widget(view)?.node.enabled.into()),
            (Api::Visible, &[view, visibility]) => {
                check(matches!(visibility, 0 | 4 | 8))?;
                let w = self.heap.view(view)?;
                w.node.visible = visibility == 0;
                w.visibility = visibility;
            }
            (Api::Visibility, &[view]) => return Ok(self.heap.widget(view)?.visibility),
            (Api::SetId, &[view, n]) => self.heap.view(view)?.id = n,
            (Api::GetId, &[view]) => return Ok(self.heap.widget(view)?.id),
            (Api::SetMax, &[view, n]) => {
                let node = &mut self.heap.view(view)?.node;
                if node.role != Role::Busy {
                    node.maximum = n.max(0) as u32;
                    node.value = node.value.min(node.maximum);
                }
            }
            (Api::SetProgress, &[view, n]) => {
                let node = &mut self.heap.view(view)?.node;
                // A bare XML ProgressBar is indeterminate. The
                // original program may still call setProgress.
                if node.role != Role::Busy {
                    node.value = (n.max(0) as u32).min(node.maximum);
                }
            }
            (Api::IntString, &[v]) => {
                let mut text = Text::EMPTY;
                write!(&mut text, "{v}").map_err(|_| Error::Bounds)?;
                return self.string(text, false);
            }
            (Api::StringLength, &[value]) => {
                return Ok(self.heap.text(value)?.as_str().encode_utf16().count() as i32);
            }
            (Api::AsString, &[value]) => {
                if matches!(self.heap.body(value)?, Body::Text(..)) {
                    return Ok(value);
                }
                return self.string(self.heap.text(value)?, false);
            }
            (Api::Library, &[name]) => {
                let lib = self.app.library.as_ref().ok_or(Error::Execute)?;
                let stem = lib
                    .soname()
                    .and_then(|s| s.strip_prefix("lib"))
                    .and_then(|s| s.strip_suffix(".so"))
                    .ok_or(Error::Execute)?;
                if self.heap.text(name)?.as_str() != stem {
                    return Err(Error::Execute);
                }
                self.library_loaded = true;
            }
            (Api::IntValue | Api::StringValue, &[prefs, key, default]) => {
                check(matches!(self.heap.body(prefs)?, Body::Preferences))?;
                let key = self.heap.text(key)?;
                let stored = self.preferences.get(&mut self.access, key.as_str())?;
                return match (action, stored) {
                    (_, None) => Ok(default),
                    (Api::IntValue, Some(Value::Number(n))) => Ok(n),
                    (Api::StringValue, Some(Value::String(text))) => self.string(text, false),
                    _ => Err(Error::Execute),
                };
            }
            (Api::Edit, &[prefs]) => {
                check(matches!(self.heap.body(prefs)?, Body::Preferences))?;
                return self.object(api::EDITOR, Body::Editor);
            }
            (Api::PutInt | Api::PutString, &[editor, key, v]) => {
                check(matches!(self.heap.body(editor)?, Body::Editor))?;
                let value = if action == Api::PutInt {
                    Value::Number(v)
                } else {
                    Value::String(self.heap.text(v)?)
                };
                self.preferences
                    .put(editor, self.heap.text(key)?.as_str(), value)?;
                return Ok(editor);
            }
            (Api::Commit, &[editor]) => {
                check(matches!(self.heap.body(editor)?, Body::Editor))?;
                return self
                    .preferences
                    .commit(&mut self.access, editor)
                    .map(i32::from);
            }
            (Api::LastLocation, &[locator, provider]) => {
                check(matches!(self.heap.body(locator)?, Body::Locator))?;
                let name = self.heap.text(provider)?;
                let fine = match name.as_str() {
                    "network" => false,
                    "gps" => true,
                    _ => return Ok(0),
                };
                let fix = match self.access.position(fine) {
                    Ok(fix) => fix,
                    Err(Error::Offline) => return Ok(0),
                    Err(e) => return Err(e),
                };
                return self.object(api::FIX, Body::Position(fix, Text::new(name.as_str())?));
            }
            (Api::Accuracy | Api::Provider | Api::Radius, &[location]) => {
                let Body::Position(fix, provider) = self.heap.body(location)? else {
                    return Err(Error::Execute);
                };
                if action == Api::Radius {
                    return super::numeric::accuracy(fix.accuracy_m);
                }
                if action == Api::Accuracy {
                    return Ok(i32::from(fix.accuracy_m > 0));
                }
                return self.string(Text::new(provider.as_str())?, false);
            }
            _ => return self.notifications(action, params),
        }
        Ok(0)
    }

    #[inline(never)]
    fn notifications(&mut self, action: Api, params: &[i32]) -> Result<i32> {
        match (action, params) {
            (Api::CreateChannel, &[obj, key, title, importance]) => {
                let id = self.heap.text(key)?;
                let description = self.heap.text(title)?;
                check(
                    !id.is_empty()
                        && legible(id.as_str())
                        && !description.as_str().trim().is_empty()
                        && legible(description.as_str())
                        && (0..=5).contains(&importance),
                )?;
                self.heap
                    .construct(obj, Body::Channel(Text::new(id.as_str())?, importance))?;
            }
            (Api::RegisterChannel, &[manager, channel]) => {
                check(matches!(self.heap.body(manager)?, Body::Manager))?;
                let Body::Channel(id, importance) = self.heap.body(channel)? else {
                    return Err(Error::Execute);
                };
                // A subsequent call may not increase an existing channel's importance.
                if !self.channels.iter().any(|(key, _)| key == id) {
                    let empty = self
                        .channels
                        .iter_mut()
                        .find(|(key, _)| key.is_empty())
                        .ok_or(Error::Budget)?;
                    *empty = (*id, *importance);
                }
            }
            (Api::CreateBuilder, &[obj, main, key]) => {
                self.receiver(main)?;
                let channel = Text::new(self.heap.text(key)?.as_str())?;
                check(!channel.is_empty())?;
                self.heap.construct(
                    obj,
                    Body::Builder(Notification {
                        channel,
                        title: Text::EMPTY,
                        body: Text::EMPTY,
                        icon: 0,
                    }),
                )?;
            }
            (Api::Icon | Api::Title | Api::Body, &[builder, n]) => {
                let text = if action == Api::Icon {
                    Text::EMPTY
                } else {
                    self.heap.text(n)?
                };
                let Body::Builder(draft) = self.heap.edit(builder)? else {
                    return Err(Error::Execute);
                };
                match action {
                    Api::Icon => draft.icon = n,
                    Api::Title => draft.title = Text::new(text.as_str())?,
                    _ => draft.body = Text::new(text.as_str())?,
                }
                return Ok(builder);
            }
            (Api::Build, &[builder]) => {
                let Body::Builder(draft) = self.heap.body(builder)? else {
                    return Err(Error::Execute);
                };
                check(
                    draft.icon > 0
                        && !draft.title.as_str().trim().is_empty()
                        && legible(draft.title.as_str())
                        && legible(draft.body.as_str()),
                )?;
                return self.object(api::NOTICE, Body::Notice(*draft));
            }
            (Api::Publish, &[manager, id, notification]) => {
                check(matches!(self.heap.body(manager)?, Body::Manager))?;
                let Body::Notice(notice) = self.heap.body(notification)? else {
                    return Err(Error::Execute);
                };
                let (_, level) = self
                    .channels
                    .iter()
                    .find(|(key, _)| *key == notice.channel)
                    .ok_or(Error::Execute)?;
                if *level != 0 {
                    self.access
                        .notify(id as u32, notice.title.as_str(), notice.body.as_str())?;
                }
            }
            _ => return Err(Error::InvalidCode),
        }
        Ok(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sp_is_checked_without_a_floating_point_context() {
        for (n, v) in [(1.0f32, 1), (1.5, 2), (17.2, 17), (42.0, 42), (512.0, 512)] {
            assert_eq!(text_size(n.to_bits() as i32), Ok(v));
        }
        for n in [0.0f32, -1.0, 512.1, f32::NAN, f32::INFINITY] {
            assert_eq!(text_size(n.to_bits() as i32), Err(Error::Bounds));
        }
    }
}
