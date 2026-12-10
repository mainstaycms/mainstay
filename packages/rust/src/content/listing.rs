use super::column::ListingColumn;
use super::field::FieldKind;
use super::readable::Readable;
use super::refusal::Refusal;

pub const DEFAULT_PER_PAGE: u64 = 15;
pub const MOST_PER_PAGE: u64 = 100;
/// The levels of relations a read follows when it names none, as a write's answer does.
pub const DEFAULT_DEPTH: u64 = 1;
const LARGEST_DATABASE_OFFSET: u64 = i64::MAX as u64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pagination {
    pub page: u64,
    pub per_page: u64,
}

impl Pagination {
    /// Reads the raw `page` and `perPage` query values; absent or empty means the default.
    pub fn parse(page: Option<&str>, per_page: Option<&str>) -> Result<Self, Refusal> {
        let page = whole_number("page", page)?.unwrap_or(1);
        let per_page = whole_number("perPage", per_page)?.unwrap_or(DEFAULT_PER_PAGE as i64);

        if page < 1 {
            return Err(Refusal::unprocessable("page must be at least 1"));
        }

        if !(1..=MOST_PER_PAGE as i64).contains(&per_page) {
            return Err(Refusal::unprocessable(format!(
                "perPage must be between 1 and {MOST_PER_PAGE}"
            )));
        }

        Ok(Self {
            page: page as u64,
            per_page: per_page as u64,
        })
    }

    /// Capped at what a database offset can hold, so a page far past the end is an empty page, not an error.
    pub fn offset(self) -> u64 {
        (self.page - 1)
            .saturating_mul(self.per_page)
            .min(LARGEST_DATABASE_OFFSET)
    }

    pub fn last_page(self, total: u64) -> u64 {
        total.div_ceil(self.per_page).max(1)
    }
}

/// Reads the raw `depth` query value, of which `most` is the deepest this caller may ask for.
pub fn parse_depth(raw: Option<&str>, most: u64) -> Result<u64, Refusal> {
    let depth = whole_number("depth", raw)?.unwrap_or(DEFAULT_DEPTH as i64);

    u64::try_from(depth)
        .ok()
        .filter(|depth| *depth <= most)
        .ok_or_else(|| Refusal::unprocessable(format!("depth must be between 0 and {most}")))
}

fn whole_number(name: &str, raw: Option<&str>) -> Result<Option<i64>, Refusal> {
    let Some(raw) = raw.filter(|raw| !raw.is_empty()) else {
        return Ok(None);
    };

    let digits = raw.strip_prefix('-').unwrap_or(raw);
    let is_whole_number = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());

    raw.parse()
        .ok()
        .filter(|_| is_whole_number)
        .map(Some)
        .ok_or_else(|| Refusal::unprocessable(format!("{name} must be a whole number")))
}

#[derive(Clone, Debug, PartialEq)]
pub struct SortKey {
    pub column: ListingColumn,
    pub is_descending: bool,
}

/// Reads the raw `sort` query value against the fields the caller may see, ending with `id` ascending unless `id` is
/// already a key, so a page never repeats or skips a row.
pub fn parse_sort(raw: Option<&str>, readable: Readable) -> Result<Vec<SortKey>, Refusal> {
    let mut keys: Vec<(String, SortKey)> = Vec::new();

    for item in raw
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
    {
        let (name, is_descending) = match item.strip_prefix('-') {
            Some(name) => (name, true),
            None => (item, false),
        };

        let column = ListingColumn::named(name, readable)
            .filter(|column| !matches!(column.kind(), FieldKind::Relation(_)))
            .ok_or_else(|| Refusal::unprocessable(format!("cannot sort by `{name}`")))?;

        if keys.iter().any(|(taken, _)| taken == name) {
            return Err(Refusal::unprocessable(format!("`{name}` is named twice in sort")));
        }

        keys.push((name.to_owned(), SortKey { column, is_descending }));
    }

    let mut keys: Vec<SortKey> = keys.into_iter().map(|(_, key)| key).collect();

    if !keys.iter().any(|key| key.column == ListingColumn::Id) {
        keys.push(SortKey {
            column: ListingColumn::Id,
            is_descending: false,
        });
    }

    Ok(keys)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::content_type::ContentType;
    use crate::content::field::Field;

    fn article() -> ContentType {
        ContentType::new("article", "Article", "articles")
            .fields([Field::integer("views"), Field::integer("budget").internal()])
    }

    fn parse(page: Option<&str>, per_page: Option<&str>) -> Result<Pagination, Refusal> {
        Pagination::parse(page, per_page)
    }

    fn column_names(raw: &str) -> Vec<(String, bool)> {
        parse_sort(Some(raw), Readable::new(&article(), false))
            .expect("the sort parses")
            .into_iter()
            .map(|key| {
                let name = match key.column {
                    ListingColumn::Id => "id".to_owned(),
                    ListingColumn::CreatedAt => "createdAt".to_owned(),
                    ListingColumn::UpdatedAt => "updatedAt".to_owned(),
                    ListingColumn::Field(field) => field.name.to_owned(),
                };
                (name, key.is_descending)
            })
            .collect()
    }

    #[test]
    fn pagination_defaults_when_absent_or_empty() {
        let expected = Pagination { page: 1, per_page: 15 };

        assert_eq!(parse(None, None), Ok(expected));
        assert_eq!(parse(Some(""), Some("")), Ok(expected));
    }

    #[test]
    fn pagination_reads_whole_numbers_within_range() {
        assert_eq!(parse(Some("3"), Some("100")), Ok(Pagination { page: 3, per_page: 100 }));
    }

    #[test]
    fn pagination_refuses_what_is_not_a_whole_number_in_range() {
        for page in [
            "0",
            "-1",
            "abc",
            "1.5",
            "1e1",
            "true",
            "+1",
            " 1",
            "-",
            "99999999999999999999",
        ] {
            assert!(parse(Some(page), None).is_err(), "page={page}");
        }

        for per_page in ["0", "-1", "abc", "1.5", "1e1", "101", "1000"] {
            assert!(parse(None, Some(per_page)).is_err(), "perPage={per_page}");
        }
    }

    #[test]
    fn pagination_counts_pages_and_offsets() {
        let pagination = Pagination { page: 3, per_page: 10 };

        assert_eq!(pagination.offset(), 20);
        assert_eq!(pagination.last_page(0), 1);
        assert_eq!(pagination.last_page(10), 1);
        assert_eq!(pagination.last_page(11), 2);
    }

    #[test]
    fn the_offset_of_a_huge_page_stays_within_what_a_database_accepts() {
        for page in [i64::MAX as u64, i64::MAX as u64 / 10] {
            let pagination = Pagination { page, per_page: 100 };

            assert_eq!(pagination.offset(), i64::MAX as u64, "page={page}");
        }
    }

    #[test]
    fn no_sort_is_id_ascending() {
        assert_eq!(column_names(""), [("id".to_owned(), false)]);
        assert_eq!(column_names(" , "), [("id".to_owned(), false)]);
    }

    #[test]
    fn keys_are_trimmed_and_keep_their_direction() {
        assert_eq!(
            column_names(" -views , ,title ,"),
            [
                ("views".to_owned(), true),
                ("title".to_owned(), false),
                ("id".to_owned(), false)
            ]
        );
    }

    #[test]
    fn id_as_a_key_is_not_added_again() {
        assert_eq!(column_names("-id"), [("id".to_owned(), true)]);
    }

    #[test]
    fn sort_refuses_unknown_or_repeated_keys() {
        for raw in [
            "nope",
            "-nope",
            "-",
            "uri",
            "type",
            "locale",
            "content",
            "Title",
            "title,title",
            "views,-views",
            "id,-id",
            "title,nope",
            "budget",
        ] {
            assert!(
                parse_sort(Some(raw), Readable::new(&article(), false)).is_err(),
                "sort={raw}"
            );
        }
    }

    #[test]
    fn an_internal_field_sorts_only_for_a_caller_it_is_shown_to() {
        assert!(parse_sort(Some("-budget"), Readable::new(&article(), true)).is_ok());
    }
}
