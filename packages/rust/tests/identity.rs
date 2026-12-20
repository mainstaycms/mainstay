use std::time::Duration;

use app::identity::mail::{Invitation, ResetLink};
use app::identity::throttle;
use laravel::db::{self, col};
use laravel::mail;
use laravel::testing::prelude::*;

const PASSWORD: &str = "fake test password";
const SESSION: &str = "session@example.test";
const NOT_ASSIGNED: &str = "nobody@example.test";

fn sign_in(app: &Application, email: &str, password: &str) -> laravel::testing::TestRequest {
    app.post("/admin/login")
        .form([("email", email), ("password", password)])
}

#[laravel::test]
async fn an_account_signs_in_and_out(app: Application) -> laravel::Result<()> {
    let signed_in = sign_in(&app, SESSION, &format!("{PASSWORD} session")).await;

    signed_in.assert_redirect_to("/admin").assert_authenticated();
    signed_in
        .assert_cookie_missing("XSRF-TOKEN")
        .assert_cookie_missing("remember_web");

    let page = app.get("/admin").with_cookies_from(&signed_in).await;

    page.assert_ok().assert_see("Signed in as");
    app.post("/admin/logout")
        .with_cookies_from(&signed_in)
        .await
        .assert_redirect_to("/admin/login")
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn a_remember_cookie_is_set_only_when_ticked(app: Application) -> laravel::Result<()> {
    let ticked = app
        .post("/admin/login")
        .form([
            ("email", "remember@example.test"),
            ("password", "fake test password remember"),
            ("remember", "1"),
        ])
        .await;

    ticked.assert_cookie_present("remember_web");

    Ok(())
}

#[laravel::test]
async fn every_refusal_is_the_same_answer(app: Application) -> laravel::Result<()> {
    let right = format!("{PASSWORD} wrong");
    let refusals = [
        sign_in(&app, "wrong@example.test", "not it").await,
        sign_in(&app, NOT_ASSIGNED, &right).await,
        sign_in(&app, "invitee@example.test", &right).await,
    ];

    for refusal in &refusals {
        refusal.assert_redirect_to("/admin/login").assert_guest();
    }
    let mut pages = Vec::new();

    for refusal in &refusals {
        pages.push(app.get("/admin/login").with_cookies_from(refusal).await.text());
    }

    assert!(
        pages
            .windows(2)
            .all(|pair| pair[0].replace(&token_of(&pair[0]), "") == pair[1].replace(&token_of(&pair[1]), ""))
    );

    Ok(())
}

fn token_of(page: &str) -> String {
    page.split("name=\"_token\" value=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_default()
        .to_owned()
}

#[laravel::test]
async fn the_sixth_attempt_is_refused_whatever_the_proxy_headers_say(app: Application) -> laravel::Result<()> {
    let email = "throttled@example.test";
    let right = format!("{PASSWORD} throttled");

    for attempt in 0..5 {
        sign_in(&app, email, "wrong")
            .header("x-forwarded-for", format!("10.0.0.{attempt}"))
            .await
            .assert_redirect_to("/admin/login");
    }

    sign_in(&app, &email.to_uppercase(), &right)
        .header("x-forwarded-for", "192.0.2.77")
        .await
        .assert_redirect_to("/admin/login")
        .assert_guest();

    throttle::clear(&throttle::key(email, std::net::Ipv4Addr::LOCALHOST.into())).await?;

    Ok(())
}

#[laravel::test]
async fn a_guest_goes_to_sign_in_and_back_only_inside_the_admin(app: Application) -> laravel::Result<()> {
    let guest = app.get("/admin/anything?tab=2").await;

    guest.assert_redirect_to("/admin/login");

    let signed_in = sign_in(&app, "session@example.test", &format!("{PASSWORD} session"))
        .with_cookies_from(&guest)
        .await;

    signed_in.assert_redirect_to("/admin/anything?tab=2");

    Ok(())
}

#[laravel::test]
async fn a_reset_link_is_mailed_at_the_configured_origin_and_works_once(app: Application) -> laravel::Result<()> {
    let sent = mail::fake();
    let ask = |email: &'static str| {
        app.post("/admin/forgot-password")
            .header("host", "evil.example")
            .header("x-forwarded-host", "evil.example")
            .form([("email", email)])
    };

    let known = ask("reset@example.test").await;
    let unknown = ask(NOT_ASSIGNED).await;

    known.assert_redirect_to("/admin/forgot-password");
    assert_eq!(known.status(), unknown.status());
    assert_eq!(known.header("location"), unknown.header("location"));

    let link = loop_until_sent(&sent).await;
    let origin = laravel::config().app.url.clone();

    assert!(link.starts_with(&format!("{origin}/admin/reset-password/")), "{link}");
    assert!(!link.contains("evil.example"));
    sent.assert_sent_times::<ResetLink>(1);

    let (path, email) = split(&link, &origin);
    let form = app.get(&path).await;

    form.assert_ok().assert_see("name=\"password\"");

    let token = path.rsplit('/').next().unwrap().to_owned();
    let new = "a brand new password";
    let choose = |token: &str, password: &str| {
        app.post("/admin/reset-password").form([
            ("token", token),
            ("email", email.as_str()),
            ("password", password),
            ("password_confirmation", password),
        ])
    };
    let token_without_user = format!("{token}x");

    choose(&token_without_user, new)
        .await
        .assert_redirect_contains("/admin/reset-password/");
    choose(&token, "short")
        .await
        .assert_redirect_contains("/admin/reset-password/");
    choose(&token, new).await.assert_redirect_to("/admin/login");
    choose(&token, "another new password")
        .await
        .assert_redirect_contains("/admin/reset-password/");

    sign_in(&app, "reset@example.test", new).await.assert_authenticated();

    let stored: String = db::table("mainstay_users")
        .filter(col("email").eq("reset@example.test"))
        .value("password")
        .await?
        .unwrap();

    assert_eq!(stored.len(), 97);
    assert!(stored.starts_with("$argon2id$v=19$m=47104,t=1,p=1$"));

    Ok(())
}

async fn loop_until_sent(sent: &mail::MailFake) -> String {
    for _ in 0..100 {
        if let Some(email) = sent.sent::<ResetLink>().first() {
            return email.mailable().link.clone();
        }
        laravel::task::sleep(Duration::from_millis(50)).await;
    }

    panic!("no reset mail was sent");
}

fn split(link: &str, origin: &str) -> (String, String) {
    let rest = link.strip_prefix(origin).unwrap();
    let (path, query) = rest.split_once("?email=").unwrap();

    (path.to_owned(), query.replace("%40", "@"))
}

#[laravel::test]
async fn a_token_that_is_not_the_one_mailed_byte_for_byte_is_refused_and_the_link_stays_good(
    app: Application,
) -> laravel::Result<()> {
    let sent = mail::fake();

    app.post("/admin/forgot-password")
        .form([("email", "reset@example.test")])
        .await;
    let (path, email) = split(&loop_until_sent(&sent).await, &laravel::config().app.url.clone());
    let token = path.rsplit('/').next().unwrap().to_owned();
    let new = "a brand new password";
    let choose = |token: &str| {
        app.post("/admin/reset-password").form([
            ("token", token),
            ("email", email.as_str()),
            ("password", new),
            ("password_confirmation", new),
        ])
    };
    let mistyped = [
        format!(" {token}"),
        format!("{token} "),
        format!("{token}\t"),
        format!("{token}\n"),
        format!("{token}\0"),
        format!("{token}\u{200B}"),
        token.to_uppercase(),
    ];

    for sent_token in &mistyped {
        choose(sent_token)
            .await
            .assert_redirect_contains("/admin/reset-password/");
    }

    choose(&token).await.assert_redirect_to("/admin/login");
    sign_in(&app, "reset@example.test", new).await.assert_authenticated();

    Ok(())
}

#[laravel::test]
async fn only_an_account_that_covers_the_invited_may_invite(app: Application) -> laravel::Result<()> {
    let sent = mail::fake();
    let manager = sign_in(&app, "manager@example.test", &format!("{PASSWORD} manager")).await;
    let limited = sign_in(&app, "limited@example.test", &format!("{PASSWORD} limited")).await;
    let editor = sign_in(&app, SESSION, &format!("{PASSWORD} session")).await;

    app.post("/admin/users/1010/invite")
        .await
        .assert_redirect_to("/admin/login");
    app.post("/admin/users/1010/invite")
        .with_cookies_from(&editor)
        .await
        .assert_status(404);
    app.post("/admin/users/1011/invite")
        .with_cookies_from(&limited)
        .await
        .assert_status(403);
    app.post("/admin/users/abc/invite")
        .with_cookies_from(&manager)
        .await
        .assert_status(404);
    app.post("/admin/users/99999/invite")
        .with_cookies_from(&manager)
        .await
        .assert_status(404);
    app.post("/admin/users/1001/invite")
        .with_cookies_from(&manager)
        .await
        .assert_redirect_to("/admin");
    app.post("/admin/users/%2B1010/invite")
        .with_cookies_from(&manager)
        .await
        .assert_status(404);
    sent.assert_sent_times::<Invitation>(0);

    app.post("/admin/users/1010/invite")
        .with_cookies_from(&manager)
        .await
        .assert_redirect_to("/admin/users/1010");
    sent.assert_sent_times::<Invitation>(1);

    Ok(())
}

#[laravel::test]
async fn a_body_past_a_megabyte_is_refused(app: Application) -> laravel::Result<()> {
    app.post("/admin/login")
        .body(vec![b'a'; 1_100_000])
        .await
        .assert_status(413);

    Ok(())
}

#[laravel::test]
async fn an_email_is_trimmed_as_laravel_trims_and_no_other_script_lowers_to_an_address(
    app: Application,
) -> laravel::Result<()> {
    let password = format!("{PASSWORD} session");

    for typed in ["\u{200b}SESSION@example.test\u{200e}", "\u{feff}session@example.test\0"] {
        sign_in(&app, typed, &password)
            .await
            .assert_redirect_to("/admin")
            .assert_authenticated();
    }
    for typed in ["sess\u{130}on@example.test", "session@example.tes\u{212a}"] {
        sign_in(&app, typed, &password)
            .await
            .assert_redirect_to("/admin/login")
            .assert_guest();
    }

    Ok(())
}

#[laravel::test]
async fn a_blank_password_is_refused_and_never_counted_but_a_no_break_space_is_a_wrong_one(
    app: Application,
) -> laravel::Result<()> {
    let email = "long@example.test";

    for blank in ["", " ", "\t\n", "\0", "        "] {
        sign_in(&app, email, blank).await.assert_redirect_to("/admin/login");
    }
    sign_in(&app, email, &format!("{PASSWORD} long"))
        .await
        .assert_redirect_to("/admin");

    for _ in 0..5 {
        sign_in(&app, NOT_ASSIGNED, "\u{a0}")
            .await
            .assert_redirect_to("/admin/login");
    }
    let locked = sign_in(&app, NOT_ASSIGNED, "x").await;
    let page = app.get("/admin/login").with_cookies_from(&locked).await;

    page.assert_see("Try again in a minute");
    throttle::clear(&throttle::key(NOT_ASSIGNED, std::net::Ipv4Addr::LOCALHOST.into())).await?;

    Ok(())
}

#[laravel::test]
async fn a_blank_new_password_is_refused_and_goes_back_to_the_form_of_the_token_sent(
    app: Application,
) -> laravel::Result<()> {
    let sent = mail::fake();

    app.post("/admin/forgot-password")
        .form([("email", "reset@example.test")])
        .await;
    let (path, email) = split(&loop_until_sent(&sent).await, &laravel::config().app.url.clone());
    let token = path.rsplit('/').next().unwrap().to_owned();
    let typed = format!("  {}  ", email.to_uppercase());

    app.post("/admin/reset-password")
        .form([
            ("token", token.as_str()),
            ("email", typed.as_str()),
            ("password", "        "),
            ("password_confirmation", "        "),
        ])
        .await
        .assert_redirect_to(format!(
            "/admin/reset-password/{token}?email={}",
            email.to_uppercase().replace('@', "%40")
        ));
    sign_in(&app, "reset@example.test", &format!("{PASSWORD} reset"))
        .await
        .assert_authenticated();

    Ok(())
}

#[laravel::test]
async fn an_address_too_long_for_the_session_is_not_kept_and_one_too_long_for_the_file_system_is_refused(
    app: Application,
) -> laravel::Result<()> {
    let guest = app.get(format!("/admin/{}", "a".repeat(2100))).await;

    guest.assert_redirect_to("/admin/login");
    sign_in(&app, SESSION, &format!("{PASSWORD} session"))
        .with_cookies_from(&guest)
        .await
        .assert_redirect_to("/admin");
    app.get(format!("/admin/{}", "a".repeat(9000))).await.assert_status(414);

    Ok(())
}

#[laravel::test]
async fn a_path_that_takes_only_a_post_is_any_other_path_to_a_guest_and_not_found_to_an_account(
    app: Application,
) -> laravel::Result<()> {
    let manager = sign_in(&app, "manager@example.test", &format!("{PASSWORD} manager")).await;

    for path in [
        "/admin/logout",
        "/admin/reset-password",
        "/admin/reset-password/",
        "/admin/users/1010/invite",
    ] {
        app.get(path).await.assert_redirect_to("/admin/login");
    }
    for path in ["/admin/logout", "/admin/reset-password", "/admin/users/1010/invite"] {
        app.get(path).with_cookies_from(&manager).await.assert_status(404);
    }

    Ok(())
}
