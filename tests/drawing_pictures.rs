//! Checks `<image>` elements in inline drawings that show pictures from files, as the avatars on
//! Reddit do. The page can also be opened in other browsers. In a file of its own, because a process
//! can have only one Servo.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Cursor, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use image::{ImageFormat, Rgb, RgbImage};
use servo::{
    Preferences, ServoBuilder, SoftwareRenderingContext, WebView, WebViewBuilder, WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const PAGE: &[u8] = include_bytes!("drawing_pictures.html");
const DRAWING: &[u8] = b"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 4 4'>\
    <rect width='4' height='4' fill='#00f'/></svg>";

const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const WHITE: [u8; 3] = [255, 255, 255];

/// Places in the window, and the colors there.
const COLORS: [(u32, u32, [u8; 3]); 12] = [
    // The hexagon: its middle, close to its sides and bottom, and a corner that is cut off.
    (30, 26, RED),
    (6, 26, RED),
    (54, 26, RED),
    (30, 53, RED),
    (2, 2, WHITE),
    (57, 52, WHITE),
    // The size in the stylesheet is half of the box.
    (110, 10, BLUE),
    (145, 45, WHITE),
    (230, 30, RED),
    (330, 30, BLUE),
    (430, 30, RED),
    (630, 30, WHITE),
];

#[derive(Default)]
struct Page {
    title: RefCell<Option<String>>,
}

impl WebViewDelegate for Page {
    fn notify_new_frame_ready(&self, webview: WebView) {
        webview.paint();
    }

    fn notify_page_title_changed(&self, _: WebView, title: Option<String>) {
        *self.title.borrow_mut() = title;
    }
}

fn picture(color: [u8; 3]) -> Vec<u8> {
    let mut file = Cursor::new(Vec::new());
    RgbImage::from_pixel(128, 128, Rgb(color))
        .write_to(&mut file, ImageFormat::Png)
        .unwrap();
    file.into_inner()
}

fn answer(mut stream: TcpStream) -> std::io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let request = lines.next().unwrap_or(Ok(String::new()))?;
    while !lines.next().unwrap_or(Ok(String::new()))?.is_empty() {}
    let address = request.split(' ').nth(1).unwrap_or_default();
    let (status, kind, body) = match address.split('?').next().unwrap() {
        "/" => ("200 OK", "text/html", PAGE.to_vec()),
        "/picture.png" => ("200 OK", "image/png", picture(RED)),
        "/blue.png" => ("200 OK", "image/png", picture(BLUE)),
        "/drawing.svg" => ("200 OK", "image/svg+xml", DRAWING.to_vec()),
        _ => ("404 Not Found", "text/plain", b"nothing here".to_vec()),
    };
    if kind != "text/html" {
        // The page is there first.
        thread::sleep(Duration::from_millis(200));
    }
    write!(
        stream,
        "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )?;
    stream.write_all(&body)
}

fn serve() -> Url {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    thread::spawn(move || {
        for stream in listener.incoming() {
            thread::spawn(move || answer(stream.unwrap()));
        }
    });
    Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap()
}

#[test]
fn drawings_show_pictures_from_files() {
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(700, 100)).unwrap());
    let servo = ServoBuilder::default()
        .preferences(Preferences {
            network_http_proxy_uri: String::new(),
            network_https_proxy_uri: String::new(),
            ..Preferences::default()
        })
        .build();
    let page = Rc::new(Page::default());
    let webview = WebViewBuilder::new(&servo, context)
        .delegate(page.clone())
        .url(serve())
        .build();
    let deadline = Instant::now() + Duration::from_secs(30);
    let wait_until = |done: &dyn Fn() -> bool| {
        while !done() {
            assert!(
                Instant::now() < deadline,
                "timed out: {:?}",
                page.title.borrow()
            );
            servo.spin_event_loop();
            thread::sleep(Duration::from_millis(1));
        }
    };
    let is_done = |title: &Option<String>| {
        title
            .as_ref()
            .is_some_and(|title| title.starts_with("done"))
    };
    wait_until(&|| is_done(&page.title.borrow()));
    assert_eq!(page.title.borrow().as_deref(), Some("done picture error"));

    // The drawing for a change comes a moment after it.
    loop {
        let picture = Rc::new(RefCell::new(None));
        let result = picture.clone();
        webview.take_screenshot(None, move |picture| *result.borrow_mut() = Some(picture));
        wait_until(&|| picture.borrow().is_some());
        let picture = picture.borrow_mut().take().unwrap().unwrap();
        let wrong: Vec<_> = COLORS
            .iter()
            .filter_map(|&(x, y, color)| {
                let [red, green, blue, _] = picture.get_pixel(x, y).0;
                ([red, green, blue] != color).then_some((x, y, [red, green, blue]))
            })
            .collect();
        if wrong.is_empty() {
            break;
        }
        assert!(Instant::now() < deadline, "{wrong:?}");
    }
}
