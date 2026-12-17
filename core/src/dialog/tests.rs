use super::*;
use crate::{
    Attachment, Command, Event,
    fixture::{self, Exchange},
    transfer::{Control, Id},
};
use serde_json::json;
const DEST: &str = "https://integration.test/accept";
const SUBMIT: &str = "actions/dialogs/submit";
fn scope() -> Scope {
    Scope {
        team: "t".into(),
        channel: "c".into(),
    }
}
fn event(form: &Value) -> Value {
    json!({"channel_id":"c","url":DEST,"trigger_id":"abc","dialog":form})
}
fn open() -> Result<Open> {
    Open::parse(&json!({"dialog":event(&json!({"title":"Check"})).to_string()})).ok_or(INVALID)
}
fn dialog(fields: Value) -> Result<Dialog> {
    let mut definition = json!({"title":"Test","callback_id":"cb",
        "notify_on_cancel":true,"state":"opaque","source_url":"https://service.test/refresh"});
    definition["elements"] = fields;
    Dialog::open(scope(), &event(&definition))
}

#[test]
fn command_and_websocket_may_arrive_in_either_order_only_once() -> Result<()> {
    for early in [true, false] {
        let mut inbox = Inbox::default();
        let other = &mut Inbox::default();
        assert!(other.received(open()?)?.is_none());
        assert!(inbox.authorize("", "t", "c")?.is_none());
        assert!(inbox.authorize("xyz", "t", "c")?.is_none());
        let shown = if early {
            assert!(inbox.received(open()?)?.is_none());
            assert!(inbox.received(open()?)?.is_none());
            inbox.authorize("abc", "t", "c")?
        } else {
            assert!(inbox.authorize("abc", "t", "c")?.is_none());
            inbox.received(open()?)?
        };
        let shown = shown.ok_or(INVALID)?;
        assert_eq!(
            (shown.team(), shown.channel(), shown.form.title.as_str()),
            ("t", "c", "Check")
        );
        assert!(inbox.received(open()?)?.is_none());
        assert!(inbox.authorize("abc", "t", "c")?.is_none());
    }
    let mut inbox = Inbox::default();
    inbox.authorize("abc", "t", "other")?;
    assert!(inbox.received(open()?).is_err());
    let now = Instant::now();
    inbox.pair("abc".into(), Part::Permit(scope()), now + LIFETIME)?;
    assert!(
        inbox
            .pair("abc".into(), Part::Event(open()?.raw), now + 2 * LIFETIME)?
            .is_none()
    );
    for i in 0..50 {
        inbox.authorize(&i.to_string(), "t", "c")?;
    }
    assert_eq!(inbox.waiting.len(), LIMIT);
    assert!(Open::parse(&json!({"dialog":{"trigger_id":"../bad"}})).is_none());
    Ok(())
}

#[test]
fn reject_ambiguous_names_traversal_bad_sections_and_unknown_fields() {
    for elements in [
        json!([{"type":"text","name":"x"},{"type":"bool","name":"x"}]),
        json!([{"type":"text","name":"x","min_length":8,"max_length":5}]),
        json!([{"type":"text","name":"x","subtype":"custom"}]),
        json!([{"type":"select","name":"x","data_source":"bad"}]),
        json!([{"type":"action_button","name":"x","action_button":{"url":"/plugins/a/../trap"}}]),
        json!([{"type":"select","name":"x","data_source":"dynamic","data_source_url":"file:///x"}]),
        json!([{"type":"checkbox_matrix","name":"x","matrix_config":{"rows":[],"columns":[]}}]),
        json!([{"type":"radio","name":"x","options":[{"text":"x","value":"1"},{"text":"y","value":"1"}]}]),
        json!([{"type":"unknown","name":"x"}]),
        json!([{"type":"text"}]),
        json!({"elements":4}),
    ] {
        assert!(dialog(elements).is_err());
    }
    assert!(Form::parse(&json!({"title":"x","submit_buttons":"absent"})).is_err());
    assert!(Form::parse(&json!({"title":"x","source_url":"javascript:bad()"})).is_err());
    let mut deep = json!([]);
    for _ in 0..4 {
        deep = json!([{"type":"collapsible","collapsible_config":{"elements":deep}}]);
    }
    assert!(dialog(deep).is_err());
}

#[test]
fn all_text_formats_and_typed_values_validate_before_network() -> Result<()> {
    let d = dialog(json!([
        {"type":"textarea","name":"notes","min_length":2,"max_length":10},
        {"type":"text","name":"email","subtype":"email"},
        {"type":"text","name":"url","subtype":"url"},
        {"type":"text","name":"count","subtype":"number"},
        {"type":"text","name":"password","subtype":"password","optional":true},
        {"type":"text","name":"phone","subtype":"tel"},
        {"type":"bool","name":"notify","default":"true"},
        {"type":"radio","name":"kind","options":[{"text":"One","value":"a"}]},
        {"type":"select","name":"list","multiselect":true,"options":[{"text":"One","value":"1"}]},
        {"type":"select","name":"to","data_source":"users"},
        {"type":"select","name":"channel","data_source":"channels","optional":true}
    ]))?;
    let mut v = d.form.defaults();
    assert!(v.flag("notify"));
    assert_eq!(v.text("notes"), "");
    for (key, value) in [
        ("notes", "a"),
        ("email", "bad"),
        ("phone", "bad"),
        ("url", "file:///"),
        ("count", "NaN"),
        ("to", "../"),
        ("kind", "no"),
    ] {
        v.set(key, value);
    }
    let Some(bad) = d.prepare(Action::Submit(None), &v).err() else {
        return Err(INVALID);
    };
    assert_eq!(bad.fields.len(), 8);
    v.set("notes", "eleven letters");
    v.toggle("list", "1");
    assert!(d.form.encode(&v, true).is_err());
    for (key, value) in [
        ("notes", "ok"),
        ("email", "r@a.test"),
        ("phone", "+49 123"),
        ("url", "https://a.test"),
        ("count", "4.25"),
        ("to", "a"),
        ("kind", "a"),
    ] {
        v.set(key, value);
    }
    let encoded = d.form.encode(&v, true).map_err(|_| INVALID)?;
    assert_eq!(encoded.0["count"], 4.25);
    assert_eq!(encoded.0["list"], json!(["1"]));
    assert!(encoded.flag("notify") && !encoded.0.contains_key("password"));
    assert!(d.prepare(Action::Submit(Some("x".into())), &v).is_err());
    Ok(())
}

#[test]
fn nested_sections_matrix_checkbox_defaults_and_submit_buttons() -> Result<()> {
    let form = Form::parse(
        &json!({"title":"Plan","size":"large","submit_buttons":"button","elements":[
            {"type":"collapsible","subtype":"grid","name":"panel","collapsible_config":{"collapsed":true,"elements":[
                {"type":"checkbox_group","name":"tasks","options":[{"text":"Rest","value":"rest"},{"text":"Run","value":"run"}],"default":"run, rest"},
                {"type":"checkbox_matrix","name":"matrix","matrix_config":{"rows":[{"text":"A","value":"a"}],
                 "columns":[{"text":"X","value":"x"},{"text":"Y","value":"y"}],"row_selection":"single"},"default":"a:x"}]}},
            {"type":"select","name":"button","options":[{"text":"Accept","value":"ok"}]}
        ]}),
    )?;
    assert_eq!(form.submit_options().len(), 1);
    let mut v = form.defaults();
    assert!(matches!(
        form.fields[0].kind,
        Kind::Section {
            collapsed: true,
            grid: true,
            ..
        }
    ));
    assert_eq!(form.fields[1].depth, 1);
    assert_eq!(v.list("tasks").count(), 2);
    v.toggle("tasks", "rest");
    v.cell("matrix", "a", "y", true);
    assert_eq!(v.matrix("matrix", "a").collect::<Vec<_>>(), ["y"]);
    let mut d = dialog(json!([]))?;
    d.refresh(form);
    assert!(d.prepare(Action::Submit(None), &v).is_err());
    assert!(d.prepare(Action::Submit(Some("ok".into())), &v).is_ok());
    v.cell("matrix", "a", "x", false);
    assert!(d.prepare(Action::Submit(Some("ok".into())), &v).is_err());
    v.cell("matrix", "a", "x", true);
    v.cell("matrix", "a", "y", true);
    assert_eq!(v.list("matrix").count(), 0);
    Ok(())
}

#[test]
fn timezone_and_calendar_constraints_do_not_shift_days() -> Result<()> {
    let date = DateSpec::parse(
        &json!({"type":"date","datetime_config":{"min_date":"2025-01-08","max_date":"2025-01-15","location_timezone":"Asia/Tokyo"}}),
    )?;
    assert_eq!(date.encode("2025-01-10")?, "2025-01-10");
    assert!(date.encode("2025-01-01").is_err() && date.encode("2025-01-18").is_err());
    assert!(date.limits().contains("Asia/Tokyo"));
    let t = DateSpec::parse(
        &json!({"type":"datetime","datetime_config":{"location_timezone":"America/New_York","time_interval":15}}),
    )?;
    assert_eq!(t.display("2025-01-10T01:00:00Z"), "2025-01-09 20:00:00");
    assert_eq!(t.encode("2025-01-09 20:00:00")?, "2025-01-10T01:00:00Z");
    assert!(t.encode("2025-03-09 02:45").is_err());
    assert!(t.encode("2025-11-02 01:45").is_err());
    assert_eq!(t.display("invalid"), "invalid");
    for relative in [
        "today",
        "tomorrow",
        "yesterday",
        "+2d",
        "-1w",
        "+3m",
        "+4H",
        "-30M",
        "+90S",
    ] {
        assert!(t.encode(relative).is_ok());
    }
    assert!(t.encode("+1x").is_err());
    let d = dialog(json!([{"name":"when","type":"datetime","default":"tomorrow"}]))?;
    assert!(d.prepare(Action::Submit(None), &d.form.defaults()).is_ok());
    Ok(())
}

fn run(s: &crate::Session, d: &Dialog, action: Action, v: &Answers) -> Result<Reply> {
    let request = d.prepare(action, v).map_err(|_| INVALID)?;
    let ticket = Id::new_v4();
    match s.execute(Command::Dialog(ticket, Box::new(request)))? {
        Event::Dialog(id, result) if id == ticket => result,
        _ => Err(INVALID),
    }
}
fn expected(url: &str, data: &Value) -> Value {
    json!({"channel_id":"c","team_id":"t","user_id":"reader","callback_id":"cb","state":"opaque","url":url,"cancelled":false,"submission":data})
}

#[test]
fn only_account_api_gets_callback_lookup_state_refresh_and_execute() -> fixture::Test {
    let mut refresh = expected(
        "https://service.test/refresh",
        &json!({"selected_field":"a","a":"value"}),
    );
    refresh["type"] = json!("refresh");
    let mut cancelled = expected(DEST, &json!({}));
    cancelled["cancelled"] = Value::Bool(true);
    let lookup = expected(
        "https://search.test/q",
        &json!({"selected_field":"q","query":"jum","a":"value"}),
    );
    fixture::run(vec![
        Exchange::new("POST","actions/dialogs/lookup",json!({"items":[{"text":"Jump","value":"1"}]})).expect(lookup),
        Exchange::new("POST","actions/dialogs/execute",json!({"trigger_id":"abc"}))
            .expect(json!({"url":"https://host.test/execute","context":{"id":"3"},"team_id":"t","channel_id":"c"})),
        Exchange::new("POST",SUBMIT,json!({"type":"form","form":{"title":"Reloaded","size":"medium","notify_on_cancel":true,"state":"opaque"}})).expect(refresh),
        Exchange::new("POST",SUBMIT,json!({})).expect(cancelled),
    ],|s|{
        let mut d=dialog(json!([
            {"type":"text","name":"a","default":"value","refresh":true},
            {"type":"select","name":"q","data_source":"dynamic","data_source_url":"https://search.test/q"},
            {"type":"action_button","name":"open","action_button":{"url":"https://host.test/execute","context":{"id":"3"}}}
        ]))?;
        let v=d.form.defaults();
        assert!(d.form.can_refresh());
        assert!(d.prepare(Action::Execute("q".into()),&v).is_err());
        assert!(d.prepare(Action::Refresh(Some("q".into())),&v).is_err());
        assert!(d.prepare(Action::Lookup{field:"a".into(),query:String::new()},&v).is_err());
        assert!(matches!(run(s,&d,Action::Lookup{field:"q".into(),query:"jum".into()},&v)?,Reply::Options(choices) if choices[0].value=="1"));
        assert!(matches!(run(s,&d,Action::Execute("open".into()),&v)?,Reply::Trigger(id) if id=="abc"));
        let Reply::Refreshed(form)=run(s,&d,Action::Refresh(Some("a".into())),&v)? else{return Err(INVALID.into())};
        d.refresh(*form);
        assert!(matches!(run(s,&d,Action::Cancel,&v)?,Reply::Complete));
        Ok(())
    })
}

#[test]
fn retain_submitted_values_across_steps_and_correct_server_errors() -> fixture::Test {
    let first = expected(DEST, &json!({"n":2}));
    let second = expected(DEST, &json!({"n":2,"flag":false}));
    fixture::run(vec![
        Exchange::new("POST",SUBMIT,json!({"error":"Try again","errors":{"n":"Already taken"}})).expect(first.clone()),
        Exchange::new("POST",SUBMIT,json!({"type":"form","form":{"title":"Next","state":"opaque","elements":[{"name":"flag","type":"bool"}]}})).expect(first),
        Exchange::new("POST",SUBMIT,json!({"type":"unexpected"})).expect(second.clone()),
        Exchange::new("POST",SUBMIT,json!({"type":"ok"})).expect(second)
    ],|s|{
        let mut d=dialog(json!([{"type":"text","name":"n","subtype":"number","default":"2"}]))?;
        let v=d.form.defaults();
        assert!(matches!(run(s,&d,Action::Submit(None),&v)?,Reply::Rejected(error) if error.message=="Try again"&&error.fields["n"]=="Already taken"));
        let Reply::Next(next,answers,files)=run(s,&d,Action::Submit(None),&v)? else{return Err(INVALID.into())};
        d.advance(*next,answers,files);
        let v=d.form.defaults();
        assert!(d.prepare(Action::Cancel,&v).is_err());
        assert!(run(s,&d,Action::Submit(None),&v).is_err());
        assert!(matches!(run(s,&d,Action::Submit(None),&v)?,Reply::Complete));
        Ok(())
    })
}

#[test]
fn cancellation_and_attached_files_never_go_to_the_callback_directly() -> fixture::Test {
    let mut submit = expected(DEST, &json!({"files":"a,b"}));
    submit["file_ids"] = json!(["a", "b"]);
    fixture::run(
        vec![Exchange::new("POST", SUBMIT, json!(null)).expect(submit)],
        |s| {
            let d = dialog(
                json!([{"name":"files","type":"file","default":"a,b","allow_multiple":true}]),
            )?;
            let mut v = d.form.defaults();
            let data = || Attachment::local("unused".into());
            let upload = |field: &str, files: Vec<Attachment>, control| Action::Upload {
                field: field.into(),
                files,
                control,
            };
            assert!(
                d.prepare(upload("other", vec![data()], Control::default()), &v)
                    .is_err()
            );
            assert!(
                d.prepare(upload("files", vec![data(); 10], Control::default()), &v)
                    .is_err()
            );
            let control = Control::default();
            assert!(control.cancel());
            assert!(run(s, &d, upload("files", vec![data()], control), &v).is_err());
            assert!(matches!(
                run(s, &d, Action::Submit(None), &v)?,
                Reply::Complete
            ));
            v.set("files", json!(["../"]));
            assert!(d.prepare(Action::Submit(None), &v).is_err());
            Ok(())
        },
    )
}

#[test]
fn populated_single_file_and_combined_upload_budgets_are_checked() -> fixture::Test {
    fixture::run(vec![], |s| {
        let mut d = dialog(json!([{"name":"file","type":"file","display_name":"Document"}]))?;
        let mut v = d.form.defaults();
        let file = Attachment::from_result(&json!({"id":"abc","name":"a.png"})).ok_or(INVALID)?;
        let request = d
            .prepare(
                Action::Upload {
                    field: "file".into(),
                    files: vec![file],
                    control: Control::default(),
                },
                &v,
            )
            .map_err(|_| INVALID)?;
        assert!(request.uploading());
        assert!(matches!(s.dialog_request(request)?,Reply::Uploaded(files) if files[0].id=="abc"));
        v.set("file", json!(["abc", "def"]));
        assert!(d.prepare(Action::Submit(None), &v).is_err());
        let next = Form::parse(
            &json!({"title":"Files","callback_id":"next","submit_label":"Send","icon_url":"/api/v4/files/abc",
            "elements":[{"name":"a","type":"file","allow_multiple":true},{"name":"b","type":"file","allow_multiple":true}]}),
        )?;
        let previous = (0..8).map(|i| i.to_string()).collect::<Vec<_>>();
        d.advance(next, Answers::default(), previous);
        v.set("a", json!(["9", "10"]));
        v.set("b", json!(["0"]));
        assert!(d.prepare(Action::Submit(None), &v).is_ok());
        v.set("b", json!(["11"]));
        assert!(d.prepare(Action::Submit(None), &v).is_err());
        v.set("b", json!(["1", "2", "3", "4", "5", "6", "7", "8", "9"]));
        assert!(d.prepare(Action::Submit(None), &v).is_err());
        Ok(())
    })
}

#[test]
fn malformed_open_requests_and_scoped_refresh_bounds_are_enforced() -> fixture::Test {
    assert!(Open::parse(&Value::Null).is_none());
    assert!(endpoint("/plugins/integration/id"));
    assert!(!endpoint("/plugins/a//login"));
    let fields = (0..161)
        .map(|i| json!({"name":i.to_string(),"type":"text"}))
        .collect();
    assert!(dialog(Value::Array(fields)).is_err());
    let d = Form::parse(
        &json!({"title":"Date","source_url":"https://host.test/reload","elements":[{
        "type":"datetime","name":"date","datetime_config":{"min_date":"2025-01-03T10:00:00Z","max_date":"2025-01-03T12:00:00Z","location_timezone":"UTC"}}]}),
    )?;
    let Some(Kind::Date(spec)) = d.find("date").map(|e| &e.kind) else {
        return Err(INVALID.into());
    };
    assert!(spec.encode("2025-01-03 14:30").is_err());
    assert!(spec.limits().contains("Until"));
    let mut dia = dialog(json!([]))?;
    dia.refresh(d);
    let mut body = expected("https://host.test/reload", &json!({}));
    body["type"] = json!("refresh");
    body["state"] = json!("");
    fixture::run(
        vec![Exchange::new("POST", SUBMIT, json!({})).expect(body)],
        |s| {
            assert!(matches!(
                run(s, &dia, Action::Refresh(None), &Answers::default())?,
                Reply::Complete
            ));
            Ok(())
        },
    )
}

#[test]
fn refresh_keeps_compatible_edits_and_never_exposes_passwords() -> Result<()> {
    let form = |kind: &str| {
        Form::parse(&json!({"title":"Schedule","elements":[
            {"name":"scope","type":"text","subtype":kind},
            {"name":"x","type":"text"},
            {"name":"choices","type":"select","multiselect":true,"options":[{"text":"A","value":"a"}]},
            {"name":"matrix","type":"checkbox_matrix","matrix_config":{"rows":[{"text":"A","value":"a"}],"columns":[{"text":"B","value":"b"}]}},
            {"name":"date","type":"date"},
            {"name":"checkbox","type":"bool"}
        ]}))
    };
    let before = form("password")?;
    let mut values = before.defaults();
    values.set("scope", "secret");
    values.set("x", "edited");
    values.set("date", "2026-03-01");
    values.set("choices", json!(["a", "removed"]));
    values.set("matrix", json!(["a:b,removed"]));
    let keys = values.0.keys().cloned().collect();
    let next = form("text")?.refreshed(&before, &values, &keys);
    assert_eq!(next.text("scope"), "");
    assert_eq!(next.text("x"), "edited");
    assert_eq!(next.text("date"), "2026-03-01");
    assert_eq!(next.0["choices"], json!(["a"]));
    assert_eq!(next.0["matrix"], json!(["a:b"]));
    Ok(())
}

#[test]
fn scalar_and_array_defaults_retain_zero_and_leave_radio_unset() -> Result<()> {
    let d = dialog(json!([
        {"name":"n","type":"text","subtype":"number","default":0},
        {"name":"b","type":"bool","default":" YES "},
        {"name":"f","type":"bool","default":false},
        {"name":"r","type":"radio","optional":true,"options":[{"text":"First","value":1}]},
        {"name":"zero","type":"radio","default":0,"options":[{"text":"Zero","value":0}]},
        {"name":"options","type":"select","multiselect":true,"options":[{"text":"One","value":1},{"text":"None","value":0}],"default":[0,"unknown",0,1]},
        {"name":"dynamic","type":"select","multiselect":true,"data_source":"dynamic","data_source_url":DEST,"default":["a,b"," a,b ","c"]},
        {"name":"bad","type":"radio","optional":true,"default":"outdated","options":[{"text":"New","value":"1"}]}
    ]))?;
    let answers = d.form.defaults();
    assert_eq!(answers.text("n"), "0");
    assert!(answers.flag("b") && !answers.flag("f"));
    assert_eq!(answers.text("r"), "");
    assert_eq!(answers.text("bad"), "");
    assert_eq!(answers.text("zero"), "0");
    let values = d.form.encode(&answers, true).map_err(|_| INVALID)?;
    assert_eq!(values.0["n"], 0);
    assert_eq!(values.0["options"], json!(["0", "1"]));
    assert_eq!(values.0["dynamic"], json!(["a,b", "c"]));
    Ok(())
}

#[test]
fn refresh_drops_removed_rows_choices_and_incompatible_selections() -> Result<()> {
    let form = |id: &str, multi| {
        Form::parse(&json!({"title":"Schedule","elements":[
            {"name":"scope","type":"select","multiselect":multi,"options":[{"text":"Current","value":"current"}]},
            {"name":"choice","type":"radio","options":[{"text":"Allowed","value":id}]},
            {"name":"grid","type":"checkbox_matrix","matrix_config":{"rows":[{"text":"Row","value":id}],"columns":[{"text":"Q","value":"q"}]}},
            {"name":"untouched","type":"text","optional":true}
        ]}))
    };
    let original = form("old", true)?;
    let mut answers = original.defaults();
    answers.set("scope", json!(["current"]));
    answers.set("choice", "old");
    answers.set("grid", json!(["old:q"]));
    let keys = answers.0.keys().cloned().collect();
    answers.0.remove("untouched");
    let new = form("new", false)?;
    let mut next = new.refreshed(&original, &answers, &keys);
    assert_eq!(next.text("scope"), "");
    assert_eq!(next.text("choice"), "");
    assert_eq!(next.0["grid"], json!([]));
    next.set("grid", json!(["malformed"]));
    assert!(
        new.encode(&next, true)
            .is_err_and(|e| e.fields.contains_key("grid"))
    );
    assert!(super::form::choices(&Value::Array(vec![Value::Null; 1001])).is_err());
    let date = DateSpec::parse(&json!({"type":"date"}))?;
    assert_eq!(date.limits(), "");
    Ok(())
}

#[test]
fn invalid_execute_or_cancel_response_cannot_create_a_dialog() -> fixture::Test {
    let d = dialog(json!([{"type":"action_button","name":"open","action_button":{"url":DEST}}]))?;
    fixture::run(
        vec![
            Exchange::new(
                "POST",
                "actions/dialogs/execute",
                json!({"trigger_id":"invalid/trigger"}),
            )
            .expect(json!({"url":DEST,"team_id":"t","channel_id":"c"})),
            Exchange::new(
                "POST",
                SUBMIT,
                json!({"type":"form","form":{"title":"Bad cancel response"}}),
            ),
            Exchange::new(
                "POST",
                SUBMIT,
                json!({"errors":{"file":"  ","form":"Invalid"}}),
            ),
        ],
        |s| {
            let v = d.form.defaults();
            assert!(run(s, &d, Action::Execute("open".into()), &v).is_err());
            assert!(run(s, &d, Action::Cancel, &v).is_err());
            let Reply::Rejected(error) = run(s, &d, Action::Submit(None), &v)? else {
                return Err(INVALID.into());
            };
            assert_eq!(error.fields.len(), 1);
            assert!(error.fields.contains_key("form"));
            Ok(())
        },
    )
}
