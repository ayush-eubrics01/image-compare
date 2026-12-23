//! Application state: which files are shown, and which decoded images are kept.

use crate::{
    filesystem::{self, ImageFile},
    image_loader::{self, Pixels},
    matcher,
    settings::{EDITS, ORIGINALS, Settings},
    ui,
};
use gpui::{
    Context, FocusHandle, PathPromptOptions, RenderImage, SharedString, Subscription, Task, Window,
    actions, prelude::*,
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

actions!(viewer, [Previous, Next, TwoImages, ThreeImages, Refresh, Close]);
#[cfg(target_os = "macos")]
actions!(viewer, [Quit]);

/// Decoding a large photo briefly needs 100 MB, so only a full set of panels runs at once.
const PARALLEL_LOADS: usize = 3;
/// While the window is being resized the old images are stretched; decoding waits for a pause.
const RESIZE_PAUSE: Duration = Duration::from_millis(120);

#[derive(Default)]
pub struct Folder {
    pub files: Vec<ImageFile>,
    pub error: Option<SharedString>,
    /// Present while scanning; dropping it abandons the scan.
    pub scan: Option<Task<()>>,
}

/// The file in one panel.
#[derive(Clone)]
pub struct Shown {
    pub path: PathBuf,
    pub name: SharedString,
    /// Confidence of an automatic match.
    pub score: Option<f32>,
}

pub struct LoadedImage {
    pub result: Result<Arc<RenderImage>, SharedString>,
    /// The panel size this was decoded for.
    area: Pixels,
}

/// The list for picking a file by hand.
pub struct Picker {
    pub slot: usize,
    /// Positions in the folder and match confidence.
    pub entries: Vec<(usize, Option<f32>)>,
}

pub struct Viewer {
    pub settings: Settings,
    pub focus: FocusHandle,
    pub folders: [Folder; 2],
    /// Position in the originals folder.
    pub index: usize,
    /// One entry per panel, the original first.
    pub shown: Vec<Option<Shown>>,
    pub picker: Option<Picker>,
    pub settings_open: bool,
    pub notice: Option<SharedString>,
    /// Files picked by hand, by original and panel.
    picked: HashMap<(PathBuf, usize), PathBuf>,
    /// Decoded images of the current, next and previous original. Nothing else is kept.
    images: HashMap<PathBuf, LoadedImage>,
    loading: HashSet<PathBuf>,
    /// What `images` should contain, most urgent first.
    wanted: Vec<PathBuf>,
    /// Panel size in physical pixels.
    area: Pixels,
    resize: Option<Task<()>>,
    _subscriptions: [Subscription; 2],
}

impl Viewer {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let bounds = cx.observe_window_bounds(window, |this, window, cx| {
            this.resize = Some(cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(RESIZE_PAUSE).await;
                this.update_in(cx, |this, window, cx| this.fit_panels(window, cx)).ok();
            }));
        });
        // Shows edits that were saved while another application was in front.
        let activation = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.scan(ORIGINALS, cx);
                this.scan(EDITS, cx);
            }
        });
        let mut this = Self {
            settings: Settings::load(),
            focus,
            folders: Default::default(),
            index: 0,
            shown: Vec::new(),
            picker: None,
            settings_open: false,
            notice: None,
            picked: HashMap::new(),
            images: HashMap::new(),
            loading: HashSet::new(),
            wanted: Vec::new(),
            area: (0, 0),
            resize: None,
            _subscriptions: [bounds, activation],
        };
        this.fit_panels(window, cx);
        this.scan(ORIGINALS, cx);
        this.scan(EDITS, cx);
        this
    }

    // Folders

    pub fn choose_folder(&mut self, which: usize, cx: &mut Context<Self>) {
        let answer = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Select".into()),
        });
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |this, cx| match answer {
                Ok(Ok(Some(mut paths))) if !paths.is_empty() => {
                    this.settings.folders[which] = Some(paths.swap_remove(0));
                    this.folders[which] = Folder::default();
                    this.picker = None;
                    if which == ORIGINALS {
                        this.index = 0;
                    }
                    this.save_settings();
                    this.scan(which, cx);
                    this.update(cx);
                }
                Ok(Err(err)) => {
                    this.notice = Some(format!("Cannot open the folder dialog: {err}").into());
                    cx.notify();
                }
                _ => {}
            })
            .ok();
        })
        .detach();
    }

    fn scan(&mut self, which: usize, cx: &mut Context<Self>) {
        let Some(path) = self.settings.folders[which].clone() else { return };
        let files = cx.background_spawn(async move { filesystem::scan(&path) });
        self.folders[which].scan = Some(cx.spawn(async move |this, cx| {
            let files = files.await;
            this.update(cx, |this, cx| {
                let current = this.original().map(|file| file.path.clone());
                let (files, error) = match files {
                    Ok(files) => (files, None),
                    Err(error) => (Vec::new(), Some(error.into())),
                };
                let folder = &mut this.folders[which];
                folder.scan = None;
                let same = folder.files.iter().map(|file| &file.path);
                if folder.error == error && same.eq(files.iter().map(|file| &file.path)) {
                    return cx.notify();
                }
                this.folders[which] = Folder { files, error, scan: None };
                this.picker = None;
                if which == ORIGINALS {
                    // Stay on the same photo when files were added or removed.
                    let files = &this.folders[ORIGINALS].files;
                    this.index = files
                        .iter()
                        .position(|file| Some(&file.path) == current.as_ref())
                        .unwrap_or(this.index.min(files.len().saturating_sub(1)));
                }
                this.update(cx);
            })
            .ok();
        }));
    }

    /// Looks for new files, drops manual picks for this photo and reads its images again.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.original().map(|file| file.path.clone()) {
            self.picked.retain(|(original, _), _| *original != path);
        }
        for image in self.images.values_mut() {
            image.area = (0, 0);
        }
        self.notice = None;
        self.scan(ORIGINALS, cx);
        self.scan(EDITS, cx);
        self.update(cx);
    }

    // Selection

    fn original(&self) -> Option<&ImageFile> {
        self.folders[ORIGINALS].files.get(self.index)
    }

    pub fn go_to(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        if let Some(index) = index.filter(|index| *index < self.folders[ORIGINALS].files.len()) {
            self.index = index;
            self.picker = None;
            self.update(cx);
        }
    }

    pub fn set_panels(&mut self, panels: usize, window: &Window, cx: &mut Context<Self>) {
        self.settings.panels = panels;
        self.picker = None;
        self.save_settings();
        self.update(cx);
        self.fit_panels(window, cx);
    }

    pub fn toggle_settings(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.settings_open = !self.settings_open;
        self.fit_panels(window, cx);
        cx.notify();
    }

    pub fn change_matching(&mut self, prefix: isize, score: i8, cx: &mut Context<Self>) {
        let settings = &mut self.settings;
        settings.prefix_len = settings.prefix_len.saturating_add_signed(prefix).min(64);
        settings.min_score = settings.min_score.saturating_add_signed(score).min(100);
        self.picker = None;
        self.save_settings();
        self.update(cx);
    }

    pub fn close(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.picker.take().is_none() && self.settings_open {
            self.toggle_settings(window, cx);
        }
        cx.notify();
    }

    pub fn open_picker(&mut self, slot: usize, cx: &mut Context<Self>) {
        let entries = match self.original() {
            Some(original) if slot > 0 => {
                let names = self.folders[EDITS].files.iter().map(|file| &file.parsed);
                matcher::rank(&original.parsed, names, self.settings.prefix_len)
                    .into_iter()
                    .map(|found| (found.index, Some(found.score)))
                    .collect()
            }
            _ => (0..self.folders[ORIGINALS].files.len()).map(|index| (index, None)).collect(),
        };
        self.picker = Some(Picker { slot, entries });
        cx.notify();
    }

    pub fn pick(&mut self, slot: usize, index: usize, cx: &mut Context<Self>) {
        if slot == 0 {
            return self.go_to(Some(index), cx);
        }
        if let (Some(original), Some(file)) =
            (self.original(), self.folders[EDITS].files.get(index))
        {
            self.picked.insert((original.path.clone(), slot), file.path.clone());
        }
        self.picker = None;
        self.update(cx);
    }

    fn save_settings(&mut self) {
        self.notice =
            self.settings.save().err().map(|err| format!("Cannot save settings: {err}").into());
    }

    /// The files to show next to the original at `index`.
    fn files_for(&self, index: usize) -> Vec<Option<Shown>> {
        let Some(original) = self.folders[ORIGINALS].files.get(index) else { return Vec::new() };
        let edits = &self.folders[EDITS].files;
        let picked: Vec<Option<&ImageFile>> = (1..self.settings.panels)
            .map(|slot| {
                let path = self.picked.get(&(original.path.clone(), slot))?;
                edits.iter().find(|file| file.path == *path)
            })
            .collect();
        let shown = |file: &ImageFile, score| Shown {
            path: file.path.clone(),
            name: file.name.clone(),
            score,
        };
        let suggestions = matcher::suggest(
            &original.parsed,
            edits.iter().map(|file| &file.parsed),
            self.settings.prefix_len,
            self.settings.min_score,
        )
        .into_iter()
        .map(|found| (&edits[found.index], found.score))
        // Both folders may be the same one.
        .filter(|(file, _)| file.path != original.path)
        .map(|(file, score)| shown(file, Some(score)));

        let picked = picked.into_iter().map(|file| file.map(|file| shown(file, None))).collect();
        let mut files = vec![Some(shown(original, None))];
        files.extend(fill_panels(picked, suggestions));
        files
    }

    /// Brings panels and images in line with folders, position and settings.
    fn update(&mut self, cx: &mut Context<Self>) {
        self.shown = self.files_for(self.index);
        let mut wanted: Vec<PathBuf> = Vec::new();
        let next = self.files_for(self.index + 1);
        let previous = self.index.checked_sub(1).map(|index| self.files_for(index));
        for file in self.shown.iter().chain(&next).chain(previous.iter().flatten()).flatten() {
            if !wanted.contains(&file.path) {
                wanted.push(file.path.clone());
            }
        }
        self.wanted = wanted;

        let wanted = &self.wanted;
        for (_, image) in self.images.extract_if(|path, _| !wanted.contains(path)) {
            release(image, cx);
        }
        self.load_images(cx);
        cx.notify();
    }

    // Images

    pub fn image(&self, file: &Shown) -> Option<&LoadedImage> {
        self.images.get(&file.path)
    }

    fn fit_panels(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.area = ui::panel_area(self, window);
        self.load_images(cx);
    }

    /// Starts decoding the most urgent images. Files that are skipped while scrolling through a
    /// folder never get here, because every finished image starts the then most urgent one.
    fn load_images(&mut self, cx: &mut Context<Self>) {
        let area = self.area;
        for path in &self.wanted {
            if self.loading.len() >= PARALLEL_LOADS {
                break;
            }
            if self.images.get(path).is_some_and(|image| image.area == area)
                || !self.loading.insert(path.clone())
            {
                continue;
            }
            let path = path.clone();
            let file = path.clone();
            let result = cx.background_spawn(async move { image_loader::load(&file, area) });
            cx.spawn(async move |this, cx| {
                let result = result.await.map_err(SharedString::from);
                this.update(cx, |this, cx| {
                    this.loading.remove(&path);
                    if this.wanted.contains(&path)
                        && let Some(old) = this.images.insert(path, LoadedImage { result, area })
                    {
                        release(old, cx);
                    }
                    this.load_images(cx);
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }
}

/// A file picked by hand replaces the suggestion of its own panel and leaves the others alone.
/// The replaced suggestion must not move on to the next panel.
fn fill_panels<T>(
    picked: Vec<Option<T>>,
    mut suggestions: impl Iterator<Item = T>,
) -> Vec<Option<T>> {
    picked
        .into_iter()
        .map(|picked| {
            let suggestion = suggestions.next();
            picked.or(suggestion)
        })
        .collect()
}

/// Frees the copy in graphics memory; the pixels themselves go with the last reference.
fn release(image: LoadedImage, cx: &mut Context<Viewer>) {
    if let Ok(image) = image.result {
        cx.drop_image(image, None);
    }
}

#[cfg(test)]
mod tests {
    use super::fill_panels;

    #[test]
    fn picking_a_file_changes_only_its_panel() {
        let fill = |picked: [Option<&'static str>; 2], suggestions: &[&'static str]| {
            fill_panels(picked.to_vec(), suggestions.iter().copied())
        };
        assert_eq!(fill([None, None], &["a", "b", "c"]), [Some("a"), Some("b")]);
        assert_eq!(fill([Some("x"), None], &["a", "b"]), [Some("x"), Some("b")]);
        assert_eq!(fill([Some("x"), None], &["a"]), [Some("x"), None], "`a` does not come back");
        assert_eq!(fill([None, Some("x")], &["a", "b"]), [Some("a"), Some("x")]);
    }
}
