//! A router made here: it is found, asked for its address, asked to open a door, and asked to close it.

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};

use sinephile_cast::router::{open_at, Shut};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, UdpSocket};

/// What it says its outside address is, whether it opens only for good, a port somebody has, and what it was asked.
struct Router {
    outside: &'static str,
    for_good_only: bool,
    taken: Option<u16>,
    asked: Vec<String>,
}

async fn router(r: Router) -> (Arc<Mutex<Router>>, SocketAddr) {
    let shared = Arc::new(Mutex::new(r));
    let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = door.local_addr().unwrap();
    let udp = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let whom = udp.local_addr().unwrap();
    tokio::spawn(async move {
        let mut buf = [0u8; 2048];
        while let Ok((n, who)) = udp.recv_from(&mut buf).await {
            assert!(String::from_utf8_lossy(&buf[..n]).contains("InternetGatewayDevice:1"));
            let say = format!("HTTP/1.1 200 OK\r\nLOCATION: http://{at}/igd.xml\r\n\r\n");
            udp.send_to(say.as_bytes(), who).await.unwrap();
        }
    });
    let told = shared.clone();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = door.accept().await {
            let mut buf = vec![0u8; 16 * 1024];
            let mut n = 0;
            let text = loop {
                n += s.read(&mut buf[n..]).await.unwrap();
                let text = String::from_utf8_lossy(&buf[..n]).into_owned();
                if text.starts_with("GET") || text.contains("</s:Envelope>") {
                    break text;
                }
            };
            let field = |name: &str| {
                let after = text.split_once(&format!("<{name}>"))?.1;
                Some(after.split_once('<')?.0.to_string())
            };
            let (status, said) = {
                let mut r = told.lock().unwrap();
                if text.starts_with("GET") {
                    (200, "<root><device><deviceList><device><serviceList><service><serviceType>urn:schemas-upnp-org:service:WANIPConnection:1</serviceType><controlURL>/c</controlURL></service></serviceList></device></deviceList></device></root>".to_string())
                } else if text.contains("#GetExternalIPAddress") {
                    assert!(
                        !text.contains("InstanceID"),
                        "a television's word, not a router's"
                    );
                    (
                        200,
                        format!(
                            "<e><NewExternalIPAddress>{}</NewExternalIPAddress></e>",
                            r.outside
                        ),
                    )
                } else if text.contains("#AddPortMapping") {
                    let (port, lease) = (
                        field("NewExternalPort").unwrap(),
                        field("NewLeaseDuration").unwrap(),
                    );
                    let ask = format!(
                        "{port} to {}:{} for {lease}",
                        field("NewInternalClient").unwrap(),
                        field("NewInternalPort").unwrap()
                    );
                    let no = (r.for_good_only && lease != "0")
                        || r.taken.is_some_and(|t| t.to_string() == port);
                    r.asked
                        .push(format!("{ask}{}", if no { ": no" } else { "" }));
                    (if no { 500 } else { 200 }, "<e/>".into())
                } else {
                    r.asked
                        .push(format!("close {}", field("NewExternalPort").unwrap()));
                    (200, "<e/>".into())
                }
            };
            let reply = format!(
                "HTTP/1.1 {status} x\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}",
                said.len()
            );
            let _ = s.write_all(reply.as_bytes()).await;
        }
    });
    (shared, whom)
}

fn plain(outside: &'static str) -> Router {
    Router {
        outside,
        for_good_only: false,
        taken: None,
        asked: vec![],
    }
}

const HERE: [Ipv4Addr; 1] = [Ipv4Addr::LOCALHOST];

#[tokio::test]
async fn a_door_is_opened_for_a_few_hours_and_closed() {
    let (r, whom) = router(plain("203.0.113.9")).await;
    let door = open_at(51000, &HERE, Some(whom)).await.unwrap();
    assert_eq!(door.outside, "203.0.113.9:51000".parse().unwrap());
    door.close().await;
    assert_eq!(
        r.lock().unwrap().asked,
        ["51000 to 127.0.0.1:51000 for 14400", "close 51000"]
    );
}

#[tokio::test]
async fn a_router_that_opens_only_for_good_and_a_port_somebody_has() {
    let odd = Router {
        for_good_only: true,
        taken: Some(51000),
        ..plain("203.0.113.9")
    };
    let (r, whom) = router(odd).await;
    let door = open_at(51000, &HERE, Some(whom)).await.unwrap();
    assert_ne!(door.outside.port(), 51000);
    let asked = r.lock().unwrap().asked.clone();
    assert!(
        asked.last().unwrap().ends_with("to 127.0.0.1:51000 for 0"),
        "{asked:?}"
    );
}

#[tokio::test]
async fn a_shared_address_and_no_router_at_all_are_said() {
    let (r, whom) = router(plain("100.70.1.2")).await;
    assert_eq!(
        open_at(51000, &HERE, Some(whom)).await.unwrap_err(),
        Shut::Shared
    );
    assert!(
        r.lock().unwrap().asked.is_empty(),
        "nothing opened for nobody"
    );
    let nobody = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let e = open_at(51000, &HERE, Some(nobody.local_addr().unwrap()))
        .await
        .unwrap_err();
    assert_eq!(e, Shut::NoRouter);
}
