//! Category names are typed by people, in Indonesian or in English, and the app reads
//! putra/putri, beregu and the age group out of them. `canon` turns the English words into the
//! Indonesian ones, so that there is one set of rules to read a name with. A name without English
//! words comes out as it is, in capitals. Only for reading: never store or show the result.
//!
//! The words are in `src/lib/category_words.json`, which the screens use too (`category_name.ts`).

use regex::{Captures, Regex};
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Words {
    weights: Vec<(String, String)>,
    words: Vec<(String, String)>,
    ages: Vec<Age>,
    age_up_to: Vec<(i64, String)>,
}

#[derive(Deserialize)]
struct Age {
    pattern: String,
    below: i64,
}

struct Rules {
    weights: Vec<(Regex, String)>,
    words: Vec<(Regex, String)>,
    ages: Vec<(Regex, i64)>,
    age_up_to: Vec<(i64, String)>,
}

static RULES: LazyLock<Rules> = LazyLock::new(|| {
    let w: Words = serde_json::from_str(include_str!("../../src/lib/category_words.json")).expect("category_words.json");
    let compile = |p: &str| Regex::new(p).expect("category_words.json: pattern");
    Rules {
        weights: w.weights.iter().map(|(p, s)| (compile(p), s.clone())).collect(),
        words: w.words.iter().map(|(p, s)| (compile(p), s.clone())).collect(),
        ages: w.ages.iter().map(|a| (compile(&a.pattern), a.below)).collect(),
        age_up_to: w.age_up_to,
    }
});

impl Rules {
    /// The age group of people who are at most this old. "Under 21" and older stay as written.
    fn age_group(&self, oldest: i64) -> Option<&str> {
        if oldest < 4 {
            return None;
        }
        self.age_up_to.iter().find(|(age, _)| oldest <= *age).map(|(_, group)| group.as_str())
    }
}

pub(crate) fn canon(name: &str) -> String {
    let rules = &*RULES;
    let mut out = name.to_uppercase();
    for (re, sign) in &rules.weights {
        out = re.replace_all(&out, |c: &Captures| format!("{sign}{} KG", &c[1])).into_owned();
    }
    for (re, word) in &rules.words {
        out = re.replace_all(&out, word.as_str()).into_owned();
    }
    for (re, below) in &rules.ages {
        out = re
            .replace_all(&out, |c: &Captures| {
                let age: i64 = c[1].parse().unwrap_or(0);
                let weight = c.get(2).is_some_and(|m| !m.as_str().is_empty());
                let group = if weight || (*below == 1 && age == 21) { None } else { rules.age_group(age - below) };
                group.unwrap_or(&c[0]).to_string()
            })
            .into_owned();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::canon;

    /// The same list as `categoryName.test.ts`: both must read a name the same way.
    #[test]
    fn reads_english_names_like_the_screens_do() {
        let cases: Vec<(String, String)> = serde_json::from_str(include_str!("../../src/lib/__tests__/category_names.json")).unwrap();
        for (name, want) in cases {
            assert_eq!(canon(&name), want, "{name}");
        }
    }
}
