//! The index's long readers, timed as the app calls them: one note's
//! unlinked mentions, its backlinks with more context, and a search; and
//! how soon a superseded one stops.
//!
//! Ignored, because it needs the vault `scoria-bench generate` writes:
//! `SCORIA_BENCH_VAULT=<dir> cargo test -p scoria --release long_readers -- --ignored --nocapture`.

use super::*;
use crate::search::run_search;
use crate::superseded::Generation;
use scoria_search::Search;

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.
}

/// The median of `runs` timings of `f`, in milliseconds.
fn median(runs: usize, mut f: impl FnMut()) -> f64 {
    let mut times: Vec<f64> = (0..runs)
        .map(|_| {
            let t = Instant::now();
            f();
            ms(t)
        })
        .collect();
    times.sort_by(|a, b| a.total_cmp(b));
    times[runs / 2]
}

/// `f` on a rayon pool of `threads`, as a machine with that many cores
/// would run it.
fn on<R: Send>(threads: usize, f: impl FnOnce() -> R + Send) -> R {
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .unwrap()
        .install(f)
}

/// Starts `scan` with a ticket on a pool of `threads`, supersedes it after
/// `after`, and gives how long it went on past that, and whether it gave up.
fn stop_after(
    threads: usize,
    after: Duration,
    scan: impl FnOnce(&Ticket) -> bool + Send,
) -> (f64, bool) {
    let owner = Generation::default();
    let ticket = owner.next();
    std::thread::scope(|s| {
        let running = s.spawn(|| {
            let gave_up = on(threads, || scan(&ticket));
            (Instant::now(), gave_up)
        });
        std::thread::sleep(after);
        let stopped = Instant::now();
        owner.stop();
        let (done, gave_up) = running.join().unwrap();
        (
            done.saturating_duration_since(stopped).as_secs_f64() * 1000.,
            gave_up,
        )
    })
}

#[test]
#[ignore = "needs SCORIA_BENCH_VAULT, a vault from `scoria-bench generate`"]
fn long_readers_on_the_bench_vault() {
    let root = PathBuf::from(
        std::env::var_os("SCORIA_BENCH_VAULT").expect("SCORIA_BENCH_VAULT names the vault"),
    );
    let t = Instant::now();
    let state = VaultState::load(&root).unwrap();
    println!("load {:.0} ms, {} notes", ms(t), state.texts().len());
    let never = Ticket::never();

    let t = Instant::now();
    let names = state.names();
    let refs: Vec<Name<'_>> = names
        .iter()
        .map(|(text, path)| Name { text, path })
        .collect();
    let finder = Finder::new(&refs);
    println!(
        "vault-wide finder: {:.0} ms for {} names",
        ms(t),
        refs.len()
    );

    // Three notes: the first in path order, the middle one and the last.
    let mut paths: Vec<String> = state.texts().keys().cloned().collect();
    paths.sort();
    let picks = [&paths[0], &paths[paths.len() / 2], &paths[paths.len() - 1]];
    for path in picks {
        let mut found = 0;
        let mentions = |extra: bool| mention_sections(&state, path, finder.as_ref(), extra, &never);
        let narrow = median(5, || {
            let rows = mentions(false).unwrap();
            found = rows.incoming.count + rows.outgoing.count;
        });
        let wide = median(5, || {
            mentions(true);
        });
        let one = on(1, || median(3, || drop(mentions(false))));
        let eight = on(8, || median(3, || drop(mentions(false))));
        let linked = median(5, || {
            backlinks::linked_mentions(&state.cache(), &state.texts(), path, true);
        });
        println!(
            "{path}: mention_sections {narrow:.1} ms ({found} mentions), with more context \
             {wide:.1} ms; on 1 thread {one:.1} ms, on 8 {eight:.1} ms; \
             linked_mentions with more context {linked:.2} ms"
        );
        let text = state.texts().get(path).cloned().unwrap();
        let outgoing = median(5, || {
            backlinks::unlinked_outgoing(&text, path, finder.as_ref(), false);
        });
        println!(
            "  of which outgoing {outgoing:.2} ms over {} bytes",
            text.len()
        );
    }

    for query in [
        "the",
        "search",
        "\"graph search\"",
        "tag:#rope",
        "/vault \\d+/",
    ] {
        let search = Search::new(query).unwrap();
        let mut hits = 0;
        let took = median(5, || {
            hits = run_search(&search, &state, &never).unwrap().len()
        });
        println!("run_search {query}: {took:.1} ms, {hits} files");
    }

    // How long a superseded scan goes on, on one thread, where a scan is
    // longest: stopped a little way in.
    let path = picks[0];
    let (late, gave_up) = stop_after(1, Duration::from_millis(20), |ticket| {
        mention_sections(&state, path, finder.as_ref(), false, ticket).is_none()
    });
    println!("mention_sections on 1 thread, superseded at 20 ms: stopped {late:.2} ms later, gave up {gave_up}");
    let search = Search::new("the").unwrap();
    let (late, gave_up) = stop_after(1, Duration::from_millis(50), |ticket| {
        run_search(&search, &state, ticket).is_none()
    });
    println!("run_search the on 1 thread, superseded at 50 ms: stopped {late:.2} ms later, gave up {gave_up}");
    let all = rayon::current_num_threads();
    let (late, gave_up) = stop_after(all, Duration::from_millis(10), |ticket| {
        run_search(&search, &state, ticket).is_none()
    });
    println!("run_search the on {all} threads, superseded at 10 ms: stopped {late:.2} ms later, gave up {gave_up}");
}
