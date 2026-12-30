//! Checks that only inline drawings show the pictures that they have fetched, and that SVG files do
//! not, even if they know what stands for such a picture. In a file of its own, because a process can
//! have only one Servo.

use std::cell::RefCell;
use std::io::{BufRead, BufReader, Cursor, Write};
use std::net::{TcpListener, TcpStream};
use std::rc::Rc;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use image::{ImageFormat, Rgb, RgbImage};
use servo::{
    Preferences, ServoBuilder, SoftwareRenderingContext, WebView, WebViewBuilder, WebViewDelegate,
};
use url::Url;
use winit::dpi::PhysicalSize;

const PAGE: &[u8] = include_bytes!("drawing_pictures_apart.html");
const SCHEME: &str = "sanderling-picture:";

const RED: [u8; 3] = [255, 0, 0];
const GREEN: [u8; 3] = [0, 255, 0];
const WHITE: [u8; 3] = [255, 255, 255];

/// Places in the window, and the colors there.
const COLORS: [(u32, u32, [u8; 3]); 9] = [
    // The inline drawing.
    (30, 30, RED),
    // The background, and the file in another inline drawing.
    (115, 30, GREEN),
    (145, 30, WHITE),
    (215, 30, GREEN),
    (245, 30, WHITE),
    // Images with the addresses `data:` and `blob:`.
    (315, 30, GREEN),
    (345, 30, WHITE),
    (415, 30, GREEN),
    (445, 30, WHITE),
];

/// Finds out from the log what stands for the picture. Pages have no way to know.
struct Log;

static ADDRESS: Mutex<Option<String>> = Mutex::new(None);

impl log::Log for Log {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }

    fn log(&self, record: &log::Record) {
        if record.target().starts_with("net::inline_svg") {
            let text = record.args().to_string();
            if let Some(at) = text.find(SCHEME) {
                *ADDRESS.lock().unwrap() = Some(text[at..].to_owned());
            }
        }
    }

    fn flush(&self) {}
}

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
    let (kind, body) = match request.split(' ').nth(1).unwrap_or_default() {
        "/" => ("text/html", PAGE.to_vec()),
        _ => ("image/png", picture(RED)),
    };
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: {kind}\r\nContent-Length: {}\r\n\r\n",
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
fn svg_files_do_not_show_pictures_of_inline_drawings() {
    // The page has to be in this process, or its log does not get here.
    // SAFETY: this is the only test here, and nothing else runs yet.
    unsafe { std::env::remove_var("SANDERLING_CONTENT_PROGRAM") };
    log::set_logger(&Log).unwrap();
    log::set_max_level(log::LevelFilter::Debug);
    let context = Rc::new(SoftwareRenderingContext::new(PhysicalSize::new(500, 100)).unwrap());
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
    let deadline = Instant::now() + Duration::from_secs(20);
    let wrong = RefCell::new(Vec::new());
    let wait_until = |done: &dyn Fn() -> bool| {
        while !done() {
            assert!(
                Instant::now() < deadline,
                "timed out: {:?}, {:?}",
                page.title.borrow(),
                wrong.borrow()
            );
            servo.spin_event_loop();
            thread::sleep(Duration::from_millis(1));
        }
    };
    wait_until(&|| ADDRESS.lock().unwrap().is_some());
    let address = ADDRESS.lock().unwrap().clone().unwrap();
    // Long and random.
    assert_eq!(address.len(), SCHEME.len() + 36, "{address}");
    webview.evaluate_javascript(format!("check('{address}')"), |_| {});
    let is_done = |title: &Option<String>| {
        title
            .as_ref()
            .is_some_and(|title| title.starts_with("done"))
    };
    wait_until(&|| is_done(&page.title.borrow()));
    assert_eq!(
        page.title.borrow().as_deref(),
        Some("done 0,0,0,0 | 0,0,0,0")
    );

    // The drawing for a change comes a moment after it.
    loop {
        let picture = Rc::new(RefCell::new(None));
        let result = picture.clone();
        webview.take_screenshot(None, move |picture| *result.borrow_mut() = Some(picture));
        wait_until(&|| picture.borrow().is_some());
        let picture = picture.borrow_mut().take().unwrap().unwrap();
        *wrong.borrow_mut() = COLORS
            .iter()
            .filter_map(|&(x, y, color)| {
                let [red, green, blue, _] = picture.get_pixel(x, y).0;
                ([red, green, blue] != color).then_some((x, y, [red, green, blue]))
            })
            .collect();
        if wrong.borrow().is_empty() {
            break;
        }
    }
}
