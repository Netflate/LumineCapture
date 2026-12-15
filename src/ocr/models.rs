// Manages OCR models: downloadable assets, local disk cache, and active selection.
//
// Model files are stored in `~/.local/share/LumineCapture/models`, and active choice
// in `~/.local/state/LumineCapture/ocr-model`.
//
// Uses a shared text detector across all languages, while each language has its own
// recognizer and dictionary file.

use log::{error, warn};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use super::download::{Downloader, Job, Update};

pub const BASE_URL: &str = "https://github.com/GreatV/oar-ocr/releases/download/v0.3.0";

#[derive(Debug, Clone, Copy)]
pub struct Asset {
    pub file: &'static str,
    pub size: u64,
    pub sha256: &'static str,
    pub url: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    pub factor: f32,
    pub cap: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Prep {
    pub stretch: Option<Stretch>,
    pub pad_background: bool,
    pub logical_order: bool,
}

impl Prep {
    pub const NONE: Self = Self {
        stretch: None,
        pad_background: false,
        logical_order: false,
    };
}

pub struct Model {
    pub id: &'static str,
    pub name_key: &'static str,
    pub note_key: &'static str,
    pub recognizer: Asset,
    pub dict: Asset,
    pub prep: Prep,
}

pub const DETECTOR: Asset = Asset {
    file: "pp-ocrv5_mobile_det.onnx",
    size: 4_826_518,
    sha256: "1eb7b4f7ab657ebd1c66d5f79bca7497f29768a2e3c15e52daecbba1a8e4a039",
    url: None,
};

pub const MODELS: &[Model] = &[
    Model {
        id: "latin",
        name_key: crate::i18n::keys::MODEL_LATIN_NAME,
        note_key: crate::i18n::keys::MODEL_LATIN_NOTE,
        prep: Prep::NONE,
        recognizer: Asset {
            file: "latin_pp-ocrv5_mobile_rec.onnx",
            size: 8_069_614,
            sha256: "e3a6bfeea1c8a01d6fccfd480a0bd363fd907f8c65931e228bb2736f5c3e142f",
            url: None,
        },
        dict: Asset {
            file: "ppocrv5_latin_dict.txt",
            size: 2_616,
            sha256: "ccbcc45730b3fbbd9050c5bc74db6a99067141ef1035e3d14889a84a6b9b1aff",
            url: None,
        },
    },
    Model {
        id: "cyrillic",
        name_key: crate::i18n::keys::MODEL_CYRILLIC_NAME,
        note_key: crate::i18n::keys::MODEL_CYRILLIC_NOTE,
        prep: Prep::NONE,
        recognizer: Asset {
            file: "cyrillic_pp-ocrv5_mobile_rec.onnx",
            size: 8_076_390,
            sha256: "a18d96d7c8d73d90f2ed056549caa1de3a8e6cb744cccba16cd593ea8cd2d569",
            url: None,
        },
        dict: Asset {
            file: "ppocrv5_cyrillic_dict.txt",
            size: 2_781,
            sha256: "db40aa52ceb112055be80c694afdf655d5d2c4f7873704524cc16a447ca913ba",
            url: None,
        },
    },
    Model {
        id: "chinese",
        name_key: crate::i18n::keys::MODEL_CHINESE_NAME,
        note_key: crate::i18n::keys::MODEL_CHINESE_NOTE,
        prep: Prep::NONE,
        recognizer: Asset {
            file: "pp-ocrv5_mobile_rec.onnx",
            size: 16_562_373,
            sha256: "243a0f06d826761323e9045e9b113ab2c191c3aa50565585e628300b8eda0224",
            url: None,
        },
        dict: Asset {
            file: "ppocrv5_dict.txt",
            size: 74_012,
            sha256: "d1979e9f794c464c0d2e0b70a7fe14dd978e9dc644c0e71f14158cdf8342af1b",
            url: None,
        },
    },
    Model {
        id: "korean",
        name_key: crate::i18n::keys::MODEL_KOREAN_NAME,
        note_key: crate::i18n::keys::MODEL_KOREAN_NOTE,
        prep: Prep::NONE,
        recognizer: Asset {
            file: "korean_pp-ocrv5_mobile_rec.onnx",
            size: 13_446_374,
            sha256: "2d7ed96308065a86103325d22af07a88c4d06afc009f21602a4882342c0cc054",
            url: None,
        },
        dict: Asset {
            file: "ppocrv5_korean_dict.txt",
            size: 47_451,
            sha256: "a88071c68c01707489baa79ebe0405b7beb5cca229f4fc94cc3ef992328802d7",
            url: None,
        },
    },
    Model {
        id: "arabic",
        name_key: crate::i18n::keys::MODEL_ARABIC_NAME,
        note_key: crate::i18n::keys::MODEL_ARABIC_NOTE,
        prep: Prep::NONE,
        recognizer: Asset {
            file: "arabic_pp-ocrv5_mobile_rec.onnx",
            size: 8_026_538,
            sha256: "2768206d9a0ce48eba45b59619184e18161dde8f44115f029920ca17a9dc0384",
            url: None,
        },
        dict: Asset {
            file: "ppocrv5_arabic_dict.txt",
            size: 2_369,
            sha256: "7f92f7dbb9b75a4787a83bfb4f6d14a8ab515525130c9d40a9036f61cf6999e9",
            url: None,
        },
    },
    Model {
        id: "devanagari",
        name_key: crate::i18n::keys::MODEL_DEVANAGARI_NAME,
        note_key: crate::i18n::keys::MODEL_DEVANAGARI_NOTE,
        prep: Prep::NONE,
        recognizer: Asset {
            file: "devanagari_pp-ocrv5_mobile_rec.onnx",
            size: 7_939_902,
            sha256: "b3d50774dfbec6ae02249ff79a925431a4381c8c6f86d342ff6e7b63e5fefa77",
            url: None,
        },
        dict: Asset {
            file: "ppocrv5_devanagari_dict.txt",
            size: 1_943,
            sha256: "09c7440bfc5477e5c41052304b6b185aff8c4a5e8b2b4c23c1c706f6fe1ee9fc",
            url: None,
        },
    },
    Model {
        id: "telugu",
        name_key: crate::i18n::keys::MODEL_TELUGU_NAME,
        note_key: crate::i18n::keys::MODEL_TELUGU_NOTE,
        prep: Prep::NONE,
        recognizer: Asset {
            file: "te_pp-ocrv5_mobile_rec.onnx",
            size: 7_926_350,
            sha256: "0957fc03425324d30afcd4342a5708687fd0c885a5c0987cae418e96dd761a60",
            url: None,
        },
        dict: Asset {
            file: "ppocrv5_te_dict.txt",
            size: 1_831,
            sha256: "42f83f5d3fdb50778e4fa5b66c58d99a59ab7792151c5e74f34b8ffd7b61c9d6",
            url: None,
        },
    },
    Model {
        id: "tamil",
        name_key: crate::i18n::keys::MODEL_TAMIL_NAME,
        note_key: crate::i18n::keys::MODEL_TAMIL_NOTE,
        prep: Prep::NONE,
        recognizer: Asset {
            file: "ta_pp-ocrv5_mobile_rec.onnx",
            size: 7_913_282,
            sha256: "508d07ac0e1806a8b8857ebf20bd8837d68d962c3fdba030cf0022238ba819b8",
            url: None,
        },
        dict: Asset {
            file: "ppocrv5_ta_dict.txt",
            size: 1_723,
            sha256: "85b541352ae18dc6ba6d47152d8bf8adff6b0266e605d2eef2990c1bf466117b",
            url: None,
        },
    },
    Model {
        id: "thai",
        name_key: crate::i18n::keys::MODEL_THAI_NAME,
        note_key: crate::i18n::keys::MODEL_THAI_NOTE,
        prep: Prep::NONE,
        recognizer: Asset {
            file: "th_pp-ocrv5_mobile_rec.onnx",
            size: 7_918_606,
            sha256: "5f6ee21242691681261fee01bc39867da9cc8ff9b889f2f048b3cb7f74380217",
            url: None,
        },
        dict: Asset {
            file: "ppocrv5_th_dict.txt",
            size: 1_767,
            sha256: "57f5406f94bb6688fb7077f7be65f08bbd71cecf48c01ea26c522cb5c4836b7a",
            url: None,
        },
    },
    Model {
        id: "greek",
        name_key: crate::i18n::keys::MODEL_GREEK_NAME,
        note_key: crate::i18n::keys::MODEL_GREEK_NOTE,
        prep: Prep::NONE,
        recognizer: Asset {
            file: "el_pp-ocrv5_mobile_rec.onnx",
            size: 7_836_326,
            sha256: "5a4a020e48e8783e035e1af135423c2161a363acab9ef16e48238c3d181f0f71",
            url: None,
        },
        dict: Asset {
            file: "ppocrv5_el_dict.txt",
            size: 1_103,
            sha256: "31defc62c0c3ad3674a82da6192226a2ba98ef4ff014a7045cb88d59f9c3de31",
            url: None,
        },
    },
    Model {
        id: "hebrew",
        name_key: crate::i18n::keys::MODEL_HEBREW_NAME,
        note_key: crate::i18n::keys::MODEL_HEBREW_NOTE,
        prep: Prep {
            stretch: Some(Stretch {
                factor: 1.6,
                cap: 960.0,
            }),
            pad_background: true,
            logical_order: true,
        },
        recognizer: Asset {
            file: "hebrew_svtrv2_ctc.int8.onnx",
            size: 19_781_392,
            sha256: "c1121cc6470eefe091cfaa72cd72ee5d257f9adde57badb1bbf54297622830d7",
            url: Some(
                "https://huggingface.co/Rivok/paddleocr-hebrew/resolve/c6bfad5d207024ef66927dd5d061308cb407a496/server-svtrv2/ctc.int8.onnx",
            ),
        },
        dict: Asset {
            file: "hebrew_charset_v2f.txt",
            size: 280,
            sha256: "1bdb9e6baaf155ba0661c1a0687bd84ad2bb140a912e0a7c8e5c10eb496b4766",
            url: Some(
                "https://huggingface.co/Rivok/paddleocr-hebrew/resolve/c6bfad5d207024ef66927dd5d061308cb407a496/charset_v2f.txt",
            ),
        },
    },
];

#[derive(Debug, Clone, PartialEq)]
pub struct ModelFiles {
    pub detector: PathBuf,
    pub recognizer: PathBuf,
    pub dict: PathBuf,
    pub prep: Prep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelStatus {
    Missing,
    Queued,
    Downloading(u8),
    Installed,
    Failed,
}

pub enum ModelEvent {
    Progress,
    Ready(usize),
    Failed(usize, String),
}

pub struct OcrModels {
    dir: Option<PathBuf>,
    status: Vec<ModelStatus>,
    active: Option<usize>,
    recommended: usize,
    detector_on_disk: bool,
    // Task ID and cancellation flag. Responses from canceled tasks are filtered out by ID.
    jobs: Vec<Option<(u64, Arc<AtomicBool>)>>,
    next_job: u64,
    downloader: Downloader,
}

impl OcrModels {
    pub fn load() -> Self {
        let mut models = Self {
            dir: models_dir(),
            status: vec![ModelStatus::Missing; MODELS.len()],
            active: None,
            recommended: recommended_for_locale(),
            detector_on_disk: false,
            jobs: vec![None; MODELS.len()],
            next_job: 0,
            downloader: Downloader::default(),
        };
        models.refresh();
        let installed = |idx: &usize| models.status[*idx] == ModelStatus::Installed;
        models.active = read_choice()
            .and_then(|id| MODELS.iter().position(|m| m.id == id.trim()))
            .filter(installed)
            .or_else(|| (0..MODELS.len()).find(installed));
        models
    }

    pub fn status(&self, idx: usize) -> ModelStatus {
        self.status[idx]
    }

    pub fn active(&self) -> Option<usize> {
        self.active
    }

    pub fn is_downloading(&self) -> bool {
        self.status.iter().copied().any(in_flight)
    }

    pub fn recommended(&self) -> usize {
        self.recommended
    }

    pub fn installed_count(&self) -> usize {
        self.status
            .iter()
            .filter(|&&status| status == ModelStatus::Installed)
            .count()
    }

    pub fn download_progress(&self) -> Option<u8> {
        let mut queued = false;
        for status in &self.status {
            match status {
                ModelStatus::Downloading(percent) => return Some(*percent),
                ModelStatus::Queued => queued = true,
                _ => {}
            }
        }
        queued.then_some(0)
    }

    pub fn active_installed(&self) -> bool {
        self.active
            .is_some_and(|idx| self.status[idx] == ModelStatus::Installed)
    }

    pub fn files(&self, idx: usize) -> Option<ModelFiles> {
        if self.status[idx] != ModelStatus::Installed {
            return None;
        }
        let dir = self.dir.as_deref()?;
        let model = &MODELS[idx];
        Some(ModelFiles {
            detector: dir.join(DETECTOR.file),
            recognizer: dir.join(model.recognizer.file),
            dict: dir.join(model.dict.file),
            prep: model.prep,
        })
    }

    pub fn download_size(&self, idx: usize) -> u64 {
        let model = &MODELS[idx];
        let detector = if self.detector_on_disk {
            0
        } else {
            DETECTOR.size
        };
        detector + model.recognizer.size + model.dict.size
    }

    #[cfg(test)]
    pub fn fake_installed(&mut self) {
        self.status[0] = ModelStatus::Installed;
        self.active = Some(0);
    }

    pub fn set_active(&mut self, idx: Option<usize>) {
        if self.active == idx {
            return;
        }
        self.active = idx;
        self.save_choice();
    }

    pub fn download(&mut self, idx: usize) {
        let Some(dir) = self.dir.clone() else {
            error!("ocr: no data directory to download models into");
            self.status[idx] = ModelStatus::Failed;
            return;
        };
        let model = &MODELS[idx];
        let cancel = Arc::new(AtomicBool::new(false));
        self.next_job += 1;
        self.jobs[idx] = Some((self.next_job, cancel.clone()));
        self.status[idx] = ModelStatus::Queued;
        self.downloader.push(Job {
            id: self.next_job,
            model: idx,
            dir,
            assets: [DETECTOR, model.recognizer, model.dict],
            cancel,
        });
    }

    pub fn shutdown(&mut self) {
        self.downloader.stop();
    }

    pub fn cancel(&mut self, idx: usize) {
        if let Some((_, flag)) = self.jobs[idx].take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.status[idx] = ModelStatus::Missing;
    }

    /// detecor delete only when the last model is removed
    pub fn remove(&mut self, idx: usize) {
        let Some(dir) = self.dir.clone() else { return };
        let model = &MODELS[idx];
        let others = (0..MODELS.len()).any(|i| {
            i != idx && (self.status[i] == ModelStatus::Installed || in_flight(self.status[i]))
        });

        let mut files = vec![model.recognizer.file, model.dict.file];
        if !others {
            files.push(DETECTOR.file);
        }
        for file in files {
            if let Err(e) = std::fs::remove_file(dir.join(file))
                && e.kind() != std::io::ErrorKind::NotFound
            {
                warn!("ocr: failed to remove {file}: {e}");
            }
        }
        self.refresh();
    }

    pub fn poll(&mut self) -> Vec<ModelEvent> {
        let mut events = Vec::new();
        while let Some(update) = self.downloader.try_recv() {
            let (id, idx) = update.job();
            if self.jobs[idx]
                .as_ref()
                .is_none_or(|(current, _)| *current != id)
            {
                continue;
            }
            match update {
                Update::Progress { percent, .. } => {
                    self.status[idx] = ModelStatus::Downloading(percent);
                    events.push(ModelEvent::Progress);
                }
                Update::Done { result, .. } => {
                    self.jobs[idx] = None;
                    match result {
                        Ok(()) => {
                            self.detector_on_disk = true;
                            self.status[idx] = ModelStatus::Installed;
                            events.push(ModelEvent::Ready(idx));
                        }
                        Err(e) => {
                            self.status[idx] = ModelStatus::Failed;
                            events.push(ModelEvent::Failed(idx, e));
                        }
                    }
                }
            }
        }
        events
    }

    fn refresh(&mut self) {
        let Some(dir) = self.dir.as_deref() else {
            return;
        };
        self.detector_on_disk = on_disk(dir, &DETECTOR);
        for (idx, model) in MODELS.iter().enumerate() {
            if in_flight(self.status[idx]) {
                continue;
            }
            let installed = self.detector_on_disk
                && on_disk(dir, &model.recognizer)
                && on_disk(dir, &model.dict);
            self.status[idx] = if installed {
                ModelStatus::Installed
            } else {
                ModelStatus::Missing
            };
        }
    }

    fn save_choice(&self) {
        let Some(path) = choice_path() else { return };
        let id = self.active.map_or("", |idx| MODELS[idx].id);
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| std::fs::write(&path, id));
        if let Err(e) = written {
            warn!("ocr: failed to save the model choice: {e}");
        }
    }
}

pub(super) fn on_disk(dir: &Path, asset: &Asset) -> bool {
    std::fs::metadata(dir.join(asset.file)).is_ok_and(|m| m.len() == asset.size)
}

fn in_flight(status: ModelStatus) -> bool {
    matches!(status, ModelStatus::Queued | ModelStatus::Downloading(_))
}

fn models_dir() -> Option<PathBuf> {
    Some(dirs::data_dir()?.join("LumineCapture").join("models"))
}

fn choice_path() -> Option<PathBuf> {
    Some(dirs::state_dir()?.join("LumineCapture").join("ocr-model"))
}

fn read_choice() -> Option<String> {
    std::fs::read_to_string(choice_path()?).ok()
}

fn recommended_for_locale() -> usize {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|var| std::env::var(var).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default();
    let lang = locale.split(['_', '.', '@']).next().unwrap_or_default();

    let id = match lang {
        "he" | "iw" => "hebrew",
        "ru" | "uk" | "be" | "bg" | "sr" | "mk" | "kk" | "ky" | "tg" | "mn" => "cyrillic",
        "ar" | "fa" | "ur" | "ps" | "ug" => "arabic",
        "hi" | "mr" | "ne" | "sa" | "mai" | "bho" => "devanagari",
        "ta" => "tamil",
        "te" => "telugu",
        "el" => "greek",
        "zh" | "ja" => "chinese",
        "ko" => "korean",
        "th" => "thai",
        _ => "latin",
    };
    MODELS.iter().position(|m| m.id == id).unwrap_or(0)
}
