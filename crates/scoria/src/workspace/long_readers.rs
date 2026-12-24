//! The index's long readers, timed as the app calls them: one note's
//! unlinked mentions, its backlinks with more context, and a search.
//!
//! Ignored, because it needs the vault `scoria-bench generate` writes:
//! `SCORIA_BENCH_VAULT=<dir> cargo test -p scoria --release long_readers -- --ignored --nocapture`.

use super::*;
use crate::search::run_search;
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

#[test]
#[ignore = "needs SCORIA_BENCH_VAULT, a vault from `scoria-bench generate`"]
fn long_readers_on_the_bench_vault() {
    let root = PathBuf::from(
        std::env::var_os("SCORIA_BENCH_VAULT").expect("SCORIA_BENCH_VAULT names the vault"),
    );
    let t = Instant::now();
    let state = VaultState::load(&root).unwrap();
    println!("load {:.0} ms, {} notes", ms(t), state.texts().len());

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

    // A few notes, the first in path order and two others: names in this
    // vault are two words and a number.
    let mut paths: Vec<String> = state.texts().keys().cloned().collect();
    paths.sort();
    let picks = [&paths[0], &paths[paths.len() / 2], &paths[paths.len() - 1]];
    for path in picks {
        let mut found = 0;
        let narrow = median(3, || {
            let rows = mention_sections(&state, path, finder.as_ref(), false);
            found = rows.incoming.count + rows.outgoing.count;
        });
        let wide = median(3, || {
            mention_sections(&state, path, finder.as_ref(), true);
        });
        let linked = median(5, || {
            backlinks::linked_mentions(&state.cache(), &state.texts(), path, true);
        });
        println!(
            "{path}: mention_sections {narrow:.1} ms, with more context {wide:.1} ms \
             ({found} mentions); linked_mentions with context {linked:.2} ms"
        );
        // The two halves on their own: the note's names in every other
        // note, and every note's names in this one.
        let own: Vec<Name<'_>> = vec![Name {
            text: path.rsplit('/').next().unwrap().trim_end_matches(".md"),
            path,
        }];
        let own = Finder::new(&own);
        let incoming = median(3, || {
            backlinks::unlinked_incoming(
                &state.texts(),
                path,
                own.as_ref(),
                &state.excluded(),
                false,
            );
        });
        let one_core = median(1, || {
            let texts = state.texts();
            for text in texts.values() {
                own.as_ref().unwrap().find(text);
            }
        });
        println!("  incoming on one thread {one_core:.1} ms");
        let text = state.texts().get(path).cloned().unwrap();
        let outgoing = median(3, || {
            backlinks::unlinked_outgoing(&text, path, finder.as_ref(), false);
        });
        println!(
            "  incoming {incoming:.1} ms, outgoing {outgoing:.1} ms over {} bytes",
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
        let took = median(5, || hits = run_search(&search, &state).len());
        println!("run_search {query}: {took:.1} ms, {hits} files");
    }
}
