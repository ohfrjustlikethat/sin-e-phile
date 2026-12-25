//! A fake Trakt that keeps state, for the sync's tests: history, ratings, a watchlist and a collection, last activity
//! times that move when they change, pagination headers, scrobbling with Trakt's threshold (80%: a stop at or past it
//! is a watch, before it the place is kept), and switches to make writes fail or every request hang.

use std::collections::HashMap;
use std::sync::Mutex;

use serde_json::{json, Value};
use sinephile_metadata_api::{Method, Request, Response, ResponseFuture, Transport};
use sinephile_persistence::time::iso_of;

#[derive(Clone, Debug, PartialEq)]
pub struct Watch {
    pub id: i64,
    pub kind: &'static str,
    pub imdb: String,
    pub at: i64,
}

#[derive(Default)]
pub struct State {
    pub history: Vec<Watch>,
    /// imdb -> (rating 1 to 10, rated_at)
    pub ratings: HashMap<String, (i64, i64)>,
    /// imdb -> (kind "movie" | "show", listed_at)
    pub watchlist: HashMap<String, (&'static str, i64)>,
    pub collection: Vec<String>,
    pub watched_at: i64,
    pub rated_at: i64,
    pub listed_at: i64,
    pub next_id: i64,
    /// Every write answers this status instead (503, 420, 429...).
    pub fail_writes: Option<u16>,
    /// Every request waits for ever.
    pub hang: bool,
    pub threshold: f64,
    /// The time the fake's clock says, for what it writes.
    pub now: i64,
}

/// A request as the fake saw it: (method, path, body, timeout in seconds).
pub type Seen = (String, String, Option<String>, Option<u64>);

pub struct FakeTrakt {
    pub state: Mutex<State>,
    pub requests: Mutex<Vec<Seen>>,
    pub titles: HashMap<String, (String, i64)>,
}

impl FakeTrakt {
    pub fn new(now: i64, titles: &[(&str, &str, i64)]) -> Self {
        Self {
            state: Mutex::new(State {
                next_id: 1000,
                threshold: 80.0,
                now,
                watched_at: now - 86_400 * 30,
                rated_at: now - 86_400 * 30,
                listed_at: now - 86_400 * 30,
                ..Default::default()
            }),
            requests: Mutex::new(Vec::new()),
            titles: titles
                .iter()
                .map(|(tt, t, y)| (tt.to_string(), (t.to_string(), *y)))
                .collect(),
        }
    }

    pub fn posts(&self) -> Vec<String> {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .filter(|r| r.0 == "POST")
            .map(|r| r.1.clone())
            .collect()
    }

    fn obj(&self, imdb: &str) -> Value {
        let (title, year) = self
            .titles
            .get(imdb)
            .cloned()
            .unwrap_or(("Unknown".into(), 2030));
        json!({ "title": title, "year": year, "ids": { "imdb": imdb, "trakt": 1 } })
    }

    fn answer(&self, r: &Request) -> Response {
        let path = r
            .url
            .split_once("trakt.tv")
            .map(|(_, p)| p)
            .unwrap_or(&r.url);
        let path = path.split('?').next().unwrap_or(path).to_string();
        let body: Value = r
            .body
            .as_deref()
            .and_then(|b| serde_json::from_str(b).ok())
            .unwrap_or(Value::Null);
        let mut s = self.state.lock().unwrap();
        let now = s.now;
        let ok = |v: Value| {
            Response::new(200, v.to_string()).with_header("x-pagination-page-count", "1")
        };
        if r.method == Method::Post {
            if let Some(status) = s.fail_writes {
                let mut resp = Response::new(status, "");
                if status == 429 {
                    resp = resp.with_header("retry-after", "120");
                }
                return resp;
            }
        }
        let each = |body: &Value, f: &mut dyn FnMut(&'static str, &Value)| {
            for (list, kind) in [
                ("movies", "movie"),
                ("episodes", "episode"),
                ("shows", "show"),
            ] {
                for one in body
                    .get(list)
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
                {
                    f(kind, &one);
                }
            }
        };
        let imdb_of = |v: &Value| {
            v.pointer("/ids/imdb")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string()
        };
        let at_of = |v: &Value, k: &str| {
            v.get(k)
                .and_then(Value::as_str)
                .and_then(sinephile_persistence::time::secs_of_any)
                .unwrap_or(now)
        };
        match (r.method, path.as_str()) {
            (Method::Get, "/sync/last_activities") => ok(json!({
                "movies": { "watched_at": iso_of(s.watched_at), "rated_at": iso_of(s.rated_at), "watchlisted_at": iso_of(s.listed_at) },
                "episodes": { "watched_at": iso_of(s.watched_at) },
                "shows": { "watchlisted_at": iso_of(s.listed_at) },
            })),
            (Method::Get, "/sync/history/movies") | (Method::Get, "/sync/history/episodes") => {
                let kind = if path.ends_with("movies") {
                    "movie"
                } else {
                    "episode"
                };
                let rows: Vec<Value> = s
                    .history
                    .iter()
                    .filter(|w| w.kind == kind)
                    .map(|w| json!({ "id": w.id, "watched_at": iso_of(w.at), "action": "watch", "type": kind, kind: self.obj(&w.imdb) }))
                    .collect();
                ok(json!(rows))
            }
            (Method::Get, "/sync/ratings/movies") => {
                let rows: Vec<Value> = s
                    .ratings
                    .iter()
                    .map(|(tt, (v, at))| json!({ "rated_at": iso_of(*at), "rating": v, "type": "movie", "movie": self.obj(tt) }))
                    .collect();
                ok(json!(rows))
            }
            (Method::Get, "/sync/watchlist/movies") | (Method::Get, "/sync/watchlist/shows") => {
                let kind = if path.ends_with("movies") {
                    "movie"
                } else {
                    "show"
                };
                let rows: Vec<Value> = s
                    .watchlist
                    .iter()
                    .filter(|(_, (k, _))| *k == kind)
                    .map(|(tt, (_, at))| json!({ "listed_at": iso_of(*at), "type": kind, kind: self.obj(tt) }))
                    .collect();
                ok(json!(rows))
            }
            (Method::Post, "/sync/history") => {
                let mut added = Vec::new();
                each(&body, &mut |kind, one| {
                    added.push((kind, imdb_of(one), at_of(one, "watched_at")))
                });
                for (kind, imdb, at) in added {
                    s.next_id += 1;
                    let id = s.next_id;
                    s.history.push(Watch { id, kind, imdb, at });
                }
                s.watched_at = now;
                Response::new(201, json!({ "added": {} }).to_string())
            }
            (Method::Post, "/sync/history/remove") => {
                let ids: Vec<i64> = body
                    .get("ids")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default()
                    .iter()
                    .filter_map(Value::as_i64)
                    .collect();
                s.history.retain(|w| !ids.contains(&w.id));
                s.watched_at = now;
                ok(json!({ "deleted": {} }))
            }
            (Method::Post, "/sync/ratings") => {
                let mut rated = Vec::new();
                each(&body, &mut |_, one| {
                    rated.push((
                        imdb_of(one),
                        one.get("rating").and_then(Value::as_i64).unwrap_or(0),
                        at_of(one, "rated_at"),
                    ))
                });
                for (tt, v, at) in rated {
                    s.ratings.insert(tt, (v, at));
                }
                s.rated_at = now;
                Response::new(201, "{}")
            }
            (Method::Post, "/sync/ratings/remove") => {
                let mut gone = Vec::new();
                each(&body, &mut |_, one| gone.push(imdb_of(one)));
                for tt in gone {
                    s.ratings.remove(&tt);
                }
                s.rated_at = now;
                ok(json!({}))
            }
            (Method::Post, "/sync/watchlist") => {
                let mut saved = Vec::new();
                each(&body, &mut |kind, one| {
                    saved.push((imdb_of(one), if kind == "show" { "show" } else { "movie" }))
                });
                for (tt, kind) in saved {
                    s.watchlist.insert(tt, (kind, now));
                }
                s.listed_at = now;
                Response::new(201, "{}")
            }
            (Method::Post, "/sync/watchlist/remove") => {
                let mut gone = Vec::new();
                each(&body, &mut |_, one| gone.push(imdb_of(one)));
                for tt in gone {
                    s.watchlist.remove(&tt);
                }
                s.listed_at = now;
                ok(json!({}))
            }
            (Method::Post, "/sync/collection") => {
                let mut got = Vec::new();
                each(&body, &mut |_, one| got.push(imdb_of(one)));
                s.collection.extend(got);
                Response::new(201, "{}")
            }
            (Method::Post, "/sync/collection/remove") => {
                let mut gone = Vec::new();
                each(&body, &mut |_, one| gone.push(imdb_of(one)));
                s.collection.retain(|tt| !gone.contains(tt));
                ok(json!({}))
            }
            (Method::Post, p) if p.starts_with("/scrobble/") => {
                let (kind, one) = ["movie", "episode"]
                    .iter()
                    .find_map(|k| body.get(*k).map(|o| (*k, o.clone())))
                    .unwrap();
                let progress = body.get("progress").and_then(Value::as_f64).unwrap_or(0.0);
                let imdb = imdb_of(&one);
                let action = match p {
                    "/scrobble/start" => "start",
                    "/scrobble/pause" => "pause",
                    _ if progress >= s.threshold => "scrobble",
                    _ => "pause",
                };
                let mut id = 0;
                if action == "scrobble" {
                    s.next_id += 1;
                    id = s.next_id;
                    s.history.push(Watch {
                        id,
                        kind: if kind == "movie" { "movie" } else { "episode" },
                        imdb,
                        at: now,
                    });
                    s.watched_at = now;
                }
                Response::new(
                    201,
                    json!({ "id": id, "action": action, "progress": progress }).to_string(),
                )
            }
            _ => Response::new(404, ""),
        }
    }
}

impl Transport for FakeTrakt {
    fn send(&self, request: Request) -> ResponseFuture<'_> {
        let method = if request.method == Method::Post {
            "POST"
        } else {
            "GET"
        };
        let path = request
            .url
            .split_once("trakt.tv")
            .map(|(_, p)| p.to_string())
            .unwrap_or_default();
        self.requests.lock().unwrap().push((
            method.into(),
            path,
            request.body.clone(),
            request.timeout.map(|t| t.as_secs()),
        ));
        if self.state.lock().unwrap().hang {
            return Box::pin(std::future::pending());
        }
        let r = self.answer(&request);
        Box::pin(async move { Ok(r) })
    }
}
