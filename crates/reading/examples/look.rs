//! What a book is, for a person: `cargo run -p sinephile-reading --example look -- <file or folder>...`.

use std::time::Instant;

use sinephile_reading::{open, Book};

fn main() {
    let scratch = std::env::temp_dir().join("sinephile-look");
    for path in std::env::args().skip(1) {
        let t = Instant::now();
        println!("== {path}");
        match open(path.as_ref(), &scratch) {
            Err(e) => println!("   {e:?}"),
            Ok(Book::Words(b)) => {
                println!(
                    "   words: {} parts, {} characters, {} chapters, {:?}",
                    b.parts.len(),
                    b.chars,
                    b.chapters.len(),
                    t.elapsed()
                );
                println!(
                    "   {:?} by {:?}, {:?} {:?}, cover {:?}",
                    b.info.title, b.info.people, b.info.language, b.info.year, b.cover
                );
                let html: usize = b.parts.iter().map(|p| p.html.len()).sum();
                let shown: usize = b
                    .parts
                    .iter()
                    .map(|p| p.html.matches("<img ").count())
                    .sum();
                println!(
                    "   {html} bytes of HTML, {shown} pictures shown, links {}",
                    b.parts
                        .iter()
                        .map(|p| p.html.matches("data-to=").count())
                        .sum::<usize>()
                );
                for c in b.chapters.iter().take(4) {
                    let part = &b.parts[c.part];
                    println!(
                        "     {:>8} {}{} | {}",
                        c.at,
                        "  ".repeat(c.deep.into()),
                        c.title,
                        part.html
                            .chars()
                            .take(60)
                            .collect::<String>()
                            .replace('\n', " ")
                    );
                }
            }
            Ok(Book::Pictures(b)) => {
                println!(
                    "   pictures: {} pages, {} chapters, {:?} opened",
                    b.len(),
                    b.marks.len(),
                    t.elapsed()
                );
                println!("   {:?}", b.info);
                let shapes: Vec<_> = (0..b.len()).filter_map(|i| b.shape(i)).collect();
                println!(
                    "   shapes of {} in {:?}, first {:?}",
                    shapes.len(),
                    t.elapsed(),
                    shapes.first()
                );
                let bad: Vec<_> = (0..b.len())
                    .filter_map(|i| {
                        b.page(i, None)
                            .err()
                            .map(|e| (i, b.name(i).unwrap_or("").to_owned(), e))
                    })
                    .collect();
                println!(
                    "   all read in {:?}; {} would not: {:?}",
                    t.elapsed(),
                    bad.len(),
                    bad.iter().take(3).collect::<Vec<_>>()
                );
            }
        }
    }
}
