use crate::state::{CloseIntent, State};
use rune::{App, AppSpec, Env, Key, KeyEvent, Mods, Runtime};
use std::time::{Duration, Instant};

fn runtime(size: (f32, f32)) -> Runtime<State> {
    App::new(AppSpec {
        init: State::default,
        ..crate::spec()
    })
    .titlebar(rune::Titlebar::new(44.0))
    .on_key_capture(State::key)
    .on_close_request(State::close_window)
    .headless_runtime(size, Env::new(true, 1.0))
}

#[test]
fn titlebar_keeps_menus_clear_of_caption_controls_and_preserves_palette_shortcut() {
    for size in [(760.0, 560.0), (1320.0, 850.0)] {
        let mut rt = runtime(size);
        rt.frame(0.0);
        assert!(rt.find("command-palette").is_none());
        assert!(rt.find("rune-caption-close").is_some());
        let (theme_x, _) = rt.find("theme-toggle").unwrap();
        let (minimize_x, _) = rt.find("rune-caption-minimize").unwrap();
        assert!(
            theme_x + 30.0 <= minimize_x,
            "toolbar overlaps window controls"
        );
        click(&mut rt, "menu-File-trigger", 1.0);
        assert!(rt.find("command-open").is_some());
        rt.state.menu = None;
        command(&mut rt, 'p', 2.0);
        assert!(rt.state.palette);
        assert!(rt.find("palette-input").is_some());
    }
}

#[test]
fn table_dialog_inserts_accessible_source_as_one_undoable_edit_in_all_editing_views() {
    use crate::{insertion::Kind, preview::Mode};
    for mode in [Mode::Code, Mode::Design, Mode::Split] {
        let mut rt = runtime((1320.0, 850.0));
        let source = "<!doctype html><!--keep--><html><head><title>Keep</title></head><body><p>Before</p></body></html>";
        rt.state.add("index.html".into(), source.into(), None);
        rt.state.preview.mode = mode;
        rt.state.poll_preview(0.0, &mut rune::Tx::default());
        rt.frame(0.0);
        click(&mut rt, "insert-table", 1.0);
        assert!(rt.state.insertion.is_open());
        assert!(rt.state.insertion.kind == Kind::Table);
        assert_eq!(rt.state.docs[0].edit.text, source);
        click(&mut rt, "table-grid-4-3", 2.0);
        click(&mut rt, "table-header-column", 3.0);
        rt.state.insertion.third = rune::TextEdit::new("Coast & <tide>");
        click(&mut rt, "insert-confirm", 4.0);
        assert!(!rt.state.insertion.is_open());
        let inserted = &rt.state.docs[0].edit.text;
        assert_eq!(inserted.matches("<tr>").count(), 4);
        assert_eq!(inserted.matches("scope=\"col\"").count(), 3);
        assert_eq!(inserted.matches("scope=\"row\"").count(), 3);
        assert!(inserted.contains("<caption>Coast &amp; &lt;tide&gt;</caption>"));
        assert!(
            inserted
                .contains("<!--keep--><html><head><title>Keep</title></head><body><p>Before</p>")
        );
        rt.state.docs[0].edit.undo();
        assert_eq!(rt.state.docs[0].edit.text, source);
    }
}

#[test]
fn insertion_modal_cancels_rejects_invalid_sizes_and_fences_document_changes() {
    let mut rt = runtime((760.0, 560.0));
    rt.state.create(0);
    rt.frame(0.0);
    let original = rt.state.docs[0].edit.text.clone();
    click(&mut rt, "menu-Insert-trigger", 0.5);
    click(&mut rt, "menu-insert-table", 1.0);
    command(&mut rt, 'n', 1.5);
    assert_eq!(rt.state.docs.len(), 1, "modal allowed workspace shortcuts");
    rt.state.insertion.first = rune::TextEdit::new("10000000");
    click(&mut rt, "insert-confirm", 2.0);
    assert!(rt.state.insertion.error.is_some());
    assert_eq!(rt.state.docs[0].edit.text, original);
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(3.0);
    assert!(!rt.state.insertion.is_open());
    click(&mut rt, "menu-Insert-trigger", 3.5);
    click(&mut rt, "menu-insert-table", 4.0);
    rt.state.docs[0].edit.insert("<!--changed-->");
    let changed = rt.state.docs[0].edit.text.clone();
    click(&mut rt, "insert-confirm", 5.0);
    assert!(
        rt.state
            .insertion
            .error
            .as_ref()
            .unwrap()
            .contains("changed")
    );
    assert_eq!(rt.state.docs[0].edit.text, changed);
    click(&mut rt, "insert-cancel", 6.0);
    assert!(!rt.state.insertion.is_open());
    rt.state.preview.mode = crate::preview::Mode::Live;
    rt.state.insert_item("table", &mut rune::Tx::default());
    assert!(!rt.state.insertion.is_open());
}

#[test]
fn insertion_inputs_submit_links_and_keep_newlines_inside_lists() {
    let mut rt = runtime((1320.0, 850.0));
    rt.state.create(0);
    rt.frame(0.0);
    click(&mut rt, "insert-link", 1.0);
    click(&mut rt, "insert-first", 1.5);
    rt.key(KeyEvent::from(Key::Text("Coast & <tides>".into())));
    rt.frame(2.0);
    click(&mut rt, "insert-second", 2.5);
    rt.key(KeyEvent::from(Key::Text("coast.html".into())));
    rt.key(KeyEvent::from(Key::Enter));
    rt.frame(3.0);
    assert!(!rt.state.insertion.is_open());
    assert!(
        rt.state.docs[0]
            .edit
            .text
            .contains("<a href=\"coast.html\">Coast &amp; &lt;tides&gt;</a>")
    );
    click(&mut rt, "insert-unordered", 4.0);
    click(&mut rt, "insert-first", 4.5);
    rt.key(KeyEvent::from(Key::Text("Coast".into())));
    rt.key(KeyEvent::from(Key::Enter));
    rt.key(KeyEvent::from(Key::Text("Tides".into())));
    rt.frame(5.0);
    assert!(rt.state.insertion.is_open());
    assert_eq!(rt.state.insertion.first.text, "Coast\nTides");
    click(&mut rt, "insert-confirm", 6.0);
    assert!(
        rt.state.docs[0]
            .edit
            .text
            .contains("<ul>\n    <li>Coast</li>\n    <li>Tides</li>\n</ul>")
    );
}

#[test]
fn settings_route_discord_privacy_and_exam_switches_through_native_controls() {
    let mut rt = runtime((1320.0, 850.0));
    rt.frame(0.0);
    click(&mut rt, "menu-Preferences-trigger", 1.0);
    click(&mut rt, "command-settings", 2.0);
    assert!(rt.state.settings);
    assert!(rt.state.session.discord.enabled);
    assert!(!rt.state.session.discord.share_filename);
    click(&mut rt, "setting-filename", 3.0);
    assert!(rt.state.session.discord.share_filename);
    click(&mut rt, "setting-exam", 4.0);
    assert!(rt.state.session.exam_mode);
    assert!(crate::discord::Snapshot::from_state(&rt.state).is_none());
    click(&mut rt, "setting-discord", 5.0);
    click(&mut rt, "setting-filename", 6.0);
    assert!(
        rt.state.session.discord.enabled,
        "exam mode allowed the disabled presence switch"
    );
    assert!(
        !rt.state.session.discord.share_filename,
        "filename permission could not be revoked during exam mode"
    );
    let bytes = serde_json::to_string(&rt.state.session).unwrap();
    let loaded: crate::session::Session = serde_json::from_str(&bytes).unwrap();
    assert!(loaded.exam_mode);
    assert!(!loaded.discord.share_filename);
    rt.key(KeyEvent::from(Key::Escape));
    rt.frame(7.0);
    assert!(!rt.state.settings);
}

#[test]
fn authoring_views_keep_canvas_source_and_tools_accessible_after_resize() {
    for size in [(760.0, 560.0), (1320.0, 850.0), (1600.0, 1000.0)] {
        let mut rt = runtime(size);
        rt.state.create(0);
        rt.frame(0.0);
        for (time, mode) in crate::preview::Mode::ALL.into_iter().enumerate() {
            click(&mut rt, &format!("mode-{}", mode.name()), time as f64 + 1.0);
            assert_eq!(rt.state.preview.mode, mode);
            assert_eq!(
                rt.presented("website-canvas")
                    .is_some_and(|(rect, opacity)| opacity > 0.01
                        && rect[2] > 1.0
                        && rect[3] > 1.0),
                mode != crate::preview::Mode::Code
            );
            assert_eq!(
                rt.presented("source-1")
                    .is_some_and(|(rect, opacity)| opacity > 0.01
                        && rect[2] > 1.0
                        && rect[3] > 1.0),
                matches!(
                    mode,
                    crate::preview::Mode::Code | crate::preview::Mode::Split
                )
            );
            if mode != crate::preview::Mode::Code {
                assert!(rt.find("tools").is_some());
            }
        }
    }
}

#[test]
fn view_switches_retain_editor_path_scroll_selection_and_block_hidden_typing() {
    use crate::{
        commands::{self, Action},
        preview::Mode,
    };
    let mut rt = runtime((1320.0, 850.0));
    let source = format!(
        "<html><body>\n{}</body></html>",
        "<p>Coast 🌊</p>\n".repeat(1000)
    );
    rt.state.add("index.html".into(), source.clone(), None);
    rt.state.docs[0].edit.anchor = 0;
    rt.state.docs[0].edit.focus = 0;
    rt.frame(0.0);
    click(&mut rt, "source-1", 1.0);
    let viewport = rt
        .elements()
        .into_iter()
        .find(|e| e.key.as_deref() == Some("scroll") && e.path.contains("source-1"))
        .unwrap()
        .path;
    rt.update(|_, tx| tx.scroll_to_instant(viewport, 0.0, 400.0));
    rt.frame(0.0);
    rt.settle_all();
    rt.frame(0.0);
    let scroll = |rt: &Runtime<State>| {
        rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some("input") && e.path.contains("source-1"))
            .expect("mounted source field")
    };
    let before = scroll(&rt);
    assert!(
        before.scrolled[1] > 300.0,
        "test did not scroll the source: {:?}",
        rt.elements()
            .into_iter()
            .filter(|e| e.path.contains("source-1")
                && matches!(e.key.as_deref(), Some("scroll" | "input")))
            .map(|e| (e.path, e.rect, e.scroll_axes, e.scrolled, e.text_size))
            .collect::<Vec<_>>()
    );
    let selection = (rt.state.docs[0].edit.anchor, rt.state.docs[0].edit.focus);
    for mode in [Mode::Design, Mode::Live, Mode::Split, Mode::Code] {
        rt.update(|s, tx| commands::execute(s, Action::View(mode), tx));
        rt.frame(0.0);
        rt.settle_all();
        rt.frame(0.0);
        let current = scroll(&rt);
        assert_eq!(current.path, before.path, "editor remounted in {mode:?}");
        assert_eq!(
            current.text_size, before.text_size,
            "unwrapped text reflowed in {mode:?}"
        );
        assert!(
            (current.scrolled[1] - before.scrolled[1]).abs() < 1.0,
            "source scroll changed in {mode:?}"
        );
        assert_eq!(
            (rt.state.docs[0].edit.anchor, rt.state.docs[0].edit.focus),
            selection
        );
        if matches!(mode, Mode::Design | Mode::Live) {
            assert!(
                !rt.elements()
                    .iter()
                    .any(|e| e.path.contains("source-1") && e.focused)
            );
            rt.key(KeyEvent {
                key: Key::Text("must not enter hidden source".into()),
                mods: Mods::default(),
            });
            rt.frame(0.0);
            assert_eq!(rt.state.docs[0].edit.text, source);
        }
    }
    click(&mut rt, "source-1", 2.0);
    rt.key(KeyEvent {
        key: Key::Text(" still editable ".into()),
        mods: Mods::default(),
    });
    rt.frame(0.0);
    assert!(rt.state.docs[0].edit.text.contains(" still editable "));
    command(&mut rt, 'z', 3.0);
    assert_eq!(rt.state.docs[0].edit.text, source);
}

#[test]
fn design_first_document_accepts_keyboard_undo_after_returning_to_code() {
    use crate::{
        commands::{self, Action},
        preview::Mode,
    };
    let mut rt = runtime((1320.0, 850.0));
    let original = "<html><body><p>Coast</p></body></html>";
    rt.state.add("index.html".into(), original.into(), None);
    rt.state.preview.mode = Mode::Design;
    rt.frame(0.0);
    rt.update(|s, _| {
        s.docs[0]
            .edit
            .undo_group(|edit| edit.insert("<p>Paragraph</p>"));
    });
    rt.frame(1.0);
    rt.update(|s, tx| commands::execute(s, Action::View(Mode::Code), tx));
    rt.frame(2.0);
    click(&mut rt, "source-1", 3.0);
    command(&mut rt, 'z', 4.0);
    assert_eq!(rt.state.docs[0].edit.text, original);
    command(&mut rt, 'y', 5.0);
    assert!(rt.state.docs[0].edit.text.contains("<p>Paragraph</p>"));
}

#[test]
fn compact_workspace_inserts_formats_and_undoes_without_duplicate_metadata() {
    let mut rt = runtime((1320.0, 850.0));
    rt.state.create(0);
    rt.frame(0.0);
    for key in [
        "open-doc-1",
        "dom-search",
        "dom-tree",
        "document-properties",
    ] {
        assert!(rt.find(key).is_none(), "removed UI {key}");
    }
    let original = rt.state.docs[0].edit.text.clone();
    click(&mut rt, "insert-paragraph", 1.0);
    assert!(rt.state.docs[0].edit.text.contains("<p>Paragraph</p>"));
    rt.state.docs[0].edit.undo();
    assert_eq!(rt.state.docs[0].edit.text, original);
    click(&mut rt, "format-code", 2.0);
    await_io(&mut rt.state, |s| !s.transformations.is_pending());
    rt.state.poll_formatting(&mut rune::Tx::default());
    assert_ne!(rt.state.docs[0].edit.text, original);
    rt.state.docs[0].edit.undo();
    assert_eq!(rt.state.docs[0].edit.text, original);
    assert!(!rt.state.error);
}

#[test]
fn native_canvas_context_menu_executes_source_preserving_delete_and_undo() {
    let mut rt = runtime((1320.0, 850.0));
    let source =
        "<!doctype html><!--keep--><html><body><p>Delete me</p><p>Keep me</p></body></html>";
    rt.state.add("index.html".into(), source.into(), None);
    rt.state.preview.mode = crate::preview::Mode::Design;
    rt.state.poll_preview(0.0, &mut rune::Tx::default());
    rt.state.select_element(2);
    rt.state.context = Some(rune::PointerPress { x: 600.0, y: 250.0 });
    rt.frame(0.0);
    click(&mut rt, "context-delete", 1.0);
    assert_eq!(
        rt.state.docs[0].edit.text,
        source.replace("<p>Delete me</p>", "")
    );
    assert!(rt.state.context.is_none());
    rt.state.docs[0].edit.undo();
    assert_eq!(rt.state.docs[0].edit.text, source);
}

fn click(rt: &mut Runtime<State>, key: &str, time: f64) {
    let (x, y) = rt
        .find(key)
        .unwrap_or_else(|| panic!("missing control {key}"));
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    rt.frame(time);
}

fn await_io(s: &mut State, done: impl Fn(&State) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !done(s) {
        assert!(Instant::now() < deadline, "I/O timed out: {}", s.status);
        s.poll(0.0, &mut rune::Tx::default());
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn file_tiles_create_documents_and_dirty_close_can_be_cancelled() {
    let mut rt = runtime((1320.0, 850.0));
    rt.frame(0.0);
    click(&mut rt, "format-0", 1.0);
    assert!(!rt.state.home);
    assert_eq!(rt.state.docs[0].language(), "HTML");
    rt.state.docs[0].edit.insert("<!-- keep -->");
    rt.state.create(1);
    rt.frame(2.0);
    click(&mut rt, "close-2", 3.0);
    assert!(rt.state.closing.is_some());
    click(&mut rt, "cancel-close", 4.0);
    assert!(rt.state.closing.is_none());
    assert_eq!(rt.state.docs.len(), 2);
    assert!(rt.state.docs[0].edit.text.contains("<!-- keep -->"));
}

#[test]
fn saving_a_background_tab_preserves_later_edits_and_external_conflicts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("index.html");
    let mut s = State::default();
    s.create(0);
    let id = s.docs[0].id;
    let snapshot = s.docs[0].edit.text.clone();
    s.save_to(id, path.clone());
    s.docs[0].edit.insert("<!-- later -->");
    s.create(1);
    await_io(&mut s, |s| !s.docs[0].saving);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), snapshot);
    assert!(s.docs[0].dirty());
    assert!(s.docs[0].edit.text.contains("<!-- later -->"));
    assert_eq!(s.docs[1].language(), "CSS");
    std::fs::write(&path, "external").unwrap();
    s.save_to(id, path.clone());
    await_io(&mut s, |s| !s.docs[0].saving);
    assert!(s.error);
    assert_eq!(std::fs::read_to_string(path).unwrap(), "external");
}

#[test]
fn closing_an_earlier_tab_keeps_the_active_document_and_exit_protects_drafts() {
    let mut s = State::default();
    s.create(0);
    s.create(1);
    s.create(2);
    let active = s.docs[s.active].id;
    s.remove(s.docs[0].id);
    assert_eq!(s.docs[s.active].id, active);
    s.request_close(CloseIntent::Window);
    assert!(s.closing.is_some());
}

#[test]
fn click_targets_survive_resize_and_light_theme() {
    for size in [(760.0, 560.0), (1000.0, 700.0), (1600.0, 1000.0)] {
        let mut rt = runtime(size);
        rt.state.session.light = true;
        rt.frame(0.0);
        assert!(rt.find("format-search").is_some());
        click(&mut rt, "format-0", 1.0);
        assert!(rt.find("source-1").is_some());
        assert!(rt.find("save-document").is_some());
    }
}

fn command(rt: &mut Runtime<State>, key: char, time: f64) {
    rt.key(KeyEvent {
        key: Key::Command(key),
        mods: Mods {
            cmd: true,
            ctrl: true,
            ..Default::default()
        },
    });
    rt.frame(time);
}

#[test]
fn shortcuts_open_queued_native_dialogs_and_saving_preserves_undo() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("saved.html");
    let mut rt = runtime((1320.0, 850.0));
    rt.state.create(0);
    rt.frame(0.0);
    click(&mut rt, "source-1", 1.0);
    command(&mut rt, 'a', 2.0);
    rt.key(KeyEvent {
        key: Key::Text("<!-- edited -->".into()),
        mods: Mods::default(),
    });
    rt.frame(3.0);
    assert!(rt.state.docs[0].edit.text.contains("<!-- edited -->"));
    command(&mut rt, 's', 4.0);
    assert!(rt.file_dialog().is_some());
    rt.resolve_file_dialog(Some(path.clone())).unwrap();
    rt.frame(5.0);
    await_io(&mut rt.state, |s| !s.docs[0].saving);
    assert_eq!(
        std::fs::read_to_string(path).unwrap(),
        rt.state.docs[0].edit.text
    );
    assert!(!rt.state.docs[0].dirty());
    click(&mut rt, "source-1", 6.0);
    command(&mut rt, 'z', 7.0);
    assert!(
        rt.state.docs[0].dirty(),
        "save must preserve editor undo history"
    );
    command(&mut rt, 'w', 8.0);
    assert!(rt.state.closing.is_some());
}

#[test]
fn opening_starts_at_first_line_and_reopening_keeps_existing_selection() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("source.css");
    std::fs::write(&path, "p { color: red; }\n\nbody { margin: 0; }\n").unwrap();
    let mut state = State::default();
    state.open(path.clone());
    await_io(&mut state, |s| s.docs.len() == 1);
    assert_eq!(
        (state.docs[0].edit.anchor, state.docs[0].edit.focus),
        (0, 0)
    );
    state.docs[0].edit.anchor = 4;
    state.docs[0].edit.focus = 9;
    state.open(path);
    await_io(&mut state, |s| s.status == "File opened");
    assert_eq!(state.docs.len(), 1);
    assert_eq!(
        (state.docs[0].edit.anchor, state.docs[0].edit.focus),
        (4, 9)
    );
}

#[test]
fn unwrapped_paragraph_layout_preserves_unicode_lines_geometry_and_undo() {
    for middle in ["second line\nthird line", "مرحبا بالعالم\n日本語 🌊"] {
        let source = format!("{}\n{middle}\nlast", "a wide source line ".repeat(50));
        for scale in [1.0, 2.0] {
            let mut rt = Runtime::new(
                rune::TextEdit::new(&source),
                |edit: &rune::TextEdit, _| {
                    rune::col().size(240.0, 300.0).child(
                        rune::text_input(edit, rune::TextStyle::new(14.0, 400.0))
                            .nowrap()
                            .key("field")
                            .label("Source geometry fixture")
                            .w_full()
                            .on_edit(|edit: &mut rune::TextEdit| edit),
                    )
                },
                (240.0, 300.0),
                Env::new(true, scale),
            );
            rt.frame(0.0);
            let assert_lines = |rt: &Runtime<rune::TextEdit>| {
                let starts: Vec<_> = std::iter::once(0)
                    .chain(rt.state.text.match_indices('\n').map(|(i, _)| i + 1))
                    .collect();
                for (index, &byte) in starts.iter().enumerate() {
                    let line = rt.text_line("field", byte).unwrap();
                    assert_eq!(line.start, byte);
                    assert_eq!(
                        line.prev,
                        index.checked_sub(1).map(|i| starts[i]),
                        "previous: scale {scale}, line {index}, edited {}",
                        rt.state.text.contains("new\n")
                    );
                    assert_eq!(
                        line.next,
                        starts.get(index + 1).copied(),
                        "next: scale {scale}, line {index}, edited {}",
                        rt.state.text.contains("new\n")
                    );
                    assert!(line.rect.iter().all(|v| v.is_finite()));
                    if index > 0 {
                        assert!(
                            line.rect[1]
                                > rt.text_line("field", starts[index - 1]).unwrap().rect[1]
                        );
                    }
                }
                let long = rt.text_line("field", starts[1] - 2).unwrap();
                assert_eq!(long.start, 0, "unwrapped source acquired a soft break");
                assert!(long.rect[2] > 240.0, "horizontal extent was clipped");
            };
            assert_lines(&rt);
            rt.state.anchor = source
                .find("日本語")
                .or_else(|| source.find("third"))
                .unwrap();
            rt.state.focus = rt.state.anchor;
            rt.state.insert("new\n");
            let edited = rt.state.text.clone();
            rt.invalidate();
            rt.frame(1.0);
            assert_lines(&rt);
            rt.state.undo();
            rt.invalidate();
            rt.frame(2.0);
            assert_eq!(rt.state.text, source);
            assert_lines(&rt);
            rt.state.redo();
            rt.invalidate();
            rt.frame(3.0);
            assert_eq!(rt.state.text, edited);
            assert_lines(&rt);
        }
    }
}

#[test]
fn large_unwrapped_input_settles_and_shapes_a_far_scrolled_line() {
    for scale in [1.0, 2.0] {
        let last = "مرحبا 日本語 🌊 ".repeat(100);
        let source = format!("{}{}", "coastal fieldwork\n".repeat(20_000), last);
        fn view(edit: &rune::TextEdit, _: &mut rune::Cx<rune::TextEdit>) -> rune::El {
            rune::col()
                .key("viewport")
                .size(320.0, 180.0)
                .scroll(rune::ScrollSpec::default())
                .child(
                    rune::text_input(edit, rune::TextStyle::new(14.0, 400.0))
                        .nowrap()
                        .caret_blink(false)
                        .key("field")
                        .label("Large source viewport")
                        .w_full()
                        .on_edit(|edit: &mut rune::TextEdit| edit),
                )
        }
        let mut rt = Runtime::new(
            rune::TextEdit::new(&source),
            view,
            (320.0, 180.0),
            Env::new(true, scale),
        );
        rt.state.anchor = 0;
        rt.state.focus = 0;
        let mut animating = true;
        for _ in 0..16 {
            animating = rt.frame(1.0 / 60.0);
            if !animating {
                break;
            }
        }
        assert!(!animating, "offscreen paragraphs kept the input drawing");
        rt.update(|_, tx| tx.scroll_to_instant("viewport", 0.0, 1e9));
        rt.frame(1.0 / 60.0);
        let line = rt.text_line("field", source.len() - last.len()).unwrap();
        assert_eq!(line.start, source.len() - last.len());
        assert!(line.rect[2] > 320.0, "far Unicode line was not shaped");
        let mut reference = Runtime::new(
            rune::TextEdit::new(&last),
            view,
            (320.0, 180.0),
            Env::new(true, scale),
        );
        reference.frame(0.0);
        let expected = reference.text_line("field", 0).unwrap().rect[2];
        assert!((line.rect[2] - expected).abs() < 1.0);
        rt.update(|_, tx| tx.focus("field", false));
        rt.frame(0.0);
        for (key, byte) in [(Key::End, source.len()), (Key::Home, 0)] {
            rt.key(KeyEvent {
                key,
                mods: Mods {
                    ctrl: true,
                    cmd: true,
                    ..Default::default()
                },
            });
            rt.frame(0.0);
            assert_eq!(rt.state.focus, byte);
        }
        assert_eq!(rt.state.text, source);
    }
}

#[test]
fn native_open_dialog_cancellation_and_menu_commands_use_actual_routing() {
    let mut rt = runtime((1320.0, 850.0));
    rt.frame(0.0);
    click(&mut rt, "menu-File-trigger", 0.5);
    click(&mut rt, "command-open", 1.0);
    assert!(rt.file_dialog().is_some());
    rt.resolve_file_dialog(None).unwrap();
    rt.frame(2.0);
    assert!(rt.state.docs.is_empty());
    click(&mut rt, "menu-File-trigger", 3.0);
    click(&mut rt, "command-new-css", 4.0);
    assert_eq!(rt.state.docs[0].language(), "CSS");
    assert!(rt.state.menu.is_none());
}

#[test]
fn insert_media_uses_native_picker_relative_urls_and_document_fencing() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("index.html");
    let image = directory.path().join("coast & sea.svg");
    std::fs::write(&path, "<html><body></body></html>").unwrap();
    std::fs::write(&image, "<svg/>").unwrap();
    let mut rt = runtime((1320.0, 850.0));
    rt.state.add(
        "index.html".into(),
        std::fs::read_to_string(&path).unwrap(),
        Some(path.canonicalize().unwrap()),
    );
    rt.frame(0.0);
    click(&mut rt, "insert-image", 1.0);
    assert!(rt.file_dialog().is_some());
    rt.resolve_file_dialog(Some(image.clone())).unwrap();
    rt.frame(2.0);
    assert!(rt.state.insertion.is_open());
    assert_eq!(rt.state.insertion.second.text, "coast%20%26%20sea.svg");
    assert!(!rt.state.docs[0].edit.text.contains("<img"));
    rt.state.insertion.first = rune::TextEdit::new("Coast & sea");
    click(&mut rt, "insert-confirm", 2.5);
    assert!(
        rt.state.docs[0]
            .edit
            .text
            .contains("src=\"coast%20%26%20sea.svg\"")
    );
    assert!(
        rt.state.docs[0]
            .edit
            .text
            .contains("alt=\"Coast &amp; sea\"")
    );
    rt.state.docs[0].edit.undo();
    click(&mut rt, "insert-image", 3.0);
    rt.state.docs[0].edit.insert("<!--changed-->");
    let changed = rt.state.docs[0].edit.text.clone();
    rt.resolve_file_dialog(Some(image)).unwrap();
    rt.frame(4.0);
    assert_eq!(rt.state.docs[0].edit.text, changed);
    assert!(rt.state.error);
}

#[test]
fn large_directories_mount_only_a_viewport_of_file_rows() {
    let mut rt = runtime((1320.0, 850.0));
    rt.state.folder = Some("project".into());
    rt.state.entries = (0..10_000)
        .map(|i| websmith_core::local::Entry {
            path: format!("project/file-{i}.html").into(),
            directory: false,
        })
        .collect();
    rt.frame(0.0);
    let mounted = rt
        .elements()
        .iter()
        .filter(|e| {
            e.key
                .as_deref()
                .is_some_and(|k| k.starts_with("file-project"))
        })
        .count();
    assert!(
        mounted > 0 && mounted < rt.state.entries.len() / 10,
        "mounted {mounted} rows"
    );
}

#[test]
fn save_and_close_cancellation_keeps_the_document_and_success_closes_it() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("saved.html");
    let mut rt = runtime((1320.0, 850.0));
    rt.state.create(0);
    rt.state.request_close(CloseIntent::Tab(1));
    rt.frame(0.0);
    click(&mut rt, "save-close", 1.0);
    assert!(rt.file_dialog().is_some());
    rt.resolve_file_dialog(None).unwrap();
    rt.frame(2.0);
    assert_eq!(rt.state.docs.len(), 1);
    assert!(rt.state.closing.is_some());
    click(&mut rt, "save-close", 3.0);
    rt.resolve_file_dialog(Some(path.clone())).unwrap();
    rt.frame(4.0);
    await_io(&mut rt.state, |s| s.docs.is_empty());
    assert!(
        std::fs::read_to_string(path)
            .unwrap()
            .contains("<!DOCTYPE html>")
    );
    assert!(rt.state.closing.is_none());
}

#[test]
fn palette_enter_activates_the_keyboard_focused_result() {
    let mut rt = runtime((1320.0, 850.0));
    rt.frame(0.0);
    command(&mut rt, 'p', 1.0);
    for i in 0..20 {
        if rt
            .elements()
            .iter()
            .any(|e| e.focused && e.key.as_deref() == Some("command-new-css"))
        {
            break;
        }
        rt.key(KeyEvent {
            key: Key::Tab,
            mods: Mods::default(),
        });
        rt.frame(2.0 + i as f64);
    }
    assert!(
        rt.elements()
            .iter()
            .any(|e| e.focused && e.key.as_deref() == Some("command-new-css"))
    );
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    rt.frame(30.0);
    assert_eq!(rt.state.docs.first().map(|d| d.language()), Some("CSS"));
}

#[test]
fn palette_search_enter_executes_the_first_matching_command() {
    let mut rt = runtime((1320.0, 850.0));
    rt.frame(0.0);
    command(&mut rt, 'p', 1.0);
    rt.key(KeyEvent {
        key: Key::Text("stylesheet".into()),
        mods: Mods::default(),
    });
    rt.frame(2.0);
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::default(),
    });
    rt.frame(3.0);
    assert_eq!(rt.state.docs.first().map(|d| d.language()), Some("CSS"));
}
