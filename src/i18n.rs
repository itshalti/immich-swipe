//! Built-in catalogs. GLib orders LANGUAGE, LC_ALL, LC_MESSAGES and LANG for us.
use std::{collections::BTreeMap, sync::LazyLock};

type Catalog = BTreeMap<String, String>;
#[path = "../locales/en.rs"]
mod catalogs;
use catalogs::CATALOGS;

fn preferred(names: impl IntoIterator<Item = impl AsRef<str>>) -> (&'static str, &'static str) {
    for name in names {
        let lang = name.as_ref().split(['_', '-', '.', '@']).next().unwrap();
        if matches!(lang, "C" | "POSIX") {
            break;
        }
        if let Some(&catalog) = CATALOGS
            .iter()
            .find(|(code, _)| code.eq_ignore_ascii_case(lang))
        {
            return catalog;
        }
    }
    CATALOGS[0]
}

static LOCALE: LazyLock<(&str, &str)> = LazyLock::new(|| preferred(gtk::glib::language_names()));
static TEXT: LazyLock<Catalog> = LazyLock::new(|| {
    let mut messages: Catalog =
        serde_json::from_str(CATALOGS[0].1).expect("Invalid English catalog");
    if LOCALE.0 != "en" {
        messages.extend(
            serde_json::from_str::<Catalog>(LOCALE.1).expect("Invalid translation catalog"),
        );
    }
    messages
});

pub fn tr(key: &'static str) -> &'static str {
    TEXT.get(key).map(String::as_str).unwrap_or(key)
}

pub fn decimal(n: f64, digits: usize) -> String {
    let value = format!("{n:.digits$}");
    match LOCALE.0 {
        "ru" | "de" | "fr" | "es" | "it" | "pt" => value.replace('.', ","),
        _ => value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regional_variants_and_language_order() {
        assert_eq!(preferred(["pt_BR.UTF-8"]).0, "pt");
        assert_eq!(preferred(["zh-Hans"]).0, "zh");
        assert_eq!(preferred(["xx", "ru_RU@variant", "de"]).0, "ru");
        assert_eq!(preferred(["C.UTF-8", "fr"]).0, "en");
        assert_eq!(preferred(["xx"]).0, "en");
    }
    #[test]
    fn catalogs_match_english() {
        fn slots(value: &str) -> Vec<&str> {
            let mut fields: Vec<_> = value
                .split('{')
                .skip(1)
                .map(|part| part.split_once('}').expect("unclosed placeholder").0)
                .collect();
            assert_eq!(value.matches('}').count(), fields.len());
            fields.sort_unstable();
            fields
        }
        let english: Catalog = serde_json::from_str(CATALOGS[0].1).unwrap();
        for &(code, source) in CATALOGS {
            let catalog: Catalog = serde_json::from_str(source).unwrap();
            assert!(catalog.keys().eq(english.keys()), "Keys differ for {code}");
            for (key, value) in catalog {
                assert!(!value.trim().is_empty(), "{code}.{key}");
                assert_eq!(slots(&value), slots(&english[&key]), "{code}.{key}");
            }
        }
    }
}
