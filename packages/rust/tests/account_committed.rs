//! Accounts changing to one address from several connections at once, which a test inside a transaction can't
//! show. It builds a database of its own beside `DATABASE_URL`'s.

use laravel::task;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;

mod committed;

use committed::app_on_a_database_of_its_own;

const AT_ONCE: usize = 12;
const NEW_EMAIL: &str = "taken-at-once@example.test";
const LOCALS: [&str; AT_ONCE] = [
    "session", "remember", "wrong", "reset", "resend", "host", "long", "manager", "limited", "profile", "mover",
    "changer",
];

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

#[laravel::test(app = app_on_a_database_of_its_own)]
async fn accounts_changing_to_one_address_at_once_save_one_and_are_refused_the_rest(
    app: Application,
) -> laravel::Result<()> {
    for command in ["migrate:fresh", "mainstay:sync", "db:seed"] {
        app.command(command).await.assert_successful();
    }
    let mut sessions = Vec::new();
    for local in LOCALS {
        sessions.push((local, sign_in(&app, local).await));
    }

    let answered: laravel::Result<Vec<(u16, bool, bool)>> = task::map(sessions, AT_ONCE, {
        let app = app.clone();

        move |(local, session)| {
            let app = app.clone();

            async move {
                let posted = app
                    .post("/admin/account")
                    .form([
                        ("name", local.to_owned()),
                        ("email", NEW_EMAIL.to_owned()),
                        ("current_password", format!("fake test password {local}")),
                    ])
                    .with_cookies_from(&session)
                    .await;
                let status = posted.status().as_u16();
                let page = app.get("/admin/account").with_cookies_from(&posted).await;

                laravel::Result::Ok((
                    status,
                    page.text().contains("role=\"status\""),
                    page.text().contains("role=\"alert\""),
                ))
            }
        }
    })
    .await;
    let answered = answered?;

    assert!(answered.iter().all(|(status, ..)| *status == 302), "{answered:?}");
    assert_eq!(
        answered.iter().filter(|(_, saved, _)| *saved).count(),
        1,
        "{answered:?}"
    );
    assert_eq!(
        answered.iter().filter(|(_, _, refused)| *refused).count(),
        AT_ONCE - 1,
        "{answered:?}"
    );

    Ok(())
}
