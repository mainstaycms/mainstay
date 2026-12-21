//! Accounts made after a reseed, which a test inside a transaction can't show: the seeder gives some rows their
//! ids outright, and the next account made must not be given one of them. It builds a database of its own
//! beside `DATABASE_URL`'s.

use app::identity::user::Users;
use laravel::db::{self, col};
use laravel::testing::prelude::*;

mod committed;

use committed::app_on_a_database_of_its_own;

const MORE_THAN_THE_GAP: usize = 60;

#[laravel::test(app = app_on_a_database_of_its_own)]
async fn accounts_made_after_a_reseed_are_given_ids_above_every_seeded_one(app: Application) -> laravel::Result<()> {
    for command in ["migrate:fresh", "mainstay:sync", "db:seed", "db:seed"] {
        app.command(command).await.assert_successful();
    }
    let highest_seeded: i64 = db::table("mainstay_users")
        .order_by(col("id").desc())
        .value("id")
        .await?
        .expect("seeded accounts");

    for number in 0..MORE_THAN_THE_GAP {
        let id = Users::create("Made", &format!("made-{number}@example.test"), "editor", String::new()).await?;

        assert!(id > highest_seeded, "{id} is not above {highest_seeded}");
    }

    Ok(())
}
