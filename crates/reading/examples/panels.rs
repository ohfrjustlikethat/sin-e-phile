//! How often Guided View is right: `cargo run --release -p sinephile-reading --example panels -- <folder> [tuned|held]`,
//! where the folder has `labels.json`: for each page, its panels in reading order, in percent.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use sinephile_reading::panels::{find, Panel};

fn overlap(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let (w, h) = (
        a[2].min(b[2]) - a[0].max(b[0]),
        a[3].min(b[3]) - a[1].max(b[1]),
    );
    let both = w.max(0.0) * h.max(0.0);
    let area = |r: &[f32; 4]| (r[2] - r[0]) * (r[3] - r[1]);
    both / (area(a) + area(b) - both)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(args.next().expect("a folder with labels.json"));
    let which = args.next();
    let labels: serde_json::Value =
        serde_json::from_slice(&std::fs::read(folder.join("labels.json")).expect("labels.json"))
            .expect("JSON");
    let mut table: BTreeMap<String, [u32; 6]> = BTreeMap::new();
    let mut slowest = Duration::ZERO;
    for page in labels.as_array().expect("a list") {
        let tuned = page["tuned"].as_bool().unwrap_or(false);
        if which.as_deref().is_some_and(|w| (w == "tuned") != tuned) {
            continue;
        }
        let name = page["page"].as_str().expect("page");
        let image = image::load_from_memory(&std::fs::read(folder.join(name)).expect("a page"))
            .expect("a picture");
        let t = Instant::now();
        let found = find(&image, page["rtl"].as_bool().unwrap_or(false));
        slowest = slowest.max(t.elapsed());
        let want: Vec<[f32; 4]> = serde_json::from_value(page["panels"].clone()).expect("panels");
        let got: Vec<[f32; 4]> = found
            .iter()
            .map(|p| [p.x, p.y, p.x + p.width, p.y + p.height].map(|v| v * 100.0))
            .collect();
        let whole = found == [Panel::PAGE];
        let right = want.len() == got.len()
            && want.iter().zip(&got).all(|(a, b)| overlap(a, b) >= 0.7)
            || whole && want.len() == 1;
        for key in [
            page["series"].as_str().unwrap_or("").to_owned(),
            "all".to_owned(),
        ] {
            let row = table.entry(key).or_default();
            row[0] += 1;
            row[1] += u32::from(right);
            row[2] += u32::from(!right && whole);
            row[3] += u32::from(!right && !whole);
            row[4] += want.len() as u32;
            row[5] += want
                .iter()
                .filter(|a| got.iter().any(|b| overlap(a, b) >= 0.7))
                .count() as u32;
        }
        if !right {
            println!(
                "{} {name}: {} panels, found {}",
                if whole { "shown whole" } else { "WRONG" },
                want.len(),
                got.len()
            );
            for g in got.iter().filter(|_| !whole) {
                println!(
                    "      {:?} {}",
                    g.map(|v| v.round()),
                    if want.iter().any(|a| overlap(a, g) >= 0.7) {
                        ""
                    } else {
                        "<-"
                    }
                );
            }
        }
    }
    println!(
        "\n| pages | of | right | shown whole | wrong | panels found |\n|---|---|---|---|---|---|"
    );
    for (key, [pages, right, whole, wrong, panels, met]) in table {
        println!("| {key} | {pages} | {right} | {whole} | {wrong} | {met} of {panels} |");
    }
    println!("slowest page: {slowest:?}");
}
