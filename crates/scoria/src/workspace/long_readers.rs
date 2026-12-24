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
use std::fs;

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

/// A change to the index is taken in while a long reader is inside its
/// loop, which it could not be while the reader held the texts or the
/// cache across it: the scan is parked in its loop by its ticket, the
/// change has to be in within the timeout, and the scan then finishes on
/// the index as it was when it started.
#[test]
fn a_change_is_taken_in_while_a_long_scan_is_inside_its_loop() {
    const NOTES: usize = 40;
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".obsidian")).unwrap();
    fs::write(dir.path().join("Basalt.md"), "# Basalt\n").unwrap();
    for i in 1..NOTES {
        fs::write(dir.path().join(format!("N{i}.md")), "dark basalt here\n").unwrap();
    }
    let state = Arc::new(VaultState::load(&dir.path().to_path_buf()).unwrap());
    let words = Search::new("basalt").unwrap();
    let properties = Search::new("basalt -[draft]").unwrap();
    type Scan = Box<dyn Fn(&VaultState, &Ticket) -> usize + Send + Sync>;
    // Each scan: the look at its ticket it is parked on, and what it
    // finds, which is the index before the change it lets through. The
    // notes mention Basalt; a search finds Basalt.md too and the notes
    // the changes before it added.
    let scans: [(&str, usize, usize, Scan); 3] = [
        (
            "mention_sections",
            1,
            NOTES - 1,
            Box::new(|state, ticket| {
                let rows = mention_sections(state, "Basalt.md", None, false, ticket).unwrap();
                rows.incoming.count
            }),
        ),
        (
            "run_search of words",
            1,
            NOTES + 1,
            Box::new(move |state, ticket| run_search(&words, state, ticket).unwrap().len()),
        ),
        (
            // A query of the properties looks at its ticket once a note
            // while it copies them out of the cache, holding the cache: it
            // is parked in the matching that comes after.
            "run_search of properties",
            NOTES + 3,
            NOTES + 2,
            Box::new(move |state, ticket| run_search(&properties, state, ticket).unwrap().len()),
        ),
    ];
    for (i, (name, at, expected, scan)) in scans.into_iter().enumerate() {
        let (ticket, entered, release) = Ticket::parked(at);
        let (finished, result) = std::sync::mpsc::channel();
        let reader = state.clone();
        // On a pool of its own, so the parked thread is not one the
        // change's reading needs.
        std::thread::spawn(move || {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(2)
                .build()
                .unwrap();
            finished
                .send(pool.install(|| scan(&reader, &ticket)))
                .unwrap();
        });
        entered
            .recv_timeout(Duration::from_secs(20))
            .unwrap_or_else(|_| panic!("{name} reached its loop"));
        let new = dir.path().join(format!("New {i}.md"));
        fs::write(&new, "more basalt\n").unwrap();
        let (changed, change) = std::sync::mpsc::channel();
        let writer = state.clone();
        std::thread::spawn(move || changed.send(writer.apply(&[new])).unwrap());
        let taken = change.recv_timeout(Duration::from_secs(5));
        release.send(()).unwrap();
        assert!(taken.is_ok(), "the change waited for {name}");
        assert!(state.texts().contains_key(&format!("New {i}.md")));
        let found = result.recv_timeout(Duration::from_secs(20)).unwrap();
        // Begun before the change, so without its note.
        assert_eq!(found, expected, "{name}");
    }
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
        let eight = on(8, || {
            median(3, || drop(run_search(&search, &state, &never)))
        });
        println!("run_search {query}: {took:.1} ms, on 8 threads {eight:.1} ms, {hits} files");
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

    // A change taken in while searches and mentions run back to back, on
    // 8 threads, as a reader that never lets go of the index would.
    let edited = root.join(path);
    let running = std::sync::atomic::AtomicBool::new(true);
    let mut waits: Vec<f64> = Vec::new();
    let mut scans = 0;
    std::thread::scope(|s| {
        let reader = s.spawn(|| {
            on(8, || {
                let mut n = 0;
                while running.load(std::sync::atomic::Ordering::Relaxed) {
                    run_search(&search, &state, &never);
                    mention_sections(&state, path, finder.as_ref(), false, &never);
                    n += 1;
                }
                n
            })
        });
        std::thread::sleep(Duration::from_millis(200));
        for _ in 0..20 {
            // An edit of a note that does not add or remove one: the index
            // takes it in without resolving every link again.
            let t = Instant::now();
            state.apply(std::slice::from_ref(&edited));
            waits.push(ms(t));
            std::thread::sleep(Duration::from_millis(37));
        }
        running.store(false, std::sync::atomic::Ordering::Relaxed);
        scans = reader.join().unwrap();
    });
    waits.sort_by(|a, b| a.total_cmp(b));
    println!(
        "a change taken in during {scans} search+mentions scans on 8 threads: median {:.1} ms, \
         slowest {:.1} ms of {}",
        waits[waits.len() / 2],
        waits[waits.len() - 1],
        waits.len()
    );
    let t = Instant::now();
    state.apply(std::slice::from_ref(&edited));
    let idle = ms(t);
    println!("the same change with nothing reading: {idle:.1} ms");
}
