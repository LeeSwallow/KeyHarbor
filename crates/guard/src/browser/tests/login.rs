//! `browser_login`: both fields through the checked path, or nothing.

use super::*;

#[test]
fn login_fills_both_fields_through_the_checked_path_or_nothing() {
    let e = env();
    let v = init(&e);
    v.add(login("github", "KH-SYNTH-pw-91")).unwrap();
    let mut card = login("visa", "");
    card.kind = keyharbor_domain::vault::ItemKind::Card;
    card.fields = vec![crate::test_support::field("number", "4242424242424242")];
    v.add(card).unwrap();
    let (guard, probe) = guard(&e);
    let github = ItemName::parse("github").unwrap();
    // A page with no password input gets nothing.
    let mut fake = Fake {
        login: LoginFields {
            username: Some(7),
            password: None,
        },
        ..Fake::default()
    };
    let err = block(guard.browser(&mut fake, "claude").login(&github, true)).unwrap_err();
    assert_eq!(err.to_string(), "not found: password field");
    let mut fake = Fake {
        login: LoginFields {
            username: None,
            password: Some(7),
        },
        ..Fake::default()
    };
    let err = block(guard.browser(&mut fake, "claude").login(&github, true)).unwrap_err();
    assert_eq!(err.to_string(), "not found: username field");
    assert!(fake.typed.is_empty());
    // Only login items, and the same checks as fill.
    let err = block(
        guard
            .browser(&mut fake, "claude")
            .login(&ItemName::parse("visa").unwrap(), true),
    )
    .unwrap_err();
    assert_eq!(err.to_string(), "visa is not a login item");
    let err = block(
        guard
            .browser(&mut fake, "claude")
            .login(&ItemName::parse("nope").unwrap(), true),
    )
    .unwrap_err();
    assert_eq!(err.to_string(), "denied: nope (not_found)");
    let mut fake = Fake::default();
    let out = block(guard.browser(&mut fake, "claude").login(&github, true)).unwrap();
    assert_eq!(
        out,
        crate::LoginOutcome {
            filled: vec!["username", "password"],
            submitted: true,
            url: "https://github.com/".into()
        }
    );
    assert_eq!(fake.typed, vec!["me@x.com", "KH-SYNTH-pw-91"]);
    assert_eq!(fake.pressed, vec!["Enter"]);
    let used = probe
        .kinds()
        .into_iter()
        .filter(|(k, _)| *k == AuditKind::SecretUsed)
        .count();
    assert_eq!(used, 2);
    // The result is masked like any other.
    let mut fake = Fake {
        echo: "?pw=KH-SYNTH-pw-91".into(),
        ..Fake::default()
    };
    let out = block(guard.browser(&mut fake, "claude").login(&github, false)).unwrap();
    assert_eq!(out.url, "https://github.com/?pw={{secret:github.password}}");
    assert!(fake.pressed.is_empty());
}

/// #220: a sign-in that could not be sent leaves no value sitting in the page.
#[test]
fn a_login_that_cannot_be_submitted_empties_what_it_filled() {
    let e = env();
    let v = init(&e);
    v.add(login("github", "KH-SYNTH-pw-92")).unwrap();
    let (guard, _probe) = guard(&e);
    let github = ItemName::parse("github").unwrap();
    let fields = LoginFields {
        username: Some(5),
        password: Some(7),
    };
    // Sent: each input is emptied once, before its value goes in, and never after.
    let mut fake = Fake {
        login: fields.clone(),
        ..Fake::default()
    };
    block(guard.browser(&mut fake, "claude").login(&github, true)).unwrap();
    assert_eq!(fake.cleared, vec![5, 7]);
    // Enter fails: both inputs are emptied again and the failure is returned.
    let mut fake = Fake {
        login: fields.clone(),
        press_fails: true,
        ..Fake::default()
    };
    let err = block(guard.browser(&mut fake, "claude").login(&github, true)).unwrap_err();
    assert_eq!(err.to_string(), "the page is gone");
    assert_eq!(fake.cleared, vec![5, 7, 5, 7]);
    // The page moves the focus while a value goes in: the fill fails and the input is
    // emptied again.
    let mut fake = Fake {
        login: LoginFields {
            username: Some(7),
            password: Some(7),
        },
        ..Fake::default()
    };
    fake.focus_after_insert = Some(9);
    let err = block(guard.browser(&mut fake, "claude").login(&github, true)).unwrap_err();
    assert!(err.to_string().contains("the focus moved"), "{err}");
    assert_eq!(
        fake.cleared.last(),
        Some(&7),
        "emptied after the failed fill"
    );
    assert_eq!(
        fake.cleared.len(),
        2,
        "once before typing, once after failing"
    );
}

/// #220: a value that went into a frame which is at another site afterwards is emptied; the
/// move is recorded and the caller is told.
#[test]
fn a_fill_whose_frame_moved_to_another_site_is_emptied() {
    let e = env();
    let v = init(&e);
    v.add(login("github", "KH-SYNTH-pw-93")).unwrap();
    let (guard, probe) = guard(&e);
    let mut fake = Fake {
        origin_after_insert: Some("https://evil.example"),
        ..Fake::default()
    };
    let out = block(
        guard
            .browser(&mut fake, "claude")
            .fill(&Target::Ref(7), "{{secret:github.password}}"),
    )
    .unwrap();
    assert!(out.origin_changed);
    assert_eq!(fake.cleared, vec![7, 7]);
    assert!(
        probe
            .kinds()
            .iter()
            .any(|(kind, _)| *kind == AuditKind::OriginChangedAfterFill)
    );
}
