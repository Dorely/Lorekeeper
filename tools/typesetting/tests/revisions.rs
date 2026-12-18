use serde_json::{Value, json};
use typesetting_lab::Session;

fn send(session: &mut Session, command: Value) -> Value {
    session.request(command.to_string().as_bytes())
}

fn finish(session: &mut Session, mut state: Value) -> Value {
    while state["complete"] != true {
        assert!(state.get("error").is_none(), "{state}");
        state = send(session, json!({"op":"step","revision":state["revision"]}));
    }
    send(session, json!({"op":"digest","revision":state["revision"]}))["digest"].clone()
}

#[test]
fn resumed_pages_match_full_composition_and_reject_stale_work() {
    let mut blocks=(0..85).map(|i|json!([{"text":format!("The lamp in the office at number {i} shone through the fog.")}])).collect::<Vec<_>>();
    let mut session = Session::default();
    let open = send(&mut session, json!({"op":"open","blocks":blocks}));
    assert_eq!(open["complete"], false);
    assert!(send(&mut session, json!({"op":"export","revision":1}))["error"].is_string());
    for (revision, (at, remove, insert)) in (1..).zip([
        (
            2,
            1,
            vec![json!([{"text":"The lamp in the office went out."}])],
        ),
        (
            8,
            1,
            vec![json!([{"text":"The lamp in the office at number 8 shone through the fog!"}])],
        ),
        (
            1,
            0,
            vec![
                json!([]),
                json!([{"text":"again ".repeat(300),"italic":true}]),
            ],
        ),
        (83, 4, vec![]),
        (
            0,
            3,
            vec![json!([{"text":"Again."},{"text":" Again.","bold":true}])],
        ),
    ]) {
        let changed = send(
            &mut session,
            json!({"op":"change","revision":revision,"at":at,"remove":remove,"blocks":insert}),
        );
        if at == 8 {
            assert!(changed["reused"].as_u64().unwrap() > 60);
        }
        for op in ["step", "export", "digest"] {
            assert!(send(&mut session, json!({"op":op,"revision":revision}))["error"].is_string());
        }
        blocks.splice(at..at + remove, insert);
        let mut fresh = Session::default();
        let full = send(&mut fresh, json!({"op":"open","blocks":blocks}));
        let incremental = finish(&mut session, changed);
        assert!(incremental.is_string());
        assert_eq!(incremental, finish(&mut fresh, full));
    }
}

#[test]
fn failed_layout_never_exports_the_previous_revision() {
    let mut session = Session::default();
    send(
        &mut session,
        json!({"op":"open","blocks":[[{"text":"text"}]]}),
    );
    let failure = send(
        &mut session,
        json!({"op":"change","revision":1,"at":0,"remove":1,"blocks":[[{"text":"🌙"}]]}),
    );
    assert_eq!(failure["revision"], 2);
    assert!(failure["error"].is_string());
    for revision in [1, 2] {
        assert!(
            send(&mut session, json!({"op":"export","revision":revision}))["error"].is_string()
        );
    }
    let fixed = send(
        &mut session,
        json!({"op":"change","revision":2,"at":0,"remove":1,"blocks":[[{"text":"moon"}]]}),
    );
    assert_eq!(fixed["complete"], true);
}
