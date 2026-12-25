//! Reminder sounds you bring yourself: every .wav file in the data folder's `sounds` folder.
//! One is picked at random. They play at the current Windows volume, which is never changed.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};

pub fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join("sounds")
}

fn files(data_dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder(data_dir))
        .into_iter()
        .flatten()
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("wav")))
        .collect();
    found.sort();
    found
}

/// Random, and never the same one twice in a row. `count` must be at least 1.
fn pick(random: usize, last: usize, count: usize) -> usize {
    let next = random % count;
    if next == last && count > 1 {
        (next + 1 + (random / count) % (count - 1)) % count
    } else {
        next
    }
}

/// Plays one of the sounds. False if the folder has none, so the usual sound can be used.
pub fn play_random(data_dir: &Path) -> bool {
    static LAST: AtomicUsize = AtomicUsize::new(usize::MAX);
    let files = files(data_dir);
    if files.is_empty() {
        return false;
    }
    let random = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| (d.as_nanos() / 100) as usize);
    let next = pick(random, LAST.load(Ordering::Relaxed), files.len());
    LAST.store(next, Ordering::Relaxed);
    let path = crate::win::wide(&files[next].to_string_lossy());
    // SAFETY: the path is zero-terminated and Windows copies it before returning.
    unsafe { PlaySoundW(PCWSTR(path.as_ptr()), None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT).as_bool() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_the_same_twice_and_all_come_up() {
        for count in 2..6 {
            let mut last = usize::MAX;
            let mut seen = vec![false; count];
            for n in 0..300usize {
                let next = pick(n.wrapping_mul(2_654_435_761) >> 7, last, count);
                assert_ne!(next, last);
                (last, seen[next]) = (next, true);
            }
            assert!(seen.iter().all(|s| *s));
        }
        assert_eq!(pick(7, 0, 1), 0);
    }
}
