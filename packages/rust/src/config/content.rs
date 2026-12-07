use laravel::config::Section;

#[derive(Clone, Debug, Section)]
pub struct Content {
    /// The file `db:seed` loads the types and entries from.
    #[env("MAINSTAY_SEED_FILE", default = "../../contract/fixtures/seed.json")]
    pub seed_file: String,
}
