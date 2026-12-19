//! The app's command layer over a temporary vault (file key store), without a window.

use keyharbor_app::{Ctx, KeyStores, SystemClock, commands};
use std::sync::Mutex;

/// A clipboard in memory: tests must not touch the real one.
#[derive(Default)]
struct Board(Mutex<Vec<(String, bool)>>, Mutex<Vec<i64>>);
impl keyharbor_app::clipboard::Clipboard for Board {
    fn copy(&self, text: &str, concealed: bool) -> anyhow::Result<i64> {
        let mut copies = self.0.lock().unwrap();
        copies.push((text.to_owned(), concealed));
        Ok(copies.len() as i64)
    }
    fn clear_if_unchanged(&self, token: i64) {
        self.1.lock().unwrap().push(token);
    }
}
use keyharbor_core::{ItemSource, ItemStatus, NewItem, Vault, request};
use keyharbor_domain::{
    SessionName,
    ports::{AuditStore, SessionStore},
    request::VaultRequestStatus,
    vault::{Description, FieldName, ItemKind, ItemName, Origin},
};
use keyharbor_keystore::FileKeyStore;
use keyharbor_sqlite::SqliteStore;
use std::{path::Path, sync::Arc};
use zeroize::Zeroizing;

fn ctx_with(dir: &Path, board: Arc<Board>) -> Ctx {
    let keys_dir = dir.join("keys");
    let keys: KeyStores = Arc::new(move || Box::new(FileKeyStore::new(keys_dir.clone())));
    Ctx::new(
        dir.join("data"),
        keys,
        Arc::new(SystemClock),
        "keyharbor".into(),
        board,
        Arc::new(keyharbor_app::auth::NoneAuth),
    )
}
fn ctx(dir: &Path) -> Ctx {
    ctx_with(dir, Arc::default())
}

fn rule(agent: &str, resource: &str, target: &str, effect: &str) -> commands::RuleForm {
    commands::RuleForm {
        agent: agent.into(),
        resource: resource.into(),
        target: target.into(),
        effect: effect.into(),
    }
}
fn login(name: &str, status: ItemStatus) -> NewItem {
    NewItem {
        name: ItemName::parse(name).unwrap(),
        kind: ItemKind::Login,
        fields: vec![(
            FieldName::parse("password").unwrap(),
            Zeroizing::new("pw-SECRET-1".into()),
        )],
        origins: vec![Origin::parse("https://github.com").unwrap()],
        origin_binding: None,
        status,
        source: ItemSource::Generated,
        details: Default::default(),
    }
}

#[test]
fn without_a_vault_the_app_says_so_and_makes_no_key() {
    let tmp = tempfile::tempdir().unwrap();
    let c = ctx(tmp.path());
    assert!(!commands::overview(&c).unwrap().vault_ready);
    assert!(commands::items(&c).unwrap().is_empty());
    assert!(commands::reveal(&c, "github", "password").is_err());
    assert!(!tmp.path().join("keys").exists(), "no key was created");
}

#[test]
fn items_carry_no_value_until_revealed_and_a_reveal_is_recorded() {
    let tmp = tempfile::tempdir().unwrap();
    let c = ctx(tmp.path());
    let vault = Vault::init(
        SqliteStore::open(&tmp.path().join("data")).unwrap(),
        Box::new(FileKeyStore::new(tmp.path().join("keys"))),
        Arc::new(SystemClock),
    )
    .unwrap();
    vault.add(login("github", ItemStatus::Active)).unwrap();
    let listed = serde_json::to_string(&commands::items(&c).unwrap()).unwrap();
    assert!(!listed.contains("pw-SECRET-1"), "{listed}");
    assert!(listed.contains("{{secret:github.password}}"));
    assert_eq!(
        commands::reveal(&c, "github", "password").unwrap(),
        "pw-SECRET-1"
    );
    let audit = commands::audit(&c, 10).unwrap();
    assert_eq!(audit[0].kind, "value_revealed");
    assert!(
        !serde_json::to_string(&audit)
            .unwrap()
            .contains("pw-SECRET-1")
    );
}

#[test]
fn the_inbox_lists_requests_and_drafts_and_settles_them() {
    let tmp = tempfile::tempdir().unwrap();
    let c = ctx(tmp.path());
    let vault = Vault::init(
        SqliteStore::open(&tmp.path().join("data")).unwrap(),
        Box::new(FileKeyStore::new(tmp.path().join("keys"))),
        Arc::new(SystemClock),
    )
    .unwrap();
    vault.add(login("shop", ItemStatus::Draft)).unwrap();
    vault.add(login("old", ItemStatus::Draft)).unwrap();
    let store = SqliteStore::open(&tmp.path().join("data")).unwrap();
    let id = request::ask(
        &store,
        &SystemClock,
        "codex",
        request::Ask {
            kind: ItemKind::Card,
            name: ItemName::parse("visa").unwrap(),
            reason: Description::parse("<b>checkout</b>").unwrap(),
            origin: None,
        },
    )
    .unwrap();
    let inbox = commands::inbox(&c).unwrap();
    assert_eq!(inbox.requests.len(), 1);
    assert_eq!(inbox.drafts.len(), 2);

    commands::decline_request(&c, &id.to_string()).unwrap();
    assert_eq!(
        request::status(&store, &SystemClock, id).unwrap().status,
        VaultRequestStatus::Declined
    );
    assert_eq!(commands::confirm_draft(&c, "shop").unwrap(), "shop");
    commands::discard_draft(&c, "old").unwrap();
    let inbox = commands::inbox(&c).unwrap();
    assert!(inbox.requests.is_empty() && inbox.drafts.is_empty());
    assert!(
        store
            .list_audit(None)
            .unwrap()
            .iter()
            .all(|r| !format!("{r:?}").contains("pw-SECRET"))
    );
}

#[test]
fn sessions_show_their_sites() {
    let tmp = tempfile::tempdir().unwrap();
    let c = ctx(tmp.path());
    let store = SqliteStore::open(&tmp.path().join("data")).unwrap();
    store.create(SessionName::parse("work").unwrap()).unwrap();
    let sessions = commands::sessions(&c).unwrap();
    assert_eq!(
        (sessions[0].name.as_str(), sessions[0].state),
        ("work", "stopped")
    );
    assert!(sessions[0].sites.is_empty());
    assert!(!sessions[0].live && !sessions[0].recoverable);
}

fn init_vault(dir: &Path) -> Vault {
    Vault::init(
        SqliteStore::open(&dir.join("data")).unwrap(),
        Box::new(FileKeyStore::new(dir.join("keys"))),
        Arc::new(SystemClock),
    )
    .unwrap()
}
fn ask_card(dir: &Path) -> String {
    let store = SqliteStore::open(&dir.join("data")).unwrap();
    request::ask(
        &store,
        &SystemClock,
        "codex",
        request::Ask {
            kind: ItemKind::Card,
            name: ItemName::parse("visa").unwrap(),
            reason: Description::parse("checkout").unwrap(),
            origin: Some(Origin::parse("https://shop.example").unwrap()),
        },
    )
    .unwrap()
    .to_string()
}

#[test]
fn the_secure_form_shows_the_request_and_stores_what_the_person_typed() {
    let tmp = tempfile::tempdir().unwrap();
    let c = ctx(tmp.path());
    init_vault(tmp.path());
    let id = ask_card(tmp.path());
    let form = commands::request_form(&c, &id).unwrap();
    assert_eq!(
        (form.agent.as_str(), form.kind, form.reason.as_str()),
        ("codex", "card", "checkout")
    );
    let number = form.fields.iter().find(|f| f.name == "number").unwrap();
    assert!(number.secret);

    let empty = std::collections::BTreeMap::from([("number".to_owned(), String::new())]);
    assert!(commands::fulfill_request(&c, &id, empty).is_err());
    // A card takes fields the person names (R-48); a name no field may have is refused.
    let bad = std::collections::BTreeMap::from([("no-pe".to_owned(), "x".to_owned())]);
    assert!(commands::fulfill_request(&c, &id, bad).is_err());
    let typed = std::collections::BTreeMap::from([("number".to_owned(), "4111-SECRET".to_owned())]);
    let saved = commands::fulfill_request(&c, &id, typed).unwrap();
    assert_eq!((saved.name.as_str(), saved.warnings.len()), ("visa", 0));
    let items = serde_json::to_string(&commands::items(&c).unwrap()).unwrap();
    assert!(items.contains("\"visa\"") && !items.contains("4111-SECRET"));
    assert!(commands::inbox(&c).unwrap().requests.is_empty());
    assert!(commands::handoffs(&c).unwrap().is_empty());
}

#[test]
fn weakening_changes_ask_first_and_stricter_ones_do_not() {
    use keyharbor_app::confirm::Outcome;
    let tmp = tempfile::tempdir().unwrap();
    let c = ctx(tmp.path());
    let allow = || rule("codex", "item", "github", "allow");
    let asked = commands::set_policy(&c, allow(), false).unwrap();
    assert!(
        matches!(&asked, Outcome::Ask { question } if question.contains("policy allow codex item github"))
    );
    assert!(
        commands::policies(&c).unwrap().is_empty(),
        "nothing changed before the person confirmed"
    );
    assert_eq!(
        commands::set_policy(&c, allow(), true).unwrap(),
        Outcome::Done
    );
    assert_eq!(
        commands::set_policy(&c, rule("codex", "domain", "payment", "deny"), false).unwrap(),
        Outcome::Done
    );
    assert_eq!(commands::policies(&c).unwrap().len(), 2);
    assert!(matches!(
        commands::remove_policy(&c, "codex", "domain", "payment", false).unwrap(),
        Outcome::Ask { .. }
    ));
    assert_eq!(
        commands::remove_policy(&c, "codex", "item", "github", false).unwrap(),
        Outcome::Done
    );

    assert!(matches!(
        commands::set_setting(&c, "audit_enabled", "false", false).unwrap(),
        Outcome::Ask { .. }
    ));
    assert_eq!(
        commands::set_setting(&c, "draft_ttl", "3d", false).unwrap(),
        Outcome::Done
    );
    let settings = commands::settings(&c).unwrap();
    let get = |key: &str| {
        settings
            .iter()
            .find(|s| s.key == key)
            .unwrap()
            .value
            .clone()
    };
    assert_eq!(
        (get("audit_enabled"), get("draft_ttl")),
        ("true".to_owned(), "3d".to_owned())
    );
    assert!(matches!(
        commands::set_setting(&c, "clipboard_clear_seconds", "60", false).unwrap(),
        Outcome::Ask { .. }
    ));
    assert!(
        commands::set_setting(&c, "draft_ttl", "soon", true).is_err(),
        "a bad value is an error, not a question"
    );
}

#[test]
fn a_copied_value_is_concealed_and_recorded_and_a_placeholder_is_not_a_value() {
    let tmp = tempfile::tempdir().unwrap();
    let board = Arc::new(Board::default());
    let c = ctx_with(tmp.path(), board.clone());
    init_vault(tmp.path())
        .add(login("github", ItemStatus::Active))
        .unwrap();
    commands::copy_value(&c, "github", "password").unwrap();
    commands::copy_placeholder(&c, "{{secret:github.password}}").unwrap();
    assert!(commands::copy_placeholder(&c, "{{secret:github.password}} and more").is_err());
    assert!(commands::copy_placeholder(&c, "plain text").is_err());
    let copies = board.0.lock().unwrap().clone();
    assert_eq!(
        copies,
        [
            ("pw-SECRET-1".to_owned(), true),
            ("{{secret:github.password}}".to_owned(), false)
        ]
    );
    assert_eq!(commands::audit(&c, 1).unwrap()[0].kind, "value_revealed");
}

#[test]
fn recovering_a_session_needs_the_browser_closed_first() {
    let tmp = tempfile::tempdir().unwrap();
    let c = ctx(tmp.path());
    let store = SqliteStore::open(&tmp.path().join("data")).unwrap();
    let id = store
        .create(SessionName::parse("work").unwrap())
        .unwrap()
        .id
        .to_string();
    let refused = commands::recover_session(&c, &id, false)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("close the session's browser"), "{refused}");
    assert!(
        commands::recover_session(&c, &id, true).is_err(),
        "a stopped session needs no recovery"
    );
    assert!(
        commands::stop_session(&c, &id).is_err()
            || commands::sessions(&c).unwrap()[0].state == "stopped"
    );
}

#[test]
fn items_are_added_changed_and_removed_through_the_guard() {
    use keyharbor_app::{
        commands::{ChangeForm, NewItemForm},
        confirm::Outcome,
    };
    let tmp = tempfile::tempdir().unwrap();
    let c = ctx(tmp.path());
    init_vault(tmp.path());
    let kinds = commands::kinds();
    let login = kinds.iter().find(|k| k.kind == "login").unwrap();
    assert!(login.fields.contains(&commands::FormField {
        name: "password",
        secret: true
    }));
    assert_eq!(login.generates, Some("password"));
    assert!(
        kinds
            .iter()
            .all(|k| k.kind == "login" || k.generates.is_none())
    );
    assert!(
        kinds.iter().all(|k| k.kind != "env"),
        "retired with keyharbor run (R-52)"
    );

    let form = NewItemForm {
        name: "shop".into(),
        kind: "login".into(),
        origins: vec!["https://shop.example".into()],
        values: [("username".to_owned(), "me".to_owned())].into(),
        generate_password: true,
        plain: vec![],
    };
    assert_eq!(commands::add_item(&c, form).unwrap().name, "shop");
    let generated = commands::reveal(&c, "shop", "password").unwrap();
    assert_eq!(generated.chars().count(), 20);
    let bad = NewItemForm {
        name: "x".into(),
        kind: "secret".into(),
        origins: vec![],
        values: Default::default(),
        generate_password: true,
        plain: vec![],
    };
    assert!(
        commands::add_item(&c, bad).is_err(),
        "only a login gets a generated password"
    );

    let new_value = ChangeForm {
        values: [("password".to_owned(), "chosen-1234".to_owned())].into(),
        origins: None,
        ..Default::default()
    };
    assert_eq!(
        commands::edit_item(&c, "shop", new_value, false)
            .unwrap()
            .outcome,
        Outcome::Done
    );
    assert_eq!(
        commands::reveal(&c, "shop", "password").unwrap(),
        "chosen-1234"
    );
    let more_sites = || ChangeForm {
        values: Default::default(),
        origins: Some(vec![
            "https://shop.example".into(),
            "https://pay.example".into(),
        ]),
        ..Default::default()
    };
    assert!(matches!(
        commands::edit_item(&c, "shop", more_sites(), false)
            .unwrap()
            .outcome,
        Outcome::Ask { .. }
    ));
    let item = commands::items(&c)
        .unwrap()
        .into_iter()
        .find(|i| i.name == "shop")
        .unwrap();
    assert_eq!(
        item.origins,
        ["https://shop.example"],
        "nothing changed before the person confirmed"
    );
    assert_eq!(
        commands::edit_item(&c, "shop", more_sites(), true)
            .unwrap()
            .outcome,
        Outcome::Done
    );

    commands::remove_item(&c, "shop").unwrap();
    assert!(commands::items(&c).unwrap().is_empty());
    assert!(commands::remove_item(&c, "shop").is_err());
}

#[test]
fn a_copied_value_is_cleared_after_the_set_time() {
    let tmp = tempfile::tempdir().unwrap();
    let board = Arc::new(Board::default());
    let c = ctx_with(tmp.path(), board.clone());
    init_vault(tmp.path())
        .add(login("github", ItemStatus::Active))
        .unwrap();
    // Shorter than the default is stricter, so it needs no confirmation.
    assert_eq!(
        commands::set_setting(&c, "clipboard_clear_seconds", "5", false).unwrap(),
        keyharbor_app::confirm::Outcome::Done
    );
    let start = std::time::Instant::now();
    commands::copy_value(&c, "github", "password").unwrap();
    while board.1.lock().unwrap().is_empty() && start.elapsed().as_secs() < 15 {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(
        *board.1.lock().unwrap(),
        [1],
        "cleared well before the default 30 s"
    );
    assert!(start.elapsed().as_secs() >= 5);
}

#[test]
fn the_secure_input_window_opens_only_for_a_pending_request() {
    let tmp = tempfile::tempdir().unwrap();
    let c = ctx(tmp.path());
    init_vault(tmp.path());
    assert_eq!(
        commands::request_window_path(&c, None).unwrap(),
        None,
        "nothing waits"
    );
    let id = ask_card(tmp.path());
    let path = format!("index.html?request={id}");
    assert_eq!(
        commands::request_window_path(&c, Some(&id.to_uppercase())).unwrap(),
        Some(path.clone()),
        "the id is written back in one form"
    );
    assert_eq!(commands::request_window_path(&c, None).unwrap(), Some(path));
    for bad in ["x\" onload=\"", "00000000-0000-4000-8000-000000000000"] {
        assert!(
            commands::request_window_path(&c, Some(bad)).is_err(),
            "{bad}"
        );
    }
    commands::decline_request(&c, &id).unwrap();
    assert!(
        commands::request_window_path(&c, Some(&id)).is_err(),
        "no longer pending"
    );
}

#[test]
fn an_item_is_renamed_unless_a_rule_names_it() {
    let tmp = tempfile::tempdir().unwrap();
    let c = ctx(tmp.path());
    init_vault(tmp.path())
        .add(login("github", ItemStatus::Active))
        .unwrap();
    commands::rename_item(&c, "github", "work/github").unwrap();
    let names: Vec<String> = commands::items(&c)
        .unwrap()
        .into_iter()
        .map(|i| i.name)
        .collect();
    assert_eq!(names, ["work/github"]);
    commands::set_policy(&c, rule("codex", "item", "work/github", "deny"), false).unwrap();
    let err = commands::rename_item(&c, "work/github", "gh")
        .unwrap_err()
        .to_string();
    assert!(err.contains("policy rule(s) name this item"), "{err}");
}

#[test]
fn a_site_dropped_on_a_session_is_asked_of_the_extension() {
    use keyharbor_supervisor::bridge::bridge_socket;
    use std::io::{BufRead, BufReader, Write};
    let tmp = tempfile::Builder::new()
        .prefix("kh")
        .tempdir_in("/tmp")
        .unwrap();
    let c = ctx(tmp.path());
    let err = commands::request_site(&c, "work", "https://github.com/x")
        .unwrap_err()
        .to_string();
    assert!(err.contains("extension is not connected"), "{err}");

    std::fs::create_dir_all(tmp.path().join("data/run")).unwrap();
    let listener =
        std::os::unix::net::UnixListener::bind(bridge_socket(&tmp.path().join("data"))).unwrap();
    let bridge = std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        (&stream)
            .write_all(b"{\"outcome\":\"handed_off\",\"cookies\":3}\n")
            .unwrap();
        line
    });
    assert_eq!(
        commands::request_site(&c, "work", "https://github.com/x").unwrap(),
        commands::SiteHandOff::HandedOff { cookies: 3 }
    );
    assert!(bridge.join().unwrap().contains("\"session\":\"work\""));
}

#[test]
fn a_browser_rule_is_added_from_the_window() {
    use keyharbor_app::confirm::Outcome;
    let tmp = tempfile::tempdir().unwrap();
    let c = ctx(tmp.path());
    let deny = rule("codex", "browser", "ego-lite", "deny");
    assert_eq!(
        commands::set_policy(&c, deny, false).unwrap(),
        Outcome::Done
    );
    let rules: Vec<(&str, String)> = commands::policies(&c)
        .unwrap()
        .into_iter()
        .map(|r| (r.resource, r.target))
        .collect();
    assert_eq!(rules, [("browser", "ego-lite".to_owned())]);
}

#[test]
fn a_form_with_an_unknown_field_is_refused_and_stores_nothing() {
    use keyharbor_app::commands::{ChangeForm, NewItemForm};
    let tmp = tempfile::tempdir().unwrap();
    let c = ctx(tmp.path());
    init_vault(tmp.path())
        .add(login("github", ItemStatus::Active))
        .unwrap();
    // "no-pe" sorts before "password": the refusal comes with a value still unread. Every
    // kind takes a field the person names now (R-48), so the refused one is a bad name.
    let values = || {
        [
            ("no-pe".to_owned(), "n-SECRET".to_owned()),
            ("password".to_owned(), "changed-SECRET".to_owned()),
        ]
        .into()
    };
    let change = ChangeForm {
        values: values(),
        origins: None,
        ..Default::default()
    };
    let error = commands::edit_item(&c, "github", change, true).unwrap_err();
    assert!(!format!("{error:#}").contains("SECRET"), "{error:#}");
    let new = NewItemForm {
        name: "shop".into(),
        kind: "login".into(),
        origins: vec![],
        values: values(),
        generate_password: false,
        plain: vec![],
    };
    let error = commands::add_item(&c, new).unwrap_err();
    assert!(!format!("{error:#}").contains("SECRET"), "{error:#}");
    assert_eq!(
        commands::reveal(&c, "github", "password").unwrap(),
        "pw-SECRET-1"
    );
    assert_eq!(commands::items(&c).unwrap().len(), 1, "no shop");
}

#[test]
fn the_notices_and_the_usage_record_screen_call_the_same_records_denials() {
    use keyharbor_domain::audit::{AuditEvent, AuditKind};
    let tmp = tempfile::tempdir().unwrap();
    let c = ctx(tmp.path());
    let store = SqliteStore::open(&tmp.path().join("data")).unwrap();
    for kind in AuditKind::ALL {
        let event = AuditEvent::new("codex", kind, "x").item(kind.as_str());
        store.record(&event).unwrap();
    }
    let screen: Vec<String> = commands::audit(&c, 50)
        .unwrap()
        .into_iter()
        .filter(|e| e.denied)
        .map(|e| e.kind)
        .collect();
    let mut noticed: Vec<String> = commands::snapshot(&c)
        .unwrap()
        .denials
        .into_iter()
        .filter_map(|(_, _, item)| item)
        .collect();
    noticed.sort();
    let mut expected = screen.clone();
    expected.sort();
    assert_eq!(noticed, expected);
    assert_eq!(
        expected,
        [
            "navigation_denied",
            "secret_denied",
            "secret_denied_suppressed"
        ],
        "a suppressed run of refusals is a denial too (J-200)"
    );
}

#[test]
fn settings_say_which_change_asks_first() {
    use keyharbor_app::commands::WeakeningDto;
    let tmp = tempfile::tempdir().unwrap();
    let c = ctx(tmp.path());
    let settings = commands::settings(&c).unwrap();
    let weakening = |key: &str| &settings.iter().find(|s| s.key == key).unwrap().weakening;
    assert_eq!(
        weakening("clipboard_clear_seconds"),
        &WeakeningDto::Above { than: "30" }
    );
    assert_eq!(
        weakening("upload_max_files"),
        &WeakeningDto::Above { than: "10" }
    );
    assert_eq!(
        weakening("audit_enabled"),
        &WeakeningDto::SetTo { value: "false" }
    );
    assert_eq!(weakening("upload_dirs"), &WeakeningDto::AnyChange);
    assert_eq!(weakening("notify_denials"), &WeakeningDto::Never);
    assert_eq!(
        weakening("request_ttl_hours"),
        &WeakeningDto::Above { than: "24" }
    );
    assert_eq!(weakening("max_drafts"), &WeakeningDto::Above { than: "20" });
    assert_eq!(weakening("session_start_seconds"), &WeakeningDto::Never);
    assert_eq!(weakening("browser_call_seconds"), &WeakeningDto::Never);
    let json = serde_json::to_string(weakening("clipboard_clear_seconds")).unwrap();
    assert_eq!(json, r#"{"when":"above","than":"30"}"#);
}

#[test]
fn a_common_secret_value_comes_back_as_a_warning_without_the_value() {
    use keyharbor_app::commands::{ChangeForm, NewItemForm, ValueWarningDto};
    let tmp = tempfile::tempdir().unwrap();
    let c = ctx(tmp.path());
    init_vault(tmp.path());
    let form = NewItemForm {
        name: "me".into(),
        kind: "identity".into(),
        origins: vec![],
        values: [
            ("full_name".to_owned(), "Hong".to_owned()),
            ("military_service".to_owned(), "해당없음".to_owned()),
            (
                "veterans".to_owned(),
                "보훈 대상 아님 (확인서 2024)".to_owned(),
            ),
        ]
        .into(),
        generate_password: false,
        plain: vec![],
    };
    let saved = commands::add_item(&c, form).unwrap();
    assert_eq!(
        saved.warnings,
        [ValueWarningDto {
            item: "me".into(),
            field: "military_service".into(),
            reason: "common_word",
        }]
    );
    let shown = serde_json::to_string(&saved).unwrap();
    assert!(
        !shown.contains("해당없음") && !shown.contains("Hong"),
        "{shown}"
    );

    let change = ChangeForm {
        values: [("note".to_owned(), "N/A".to_owned())].into(),
        origins: None,
        ..Default::default()
    };
    let edited = commands::edit_item(&c, "me", change, false).unwrap();
    let shown = serde_json::to_string(&edited).unwrap();
    assert!(shown.contains(r#""outcome":"done""#), "{shown}");
    assert!(shown.contains(r#""reason":"too_short_to_mask""#), "{shown}");
    assert!(!shown.contains("N/A"), "{shown}");
}

#[test]
fn an_answer_with_a_common_secret_value_warns_without_the_value() {
    let tmp = tempfile::tempdir().unwrap();
    let c = ctx(tmp.path());
    init_vault(tmp.path());
    let id = ask_card(tmp.path());
    let typed = std::collections::BTreeMap::from([
        ("number".to_owned(), "4111-SECRET".to_owned()),
        ("cvc".to_owned(), "0000".to_owned()),
    ]);
    let saved = commands::fulfill_request(&c, &id, typed).unwrap();
    let shown = serde_json::to_string(&saved).unwrap();
    assert_eq!(saved.warnings.len(), 1, "{shown}");
    assert!(
        shown.contains(r#""field":"cvc""#) && shown.contains("too_simple"),
        "{shown}"
    );
    assert!(
        !shown.contains("0000") && !shown.contains("4111-SECRET"),
        "{shown}"
    );
}
