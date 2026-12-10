use super::*;
use crate::commands::{self, Action};

#[test]
fn hidden_code_layout_preserves_the_last_browser_viewport() {
    let mut s = State::default();
    s.preview.mode = Mode::Design;
    s.preview_layout([100.0, 120.0, 800.0, 600.0], 2.0);
    let previous = (s.preview.bounds, s.preview.scale);
    s.preview.mode = Mode::Code;
    s.preview_layout([900.0, 120.0, 0.0, 600.0], 1.0);
    assert_eq!((s.preview.bounds, s.preview.scale), previous);
}

fn authoring(source: &str) -> State {
    let mut s = State::default();
    s.add("index.html".into(), source.into(), None);
    s.preview.mode = Mode::Split;
    s.poll_preview(0.0, &mut Tx::default());
    s
}
fn select(s: &mut State, tag: &str) -> usize {
    let id = s
        .preview
        .model
        .as_ref()
        .unwrap()
        .elements
        .iter()
        .position(|n| n.tag == tag)
        .unwrap();
    s.select_element(id);
    id
}
fn sync(s: &mut State) {
    s.poll_preview(10.0, &mut Tx::default());
}

#[test]
fn preview_progress_is_monotonic_and_cannot_overwrite_newer_source() {
    let mut s = authoring("<h1>Initial</h1>");
    let document = s.docs[0].id;
    s.docs[0].edit.anchor = 0;
    s.docs[0].edit.focus = s.docs[0].edit.text.len();
    s.docs[0].edit.insert("<h1>Prepared</h1>");
    s.source_changed(&mut Tx::default());
    let prepared = crate::synchronization::prepare(crate::synchronization::Request {
        epoch: s.preview.edit_epoch,
        document,
        source: s.docs[0].snapshot(),
        root: std::env::temp_dir(),
        relative: "index.html".into(),
        overrides: BTreeMap::new(),
    })
    .unwrap();
    s.docs[0].edit.anchor = 0;
    s.docs[0].edit.focus = s.docs[0].edit.text.len();
    s.docs[0].edit.insert("<h1>Still typing</h1>");
    s.source_changed(&mut Tx::default());
    assert!(s.can_present(&prepared, 0));
    s.accept_prepared(prepared.clone(), &mut Tx::default());
    assert_eq!(s.docs[0].edit.text, "<h1>Still typing</h1>");
    assert!(!s.can_present(&prepared, 0));
    let patch = s
        .preview
        .model
        .as_ref()
        .unwrap()
        .text(0, "Stale visual draft");
    s.apply_visual_patch(patch, &mut Tx::default());
    assert_eq!(s.docs[0].edit.text, "<h1>Still typing</h1>");
    s.add("other.html".into(), "<p>Another document</p>".into(), None);
    assert!(!s.can_present(&prepared, s.active));
}

#[test]
fn pending_view_change_waits_for_the_final_visual_source_acknowledgement() {
    let mut s = authoring("<h1>Original</h1>");
    let id = select(&mut s, "h1");
    s.preview
        .sender
        .send(Event::Message(
            serde_json::json!({"revision":s.preview.revision,"operation":"editing","value":true}),
        ))
        .unwrap();
    sync(&mut s);
    assert!(s.preview.editing);
    s.preview.pending_mode = Some(Mode::Live);
    s.preview.sender.send(Event::Message(serde_json::json!({"revision":s.preview.revision,"id":id,"operation":"text","value":"Final draft"}))).unwrap();
    sync(&mut s);
    assert_eq!(s.preview.mode, Mode::Split);
    assert_eq!(s.docs[0].edit.text, "<h1>Final draft</h1>");
    s.preview
        .sender
        .send(Event::Message(
            serde_json::json!({"revision":s.preview.revision-1,"operation":"committed"}),
        ))
        .unwrap();
    sync(&mut s);
    assert_eq!(s.preview.mode, Mode::Split);
    s.preview
        .sender
        .send(Event::Message(
            serde_json::json!({"revision":s.preview.revision,"operation":"committed"}),
        ))
        .unwrap();
    sync(&mut s);
    assert_eq!(s.preview.mode, Mode::Live);
    assert!(!s.preview.editing);
    commands::execute(&mut s, Action::Undo, &mut Tx::default());
    assert_eq!(s.docs[0].edit.text, "<h1>Original</h1>");
}

#[test]
fn passive_canvas_sync_preserves_tool_choice_and_source_caret() {
    let mut s = authoring("<html><body><h1 id='title'>Coast</h1></body></html>");
    let id = select(&mut s, "h1");
    s.tools = crate::authoring::ToolPanel::Insert;
    s.docs[0].edit.anchor = 5;
    s.docs[0].edit.focus = 5;
    s.preview.sender.send(Event::Message(serde_json::json!({"revision":s.preview.revision,"id":id,"operation":"select","passive":true,"text":"Coast","computed":{}}))).unwrap();
    sync(&mut s);
    assert_eq!((s.docs[0].edit.anchor, s.docs[0].edit.focus), (5, 5));
    assert!(s.tools == crate::authoring::ToolPanel::Insert);
    let revision = s.preview.revision;
    for mode in Mode::ALL {
        s.set_mode(mode, &mut Tx::default());
        sync(&mut s);
        assert_eq!(s.preview.revision, revision, "mode switch reparsed source");
    }
}

#[test]
fn visual_authoring_preserves_source_and_undo_through_safe_save() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("index.html");
    let source = "<!doctype html>\n<!--retain--><html><head><link rel='stylesheet' href='styles/site.css'></head><body><h1 class = 'hero'>Coastal science</h1><img src='images/coast.svg' alt='Original' width='960'><table><tr><td colspan='2'>All courses</td></tr></table><script>let x='<h1>keep</h1>';</script></body></html>";
    std::fs::write(&path, source).unwrap();
    let mut s = authoring(source);
    // Native open replies store canonical paths (including Windows' long-path prefix).
    s.docs[0].path = Some(path.canonicalize().unwrap());
    select(&mut s, "h1");
    s.preview.text = TextEdit::new("Science & discovery");
    s.apply_text(&mut Tx::default());
    assert_eq!(
        s.docs[0].edit.text,
        source.replace("Coastal science", "Science &amp; discovery")
    );
    let edited = s.docs[0].edit.text.clone();
    commands::execute(&mut s, Action::Undo, &mut Tx::default());
    assert_eq!(s.docs[0].edit.text, source);
    commands::execute(&mut s, Action::Redo, &mut Tx::default());
    assert_eq!(s.docs[0].edit.text, edited);
    sync(&mut s);
    select(&mut s, "img");
    s.preview.attribute = TextEdit::new("alt");
    s.preview.value = TextEdit::new("Shoreline & wildlife");
    s.apply_attribute(&mut Tx::default());
    sync(&mut s);
    select(&mut s, "td");
    s.preview.attribute = TextEdit::new("colspan");
    s.preview.value = TextEdit::new("3");
    s.apply_attribute(&mut Tx::default());
    sync(&mut s);
    select(&mut s, "h1");
    s.preview.css_name = TextEdit::new("color");
    s.preview.css_value = TextEdit::new("#123456");
    s.apply_css(&mut Tx::default());
    sync(&mut s);
    let expected = edited
        .replace("alt='Original'", "alt=\"Shoreline &amp; wildlife\"")
        .replace("colspan='2'", "colspan=\"3\"")
        .replace(
            "<h1 class = 'hero'>",
            "<h1 style=\"color: #123456;\" class = 'hero'>",
        );
    assert_eq!(s.docs[0].edit.text, expected);
    assert!(!expected.contains("data-webryft-node"));
    let id = s.docs[0].id;
    s.save_to(id, path.clone());
    let end = std::time::Instant::now() + Duration::from_secs(5);
    while s.docs[0].saving {
        assert!(std::time::Instant::now() < end);
        s.poll(10.0, &mut Tx::default());
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!s.error, "{}", s.status);
    assert_eq!(std::fs::read_to_string(path).unwrap(), expected);
    s.docs[0].edit.undo();
    assert_ne!(
        s.docs[0].edit.text, expected,
        "Saving must retain visual undo history"
    );
}

#[test]
fn rejects_stale_browser_edits_and_live_messages() {
    let mut s = authoring("<h1>Original</h1>");
    let id = select(&mut s, "h1");
    let revision = s.preview.revision;
    s.docs[0].edit.insert("<!--code change-->");
    let code = s.docs[0].edit.text.clone();
    s.preview
        .sender
        .send(Event::Message(
            serde_json::json!({"revision":revision,"operation":"text","id":id,"value":"stale"}),
        ))
        .unwrap();
    sync(&mut s);
    assert_eq!(s.docs[0].edit.text, code);
    assert_eq!(s.preview.selected, None);
    s.preview.mode = Mode::Live;
    sync(&mut s);
    let revision = s.preview.revision;
    s.preview.sender.send(Event::Message(serde_json::json!({"revision":revision,"operation":"text","id":id,"value":"live mutation"}))).unwrap();
    sync(&mut s);
    assert_eq!(s.docs[0].edit.text, code);
}

#[test]
fn code_changes_clear_ambiguous_selection_and_refresh_the_preview() {
    let mut s = authoring("<p>One</p><p>Two</p>");
    select(&mut s, "p");
    s.docs[0].edit.anchor = 0;
    s.docs[0].edit.focus = 0;
    s.docs[0].edit.insert("<h1>New</h1>");
    sync(&mut s);
    assert_eq!(s.preview.selected, None);
    assert_eq!(s.preview.model.as_ref().unwrap().elements[0].tag, "h1");
    commands::execute(&mut s, Action::Undo, &mut Tx::default());
    sync(&mut s);
    assert_eq!(
        s.preview.model.as_ref().unwrap().source,
        "<p>One</p><p>Two</p>"
    );
}

#[test]
fn stylesheet_source_keeps_the_html_canvas_and_visual_edits_target_the_html_document() {
    let mut s = authoring("<h1>Coast</h1>");
    let html = s.docs[0].id;
    s.add("site.css".into(), "h1 { color: navy; }".into(), None);
    assert_eq!(s.preview_index(), Some(0));
    let revision = s.preview.revision;
    s.docs[1].edit.insert("/* preserved */");
    let css = s.docs[1].edit.text.clone();
    s.source_changed(&mut Tx::default());
    sync(&mut s);
    assert!(s.preview.revision > revision);
    assert_eq!(s.preview.document, html);
    select(&mut s, "h1");
    s.preview.text = TextEdit::new("Coastal research");
    s.apply_text(&mut Tx::default());
    assert_eq!(
        s.active, 0,
        "Expose the actual edited source document for Save and Undo"
    );
    assert_eq!(s.docs[0].edit.text, "<h1>Coastal research</h1>");
    assert_eq!(s.docs[1].edit.text, css);
}

#[test]
fn capture_readiness_tracks_the_current_navigation_revision() {
    let mut s = authoring("<h1>One</h1>");
    s.preview.bounds = [0.0, 0.0, 800.0, 600.0];
    let old = s.preview.revision;
    assert!(!s.preview.ready());
    s.preview.sender.send(Event::Loaded(old)).unwrap();
    sync(&mut s);
    assert!(s.preview.ready());
    s.docs[0].edit.insert("<!--changed-->");
    sync(&mut s);
    assert!(!s.preview.ready());
    s.preview.sender.send(Event::Loaded(old)).unwrap();
    sync(&mut s);
    assert!(!s.preview.ready());
    s.preview
        .sender
        .send(Event::Loaded(s.preview.revision))
        .unwrap();
    sync(&mut s);
    assert!(s.preview.ready());
}

#[test]
fn repeated_browser_selection_preserves_property_input_and_its_selection() {
    let mut s = authoring("<h1>Coast</h1>");
    let revision = s.preview.revision;
    let message = serde_json::json!({"revision":revision,"operation":"select","id":0,"text":"Coast","computed":{"color":"rgb(21, 60, 67)"}});
    s.preview
        .sender
        .send(Event::Message(message.clone()))
        .unwrap();
    sync(&mut s);
    s.preview.css_value.anchor = 0;
    s.preview.css_value.focus = s.preview.css_value.text.len();
    let selection = (s.preview.css_value.anchor, s.preview.css_value.focus);
    s.preview
        .sender
        .send(Event::Message(message.clone()))
        .unwrap();
    sync(&mut s);
    assert_eq!(
        (s.preview.css_value.anchor, s.preview.css_value.focus),
        selection
    );
    s.preview.css_value.insert("#24685e");
    s.preview.sender.send(Event::Message(message)).unwrap();
    sync(&mut s);
    assert_eq!(s.preview.css_value.text, "#24685e");
    s.apply_css(&mut Tx::default());
    assert_eq!(
        s.docs[0].edit.text,
        "<h1 style=\"color: #24685e;\">Coast</h1>"
    );
}
