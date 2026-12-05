use super::*;

#[test]
fn normalize_adds_https_and_strips_one_slash() {
    assert_eq!(normalize("werbot.net"), Ok(CLOUD.to_string()));
    assert_eq!(normalize(" https://werbot.net/ "), Ok(CLOUD.to_string()));
    assert_eq!(
        normalize("http://127.0.0.1:8080"),
        Ok("http://127.0.0.1:8080".to_string())
    );
}

#[test]
fn normalize_rejects_bad_servers() {
    for input in [
        "",
        "ftp://werbot.net",
        "https://werbot.net/api",
        "https://werbot.net?x=1",
    ] {
        assert!(normalize(input).is_err(), "{input}");
    }
}

#[test]
fn parses_both_sign_in_lines() {
    assert_eq!(
        parse_sign_in("Opening the browser to log in: https://w.example.com/oauth/authorize?a=1"),
        Some("https://w.example.com/oauth/authorize?a=1".to_string())
    );
    assert_eq!(
        parse_sign_in("Open this URL in a browser: http://127.0.0.1:8080/oauth/authorize"),
        Some("http://127.0.0.1:8080/oauth/authorize".to_string())
    );
    assert_eq!(parse_sign_in("Logged in to https://w.example.com"), None);
    assert_eq!(parse_sign_in("Opening the browser to log in: nope"), None);
}

#[test]
fn auth_transitions() {
    let mut auth = Auth::form(CLOUD);
    assert_eq!(auth.phase, Phase::Form);
    auth.fail("denied");
    assert_eq!(auth.phase, Phase::Error);
    assert_eq!(auth.error.as_deref(), Some("denied"));

    let auth = Auth::waiting("https://w.example.com".into());
    assert_eq!(auth.phase, Phase::Waiting);
    assert_eq!(auth.server, "https://w.example.com");
}
