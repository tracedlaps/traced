//! The Fluent files the other apps use (`packages/ui/i18n`) as `rune-i18n` catalogs: plurals become ICU.

use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};

use fluent_syntax::{ast::*, parser};

fn icu(p: &Pattern<String>) -> String {
    p.elements
        .iter()
        .map(|e| match e {
            PatternElement::TextElement { value } => value.clone(),
            PatternElement::Placeable { expression: Expression::Inline(i) } => match i {
                InlineExpression::StringLiteral { value } => value.clone(),
                i => format!("{{{}}}", var(i)),
            },
            PatternElement::Placeable { expression: Expression::Select { selector, variants } } => {
                let arms: String = variants
                    .iter()
                    .map(|v| match &v.key {
                        VariantKey::Identifier { name } => format!(" {name} {{{}}}", icu(&v.value)),
                        VariantKey::NumberLiteral { value } => format!(" ={value} {{{}}}", icu(&v.value)),
                    })
                    .collect();
                format!("{{{}, plural,{arms}}}", var(selector))
            }
        })
        .collect()
}

fn var(i: &InlineExpression<String>) -> &str {
    match i {
        InlineExpression::VariableReference { id } => &id.name,
        i => panic!("not converted to ICU: {i:?}"),
    }
}

/// Only when changed: rewriting a file `rune-i18n` watches would rebuild the app every time.
fn write(path: PathBuf, content: String) {
    if fs::read_to_string(&path).ok().as_ref() != Some(&content) {
        fs::write(path, content).unwrap();
    }
}

fn main() {
    let out = env::var("OUT_DIR").unwrap();
    let (out, src) = (Path::new(&out), Path::new("../ui/i18n"));
    println!("cargo:rerun-if-changed={}", src.display());
    let dir = out.join("catalogs");
    fs::create_dir_all(dir.join("app")).unwrap();
    let locales = r#"{"layers":["app"],"locales":[{"id":"en","tag":"en","label":"English"},{"id":"pt","tag":"pt","label":"Português"}]}"#;
    write(dir.join("locales.json"), locales.into());
    for lang in ["en", "pt"] {
        let ftl = fs::read_to_string(src.join(format!("{lang}.ftl"))).unwrap();
        let messages: BTreeMap<_, _> = parser::parse(ftl)
            .expect("valid Fluent")
            .body
            .iter()
            .filter_map(|e| match e {
                Entry::Message(m) => Some((m.id.name.clone(), icu(m.value.as_ref()?))),
                _ => None,
            })
            .collect();
        write(dir.join(format!("app/{lang}.json")), serde_json::to_string(&messages).unwrap());
    }
    rune_i18n::codegen::generate_with(&dir, out, rune_i18n::codegen::Options::new().with_icu(true)).unwrap();
}
