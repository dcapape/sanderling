//! Checks which of a page's icons is fetched: one that is large enough for the start page.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::mpsc::{Sender, channel};
use std::thread;
use std::time::{Duration, Instant};

use servo::{Preferences, ServoBuilder, SoftwareRenderingContext, WebViewBuilder};
use url::Url;
use winit::dpi::PhysicalSize;

const TIMEOUT: Duration = Duration::from_secs(20);

/// The icons of a page as `sizes` and `type`, and the place of the one to fetch.
const PAGES: [(&[(&str, &str)], usize); 6] = [
    // YouTube's.
    (
        &[("32x32", ""), ("48x48", ""), ("96x96", ""), ("144x144", "")],
        2,
    ),
    // WordPress'.
    (&[("32x32", ""), ("192x192", "")], 1),
    (&[("16x16", ""), ("32x32", ""), ("512x512", "")], 1),
    (&[("32x32", "image/png"), ("", "image/svg+xml")], 1),
    (&[("any", ""), ("48x48", "")], 0),
    (&[("", ""), ("16x16", "")], 0),
];

fn answer(mut stream: TcpStream, asked: &Sender<String>) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let first = lines.next().unwrap_or(Ok(String::new()))?;
    let Some(path) = first.split(' ').nth(1) else {
        return Ok(());
    };
    let page: Option<usize> = path
        .strip_prefix("/page/")
        .and_then(|page| page.parse().ok());
    let body = match page {
        Some(page) => {
            let (icons, _): (&[_], _) = PAGES[page];
            let links = icons.iter().enumerate().map(|(index, (sizes, kind))| {
                format!("<link rel=icon sizes='{sizes}' type='{kind}' href=/icon/{page}/{index}>")
            });
            links.collect()
        }
        None => {
            let _ = asked.send(path.to_owned());
            String::new()
        }
    };
    let status = if page.is_some() {
        "200 OK"
    } else {
        "404 Not Found"
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: text/html\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

#[test]
fn the_best_icon_is_fetched() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (sender, asked) = channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let sender = sender.clone();
            thread::spawn(move || answer(stream.unwrap(), &sender));
        }
    });
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(100, 100)).unwrap());
    let servo = ServoBuilder::default()
        .preferences(Preferences {
            network_http_proxy_uri: String::new(),
            network_https_proxy_uri: String::new(),
            ..Preferences::default()
        })
        .build();
    for (page, (_, best)) in PAGES.iter().enumerate() {
        let url = Url::parse(&format!("http://{address}/page/{page}")).unwrap();
        let _webview = WebViewBuilder::new(&servo, context.clone())
            .url(url)
            .build();
        let deadline = Instant::now() + TIMEOUT;
        let path = loop {
            if let Ok(path) = asked.try_recv() {
                break path;
            }
            assert!(Instant::now() < deadline, "no icon of page {page}");
            servo.spin_event_loop();
            thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(path, format!("/icon/{page}/{best}"));
    }
}
