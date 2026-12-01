//! zwp_text_input_v3: enter/leave with the keyboard focus, enable/disable and double-buffered state, the events that carry
//! Android's input method text to the client, and who receives them.
mod common;
use twl_core::Input;
use wayland_protocols::wp::text_input::zv3::client::zwp_text_input_v3::ContentPurpose;

const GREY: u32 = 0xFF303030;

fn focused(server: &common::Server) -> common::Client {
    let mut c = common::Client::connect(server, false);
    c.toplevel_filling(100, 50, GREY);
    c.wait("focused", |a| a.has("kb.enter") && a.has("ti.enter"));
    c
}

fn last(states: &std::sync::Arc<std::sync::Mutex<Vec<twl_core::text_input::ImeState>>>) -> Option<twl_core::text_input::ImeState> {
    states.lock().unwrap().last().cloned()
}

#[test]
fn enter_and_leave_follow_the_keyboard_focus() {
    let server = common::spawn_server("twl-ti-focus", (200, 100), false);
    let mut a = focused(&server);
    let mut b = common::Client::connect(&server, false);
    b.toplevel_filling(100, 50, GREY);
    b.wait("b entered", |x| x.has("ti.enter"));
    a.wait("a left", |x| x.has("ti.leave"));
    common::assert_order(&a.app.log, &["ti.enter", "ti.leave"]);

    // a text input created while its client already has the focus is entered at once
    let mut c = focused(&server);
    let _late = c.new_text_input();
    c.wait("the late text input enters", |x| x.count("ti.enter") == 2);
    server.alive();
}

#[test]
fn enable_and_disable_reach_android_with_the_content_type() {
    let (server, states) = common::spawn_ime_server("twl-ti-enable", (200, 100));
    let mut a = focused(&server);
    assert!(last(&states).is_none() || !last(&states).unwrap().enabled, "nothing is enabled yet");

    a.ti_enable_with("", 0, 0, ContentPurpose::Url);
    let st = last(&states).expect("a state for Android");
    assert!(st.enabled && st.purpose == u32::from(ContentPurpose::Url), "{st:?}");

    // state is double buffered: a disable without commit changes nothing
    a.text_input.as_ref().unwrap().disable();
    a.pump();
    assert!(last(&states).unwrap().enabled);
    a.text_input.as_ref().unwrap().commit();
    a.pump();
    assert!(!last(&states).unwrap().enabled, "disable took effect at commit");
    server.alive();
}

#[test]
fn surrounding_text_is_passed_on_with_the_commit() {
    let (server, states) = common::spawn_ime_server("twl-ti-surround", (200, 100));
    let mut a = focused(&server);
    a.ti_enable("hello world", 5, 5);
    let st = last(&states).unwrap();
    assert_eq!((st.text.as_str(), st.cursor, st.anchor), ("hello world", 5, 5));

    a.text_input.as_ref().unwrap().set_surrounding_text("hello brave world".into(), 11, 6);
    a.pump();
    assert_eq!(last(&states).unwrap().text, "hello world", "not applied before commit");
    a.text_input.as_ref().unwrap().commit();
    a.pump();
    let st = last(&states).unwrap();
    assert_eq!((st.text.as_str(), st.cursor, st.anchor), ("hello brave world", 11, 6));
    server.alive();
}

#[test]
fn committed_text_arrives_with_the_commit_serial() {
    let (server, _states) = common::spawn_ime_server("twl-ti-commit", (200, 100));
    let mut a = focused(&server);
    a.ti_enable("", 0, 0); // the client has sent one commit
    server.tx.send(Input::ImeCommit("héllo wörld".into())).unwrap();
    a.wait("commit and done", |x| x.has("ti.done 1"));
    common::assert_order(&a.app.log, &["ti.preedit - 0 0", "ti.commit héllo wörld", "ti.done 1"]);

    // the next client commit raises the serial the compositor reports
    a.ti_enable("", 0, 0);
    server.tx.send(Input::ImeCommit("x".into())).unwrap();
    a.wait("serial 2", |x| x.has("ti.done 2"));
    server.alive();
}

#[test]
fn preedit_then_finish_commits_the_composition() {
    let (server, _states) = common::spawn_ime_server("twl-ti-preedit", (200, 100));
    let mut a = focused(&server);
    a.ti_enable("", 0, 0);
    server.tx.send(Input::ImePreedit { text: "ni".into(), cursor_begin: 2, cursor_end: 2 }).unwrap();
    a.wait("preedit", |x| x.has("ti.preedit ni 2 2"));
    server.tx.send(Input::ImeFinish).unwrap();
    a.wait("finish commits the composed text", |x| x.has("ti.commit ni"));
    common::assert_order(&a.app.log, &["ti.preedit ni 2 2", "ti.done 1", "ti.preedit - 0 0", "ti.commit ni"]);

    // finishing with nothing composed sends nothing
    let n = a.count("ti.done");
    server.tx.send(Input::ImeFinish).unwrap();
    a.wait_absent("events for an empty composition", 150, |x| x.count("ti.done") > n);

    // a commit replaces the composition
    server.tx.send(Input::ImePreedit { text: "hel".into(), cursor_begin: 3, cursor_end: 3 }).unwrap();
    server.tx.send(Input::ImeCommit("hello".into())).unwrap();
    a.wait("commit", |x| x.has("ti.commit hello"));
    server.alive();
}

#[test]
fn delete_surrounding_text_is_forwarded() {
    let (server, _states) = common::spawn_ime_server("twl-ti-delete", (200, 100));
    let mut a = focused(&server);
    a.ti_enable("abc", 3, 3);
    server.tx.send(Input::ImeDelete { before: 1, after: 2 }).unwrap();
    a.wait("delete", |x| x.has("ti.delete 1 2"));
    common::assert_order(&a.app.log, &["ti.delete 1 2", "ti.done 1"]);
    server.alive();
}

#[test]
fn input_method_text_goes_only_to_the_active_text_input_of_the_focused_client() {
    let (server, states) = common::spawn_ime_server("twl-ti-isolation", (200, 100));
    let mut a = focused(&server);
    a.ti_enable("", 0, 0);
    let mut b = focused(&server); // b maps later and takes the focus: a's text input leaves and is disabled
    a.wait("a left", |x| x.has("ti.leave"));
    assert!(!last(&states).unwrap().enabled, "no active text input after the focus moved");

    server.tx.send(Input::ImeCommit("for nobody".into())).unwrap();
    a.wait_absent("text for a client that lost the focus", 150, |x| x.has("ti.commit"));
    b.wait_absent("text for a text input that was never enabled", 50, |x| x.has("ti.commit"));

    // enabling while not focused does nothing
    a.ti_enable("", 0, 0);
    assert!(!last(&states).unwrap().enabled, "a text input that is not entered cannot be enabled");

    // b enables: now it gets the text
    b.ti_enable("", 0, 0);
    server.tx.send(Input::ImeCommit("for b".into())).unwrap();
    b.wait("b gets it", |x| x.has("ti.commit for b"));
    a.wait_absent("a gets b's text", 100, |x| x.has("ti.commit for b"));
    server.alive();
}

#[test]
fn input_method_events_without_any_focus_are_ignored() {
    let (server, _states) = common::spawn_ime_server("twl-ti-nofocus", (200, 100));
    for ev in [
        Input::ImeCommit("x".into()),
        Input::ImePreedit { text: "y".into(), cursor_begin: 1, cursor_end: 1 },
        Input::ImeDelete { before: 1, after: 0 },
        Input::ImeFinish,
    ] {
        server.tx.send(ev).unwrap();
    }
    let mut c = focused(&server); // the compositor still works afterwards
    c.wait("alive", |a| a.has("ti.enter"));
    server.alive();
}

#[test]
fn delete_without_surrounding_text_becomes_backspace_keys() {
    let (server, _states) = common::spawn_ime_server("twl-ti-delete-keys", (200, 100));
    let mut a = focused(&server);
    a.ti_enable("", 0, 0); // a terminal: enabled, but no surrounding text to delete from
    server.tx.send(Input::ImeDelete { before: 2, after: 0 }).unwrap();
    a.wait("backspaces", |x| x.key_downs().len() >= 2);
    assert_eq!(a.app.key_downs(), [14, 14]);
    a.wait_absent("a delete_surrounding_text the client cannot use", 100, |x| x.has("ti.delete"));
    server.alive();
}
