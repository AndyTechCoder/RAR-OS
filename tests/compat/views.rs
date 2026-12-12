//! Native viewer regression tests compiled with the SDK only.
#![cfg_attr(not(test), no_std)]
#![forbid(unsafe_code)]
#[path = "../../services/adaptive/appview.rs"]
pub mod appview;
#[path = "../../sdk/compat/mod.rs"]
pub mod contract;
#[path = "../../services/adaptive/drawer.rs"]
pub mod drawer;
#[allow(unused_attributes)]
#[path = "../../services/adaptive/lib.rs"]
pub mod services;
#[path = "../../services/adaptive/surface.rs"]
pub mod surface;

#[cfg(test)]
mod tests {
    use super::{
        appview::{Content, draw},
        contract::{
            bridge::Route,
            protocol::{Action, Command, Item, SCREEN_BYTES, State},
            types::Text,
            view::{Input, Node, Phase, Role, Surface},
        },
        services::{
            font::Cache,
            ui::{Preferences, Rect, Theme},
        },
        surface::{Hit, Layout, Window},
    };
    #[test]
    fn wraps_location_and_long_clusters_before_taking_a_hit() {
        use super::services::font::Face;
        use super::surface::wrapped;
        let face = Face::regular(16);
        let status = "Approximate location available";
        let lines: Vec<_> = wrapped(status, face, 284).collect();
        assert_eq!(lines, ["Approximate location", "available"]);
        let value = "a\u{301}b\u{302}c";
        assert_eq!(
            wrapped(value, face, 2).collect::<Vec<_>>(),
            ["a\u{301}", "b\u{302}", "c"]
        );
        assert_eq!(
            wrapped("abc\ndef", face, 200).collect::<Vec<_>>(),
            ["abc", "def"]
        );
        let mut s = Surface::EMPTY;
        s.phase = Phase::Foreground;
        s.epoch = 1;
        s.invocation = 1;
        s.title = Text::new("Status").unwrap();
        s.add(Node {
            id: 1,
            role: Role::Button,
            clickable: true,
            text: Text::new(status).unwrap(),
            ..Node::EMPTY
        })
        .unwrap();
        let w = Window::new(320, 480, Preferences::STANDARD, Item::Trail, Route::Direct).unwrap();
        let l = Layout::new(w, &s, 0, true).unwrap();
        let row = l.find(1).unwrap();
        assert!(row.area.h >= row.face.line() * 2);
        assert!(matches!(
            l.hit(row.area.x + 5, row.area.bottom() - 3),
            Some(Hit::Control(_))
        ));
    }
    #[test]
    fn a_listening_edit_field_receives_activation_in_both_presentations() {
        for route in [Route::Adapted, Route::Direct] {
            for clickable in [false, true] {
                let mut s = Surface::EMPTY;
                s.phase = Phase::Foreground;
                s.epoch = 19;
                s.invocation = 7;
                s.title = Text::new("Clickable").unwrap();
                s.add(Node {
                    id: 1,
                    role: Role::Edit,
                    clickable,
                    ..Node::EMPTY
                })
                .unwrap();
                let w = Window::new(320, 480, Preferences::STANDARD, Item::Card, route).unwrap();
                let l = Layout::new(w, &s, 0, true).unwrap();
                let (x, y) = l.find(1).unwrap().area.center();
                let expected = if clickable {
                    Input::Activate(1)
                } else {
                    Input::Focus(1)
                };
                assert_eq!(l.hit(x, y), Some(Hit::Control(l.command(expected))));
            }
        }
    }
    #[test]
    fn original_content_width_drives_hits_and_adapted_layout_preserves_targets() {
        use super::contract::view::Extent;
        for (width, height) in [(320, 480), (640, 480), (256, 384), (512, 384)] {
            for route in [Route::Direct, Route::Adapted] {
                let mut s = Surface::EMPTY;
                s.phase = Phase::Foreground;
                s.epoch = 8;
                s.invocation = 4;
                s.title = Text::new("Sizes").unwrap();
                s.add(Node {
                    id: 1,
                    role: Role::Column,
                    height: Extent::Fill,
                    ..Node::EMPTY
                })
                .unwrap();
                s.add(Node {
                    id: 2,
                    parent: 1,
                    role: Role::Button,
                    clickable: true,
                    width: Extent::Wrap,
                    text: Text::new("Hi").unwrap(),
                    ..Node::EMPTY
                })
                .unwrap();
                s.add(Node {
                    id: 3,
                    parent: 1,
                    role: Role::Edit,
                    width: Extent::Wrap,
                    hint: Text::new("Your name").unwrap(),
                    ..Node::EMPTY
                })
                .unwrap();
                let w =
                    Window::new(width, height, Preferences::STANDARD, Item::Trail, route).unwrap();
                let l = Layout::new(w, &s, 0, true).unwrap();
                let root = l.find(1).unwrap().area;
                let button = l.find(2).unwrap().area;
                let field = l.find(3).unwrap().area;
                assert!(button.w >= 44 && field.w >= 44 && button.h >= 44 && field.h >= 44);
                assert_eq!(root.w, w.viewport.w);
                assert_eq!(
                    l.hit(button.x + 10, button.y + 10),
                    Some(Hit::Control(l.command(Input::Activate(2))))
                );
                if route.original() {
                    assert_eq!(root.h, w.viewport.h);
                    assert!(field.w > button.w && field.w < root.w);
                    assert_eq!(l.hit(button.right() + 2, button.y + 10), None);
                } else {
                    assert!(root.h < w.viewport.h);
                    assert_eq!(button.w, root.w);
                    assert_eq!(field.w, root.w);
                }
            }
        }
    }
    fn model() -> Surface {
        let mut s = Surface::EMPTY;
        s.phase = Phase::Foreground;
        s.epoch = 15;
        s.invocation = 7;
        s.title = Text::new("Title").unwrap();
        s.add(Node {
            id: 8,
            role: Role::Column,
            ..Node::EMPTY
        })
        .unwrap();
        for id in 10..=19 {
            s.add(Node {
                id,
                parent: 8,
                role: Role::Button,
                clickable: true,
                enabled: id != 10,
                text: Text::new("Select").unwrap(),
                ..Node::EMPTY
            })
            .unwrap();
        }
        s.select(19).unwrap();
        s
    }
    #[test]
    fn hit_uses_the_clipped_geometry_and_exact_epoch() {
        let s = model();
        for (width, height) in [(256, 384), (320, 480), (512, 384), (640, 480)] {
            for route in [Route::Direct, Route::Adapted] {
                let window =
                    Window::new(width, height, Preferences::STANDARD, Item::Trail, route).unwrap();
                let l = Layout::new(window, &s, i32::MIN, true).unwrap();
                assert!(l.scroll == l.max_scroll && l.scroll > 0);
                let last = l.find(19).unwrap().area;
                assert_eq!(last.clip(window.viewport), last);
                let (x, y) = last.center();
                assert_eq!(
                    l.hit(x, y),
                    Some(Hit::Control(Command {
                        invocation: 7,
                        epoch: 15,
                        action: Action::Event(Input::Activate(19))
                    }))
                );
                let top = Layout::new(window, &s, 0, false).unwrap();
                assert_ne!(top.hit(x, y), l.hit(x, y));
                let (x, y) = top.find(10).unwrap().area.center();
                assert_eq!(top.hit(x, y), None);
                for area in [window.header, window.nav] {
                    let (x, y) = area.center();
                    assert!(!matches!(l.hit(x, y), Some(Hit::Control(_))));
                }
                assert_eq!(l.hit(-1, 0), None);
            }
        }
    }
    #[test]
    fn rows_can_wrap_and_hidden_parents_disable_children() {
        let mut s = Surface::EMPTY;
        s.phase = Phase::Foreground;
        s.epoch = 1;
        s.invocation = 1;
        s.title = Text::new("Controls").unwrap();
        s.add(Node {
            id: 1,
            role: Role::Column,
            ..Node::EMPTY
        })
        .unwrap();
        s.add(Node {
            id: 2,
            parent: 1,
            role: Role::Row,
            ..Node::EMPTY
        })
        .unwrap();
        s.add(Node {
            id: 3,
            parent: 1,
            role: Role::Row,
            visible: false,
            ..Node::EMPTY
        })
        .unwrap();
        s.add(Node {
            id: 4,
            parent: 3,
            role: Role::Edit,
            ..Node::EMPTY
        })
        .unwrap();
        for i in 5..=12 {
            s.add(Node {
                id: i,
                parent: 2,
                role: Role::Edit,
                ..Node::EMPTY
            })
            .unwrap();
        }
        let w = Window::new(256, 384, Preferences::STANDARD, Item::Card, Route::Adapted).unwrap();
        let l = Layout::new(w, &s, 0, true).unwrap();
        assert!(l.find(3).is_none() && l.find(4).is_none());
        let a = l.find(5).unwrap().area;
        assert!(a.w >= 44 && a.h >= 44);
        assert!(l.find(12).unwrap().area.y > a.y);
        for id in 5..=12 {
            let cell = l.find(id).unwrap().area;
            for other in 5..id {
                assert!(cell.clip(l.find(other).unwrap().area).empty());
            }
        }
    }
    #[test]
    fn damage_and_full_render_agree_across_themes_and_text_sizes() {
        for (width, height) in [(320, 480), (640, 480), (256, 384)] {
            let s = model();
            for theme in [Theme::Ink, Theme::Paper, Theme::Contrast] {
                let prefs = Preferences {
                    theme,
                    large_text: width == 256,
                    ..Preferences::STANDARD
                };
                let w = Window::new(width, height, prefs, Item::Card, Route::Adapted).unwrap();
                let layout = Layout::new(w, &s, 5, false).unwrap();
                let n = width as usize * height as usize;
                let mut full = vec![u32::MAX; n + 1];
                let mut damaged = full.clone();
                let mut cache = Cache::new();
                assert!(draw(
                    w,
                    Content::Controls(&layout),
                    &mut full,
                    &mut cache,
                    w.screen
                ));
                assert_eq!(full[n], u32::MAX);
                for r in [
                    Rect::new(0, 0, 500, 209),
                    Rect::new(0, 209, 500, 400),
                    Rect::new(500, 0, 140, 480),
                ] {
                    assert!(draw(
                        w,
                        Content::Controls(&layout),
                        &mut damaged,
                        &mut cache,
                        r
                    ));
                }
                assert_eq!(full.iter().zip(damaged).position(|(a, b)| *a != b), None);
            }
        }
    }
    #[test]
    fn graphics_do_not_paint_the_chrome_or_trust_the_x_byte() {
        let mut image = vec![255; SCREEN_BYTES];
        let mut buffer = vec![0; 320 * 480];
        let w = Window::new(320, 480, Preferences::STANDARD, Item::Coast, Route::Direct).unwrap();
        let mut cache = Cache::new();
        assert!(!draw(
            w,
            Content::Bitmap(&image[1..]),
            &mut buffer,
            &mut cache,
            w.screen
        ));
        assert!(buffer.iter().all(|&v| v == 0));
        assert!(draw(
            w,
            Content::Bitmap(&image),
            &mut buffer,
            &mut cache,
            w.screen
        ));
        let first = buffer.clone();
        for x in image.iter_mut().skip(3).step_by(4) {
            *x = 0;
        }
        assert!(draw(
            w,
            Content::Bitmap(&image),
            &mut buffer,
            &mut cache,
            w.screen
        ));
        assert!(first == buffer);
        image.fill(0);
        assert!(draw(
            w,
            Content::Bitmap(&image),
            &mut buffer,
            &mut cache,
            w.screen
        ));
        let dest = w.picture();
        for (index, (a, b)) in first.iter().zip(buffer).enumerate() {
            if dest.contains((index % 320) as i32, (index / 320) as i32) {
                assert_eq!((*a, b), (0xffffff, 0));
            } else {
                assert_eq!(*a, b);
            }
        }
    }
    #[test]
    fn every_large_line_is_visible_with_touch_keys_and_fractional_drag() {
        let prefs = Preferences {
            large_text: true,
            ..Preferences::STANDARD
        };
        let mut w = Window::new(256, 384, prefs, Item::Packing, Route::Direct)
            .unwrap()
            .editing()
            .unwrap();
        let row = w.style.body.line();
        let area = w.content.inset(15, 13);
        assert!((row..row * 2).contains(&(area.h - 52)));
        let mut cache = Cache::new();
        let mut line = |w: Window, output: &[u8]| {
            let mut frame = vec![0; 256 * 384];
            let content = Content::Console {
                state: State::Input,
                stdout: output,
                stderr: b"",
                draft: "",
            };
            assert!(draw(w, content, &mut frame, &mut cache, w.screen));
            let mut first = Vec::new();
            for y in area.y..area.y + row {
                let at = (y * 256 + area.x) as usize;
                first.extend_from_slice(&frame[at..at + area.w as usize]);
            }
            first
        };
        let lines = (0..30).map(|i| format!("Row {i:02}\n")).collect::<Vec<_>>();
        let all = lines.concat();
        let page = |w: Window, earlier| {
            super::appview::console_page(w, State::Input, all.as_bytes(), b"", earlier)
        };
        for item in lines.iter().rev() {
            assert!(line(w, all.as_bytes()) == line(w, item.as_bytes()));
            w.history = page(w, true);
        }
        assert_eq!(w.history, 29 * row);
        for item in &lines {
            assert!(line(w, all.as_bytes()) == line(w, item.as_bytes()));
            w.history = page(w, false);
        }
        assert_eq!(w.history, 0);
        for i in 1..row {
            w.history = 7 * row + i;
            assert_eq!(page(w, true), 8 * row);
            assert_eq!(page(w, false), 7 * row);
        }
    }

    #[test]
    fn scrolling_reveals_hidden_first_line_even_after_worst_case_output() {
        let prefs = Preferences {
            large_text: true,
            ..Preferences::STANDARD
        };
        let mut w = Window::new(256, 384, prefs, Item::Packing, Route::Direct)
            .unwrap()
            .editing()
            .unwrap();
        let mut out = [b'\n'; 2048];
        let err = [b'\n'; 1024];
        out[0] = b'A';
        let limit = super::appview::console_limit(w, State::Input, &out, &err);
        assert!(limit >= 3000 * w.style.body.line());
        let mut cache = Cache::new();
        let mut show = |w: Window, bytes: &[u8]| {
            let mut p = vec![0; 256 * 384];
            let content = Content::Console {
                state: State::Input,
                stdout: bytes,
                stderr: &err,
                draft: "unchanged",
            };
            assert!(draw(w, content, &mut p, &mut cache, w.screen));
            p
        };
        let bottom = show(w, &out);
        w.history = i32::MIN;
        out[0] = b'B';
        assert!(bottom == show(w, &out));
        w.history = i32::MAX;
        let first = show(w, &out);
        w.history = limit;
        assert!(first == show(w, &out));
        out[0] = b'A';
        let other = show(w, &out);
        assert!(first != other);
        for (i, (a, b)) in first.iter().zip(other).enumerate() {
            if a != &b {
                assert!((i / 256) < w.field().y as usize);
                assert!(w.content.contains((i % 256) as i32, (i / 256) as i32));
            }
        }
    }

    #[test]
    fn terminal_escape_bytes_are_inert_and_overflow_is_rejected() {
        let w = Window::new(
            640,
            480,
            Preferences::STANDARD,
            Item::Journal,
            Route::Adapted,
        )
        .unwrap();
        let mut buffer = vec![0; 640 * 480];
        let mut cache = Cache::new();
        let run = |stdout| Content::Console {
            state: State::Input,
            stdout,
            stderr: b"failed\n",
            draft: "ready",
        };
        assert!(draw(
            w,
            run(b"\x1b[31m\xff"),
            &mut buffer,
            &mut cache,
            w.screen
        ));
        let first = buffer.clone();
        assert!(draw(w, run(b"?[31m?"), &mut buffer, &mut cache, w.screen));
        assert!(first == buffer);
        let mut padded = b"\x1b[31m\xff".to_vec();
        padded.extend([b' '; 256]);
        padded.push(b'\n');
        assert!(draw(w, run(&padded), &mut buffer, &mut cache, w.screen));
        assert!(first == buffer);
        assert!(!draw(w, run(&[0; 2049]), &mut buffer, &mut cache, w.screen));
        assert!(first == buffer);
    }
}
