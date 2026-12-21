//! The admin's frame: what each account is offered, the not-found, the settings screen, the shared build and the
//! account page (`contract/admin-frame.md`).

use app::admin::assets;
use laravel::http::Method;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

const MAINSTAY_CSS: &[u8] = include_bytes!("../../cms/dist/mainstay.css");
const MAINSTAY_JS: &[u8] = include_bytes!("../../cms/dist/mainstay.js");

async fn sign_in(app: &Application, local: &str) -> TestResponse {
    let response = app
        .post("/admin/login")
        .form([
            ("email", format!("{local}@example.test")),
            ("password", format!("fake test password {local}")),
        ])
        .await;

    response.assert_authenticated();

    response
}

/// A page with the form token taken out, so two pages of one session compare as what they show.
fn without_token(page: &TestResponse) -> String {
    let text = page.text();
    let token = text
        .split("name=\"csrf-token\" content=\"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .unwrap_or_default()
        .to_owned();

    text.replace(&token, "")
}

async fn page(app: &Application, local: &str, path: &str) -> TestResponse {
    let session = sign_in(app, local).await;

    app.get(path).with_cookies_from(&session).await
}

#[laravel::test]
async fn an_administrator_is_offered_everything_and_the_dashboard_is_current(app: Application) -> laravel::Result<()> {
    let dashboard = page(&app, "frame-admin", "/admin").await;

    dashboard.assert_ok().assert_see_html("<html lang=\"en\"");
    dashboard.assert_see_in_order(&[
        "Dashboard",
        "Content",
        "Media",
        "Globals",
        "Showcases",
        "Settings",
        "Users",
        "Roles",
    ]);
    dashboard.assert_see_html("href=\"/admin/blog_post\"");
    dashboard.assert_see_html("href=\"/admin\" aria-current=\"page\"");
    dashboard.assert_see_html("<title>Mainstay</title>");
    dashboard.assert_see_html("id=\"command-center-list\"");

    Ok(())
}

#[laravel::test]
async fn a_denial_beats_the_role_and_what_an_account_may_not_open_is_left_out(app: Application) -> laravel::Result<()> {
    let denied = page(&app, "frame-denied", "/admin").await;

    denied.assert_see_html("href=\"/admin/article\"");
    denied.assert_dont_see_html("href=\"/admin/blog_post\"");
    denied.assert_dont_see_html("href=\"/admin/settings\"");
    denied.assert_see_html("href=\"/admin/users\"");

    let viewer = page(&app, "frame-viewer", "/admin").await;

    viewer.assert_see_html("href=\"/admin/media\"");
    viewer.assert_dont_see_html("href=\"/admin/article\"");
    viewer.assert_dont_see_html("href=\"/admin/users\"");
    viewer.assert_dont_see_html("Globals");

    let granted = page(&app, "frame-granted", "/admin").await;

    granted.assert_see_html("href=\"/admin/memo\"");
    granted.assert_dont_see_html("href=\"/admin/note\"");

    Ok(())
}

#[laravel::test]
async fn names_and_emails_are_escaped_wherever_they_are_shown(app: Application) -> laravel::Result<()> {
    let dashboard = page(&app, "frame-viewer", "/admin").await;

    dashboard.assert_dont_see_html("Vic <Viewer>");
    dashboard.assert_see_html("Vic &lt;Viewer&gt; &amp; ");

    Ok(())
}

#[laravel::test]
async fn the_commands_are_the_navigation_then_a_new_one_of_each_type_but_globals(
    app: Application,
) -> laravel::Result<()> {
    let editor = page(&app, "frame-article", "/admin").await;

    editor.assert_see_html("\"label\":\"New article\"");
    editor.assert_see_html("\"id\":\"new-article\"");
    editor.assert_dont_see_html("new-banner");
    editor.assert_dont_see_html("new-note");

    Ok(())
}

#[laravel::test]
async fn a_screen_it_may_not_open_is_the_not_found_of_a_path_no_screen_has(app: Application) -> laravel::Result<()> {
    let session = sign_in(&app, "frame-viewer").await;
    let nothing = app.get("/admin/no-such-screen").with_cookies_from(&session).await;

    nothing
        .assert_not_found()
        .assert_see_html("<title>Not found · Mainstay</title>");

    for path in [
        "/admin/no/such/screen",
        "/admin/users/abc",
        "/admin/settings",
        "/admin/users",
        "/admin/roles",
    ] {
        let same = app.get(path).with_cookies_from(&session).await;

        same.assert_not_found();
        assert_eq!(without_token(&same), without_token(&nothing), "{path}");
    }

    let posted = app.post("/admin/settings").with_cookies_from(&session).await;

    posted.assert_not_found();
    assert_eq!(without_token(&posted), without_token(&nothing));

    Ok(())
}

#[laravel::test]
async fn the_settings_screen_has_a_form_of_no_setting_and_a_post_says_it_saved(
    app: Application,
) -> laravel::Result<()> {
    let session = sign_in(&app, "frame-settings").await;
    let screen = app.get("/admin/settings").with_cookies_from(&session).await;

    screen.assert_ok().assert_see_html("<title>General · Mainstay</title>");
    screen.assert_see_html("aria-label=\"Settings\"");
    screen.assert_see_html("data-dirty-form");

    let saved = app
        .post("/admin/settings")
        .form([("settings[nobody][key]", "value")])
        .with_cookies_from(&session)
        .await;

    saved.assert_redirect_to("/admin/settings");
    app.get("/admin/settings")
        .with_cookies_from(&saved)
        .await
        .assert_see_html("role=\"status\"");

    Ok(())
}

#[laravel::test]
async fn the_build_is_served_unchanged_to_anyone_with_no_cookie_and_nothing_outside_it(
    app: Application,
) -> laravel::Result<()> {
    let css = app.get(assets::STYLESHEET).await;

    css.assert_ok()
        .assert_header_contains("content-type", "text/css")
        .assert_header("cache-control", "no-cache")
        .assert_header_missing("set-cookie");
    assert_eq!(css.text().as_bytes(), MAINSTAY_CSS);

    let script = app.get(assets::SCRIPT).await;

    script
        .assert_ok()
        .assert_header_contains("content-type", "text/javascript");
    assert_eq!(script.text().as_bytes(), MAINSTAY_JS);

    let font = app.get("/vendor/mainstay/poppins-400-latin.woff2").await;

    font.assert_ok().assert_header("content-type", "font/woff2");

    for path in [
        "/vendor/mainstay/../composer.json",
        "/vendor/mainstay/..%2Fcomposer.json",
        "/vendor/mainstay/%2e%2e%2fcomposer.json",
        "/vendor/mainstay/%2E%2E/composer.json",
        "/vendor/mainstay/mainstay.css%00",
        "/vendor/mainstay/%00",
        "/vendor/mainstay/.env",
        "/vendor/mainstay/.gitignore",
        "/vendor/mainstay/sub/mainstay.css",
        "/vendor/mainstay/MAINSTAY.CSS",
        "/vendor/mainstay/",
    ] {
        let refused = app.get(path).await;

        refused.assert_client_error();
        refused.assert_header_missing("set-cookie");
    }

    Ok(())
}

#[laravel::test]
async fn the_sign_in_pages_link_the_stylesheet_as_well(app: Application) -> laravel::Result<()> {
    app.get("/admin/login")
        .await
        .assert_see_html(&format!("<link rel=\"stylesheet\" href=\"{}\">", assets::STYLESHEET));

    for (path, title) in [
        ("/admin/login", "Sign in"),
        ("/admin/forgot-password", "Forgot your password"),
        ("/admin/reset-password/abc", "Choose a password"),
    ] {
        app.get(path)
            .await
            .assert_see_html(&format!("<title>{title} · Mainstay</title>"));
    }

    Ok(())
}

async fn save(app: &Application, session: &TestResponse, fields: &[(&str, &str)]) -> TestResponse {
    let fields: Vec<(String, String)> = fields
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect();
    let posted = app.post("/admin/account").form(fields).with_cookies_from(session).await;

    posted.assert_redirect_to("/admin/account");

    app.get("/admin/account").with_cookies_from(&posted).await
}

#[laravel::test]
async fn a_name_alone_is_saved_trimmed_with_no_current_password_and_escaped_after(
    app: Application,
) -> laravel::Result<()> {
    let session = sign_in(&app, "profile").await;
    let saved = save(
        &app,
        &session,
        &[("name", "  <b>Pat</b>  "), ("email", "profile@example.test")],
    )
    .await;

    saved.assert_see_html("role=\"status\"");
    saved.assert_see_html("value=\"&lt;b&gt;Pat&lt;/b&gt;\"");
    saved.assert_dont_see_html("<b>Pat</b>");
    saved.assert_see_html("Editor");

    Ok(())
}

#[laravel::test]
async fn a_refused_change_keeps_nothing_and_shows_what_was_sent_but_never_a_password(
    app: Application,
) -> laravel::Result<()> {
    let session = sign_in(&app, "mover").await;
    let refused = save(
        &app,
        &session,
        &[
            ("name", " "),
            ("email", " Other@Example.test "),
            ("password", "a new long password"),
            ("password_confirmation", "a new long password"),
            ("current_password", "fake test password mover"),
        ],
    )
    .await;

    refused.assert_see_html("role=\"alert\"");
    refused.assert_see_html("value=\"Other@Example.test\"");
    refused.assert_dont_see_html("a new long password");

    let after = app.get("/admin/account").with_cookies_from(&refused).await;

    after.assert_dont_see_html("role=\"alert\"");
    after.assert_see_html("value=\"mover@example.test\"");
    sign_in(&app, "mover").await;

    let taken = save(
        &app,
        &session,
        &[
            ("name", "Moe Mover"),
            ("email", "SESSION@example.test"),
            ("current_password", "fake test password mover"),
        ],
    )
    .await;

    taken.assert_see_html("role=\"alert\"");

    Ok(())
}

#[laravel::test]
async fn a_new_email_needs_the_current_password_and_ends_a_link_mailed_before(app: Application) -> laravel::Result<()> {
    let session = sign_in(&app, "changer").await;
    let wrong = save(
        &app,
        &session,
        &[
            ("name", "Cha Changer"),
            ("email", "new@example.test"),
            ("current_password", "no"),
        ],
    )
    .await;

    wrong.assert_see_html("role=\"alert\"");

    laravel::db::table("mainstay_password_reset_tokens")
        .insert(laravel::db::values! { user_id: 1024, token: "x", created_at: app::content::store::now()? })
        .await?;
    let moved = save(
        &app,
        &session,
        &[
            ("name", "Cha Changer"),
            ("email", " NEW@Example.test "),
            ("current_password", "fake test password changer"),
        ],
    )
    .await;

    moved
        .assert_see_html("role=\"status\"")
        .assert_see_html("value=\"new@example.test\"");

    let links: u64 = laravel::db::table("mainstay_password_reset_tokens").count().await?;

    assert_eq!(links, 0);

    app.post("/admin/login")
        .form([
            ("email", "new@example.test"),
            ("password", "fake test password changer"),
        ])
        .await
        .assert_authenticated();

    Ok(())
}

#[laravel::test]
async fn a_new_password_ends_every_other_session_and_keeps_this_browser_in(app: Application) -> laravel::Result<()> {
    let other = sign_in(&app, "cleared").await;
    let here = sign_in(&app, "cleared").await;
    let changed = save(
        &app,
        &here,
        &[
            ("name", "Cleo Cleared"),
            ("email", "cleared@example.test"),
            ("password", "  new password with spaces  "),
            ("password_confirmation", "  new password with spaces  "),
            ("current_password", "fake test password cleared"),
        ],
    )
    .await;

    changed.assert_see_html("role=\"status\"");
    app.get("/admin").with_cookies_from(&changed).await.assert_ok();
    app.get("/admin")
        .with_cookies_from(&other)
        .await
        .assert_redirect_to("/admin/login");

    app.post("/admin/login")
        .form([
            ("email", "cleared@example.test"),
            ("password", "  new password with spaces  "),
        ])
        .await
        .assert_authenticated();
    app.post("/admin/login")
        .form([
            ("email", "cleared@example.test"),
            ("password", "fake test password cleared"),
        ])
        .await
        .assert_guest();

    Ok(())
}

#[laravel::test]
async fn five_wrong_current_passwords_lock_the_check_with_the_answer_a_wrong_one_gets(
    app: Application,
) -> laravel::Result<()> {
    let session = sign_in(&app, "guessed").await;
    let moving = |current: &'static str| {
        [
            ("name", "Gwen Guessed"),
            ("email", "guessed-moved@example.test"),
            ("current_password", current),
        ]
    };
    let mut wrong_page = String::new();

    for _ in 0..5 {
        let refused = save(&app, &session, &moving("not it")).await;

        refused.assert_see_html("role=\"alert\"");
        wrong_page = without_token(&refused);
    }

    let locked = save(&app, &session, &moving("fake test password guessed")).await;

    assert_eq!(without_token(&locked), wrong_page);

    let name_only = save(
        &app,
        &session,
        &[("name", "Gwen Renamed"), ("email", "guessed@example.test")],
    )
    .await;

    name_only.assert_see_html("role=\"status\"");
    save(&app, &session, &moving("fake test password guessed"))
        .await
        .assert_see_html("role=\"alert\"");

    Ok(())
}

#[laravel::test]
async fn nothing_a_client_sends_to_the_account_page_gives_a_server_error(app: Application) -> laravel::Result<()> {
    let session = sign_in(&app, "neighbour").await;
    let posted = app
        .post("/admin/account")
        .form([("name[]", "a"), ("name[]", "b"), ("email", "\u{0}\u{feff}")])
        .with_cookies_from(&session)
        .await;

    posted.assert_redirect_to("/admin/account");
    app.get("/admin/account")
        .with_cookies_from(&posted)
        .await
        .assert_ok()
        .assert_see_html("role=\"alert\"");

    Ok(())
}

#[laravel::test]
async fn a_method_no_screen_takes_is_the_not_found_as_a_path_with_no_screen_is(
    app: Application,
) -> laravel::Result<()> {
    let session = sign_in(&app, "frame-admin").await;
    let nothing = app.get("/admin/no-such-screen").with_cookies_from(&session).await;

    for path in [
        "/admin/settings",
        "/admin/account",
        "/admin/login",
        "/admin/logout",
        "/admin/forgot-password",
        "/admin/reset-password",
        "/admin/reset-password/abc",
        "/admin/users/1/invite",
    ] {
        for method in [Method::PUT, Method::PATCH, Method::DELETE] {
            let refused = app.request(method.clone(), path).with_cookies_from(&session).await;

            refused.assert_not_found();
            assert_eq!(without_token(&refused), without_token(&nothing), "{method} {path}");
        }
    }

    Ok(())
}

#[laravel::test]
async fn a_head_of_a_path_holding_a_nul_is_not_found_and_no_server_fault(app: Application) -> laravel::Result<()> {
    for path in ["/admin/%00", "/admin/a%00b", "/api/mainstay/%00"] {
        app.request(Method::HEAD, path).await.assert_not_found();
    }

    Ok(())
}

#[laravel::test]
async fn each_navigation_item_has_its_icon_and_the_user_menu_the_initials_of_the_name(
    app: Application,
) -> laravel::Result<()> {
    let page = page(&app, "frame-admin", "/admin").await;
    let document = page.text();

    let items = document.matches("text-ink flex flex-1 items-center gap-2\">").count();

    assert!(items > 10, "{items}");
    assert_eq!(
        document
            .matches(
                "text-ink flex flex-1 items-center gap-2\"><span class=\"flex shrink-0\" aria-hidden=\"true\"><svg"
            )
            .count(),
        items
    );
    page.assert_see_html("rounded-full bg-accent text-[0.6875rem] font-semibold text-accent-ink\">FF</span>");

    Ok(())
}
