//! What `story` makes of real openings: `cargo run -p sinephile-embedding --example story -- leads.json [form]`, where
//! the file is a list of `[form, title, opening]`. Prints each, and for how many of each form there is a story.

use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let text = std::fs::read_to_string(&args[0]).expect("the file");
    let all: Vec<[String; 3]> =
        serde_json::from_str(&text).expect("a list of [form, title, opening]");
    let mut told: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for [form, title, opening] in &all {
        let story = sinephile_embedding::story::story(opening);
        let of = told.entry(form.clone()).or_default();
        of.1 += 1;
        of.0 += usize::from(story.text.chars().count() >= 80);
        if args.get(1).is_none_or(|f| f == form) {
            println!(
                "[{form}] {title}\n   is: {:?}\n   {}\n",
                story.is, story.text
            );
        }
    }
    for (form, (some, all)) in told {
        println!("{form}: a story in {some} of {all}");
    }
}
