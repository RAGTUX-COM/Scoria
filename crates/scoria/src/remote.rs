//! The HTTP client gpui's `img()` fetches a remote image through.
//!
//! Obsidian requests every `http:` and `https:` image destination in
//! rendered markdown with no prompt, no allowlist and no setting, and sends
//! no `Referer`, `Origin` or `Cookie` with it
//! ([[Specification#Observed remote image behavior, Obsidian 1.14.4 (installer build 1.13.7)]]).
//! This client does the same: a plain `GET` with an image `Accept`, no
//! cookie store, redirects followed. gpui caches what it loads for the
//! session, so a URL drawn twice is fetched once; a failed load is cached
//! too, and [`Failures`] is what asks for one again on the triggers
//! Obsidian asks on.
//!
//! ureq is blocking, so each request runs on a thread of its own and hands
//! its answer back over a oneshot; the image loader awaits that on gpui's
//! background executor, never on the UI thread.

use futures::future::BoxFuture;
use http_client::http::{HeaderValue, Request, Response};
use http_client::{AsyncBody, HttpClient, Url};
use std::time::Duration;

/// What an image request accepts: Chromium's own list for `<img>`, which is
/// what Obsidian's requests carry.
const ACCEPT: &str = "image/avif,image/webp,image/apng,image/svg+xml,image/*,*/*;q=0.8";

/// The largest body read. A remote image bigger than this is a failed load,
/// drawn as its alt text, rather than an unbounded allocation.
const MAX_BODY: u64 = 64 * 1024 * 1024;

pub struct RemoteClient {
    agent: ureq::Agent,
    user_agent: HeaderValue,
}

impl RemoteClient {
    pub fn new() -> RemoteClient {
        let user_agent = format!("Scoria/{}", env!("CARGO_PKG_VERSION"));
        let agent = ureq::Agent::config_builder()
            // A 404 is an answer with a status, not a transport error: the
            // loader reads the status and fails the image itself.
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(60)))
            .user_agent(user_agent.as_str())
            .build()
            .into();
        RemoteClient {
            agent,
            user_agent: HeaderValue::from_str(&user_agent).expect("an ASCII user agent"),
        }
    }
}

impl HttpClient for RemoteClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        Some(&self.user_agent)
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(
        &self,
        req: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let agent = self.agent.clone();
        let uri = req.uri().to_string();
        let method = req.method().clone();
        let (tx, rx) = futures::channel::oneshot::channel();
        let spawned = std::thread::Builder::new()
            .name("scoria-remote-fetch".into())
            .spawn(move || {
                let _ = tx.send(fetch(&agent, &method, &uri));
            });
        Box::pin(async move {
            spawned?;
            rx.await?
        })
    }
}

/// One `GET` of an `http:` or `https:` URL; anything else is refused, so a
/// `file:` or `data:` destination can never reach the network layer here.
fn fetch(
    agent: &ureq::Agent,
    method: &http_client::http::Method,
    uri: &str,
) -> anyhow::Result<Response<AsyncBody>> {
    if method != http_client::http::Method::GET {
        anyhow::bail!("only GET is supported, not {method}");
    }
    if !is_remote(uri) {
        anyhow::bail!("not an http(s) URL: {uri}");
    }
    let response = agent.get(uri).header("Accept", ACCEPT).call()?;
    let status = response.status().as_u16();
    let body = response
        .into_body()
        .with_config()
        .limit(MAX_BODY)
        .read_to_vec()?;
    Ok(Response::builder()
        .status(status)
        .body(AsyncBody::from(body))?)
}

/// What a download brought back: the response's `Content-Type`, if any, and
/// the body.
pub struct Download {
    pub content_type: Option<String>,
    pub bytes: Vec<u8>,
}

/// One blocking `GET` for `editor:download-attachments`: the same agent
/// settings as an image load, and a status other than 2xx is a failure, as
/// a 404 was for Obsidian 1.15.0 (the run stopped there). Run it off the UI
/// thread.
pub fn download(url: &str) -> anyhow::Result<Download> {
    if !is_remote(url) {
        anyhow::bail!("not an http(s) URL: {url}");
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global(Some(Duration::from_secs(60)))
        .user_agent(format!("Scoria/{}", env!("CARGO_PKG_VERSION")).as_str())
        .build()
        .into();
    let response = agent.get(url).header("Accept", ACCEPT).call()?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        anyhow::bail!("{url} answered {status}");
    }
    let content_type = response
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let bytes = response
        .into_body()
        .with_config()
        .limit(MAX_BODY)
        .read_to_vec()?;
    Ok(Download {
        content_type,
        bytes,
    })
}

/// The remote images that failed to load, by URL: what a trigger may ask
/// for again.
///
/// gpui keeps a failed load in its asset cache for the life of the app,
/// exactly as it keeps a loaded one, so without this a URL that failed once
/// was never requested again. Obsidian 1.15.1 asks again for a failed image
/// whenever a view builds a new `<img>` for it, and at no other time
/// ([[Specification#The 2026-12-24 pass: when a failed remote image is asked for again]]):
/// a note opened into a leaf, the reading view's first render of the note
/// in that open, the reading view re-rendering the block that holds the
/// image, a reload of the app. Never on a timer, never while the note sits
/// open in Live Preview, and a loaded image is not asked for again at all.
/// The views name the trigger and the URLs it covers; this forgets the
/// failed ones among them, once each, so that the next draw asks again.
#[derive(Debug, Default)]
pub struct Failures {
    urls: std::collections::HashSet<String>,
}

impl Failures {
    /// `url` failed to load (or failed again).
    pub fn record(&mut self, url: &str) {
        if !self.urls.contains(url) {
            self.urls.insert(url.to_string());
        }
    }

    /// Of `urls`, the ones that failed, each taken out of the record once
    /// however often it is listed: they are what a trigger asks for again.
    /// A URL that loaded, or that was never drawn, is not among them.
    pub fn take<'a>(&mut self, urls: impl IntoIterator<Item = &'a str>) -> Vec<String> {
        let mut out = Vec::new();
        for url in urls {
            if let Some(url) = self.urls.take(url) {
                out.push(url);
            }
        }
        out
    }

    /// Every failed URL, taken out of the record: a reload of the app.
    pub fn take_all(&mut self) -> Vec<String> {
        let mut out: Vec<String> = self.urls.drain().collect();
        out.sort();
        out
    }
}

/// What forgets a finished load so that the next draw of the URL loads it
/// again: gpui's asset cache in the app, a stand-in in the tests. Forgetting
/// is not a request; one is made only when something draws the URL again.
pub trait Evict {
    fn evict(&mut self, url: &str);
}

impl Evict for gpui::App {
    fn evict(&mut self, url: &str) {
        let resource = gpui::Resource::Uri(gpui::SharedUri::from(url.to_string()));
        self.remove_asset::<gpui::ImgResourceLoader>(&resource);
    }
}

/// The app's record. The views that draw a remote image are many (the
/// reading view, Live Preview's lines and widgets, hover previews, canvas
/// cards) and most draw without an `App` at hand; gpui's cache they draw
/// from is the app's too.
fn failures() -> std::sync::MutexGuard<'static, Failures> {
    static FAILURES: std::sync::LazyLock<std::sync::Mutex<Failures>> =
        std::sync::LazyLock::new(Default::default);
    FAILURES.lock().unwrap_or_else(|e| e.into_inner())
}

/// A view drew `url` and its load had failed.
pub fn record_failure(url: &str) {
    failures().record(url);
}

/// A trigger: of `urls`, the failed ones are forgotten by `cache`, once each,
/// so the next draw of each asks again. Returns how many were.
pub fn ask_again<'a>(urls: impl IntoIterator<Item = &'a str>, cache: &mut dyn Evict) -> usize {
    let taken = failures().take(urls);
    ask_again_taken(&taken, cache)
}

/// A reload of the app: every failed URL is forgotten.
pub fn ask_again_all(cache: &mut dyn Evict) -> usize {
    let taken = failures().take_all();
    ask_again_taken(&taken, cache)
}

fn ask_again_taken(taken: &[String], cache: &mut dyn Evict) -> usize {
    for url in taken {
        cache.evict(url);
    }
    taken.len()
}

/// Whether a destination is one Obsidian fetches: `http:` or `https:`,
/// scheme case ignored. A protocol-relative `//host/x.png` is not -- it
/// resolves against `app://` there and loads nothing.
pub fn is_remote(destination: &str) -> bool {
    let d = destination.trim_start();
    ["http://", "https://"].iter().any(|scheme| {
        d.get(..scheme.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(scheme))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_http_and_https_are_remote() {
        assert!(is_remote("https://e.com/x.png"));
        assert!(is_remote("http://127.0.0.1:8731/x"));
        assert!(is_remote("HTTPS://E.COM/X.PNG"));
        assert!(!is_remote("//e.com/x.png"));
        assert!(!is_remote("file:///c/x.png"));
        assert!(!is_remote("data:image/png;base64,AAAA"));
        assert!(!is_remote("app://local/x.png"));
        assert!(!is_remote("pic.png"));
        assert!(!is_remote("http:"));
    }

    /// gpui's asset cache as far as a remote image goes: a URL drawn with
    /// nothing cached is fetched (from `server`, which answers by URL and
    /// counts), and the answer is kept, failure included, until evicted.
    struct Cache {
        kept: std::collections::HashMap<String, bool>,
        server: std::collections::HashMap<String, bool>,
        requests: Vec<String>,
    }

    impl Cache {
        fn new() -> Cache {
            Cache {
                kept: Default::default(),
                server: Default::default(),
                requests: Vec::new(),
            }
        }

        /// A view draws `url`; a failure is recorded as the views record it.
        fn draw(&mut self, url: &str, failures: &mut Failures) -> bool {
            let loaded = match self.kept.get(url) {
                Some(&loaded) => loaded,
                None => {
                    self.requests.push(url.to_string());
                    let loaded = self.server.get(url).copied().unwrap_or(false);
                    self.kept.insert(url.to_string(), loaded);
                    loaded
                }
            };
            if !loaded {
                failures.record(url);
            }
            loaded
        }

        fn count(&self, url: &str) -> usize {
            self.requests.iter().filter(|u| *u == url).count()
        }
    }

    impl Evict for Cache {
        fn evict(&mut self, url: &str) {
            self.kept.remove(url);
        }
    }

    fn trigger<'a>(
        failures: &mut Failures,
        urls: impl IntoIterator<Item = &'a str>,
        cache: &mut Cache,
    ) -> usize {
        let taken = failures.take(urls);
        ask_again_taken(&taken, cache)
    }

    const BAD: &str = "http://127.0.0.1:1/flaky.png";
    const GOOD: &str = "http://127.0.0.1:1/good.png";

    /// A failed image is not asked for again however often it is drawn:
    /// no retry on a timer or a redraw, only on a trigger.
    #[test]
    fn a_failure_is_drawn_from_the_cache_until_a_trigger() {
        let (mut failures, mut cache) = (Failures::default(), Cache::new());
        cache.server.insert(GOOD.into(), true);
        for _ in 0..5 {
            assert!(!cache.draw(BAD, &mut failures));
            assert!(cache.draw(GOOD, &mut failures));
        }
        assert_eq!((cache.count(BAD), cache.count(GOOD)), (1, 1));
    }

    /// A trigger asks once for each failed image it covers, however often
    /// the note names the URL, and not at all for a loaded one.
    #[test]
    fn a_trigger_asks_once_per_failed_image() {
        let (mut failures, mut cache) = (Failures::default(), Cache::new());
        cache.server.insert(GOOD.into(), true);
        cache.draw(BAD, &mut failures);
        cache.draw(GOOD, &mut failures);
        assert_eq!(trigger(&mut failures, [BAD, GOOD, BAD], &mut cache), 1);
        for _ in 0..3 {
            cache.draw(BAD, &mut failures);
            cache.draw(GOOD, &mut failures);
        }
        assert_eq!((cache.count(BAD), cache.count(GOOD)), (2, 1));
        // A second trigger with nothing drawn in between still finds it
        // failed (the draw recorded it again) and asks once more.
        assert_eq!(trigger(&mut failures, [BAD], &mut cache), 1);
        cache.draw(BAD, &mut failures);
        assert_eq!(cache.count(BAD), 3);
    }

    /// A trigger only covers the URLs it names: a failed image of a note
    /// that is not on screen is not forgotten, so nothing draws it again.
    #[test]
    fn a_trigger_leaves_other_urls_alone() {
        let (mut failures, mut cache) = (Failures::default(), Cache::new());
        cache.draw(BAD, &mut failures);
        assert_eq!(trigger(&mut failures, [GOOD], &mut cache), 0);
        assert_eq!(trigger(&mut failures, std::iter::empty(), &mut cache), 0);
        cache.draw(BAD, &mut failures);
        assert_eq!(cache.count(BAD), 1);
    }

    /// The server comes back: the image stays failed until a trigger, loads
    /// on the draw after it, and is a loaded image from then on, which no
    /// later trigger asks for again.
    #[test]
    fn a_failure_that_comes_back_loads_after_the_next_trigger() {
        let (mut failures, mut cache) = (Failures::default(), Cache::new());
        assert!(!cache.draw(BAD, &mut failures));
        cache.server.insert(BAD.into(), true);
        assert!(!cache.draw(BAD, &mut failures));
        assert_eq!(trigger(&mut failures, [BAD], &mut cache), 1);
        assert!(cache.draw(BAD, &mut failures));
        assert_eq!(trigger(&mut failures, [BAD], &mut cache), 0);
        assert!(cache.draw(BAD, &mut failures));
        assert_eq!(cache.count(BAD), 2);
    }

    /// A reload forgets every failure, and only failures.
    #[test]
    fn a_reload_takes_every_failure() {
        let mut failures = Failures::default();
        failures.record(BAD);
        failures.record("http://127.0.0.1:1/other.png");
        failures.record(BAD);
        assert_eq!(
            failures.take_all(),
            [
                "http://127.0.0.1:1/flaky.png",
                "http://127.0.0.1:1/other.png"
            ]
        );
        assert!(failures.take([BAD]).is_empty());
    }
}
