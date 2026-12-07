use laravel::config::Section;

#[derive(Clone, Debug, Section)]
pub struct Content {
    /// The file `db:seed` loads the entries from.
    #[env("MAINSTAY_SEED_FILE", default = "../../contract/fixtures/seed.json")]
    pub seed_file: String,

    /// The content locales, the default first. A request naming any other is refused.
    #[env("MAINSTAY_LOCALES", separator = ",", default = vec!["en".to_owned(), "nl".to_owned()])]
    pub locales: Vec<String>,
}
