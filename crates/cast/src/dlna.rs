//! A DLNA television driven over UPnP: SOAP to its AVTransport service, asked once a second where it is, since few
//! televisions keep the promise to say so themselves.

use std::time::Duration;

use tokio::sync::{mpsc, watch};
use tokio::time::{interval, Instant, MissedTickBehavior};
use url::Url;

use crate::plan::Abilities;
use crate::soap::{call, read, service};
use crate::xml::{escape, first};
use crate::{clock, said, seconds, At, CastError, Device, Do, Kind, Load, Phase, Remote, Seen};

const AV: &str = "urn:schemas-upnp-org:service:AVTransport:1";
const RC: &str = "urn:schemas-upnp-org:service:RenderingControl:1";
/// Which of a television's players is meant: a home television has one.
const INSTANCE: (&str, &str) = ("InstanceID", "0");
const CM: &str = "urn:schemas-upnp-org:service:ConnectionManager:1";
/// How long a television may take from "play" to a picture before it is said not to have started.
const TO_START: Duration = Duration::from_secs(25);
/// One that said yes to "play" and is still stopped after this long has said no: while it is getting ready it says so.
const STILL_STOPPED: Duration = Duration::from_secs(8);
/// Questions in a row unanswered before it is said to be gone.
const MISSES: u32 = 5;

/// A renderer's services, all on its own address.
#[derive(Debug, Clone)]
struct Services {
    av: Url,
    rc: Option<Url>,
    cm: Option<Url>,
}

/// The device a description is of, when it can be played on.
pub(crate) async fn describe(url: &str) -> Option<Device> {
    let l = read(url).await?;
    services(url, &l)?;
    let ip = Url::parse(url).ok()?.host_str()?.parse().ok()?;
    let id = said(first(&l, "UDN")?, 80);
    let name = said(first(&l, "friendlyName").unwrap_or_default(), 60);
    Some(Device {
        name: if name.is_empty() {
            "Television".into()
        } else {
            name
        },
        model: said(first(&l, "modelName").unwrap_or_default(), 60),
        id,
        kind: Kind::Dlna,
        ip,
        at: At::Description(url.to_string()),
    })
}

fn services(url: &str, l: &[(String, String)]) -> Option<Services> {
    Some(Services {
        av: service(url, l, AV)?,
        rc: service(url, l, RC),
        cm: service(url, l, CM),
    })
}

/// What the device says it takes, by asking it. A device that will not say takes nothing for certain.
pub async fn abilities(device: &Device) -> Abilities {
    let mut out = Abilities::dlna(&[]);
    let At::Description(url) = &device.at else {
        return out;
    };
    let Some(l) = read(url).await else { return out };
    if let Some(cm) = services(url, &l).and_then(|s| s.cm) {
        if let Ok(l) = call(&cm, CM, "GetProtocolInfo", &[]).await {
            let sink = first(&l, "Sink").unwrap_or_default();
            // `http-get:*:video/mp4:DLNA.ORG_PN=…`
            let types: Vec<&str> = sink
                .split(',')
                .filter_map(|p| p.trim().strip_prefix("http-get:")?.split(':').nth(1))
                .collect();
            out = Abilities::dlna(&types);
        }
    }
    out
}

pub(crate) async fn connect(device: &Device, url: &str) -> Result<Remote, CastError> {
    let gone = || CastError::Gone(device.name.clone());
    let l = read(url).await.ok_or_else(gone)?;
    let services = services(url, &l).ok_or_else(gone)?;
    let (asks, asked) = mpsc::channel(16);
    let (tell, seen) = watch::channel(Seen::default());
    tokio::spawn(
        Screen {
            name: device.name.clone(),
            services,
            tell,
            now: Seen::default(),
            load: None,
            since: Instant::now(),
            started: false,
            jump: None,
            misses: 0,
            looks: 0,
        }
        .drive(asked),
    );
    Ok(Remote::new(asks, seen))
}

/// What a film is, as a television wants it said (DIDL-Lite). `OP` says whether any part may be asked for.
fn didl(load: &Load) -> String {
    let op = if load.seekable { "01" } else { "00" };
    let made = if load.seekable { "0" } else { "1" };
    let long = load
        .length
        .map(|l| format!(" duration=\"{}.000\"", clock(l - load.offset)))
        .unwrap_or_default();
    format!(
        "<DIDL-Lite xmlns=\"urn:schemas-upnp-org:metadata-1-0/DIDL-Lite/\" \
         xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:upnp=\"urn:schemas-upnp-org:metadata-1-0/upnp/\">\
         <item id=\"0\" parentID=\"-1\" restricted=\"1\"><dc:title>{}</dc:title>\
         <upnp:class>object.item.videoItem.movie</upnp:class>\
         <res protocolInfo=\"http-get:*:{}:DLNA.ORG_OP={op};DLNA.ORG_CI={made};DLNA.ORG_FLAGS=0170000{}\"{long}>{}</res>\
         </item></DIDL-Lite>",
        escape(&load.title),
        escape(&load.content_type),
        "0".repeat(25),
        escape(&load.url),
    )
}

struct Screen {
    name: String,
    services: Services,
    tell: watch::Sender<Seen>,
    now: Seen,
    load: Option<Load>,
    /// When it was last asked to play something.
    since: Instant,
    /// It has shown something of this film.
    started: bool,
    /// Where to go once it is playing: few televisions take a place before that.
    jump: Option<f64>,
    misses: u32,
    looks: u32,
}

impl Screen {
    async fn drive(mut self, mut asked: mpsc::Receiver<Do>) {
        let mut tick = interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                ask = asked.recv() => match ask {
                    None => return,
                    Some(Do::Stop) => {
                        let _ = self.av("Stop", &[]).await;
                        return;
                    }
                    Some(what) => self.obey(what).await,
                },
                _ = tick.tick(), if self.load.is_some() => self.look().await,
            }
            self.tell.send_replace(self.now.clone());
        }
    }

    async fn av(
        &self,
        action: &str,
        with: &[(&str, &str)],
    ) -> Result<Vec<(String, String)>, Option<String>> {
        let with: Vec<_> = [INSTANCE].iter().chain(with).copied().collect();
        call(&self.services.av, AV, action, &with).await
    }

    fn fail(&mut self, why: Option<String>) {
        self.now.phase = Phase::Failed(match why {
            Some(why) => why,
            None => format!("{} is not answering", self.name),
        });
        self.load = None;
    }

    async fn obey(&mut self, what: Do) {
        match what {
            Do::Load(load) => {
                self.now = Seen {
                    at: load.offset + load.start,
                    length: load.length,
                    volume: self.now.volume,
                    phase: Phase::Loading,
                };
                (self.started, self.misses, self.since) = (false, 0, Instant::now());
                self.jump = (load.start > 0.0 && load.seekable).then_some(load.start);
                let about = didl(&load);
                // One already playing something refuses a new film until it is stopped; one that is not may refuse the
                // stop, which is no matter.
                let _ = self.av("Stop", &[]).await;
                let given = [
                    ("CurrentURI", load.url.as_str()),
                    ("CurrentURIMetaData", about.as_str()),
                ];
                let done = match self.av("SetAVTransportURI", &given).await {
                    Ok(_) => self.av("Play", &[("Speed", "1")]).await,
                    Err(e) => Err(e),
                };
                self.load = Some(load);
                self.loudness().await;
                if let Err(why) = done {
                    self.fail(why);
                }
            }
            Do::Play => {
                if self.av("Play", &[("Speed", "1")]).await.is_ok() {
                    self.now.phase = Phase::Playing;
                }
            }
            Do::Pause => {
                if self.av("Pause", &[]).await.is_ok() {
                    self.now.phase = Phase::Paused;
                }
            }
            Do::Seek(to) => self.go(to).await,
            Do::Volume(v) => {
                let percent = format!("{:.0}", v.clamp(0.0, 1.0) * 100.0);
                if let Some(rc) = &self.services.rc {
                    let with = [
                        INSTANCE,
                        ("Channel", "Master"),
                        ("DesiredVolume", percent.as_str()),
                    ];
                    if call(rc, RC, "SetVolume", &with).await.is_ok() {
                        self.now.volume = Some(v.clamp(0.0, 1.0));
                    }
                }
            }
            Do::Stop => {}
        }
    }

    /// How loud it is, as it says: a step up is a step from there, and never from a guess.
    async fn loudness(&mut self) {
        let Some(rc) = &self.services.rc else { return };
        let with = [INSTANCE, ("Channel", "Master")];
        if let Ok(said) = call(rc, RC, "GetVolume", &with).await {
            let percent = first(&said, "CurrentVolume").and_then(|v| v.parse::<f64>().ok());
            self.now.volume = percent.map(|p| (p / 100.0).clamp(0.0, 1.0));
        }
    }

    async fn go(&mut self, to: f64) {
        let Some(load) = &self.load else { return };
        let target = clock(to - load.offset);
        let with = [("Unit", "REL_TIME"), ("Target", target.as_str())];
        if self.av("Seek", &with).await.is_ok() {
            self.now.at = to;
        }
    }

    /// Where it is now.
    async fn look(&mut self) {
        let Some(load) = self.load.clone() else {
            return;
        };
        let (state, place) = tokio::join!(
            self.av("GetTransportInfo", &[]),
            self.av("GetPositionInfo", &[])
        );
        let Ok(state) = state else {
            self.misses += 1;
            if self.misses >= MISSES {
                self.fail(None);
            }
            return;
        };
        self.misses = 0;
        // It has a remote control of its own.
        self.looks += 1;
        if self.looks.is_multiple_of(4) {
            self.loudness().await;
        }
        let place = place.unwrap_or_default();
        // Somebody at the television put something else on.
        if let Some(uri) = first(&place, "TrackURI").filter(|u| u.starts_with("http")) {
            if self.started && uri != load.url {
                self.now.phase = Phase::Taken;
                self.load = None;
                return;
            }
        }
        if first(&state, "CurrentTransportStatus") == Some("ERROR_OCCURRED") && !self.started {
            return self.fail(Some("it cannot play this kind of file".into()));
        }
        let at = first(&place, "RelTime").and_then(seconds);
        match first(&state, "CurrentTransportState").unwrap_or_default() {
            "PLAYING" => {
                self.now.phase = Phase::Playing;
                self.started = true;
                if let Some(to) = self.jump.take() {
                    self.go(load.offset + to).await;
                    return;
                }
                if let Some(at) = at {
                    self.now.at = load.offset + at;
                }
                let own = first(&place, "TrackDuration").and_then(seconds);
                self.now.length = load.length.or(own.filter(|l| *l > 0.0));
            }
            "PAUSED_PLAYBACK" => self.now.phase = Phase::Paused,
            "STOPPED" | "NO_MEDIA_PRESENT" if self.started => {
                // The last question before the end is up to a second old, and credits are skipped by hand.
                let near = self.now.length.is_some_and(|l| self.now.at >= l - 5.0);
                self.now.phase = if near { Phase::Ended } else { Phase::Taken };
                self.load = None;
            }
            now if !self.started => {
                let stopped = matches!(now, "STOPPED" | "NO_MEDIA_PRESENT");
                let wait = if stopped { STILL_STOPPED } else { TO_START };
                if self.since.elapsed() > wait {
                    self.fail(Some("it did not start".into()));
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xml::leaves;

    const DESCRIPTION: &str = r#"<root xmlns="urn:schemas-upnp-org:device-1-0"><device>
      <friendlyName>Living room</friendlyName><modelName>TV 1</modelName><UDN>uuid:1</UDN><serviceList>
      <service><serviceType>urn:schemas-upnp-org:service:RenderingControl:1</serviceType><controlURL>/rc</controlURL></service>
      <service><serviceType>urn:schemas-upnp-org:service:AVTransport:2</serviceType><controlURL>av/control</controlURL></service>
      <service><serviceType>urn:schemas-upnp-org:service:ConnectionManager:1</serviceType><controlURL>http://10.0.0.1/cm</controlURL></service>
      </serviceList></device></root>"#;

    #[test]
    fn services_are_the_devices_own() {
        let s = services("http://192.168.1.9:80/dev/d.xml", &leaves(DESCRIPTION)).unwrap();
        assert_eq!(
            s.av.as_str(),
            "http://192.168.1.9/dev/av/control",
            "a newer version, by its own path"
        );
        assert_eq!(s.rc.unwrap().as_str(), "http://192.168.1.9/rc");
        assert!(s.cm.is_none(), "an address on another machine is not taken");
        let without = DESCRIPTION.replace("AVTransport", "Other");
        assert!(
            services("http://192.168.1.9/d.xml", &leaves(&without)).is_none(),
            "nothing to play on"
        );
    }

    #[test]
    fn a_film_is_described_with_its_name_escaped_and_what_may_be_asked_of_it() {
        let mut load = Load {
            url: "http://192.168.1.2:9/t/film?a=1&b=2".into(),
            content_type: "video/mp4".into(),
            title: "Tom & <Jerry>".into(),
            length: Some(5400.0),
            start: 0.0,
            offset: 0.0,
            seekable: true,
            subtitles: None,
        };
        let d = didl(&load);
        assert!(
            d.contains("<dc:title>Tom &amp; &lt;Jerry&gt;</dc:title>"),
            "{d}"
        );
        assert!(
            d.contains("DLNA.ORG_OP=01;DLNA.ORG_CI=0") && d.contains("a=1&amp;b=2"),
            "{d}"
        );
        assert!(d.contains("duration=\"1:30:00.000\""), "{d}");
        (load.seekable, load.offset) = (false, 3600.0);
        let d = didl(&load);
        assert!(
            d.contains("DLNA.ORG_OP=00;DLNA.ORG_CI=1") && d.contains("duration=\"0:30:00.000\""),
            "{d}"
        );
        let flags = d
            .split("ORG_FLAGS=")
            .nth(1)
            .unwrap()
            .split('"')
            .next()
            .unwrap();
        assert_eq!(flags.len(), 32);
    }
}
