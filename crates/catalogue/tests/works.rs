//! Phase 26 (ADR-0067): the list of works, asked of Wikidata once a week and a quarter of it told again each time.

use std::sync::Mutex;

use sinephile_catalogue::works::{list, Report};
use sinephile_metadata_api::transport::ResponseFuture;
use sinephile_metadata_api::wikipedia::Wikipedia;
use sinephile_metadata_api::{Request, Response, Transport};
use sinephile_persistence::model::Form;
use sinephile_persistence::repositories::profiles::PlaybackPosition;
use sinephile_persistence::repositories::{
    Maker, NewWork, Numbers, ProfileRepository, WorkRepository, MAKERS_FROM,
};
use sinephile_persistence::Db;

/// Wikidata with a few manga in it: their articles, how widely known each is, and who made them.
struct Wikidata {
    manga: Vec<(&'static str, i64)>,
    maker: Mutex<&'static str>,
    asked: Mutex<Vec<String>>,
}

impl Wikidata {
    /// What was asked since the last time: the lists, the items told of, and what was made of them.
    fn asked(&self) -> (usize, usize) {
        let asked = std::mem::take(&mut *self.asked.lock().unwrap());
        let told: usize = asked
            .iter()
            .filter(|q| q.contains("?is"))
            .map(|q| q.matches("wd:Q90").count())
            .sum();
        (asked.len(), told)
    }
}

impl Transport for Wikidata {
    fn send(&self, request: Request) -> ResponseFuture<'_> {
        let url = url::Url::parse(&request.url).unwrap();
        let query = url.query_pairs().find(|(k, _)| k == "query").unwrap().1;
        self.asked.lock().unwrap().push(query.to_string());
        let mut rows = Vec::new();
        for (i, (article, known)) in self.manga.iter().enumerate() {
            let item = format!("Q90{i}");
            let value = |v: &str| serde_json::json!({ "value": v });
            if query.contains("?is") {
                if query.contains(&format!("wd:{item} ")) || query.contains(&format!("wd:{item}}}"))
                {
                    let maker = *self.maker.lock().unwrap();
                    rows.push(serde_json::json!({ "item": value(&item), "is": value("title"), "value": value(article) }));
                    rows.push(serde_json::json!({ "item": value(&item), "is": value("by"), "who": value("Q7"), "value": value(maker) }));
                }
            } else if query.contains("wd:Q21198342") && query.contains("?known") {
                rows.push(serde_json::json!({ "item": value(&item), "article": value(article), "known": value(&known.to_string()) }));
            }
        }
        let body = serde_json::json!({ "results": { "bindings": rows } }).to_string();
        Box::pin(async move { Ok(Response::new(200, body)) })
    }
}

#[tokio::test]
async fn the_list_is_a_week_old_at_most_and_all_of_it_a_month() {
    let db = Db::in_memory().await.unwrap();
    let there = Wikidata {
        manga: vec![
            ("Harbour Lights", 40),
            ("Night Ferry", 30),
            ("The Long Water", 20),
            ("Low Tide", 10),
            ("List of ferries", 90),
        ],
        maker: Mutex::new("Hana Mori"),
        asked: Mutex::default(),
    };
    let wiki = Wikipedia::unhurried(&there);
    let run = |today| {
        let (db, wiki) = (&db, &wiki);
        async move {
            let mut report = Report::default();
            list(db, wiki, today, &mut report).await.unwrap();
            (report.added, report.told_again)
        }
    };
    // Five lists, what is known of four, and five times what was made of them.
    assert_eq!(run(20_006).await, (4, 0));
    assert_eq!(there.asked(), (11, 4));
    let works = WorkRepository::new(&db);
    let known = works.by_article().await.unwrap();
    assert_eq!(known.len(), 4);
    assert!(!known.contains_key("List of ferries"));

    // Somebody is in a chapter of one.
    let me = ProfileRepository::new(&db)
        .create("Me", true)
        .await
        .unwrap();
    let harbour = known["Harbour Lights"];
    let numbers = Numbers {
        volume: None,
        chapter: Some(3.0),
    };
    let part = works.part(harbour, numbers, "Chapter 3").await.unwrap();
    let place = PlaybackPosition {
        media_item_id: part,
        position_seconds: 5,
        duration_seconds: Some(20),
        audio_language: None,
        subtitle_language: None,
    };
    let profiles = ProfileRepository::new(&db);
    profiles.save_position(me, &place).await.unwrap();

    // Six days on nothing is asked; a week on, a quarter of what is known.
    *there.maker.lock().unwrap() = "Hana Mori-Tanaka";
    assert_eq!(run(20_012).await, (0, 0));
    assert_eq!(there.asked(), (0, 0));
    let mut again = 0;
    for week in 1..=4 {
        let (added, told) = run(20_006 + 7 * week).await;
        assert_eq!((added, told), (0, 1), "week {week}");
        assert_eq!(there.asked(), (11, 1), "week {week}");
        again += told;
    }
    assert_eq!(again, 4);
    // In a month every one of them says what Wikidata says now, and nobody has lost their place.
    for id in known.values() {
        let work = works.work(*id).await.unwrap().unwrap();
        assert_eq!(work.makers[0].name, "Hana Mori-Tanaka", "{}", work.title);
    }
    let parts = works.parts(me, harbour).await.unwrap();
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].place.as_ref().map(|p| p.at), Some(5));
}

#[tokio::test]
async fn somebody_imdb_knows_keeps_the_name_it_gives_them() {
    let db = Db::in_memory().await.unwrap();
    let works = WorkRepository::new(&db);
    let told = |name: &str| NewWork {
        makers: [77, MAKERS_FROM + 7]
            .map(|id| Maker {
                person_id: Some(id),
                name: format!("{name} {id}"),
                drew: false,
            })
            .to_vec(),
        ..NewWork::named(Form::Book, "The Lamp")
    };
    let id = works.add(&[told("Ada")]).await.unwrap()[0];
    works.tell_again(&[(id, told("Ada N."))]).await.unwrap();
    let work = works.work(id).await.unwrap().unwrap();
    let mut names: Vec<&str> = work.makers.iter().map(|m| m.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["Ada 77", "Ada N. 1900000007"]);
}

#[tokio::test]
async fn somebody_only_a_file_names_is_never_given_imdbs_number() {
    let db = Db::in_memory().await.unwrap();
    let works = WorkRepository::new(&db);
    let by = |person_id, name: &str, title: &str| NewWork {
        makers: vec![Maker {
            person_id,
            name: name.into(),
            drew: false,
        }],
        ..NewWork::named(Form::Comic, title)
    };
    let ids = works
        .add(&[
            by(Some(77), "Ada", "The Lamp"),
            by(Some(MAKERS_FROM + 7), "Hana", "Harbour Lights"),
            by(None, "Bo", "Night Ferry"),
            by(None, "Cy", "Low Tide"),
            by(None, "bo", "The Long Water"),
        ])
        .await
        .unwrap();
    let mut who = Vec::new();
    for id in ids {
        let work = works.work(id).await.unwrap().unwrap();
        who.push(work.makers[0].person_id.unwrap());
    }
    // Two people, one of them twice, between IMDb's numbers and Wikidata's.
    let (bo, cy) = (who[2], who[3]);
    assert!(bo != cy && who[4] == bo, "{who:?}");
    assert!(
        [bo, cy]
            .iter()
            .all(|n| (1_800_000_000..MAKERS_FROM).contains(n)),
        "{who:?}"
    );
}
