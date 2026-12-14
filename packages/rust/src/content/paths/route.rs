//! The route a type declares and the paths it builds: nothing here reads or writes.

use serde_json::{Map, Value};

use super::super::content_type::{ContentType, Shape};
use super::super::field::{Field, FieldKind};
use crate::app::{API_PREFIX, HEALTH_PATH};
use crate::routes::media::MEDIA_PREFIX;

/// The longest path stored, as the column holds it.
pub const LONGEST_PATH: usize = 255;

/// The pattern a type's paths are built from, such as `/blog/{slug}`. A pattern never holds its
/// locale's prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Everywhere(&'static str),
    PerLocale(&'static [(&'static str, &'static str)]),
}

impl Route {
    pub fn pattern(self, locale: &str) -> Option<&'static str> {
        match self {
            Self::Everywhere(pattern) => Some(pattern),
            Self::PerLocale(patterns) => patterns
                .iter()
                .find(|(of, _)| *of == locale)
                .map(|(_, pattern)| *pattern),
        }
    }

    fn patterns(self) -> Vec<&'static str> {
        match self {
            Self::Everywhere(pattern) => vec![pattern],
            Self::PerLocale(patterns) => patterns.iter().map(|(_, pattern)| *pattern).collect(),
        }
    }

    /// The fields any pattern names, each once.
    pub fn placeholders(self) -> Vec<&'static str> {
        let mut names = Vec::new();

        for name in self
            .patterns()
            .into_iter()
            .flat_map(|pattern| pattern.split('/').filter_map(placeholder))
        {
            if !names.contains(&name) {
                names.push(name);
            }
        }

        names
    }

    /// The route as the contract's type format writes it.
    pub fn contract_form(self) -> Value {
        match self {
            Self::Everywhere(pattern) => pattern.into(),
            Self::PerLocale(patterns) => Value::Object(
                patterns
                    .iter()
                    .map(|(locale, pattern)| ((*locale).to_owned(), (*pattern).into()))
                    .collect(),
            ),
        }
    }
}

fn placeholder(segment: &str) -> Option<&str> {
    segment.strip_prefix('{')?.strip_suffix('}')
}

/// `[a-z0-9]+(?:-[a-z0-9]+)*`, what a segment of a path is.
pub fn is_slug(text: &str) -> bool {
    text.split('-')
        .all(|word| !word.is_empty() && word.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
}

/// Whether any entry's path could be spelled so.
pub fn is_path(text: &str) -> bool {
    text.len() <= LONGEST_PATH
        && text
            .strip_prefix('/')
            .is_some_and(|rest| rest.is_empty() || rest.split('/').all(is_slug))
}

/// The path the pattern builds from the values, or the fields whose value is no path segment.
pub fn build(pattern: &'static str, values: &Map<String, Value>) -> Result<String, Vec<&'static str>> {
    let mut path = String::new();
    let mut faults = Vec::new();

    for segment in pattern.split('/').skip(1).filter(|segment| !segment.is_empty()) {
        let value = match placeholder(segment) {
            None => segment,
            Some(name) => match values.get(name).and_then(Value::as_str).filter(|value| is_slug(value)) {
                Some(value) => value,
                None => {
                    faults.push(name);
                    continue;
                }
            },
        };

        path.push('/');
        path.push_str(value);
    }

    if !faults.is_empty() {
        return Err(faults);
    }

    if path.is_empty() {
        path.push('/');
    }

    Ok(path)
}

/// Whether a request for the path in the locale reaches something other than the entry: another
/// locale, or a route of this app. The first locale is served at the root and each other under
/// `/{locale}`. The whole API and media prefixes are the app's, routes it has yet to get included.
pub fn is_answered_elsewhere(path: &str, locale: &str, locales: &[String]) -> bool {
    let is_default = locales.first().is_some_and(|default| default == locale);
    let served_at = if is_default {
        path.to_owned()
    } else {
        format!("/{locale}{}", path.trim_end_matches('/'))
    };
    let is_under = |prefix: &str| {
        served_at
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let is_in_another_locale = is_default && locales.iter().skip(1).any(|other| is_under(&format!("/{other}")));

    is_in_another_locale || is_under(API_PREFIX) || is_under(MEDIA_PREFIX) || served_at == HEALTH_PATH
}

/// What a declaration alone shows to be wrong with its route.
pub fn validate(content_type: &ContentType) -> Result<(), String> {
    let Some(route) = content_type.route else {
        return Ok(());
    };
    let handle = content_type.handle;

    if content_type.shape == Shape::Global {
        return Err(format!("global `{handle}` can't have a route"));
    }

    for pattern in route.patterns() {
        let is_well_formed = pattern.strip_prefix('/').is_some_and(|rest| {
            rest.is_empty()
                || rest
                    .split('/')
                    .all(|segment| is_slug(segment) || placeholder(segment).is_some())
        });

        if !is_well_formed {
            return Err(format!("`{handle}` has a route `{pattern}` that is no path pattern"));
        }
    }

    for name in route.placeholders() {
        if !content_type
            .all_fields()
            .any(|field| field.name == name && is_path_field(field))
        {
            return Err(format!(
                "`{handle}` has a route naming `{name}`, which is no required, public text, textarea or select \
                 field whose options are all path segments"
            ));
        }
    }

    Ok(())
}

fn is_path_field(field: Field) -> bool {
    let holds_segments = match field.kind {
        FieldKind::Text | FieldKind::Textarea => true,
        FieldKind::Select(options) => options.iter().all(|option| is_slug(option)),
        _ => false,
    };

    holds_segments && field.is_required && !field.is_internal
}

/// What only the configured locales show: a pattern for each and no other, and no pattern whose
/// every path something else answers.
pub fn validate_for_locales(types: &[ContentType], locales: &[String]) -> Result<(), String> {
    for content_type in types {
        let Some(route) = content_type.route else { continue };
        let handle = content_type.handle;

        if let Route::PerLocale(patterns) = route {
            let is_one_each =
                patterns.len() == locales.len() && locales.iter().all(|locale| route.pattern(locale).is_some());

            if !is_one_each {
                return Err(format!(
                    "`{handle}` must have one route for each content locale and no other"
                ));
            }
        }

        for locale in locales {
            let Some(pattern) = route.pattern(locale) else { continue };
            let fixed: Vec<&str> = pattern
                .split('/')
                .take_while(|segment| placeholder(segment).is_none())
                .collect();
            let is_all_fixed = fixed.len() == pattern.split('/').count();
            let start = match fixed.join("/") {
                start if start.is_empty() => "/".to_owned(),
                start => start,
            };

            // The health check is one path, so only a pattern that builds no other is stuck on it.
            if (is_all_fixed || start != HEALTH_PATH) && is_answered_elsewhere(&start, locale, locales) {
                return Err(format!(
                    "`{handle}` has a route `{pattern}` in `{locale}` whose every path something else answers"
                ));
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn locales() -> Vec<String> {
        vec!["en".to_owned(), "nl".to_owned()]
    }

    fn page(route: Route) -> ContentType {
        let mut page = ContentType::new("page", "Page", "pages").fields([
            Field::text("slug"),
            Field::text("maybe").optional(),
            Field::text("hidden").internal(),
            Field::integer("number"),
            Field::select("kind", &["a", "b-c"]),
            Field::select("odd", &["a", "B"]),
        ]);
        page.route = Some(route);
        page
    }

    #[test]
    fn a_slug_is_lowercase_words_joined_by_single_hyphens() {
        for text in ["a", "2026-a-1"] {
            assert!(is_slug(text), "{text}");
        }
        for text in ["", "A", "a--b", "-a", "a-", "a_b", "a.b", "a/b", "é", "a b"] {
            assert!(!is_slug(text), "{text}");
        }
    }

    #[test]
    fn a_path_is_built_from_the_values_and_names_those_that_are_no_segment() {
        let values = json!({ "section": "news", "slug": "Not one" });
        let values = values.as_object().expect("an object");

        assert_eq!(build("/", values), Ok("/".to_owned()));
        assert_eq!(build("/{section}/pagina", values), Ok("/news/pagina".to_owned()));
        assert_eq!(build("/{section}/{slug}/{gone}", values), Err(vec!["slug", "gone"]));
    }

    #[test]
    fn another_locales_prefix_and_the_apps_own_routes_answer_first() {
        for (path, locale) in [
            ("/nl", "en"),
            ("/nl/x", "en"),
            ("/api/mainstay", "en"),
            ("/api/mainstay/x", "en"),
            ("/up", "en"),
            ("/media", "en"),
            ("/media/x", "en"),
        ] {
            assert!(is_answered_elsewhere(path, locale, &locales()), "{locale} {path}");
        }
        for (path, locale) in [
            ("/", "en"),
            ("/nlx", "en"),
            ("/api", "en"),
            ("/up/x", "en"),
            ("/", "nl"),
            ("/nl/x", "nl"),
            ("/api/mainstay", "nl"),
            ("/up", "nl"),
        ] {
            assert!(!is_answered_elsewhere(path, locale, &locales()), "{locale} {path}");
        }
    }

    #[test]
    fn a_route_names_fields_a_path_can_be_built_from() {
        for pattern in ["/", "/blog/{slug}", "/{kind}/{title}"] {
            assert_eq!(page(Route::Everywhere(pattern)).validate(), Ok(()), "{pattern}");
        }
        for pattern in [
            "",
            "blog",
            "/blog/",
            "//x",
            "/Blog",
            "/a_b",
            "/x{slug}",
            "/{}",
            "/{ghost}",
            "/{maybe}",
            "/{hidden}",
            "/{number}",
            "/{odd}",
            "/{content}",
        ] {
            assert!(page(Route::Everywhere(pattern)).validate().is_err(), "{pattern}");
        }

        let mut banner = ContentType::global("banner", "Banner");
        banner.route = Some(Route::Everywhere("/banner"));
        assert!(banner.validate().is_err());
    }

    #[test]
    fn a_route_has_a_pattern_for_each_locale_and_paths_nothing_else_answers() {
        let validate = |route| validate_for_locales(&[page(route)], &locales());

        for route in [
            Route::PerLocale(&[("en", "/blog/{slug}"), ("nl", "/nieuws/{slug}")]),
            Route::Everywhere("/{slug}"),
            Route::Everywhere("/up/{slug}"),
            Route::PerLocale(&[("en", "/x"), ("nl", "/nl/{slug}")]),
        ] {
            assert_eq!(validate(route), Ok(()), "{route:?}");
        }
        for route in [
            Route::PerLocale(&[("en", "/a")]),
            Route::PerLocale(&[("en", "/a"), ("de", "/a")]),
            Route::PerLocale(&[("en", "/a"), ("nl", "/a"), ("de", "/a")]),
            Route::PerLocale(&[("en", "/nl/{slug}"), ("nl", "/a")]),
            Route::Everywhere("/api/mainstay/{slug}"),
            Route::Everywhere("/up"),
        ] {
            assert!(validate(route).is_err(), "{route:?}");
        }
    }
}
