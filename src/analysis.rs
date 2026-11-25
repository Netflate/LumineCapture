// Everything related to analysing the screenshot
// For now it concerns only search for windows and distinguished rectangles
// for fast selection
//
// later on it will include other features, like QR code

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use tiny_skia::Rect;

use crate::types::Placement;

pub(crate) mod cosmic;
mod kwin;
pub(crate) mod windows;

pub struct Snapshot {
    pub placements: Vec<Placement>,
}

/// What analysis found to work with later on
pub enum Found {
    /// `known` is how many from the top windows we're actually sure about:
    /// everyone except COSMIC gives us the window stacking order, so there it's all of them.
    /// COSMIC doesn't, so past `known` a window is picked only if it's alone under the pointer.
    Windows { rects: Vec<Rect>, known: usize },
}

impl Found {
    pub fn windows(rects: Vec<Rect>) -> Self {
        Self::Windows {
            known: rects.len(),
            rects,
        }
    }
}

type Analyzer = fn(&Snapshot, &AtomicBool) -> Option<Found>;
const ANALYZERS: &[Analyzer] = &[windows::find];

pub struct Hub {
    rx: Option<mpsc::Receiver<Found>>,
    stop: Arc<AtomicBool>,
}

impl Hub {
    pub fn start(snapshot: Snapshot) -> Self {
        let snapshot = Arc::new(snapshot);
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        for analyzer in ANALYZERS {
            let snapshot = Arc::clone(&snapshot);
            let tx = tx.clone();
            let stop = Arc::clone(&stop);
            thread::spawn(move || {
                if let Some(found) = analyzer(&snapshot, &stop) {
                    let _ = tx.send(found);
                }
            });
        }
        drop(tx);
        Self { rx: Some(rx), stop }
    }

    pub fn poll(&mut self) -> Option<Found> {
        let rx = self.rx.as_ref()?;
        match rx.try_recv() {
            Ok(found) => Some(found),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.rx = None;
                None
            }
        }
    }

    pub fn busy(&self) -> bool {
        self.rx.is_some()
    }
}

impl Drop for Hub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
