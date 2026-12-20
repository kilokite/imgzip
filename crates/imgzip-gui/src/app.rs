use crate::model::{
    ExtractConfig, FlatFolderRow, FolderNode, LeftPanelMode, LogEntry, LogLevel, PackConfig,
    RightPanelMode, SortColumn, SortOrder, StagingItem, TaskProgress, ViewMode, WorkspaceTab,
    build_folder_tree, decoded_pixels_to_render_image, entry_basename, filter_and_sort_entries,
    flatten_folder_tree, format_bytes, format_multiplier, format_phase, generate_demo_archive,
};
use crate::theme::{IdeaPalette, IslandsMode, apply_islands_theme};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::resizable::ResizableState;
use gpui_kit::*;
use imgzip_core::{
    ArchiveReader, ArchiveStats, ImageFormatKind, PhotoEntry, ProgressEvent, VerifyReport,
    discover_images_in_dir, pack_files,
};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

gpui_kit::actions!(
    imgzip,
    [
        OpenArchiveAction,
        NewPackAction,
        UnpackAllAction,
        VerifyArchiveAction,
        CloseModalAction,
        SelectPrevPhoto,
        SelectNextPhoto,
        ToggleThemeAction,
    ]
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtractTargetMode {
    All,
    Selected,
}

#[derive(Debug, Clone)]
pub enum ActiveModal {
    ExtractOptions {
        mode: ExtractTargetMode,
    },
    VerifyResult {
        report: VerifyReport,
        elapsed_ms: u64,
    },
}

/// Metadata details fetched lazily for the currently selected photo.
#[derive(Debug, Clone, Default)]
pub struct SelectedMetaInfo {
    pub entry_name: String,
    pub exif_bytes: Option<usize>,
    pub icc_bytes: Option<usize>,
}

/// Active loaded `.imgz` archive session.
pub struct OpenArchive {
    pub path: PathBuf,
    pub display_name: String,
    pub reader: Arc<ArchiveReader>,
    pub stats: ArchiveStats,
    pub folder_tree: FolderNode,
}

pub struct ImgZipApp {
    pub focus_handle: FocusHandle,
    pub theme_mode: IslandsMode,
    pub compact_mode: bool,

    // Panel visibility & layout modes (JetBrains IDEA Tool Windows)
    pub show_left_island: bool,
    pub show_right_island: bool,
    pub show_bottom_island: bool,
    pub left_panel_mode: LeftPanelMode,
    pub right_panel_mode: RightPanelMode,
    pub active_tab: WorkspaceTab,
    pub project_menu_open: bool,

    // Resizable panel states
    pub horizontal_resizable: Entity<ResizableState>,
    pub vertical_resizable: Entity<ResizableState>,

    // Virtualized scroll handles (O(1) rendering for 2,000 ~ 100,000+ photos)
    pub archive_list_scroll: UniformListScrollHandle,
    pub archive_grid_scroll: UniformListScrollHandle,
    pub folder_tree_scroll: UniformListScrollHandle,
    pub staging_list_scroll: UniformListScrollHandle,
    pub console_list_scroll: UniformListScrollHandle,

    // Open archive & navigation state
    pub archive: Option<OpenArchive>,
    pub recent_archives: Vec<PathBuf>,
    pub current_folder: String,
    pub expanded_folders: HashSet<String>,
    pub active_bucket_filter: Option<u32>,
    pub search_input: Entity<InputState>,
    pub search_query: String,
    pub view_mode: ViewMode,
    pub sort_col: SortColumn,
    pub sort_order: SortOrder,

    // Precomputed render caches (NEVER recomputed inside `render()`)
    pub cached_visible_indices: Vec<usize>,
    pub cached_folder_rows: Vec<FlatFolderRow>,
    pub cached_selected_pos: Option<usize>,
    pub cached_all_visible_checked: bool,

    // Selection & live preview
    pub selected_entry: Option<String>,
    pub checked_entries: HashSet<String>,
    pub preview_cache: HashMap<String, Arc<RenderImage>>,
    pub preview_cache_order: VecDeque<String>,
    pub preview_generation: u64,
    pub preview_loading: bool,
    pub preview_error: Option<String>,
    pub preview_zoom: f32,
    pub selected_meta: Option<SelectedMetaInfo>,

    // Pack Studio state
    pub staging_items: Vec<StagingItem>,
    pub pack_config: PackConfig,

    // Extract options & modals
    pub extract_config: ExtractConfig,
    pub active_modal: Option<ActiveModal>,

    // Background worker progress & bottom console logs
    pub progress_shared: Arc<Mutex<TaskProgress>>,
    pub progress_snapshot: TaskProgress,
    pub status_message: String,
    pub logs: Vec<LogEntry>,
    pub unread_console_error: bool,

    _subscriptions: Vec<Subscription>,
}

impl ImgZipApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle();
        let horizontal_resizable = cx.new(|_| ResizableState::default());
        let vertical_resizable = cx.new(|_| ResizableState::default());

        let search_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("按文件名、格式、分辨率过滤 (如 1080x2160)...")
        });

        let sub = cx.subscribe_in(
            &search_input,
            window,
            |this, state, event: &InputEvent, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    let next_q = state.read(cx).value().to_string();
                    if this.search_query != next_q {
                        this.search_query = next_q;
                        this.rebuild_visible_indices();
                        cx.notify();
                    }
                }
            },
        );

        let initial_logs = vec![
            LogEntry::new(
                LogLevel::Info,
                "imgzip Studio 已启动 · 内置 rav1e AV1 + rav1d-safe + Zstd 无损差分引擎",
            ),
            LogEntry::new(
                LogLevel::Info,
                "拖放 .imgz 归档文件到窗口即可打开浏览；拖放照片或文件夹将自动进入打包工作台",
            ),
        ];

        let mut app = Self {
            focus_handle,
            theme_mode: IslandsMode::Dark,
            compact_mode: false,

            show_left_island: true,
            show_right_island: true,
            show_bottom_island: false,
            left_panel_mode: LeftPanelMode::Tree,
            right_panel_mode: RightPanelMode::Preview,
            active_tab: WorkspaceTab::Archive,
            project_menu_open: false,

            horizontal_resizable,
            vertical_resizable,

            archive_list_scroll: UniformListScrollHandle::new(),
            archive_grid_scroll: UniformListScrollHandle::new(),
            folder_tree_scroll: UniformListScrollHandle::new(),
            staging_list_scroll: UniformListScrollHandle::new(),
            console_list_scroll: UniformListScrollHandle::new(),

            archive: None,
            recent_archives: Vec::new(),
            current_folder: String::new(),
            expanded_folders: HashSet::new(),
            active_bucket_filter: None,
            search_input,
            search_query: String::new(),
            view_mode: ViewMode::List,
            sort_col: SortColumn::Natural,
            sort_order: SortOrder::Asc,

            cached_visible_indices: Vec::new(),
            cached_folder_rows: Vec::new(),
            cached_selected_pos: None,
            cached_all_visible_checked: false,

            selected_entry: None,
            checked_entries: HashSet::new(),
            preview_cache: HashMap::new(),
            preview_cache_order: VecDeque::new(),
            preview_generation: 0,
            preview_loading: false,
            preview_error: None,
            preview_zoom: 1.0,
            selected_meta: None,

            staging_items: Vec::new(),
            pack_config: PackConfig::default(),

            extract_config: ExtractConfig::default(),
            active_modal: None,

            progress_shared: Arc::new(Mutex::new(TaskProgress::default())),
            progress_snapshot: TaskProgress::default(),
            status_message: "就绪 · 打开 .imgz 归档或拖入照片开始压缩".to_string(),
            logs: initial_logs,
            unread_console_error: false,

            _subscriptions: vec![sub],
        };

        // Support `--demo` or opening an `.imgz` file / photo folder passed on CLI args.
        let cli_args: Vec<String> = std::env::args().skip(1).collect();
        if cli_args.iter().any(|a| a == "--demo") {
            app.generate_and_open_demo(cx);
        } else if !cli_args.is_empty() {
            let paths = cli_args.into_iter().map(PathBuf::from).collect();
            app.handle_dropped_paths(paths, cx);
        }

        app
    }

    pub fn palette(&self) -> IdeaPalette {
        IdeaPalette::for_mode(self.theme_mode)
    }

    pub fn is_busy(&self) -> bool {
        self.progress_snapshot.active
    }

    pub fn push_log(&mut self, level: LogLevel, msg: impl Into<String>) {
        let msg = msg.into();
        if level == LogLevel::Error && !self.show_bottom_island {
            self.unread_console_error = true;
        }
        self.status_message = msg.clone();
        self.logs.push(LogEntry::new(level, msg));
        if self.logs.len() > 250 {
            let excess = self.logs.len() - 250;
            self.logs.drain(0..excess);
        }
    }

    /// Recompute cached filtered & sorted indices ONLY when filter/sort/archive state changes.
    pub fn rebuild_visible_indices(&mut self) {
        let Some(ref arch) = self.archive else {
            self.cached_visible_indices.clear();
            self.cached_selected_pos = None;
            self.cached_all_visible_checked = false;
            return;
        };

        self.cached_visible_indices = filter_and_sort_entries(
            arch.reader.entries(),
            &self.current_folder,
            self.active_bucket_filter,
            &self.search_query,
            self.sort_col,
            self.sort_order,
        );
        self.refresh_selection_cache();
    }

    /// Recompute cached flattened folder tree ONLY when archive or expand state changes.
    pub fn rebuild_folder_rows(&mut self) {
        let Some(ref arch) = self.archive else {
            self.cached_folder_rows.clear();
            return;
        };
        self.cached_folder_rows = flatten_folder_tree(&arch.folder_tree, &self.expanded_folders);
    }

    /// Recompute cached selection position & master-checkbox state in O(N) only on state mutation.
    pub fn refresh_selection_cache(&mut self) {
        let Some(ref arch) = self.archive else {
            self.cached_selected_pos = None;
            self.cached_all_visible_checked = false;
            return;
        };
        let entries = arch.reader.entries();
        self.cached_selected_pos = self.selected_entry.as_deref().and_then(|sel| {
            self.cached_visible_indices
                .iter()
                .position(|&idx| entries[idx].name == sel)
        });
        self.cached_all_visible_checked = !self.cached_visible_indices.is_empty()
            && self
                .cached_visible_indices
                .iter()
                .all(|&idx| self.checked_entries.contains(&entries[idx].name));
    }

    pub fn toggle_all_visible_checked(&mut self, cx: &mut Context<Self>) {
        let Some(ref arch) = self.archive else {
            return;
        };
        let entries = arch.reader.entries();
        if self.cached_all_visible_checked {
            for &idx in &self.cached_visible_indices {
                self.checked_entries.remove(&entries[idx].name);
            }
        } else {
            for &idx in &self.cached_visible_indices {
                self.checked_entries.insert(entries[idx].name.clone());
            }
        }
        self.refresh_selection_cache();
        cx.notify();
    }

    pub fn toggle_checked_entry(&mut self, name: String, cx: &mut Context<Self>) {
        if !self.checked_entries.remove(&name) {
            self.checked_entries.insert(name);
        }
        self.refresh_selection_cache();
        cx.notify();
    }

    pub fn set_folder_filter(&mut self, folder: String, cx: &mut Context<Self>) {
        self.active_tab = WorkspaceTab::Archive;
        self.current_folder = folder;
        self.active_bucket_filter = None;
        self.rebuild_visible_indices();
        self.archive_list_scroll
            .scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    pub fn set_bucket_filter(&mut self, bucket: Option<u32>, cx: &mut Context<Self>) {
        self.active_tab = WorkspaceTab::Archive;
        self.active_bucket_filter = bucket;
        if bucket.is_some() {
            self.current_folder.clear();
        }
        self.rebuild_visible_indices();
        self.archive_list_scroll
            .scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    pub fn toggle_sort_column(&mut self, col: SortColumn, cx: &mut Context<Self>) {
        if self.sort_col == col {
            self.sort_order = self.sort_order.toggle();
        } else {
            self.sort_col = col;
            self.sort_order = SortOrder::Asc;
        }
        self.rebuild_visible_indices();
        cx.notify();
    }

    pub fn toggle_folder_expanded(&mut self, path: String, cx: &mut Context<Self>) {
        if !self.expanded_folders.remove(&path) {
            self.expanded_folders.insert(path);
        }
        self.rebuild_folder_rows();
        cx.notify();
    }

    pub fn expand_or_collapse_all_folders(&mut self, cx: &mut Context<Self>) {
        let Some(ref arch) = self.archive else {
            return;
        };
        fn collect_all(node: &FolderNode, out: &mut Vec<String>) {
            if !node.path.is_empty() && !node.children.is_empty() {
                out.push(node.path.clone());
            }
            for child in &node.children {
                collect_all(child, out);
            }
        }
        let mut all = Vec::new();
        collect_all(&arch.folder_tree, &mut all);
        if self.expanded_folders.len() >= all.len() && !all.is_empty() {
            self.expanded_folders.clear();
        } else {
            for p in all {
                self.expanded_folders.insert(p);
            }
        }
        self.rebuild_folder_rows();
        cx.notify();
    }

    pub fn toggle_theme(&mut self, cx: &mut Context<Self>) {
        self.theme_mode = self.theme_mode.toggle();
        apply_islands_theme(self.theme_mode, cx);
        self.push_log(
            LogLevel::Info,
            format!("已切换主题至 {}", self.theme_mode.label()),
        );
        cx.notify();
    }

    pub fn toggle_compact_mode(&mut self, cx: &mut Context<Self>) {
        self.compact_mode = !self.compact_mode;
        self.push_log(
            LogLevel::Info,
            if self.compact_mode {
                "已开启紧凑模式 (Compact Mode)"
            } else {
                "已恢复标准间距模式"
            },
        );
        cx.notify();
    }

    pub fn selected_photo_entry(&self) -> Option<&PhotoEntry> {
        let arch = self.archive.as_ref()?;
        let name = self.selected_entry.as_deref()?;
        arch.reader.get_entry(name)
    }

    pub fn current_preview_image(&self) -> Option<Arc<RenderImage>> {
        let name = self.selected_entry.as_deref()?;
        self.preview_cache.get(name).cloned()
    }

    pub fn select_entry(&mut self, name: String, ensure_preview_open: bool, cx: &mut Context<Self>) {
        if ensure_preview_open {
            self.show_right_island = true;
            self.right_panel_mode = RightPanelMode::Preview;
        }
        if self.selected_entry.as_deref() == Some(name.as_str()) {
            cx.notify();
            return;
        }
        self.selected_entry = Some(name.clone());
        self.preview_error = None;
        self.preview_zoom = 1.0;
        self.refresh_selection_cache();

        self.load_preview_for_entry(name, false, cx);
        cx.notify();
    }

    pub fn step_selected_photo(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.cached_visible_indices.is_empty() {
            return;
        }
        let Some(ref arch) = self.archive else {
            return;
        };
        let len = self.cached_visible_indices.len() as isize;
        let next_pos = match self.cached_selected_pos {
            Some(pos) => ((pos as isize + delta).rem_euclid(len)) as usize,
            None => 0,
        };
        let next_entry_idx = self.cached_visible_indices[next_pos];
        let next_name = arch.reader.entries()[next_entry_idx].name.clone();

        self.selected_entry = Some(next_name.clone());
        self.cached_selected_pos = Some(next_pos);
        self.preview_error = None;
        self.preview_zoom = 1.0;

        // Keep virtualized list/grid scrolled to follow keyboard or preview stepping.
        self.archive_list_scroll
            .scroll_to_item(next_pos, ScrollStrategy::Nearest);
        self.archive_grid_scroll
            .scroll_to_item(next_pos / 4, ScrollStrategy::Nearest);

        self.load_preview_for_entry(next_name, true, cx);
        cx.notify();
    }

    fn load_preview_for_entry(
        &mut self,
        entry_name: String,
        debounce: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(ref arch) = self.archive else {
            return;
        };
        let reader = Arc::clone(&arch.reader);
        self.preview_generation = self.preview_generation.wrapping_add(1);
        let gen = self.preview_generation;

        // Instant hit from bounded preview texture cache.
        if self.preview_cache.contains_key(&entry_name) {
            self.preview_loading = false;
            if self
                .selected_meta
                .as_ref()
                .is_none_or(|m| m.entry_name != entry_name)
            {
                let exif_bytes = reader.get_exif(&entry_name).ok().flatten().map(|v| v.len());
                let icc_bytes = reader.get_icc(&entry_name).ok().flatten().map(|v| v.len());
                self.selected_meta = Some(SelectedMetaInfo {
                    entry_name,
                    exif_bytes,
                    icc_bytes,
                });
            }
            return;
        }

        self.preview_loading = true;
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            // Brief debounce during rapid keyboard stepping prevents queuing redundant AV1 GOP decodes.
            if debounce {
                bg.timer(Duration::from_millis(55)).await;
                let still_current = this
                    .read_with(cx, |this, _| this.preview_generation == gen)
                    .unwrap_or(false);
                if !still_current {
                    return;
                }
            }

            let name_for_bg = entry_name.clone();
            let decoded_res = bg
                .spawn(async move {
                    let pixels = reader.extract_pixels(&name_for_bg)?;
                    let render_img = decoded_pixels_to_render_image(&pixels, 1280).ok_or_else(
                        || imgzip_core::ImgzipError::Codec("预览纹理转换失败".to_string()),
                    )?;
                    let exif_bytes = reader.get_exif(&name_for_bg).ok().flatten().map(|v| v.len());
                    let icc_bytes = reader.get_icc(&name_for_bg).ok().flatten().map(|v| v.len());
                    Ok::<_, imgzip_core::ImgzipError>((render_img, exif_bytes, icc_bytes))
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                if this.preview_generation == gen {
                    this.preview_loading = false;
                }
                match decoded_res {
                    Ok((render_img, exif_bytes, icc_bytes)) => {
                        this.insert_preview_cache(entry_name.clone(), render_img);
                        if this.selected_entry.as_deref() == Some(entry_name.as_str()) {
                            this.preview_error = None;
                            this.selected_meta = Some(SelectedMetaInfo {
                                entry_name,
                                exif_bytes,
                                icc_bytes,
                            });
                        }
                    }
                    Err(err) => {
                        if this.selected_entry.as_deref() == Some(entry_name.as_str()) {
                            this.preview_error = Some(err.to_string());
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn insert_preview_cache(&mut self, key: String, image: Arc<RenderImage>) {
        if !self.preview_cache.contains_key(&key) {
            while self.preview_cache_order.len() >= 18 {
                if let Some(oldest) = self.preview_cache_order.pop_front() {
                    self.preview_cache.remove(&oldest);
                }
            }
            self.preview_cache_order.push_back(key.clone());
        }
        self.preview_cache.insert(key, image);
    }

    fn start_progress_poller(&mut self, title: impl Into<String>, cx: &mut Context<Self>) {
        let title = title.into();
        if let Ok(mut guard) = self.progress_shared.lock() {
            *guard = TaskProgress {
                active: true,
                title: title.clone(),
                phase_label: "准备中".to_string(),
                completed: 0,
                total: 0,
                current_item: String::new(),
            };
        }
        self.progress_snapshot = TaskProgress {
            active: true,
            title,
            phase_label: "准备中".to_string(),
            completed: 0,
            total: 0,
            current_item: String::new(),
        };

        let shared = Arc::clone(&self.progress_shared);
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(75))
                    .await;
                let snapshot = shared.lock().map(|g| g.clone()).unwrap_or_default();
                let still_active = snapshot.active;
                let updated = this.update(cx, |this, cx| {
                    this.progress_snapshot = snapshot;
                    cx.notify();
                });
                if !still_active || updated.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn finish_progress(&mut self) {
        if let Ok(mut guard) = self.progress_shared.lock() {
            guard.active = false;
        }
        self.progress_snapshot.active = false;
    }

    pub fn prompt_open_archive(&mut self, cx: &mut Context<Self>) {
        self.project_menu_open = false;
        if self.is_busy() {
            return;
        }
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let picked = bg
                .spawn(async move {
                    rfd::FileDialog::new()
                        .set_title("打开 imgzip 照片归档")
                        .add_filter("imgzip 归档 (*.imgz)", &["imgz"])
                        .add_filter("所有文件 (*.*)", &["*"])
                        .pick_file()
                })
                .await;

            if let Some(path) = picked {
                let _ = this.update(cx, |this, cx| {
                    this.open_archive_path(path, cx);
                });
            }
        })
        .detach();
    }

    pub fn open_archive_path(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.project_menu_open = false;
        if self.is_busy() {
            return;
        }
        self.start_progress_poller("读取归档索引", cx);
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let path_bg = path.clone();
            let opened = bg
                .spawn(async move {
                    let reader = ArchiveReader::open(&path_bg)?;
                    let stats = reader.stats();
                    let display_name = path_bg
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| path_bg.display().to_string());
                    let folder_tree = build_folder_tree(&display_name, reader.entries());
                    Ok::<_, imgzip_core::ImgzipError>(OpenArchive {
                        path: path_bg,
                        display_name,
                        reader: Arc::new(reader),
                        stats,
                        folder_tree,
                    })
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.finish_progress();
                match opened {
                    Ok(arch) => {
                        let mut expanded = HashSet::new();
                        for child in &arch.folder_tree.children {
                            expanded.insert(child.path.clone());
                        }
                        let log_msg = format!(
                            "已打开 {} · {} 张照片 · {} → {}（节省 {:.1}%，{}）",
                            arch.display_name,
                            arch.stats.photo_count,
                            format_bytes(arch.stats.original_total_bytes),
                            format_bytes(arch.stats.archive_total_bytes),
                            arch.stats.space_savings_percent,
                            format_multiplier(
                                arch.stats.original_total_bytes,
                                arch.stats.archive_total_bytes
                            ),
                        );

                        this.recent_archives.retain(|p| p != &arch.path);
                        this.recent_archives.insert(0, arch.path.clone());
                        this.recent_archives.truncate(6);

                        this.archive = Some(arch);
                        this.active_tab = WorkspaceTab::Archive;
                        this.current_folder.clear();
                        this.active_bucket_filter = None;
                        this.expanded_folders = expanded;
                        this.checked_entries.clear();
                        this.preview_cache.clear();
                        this.preview_cache_order.clear();
                        this.selected_entry = None;
                        this.selected_meta = None;
                        this.preview_error = None;

                        this.rebuild_folder_rows();
                        this.rebuild_visible_indices();
                        this.archive_list_scroll
                            .scroll_to_item(0, ScrollStrategy::Top);

                        this.push_log(LogLevel::Success, log_msg);

                        let first_name = this.archive.as_ref().and_then(|a| {
                            this.cached_visible_indices
                                .first()
                                .map(|&idx| a.reader.entries()[idx].name.clone())
                        });
                        if let Some(first) = first_name {
                            this.select_entry(first, false, cx);
                        }
                    }
                    Err(err) => {
                        this.push_log(
                            LogLevel::Error,
                            format!("打开归档失败 ({}): {err}", path.display()),
                        );
                        this.show_bottom_island = true;
                        this.unread_console_error = false;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn close_archive(&mut self, cx: &mut Context<Self>) {
        self.project_menu_open = false;
        self.archive = None;
        self.current_folder.clear();
        self.active_bucket_filter = None;
        self.selected_entry = None;
        self.checked_entries.clear();
        self.cached_visible_indices.clear();
        self.cached_folder_rows.clear();
        self.cached_selected_pos = None;
        self.cached_all_visible_checked = false;
        self.preview_cache.clear();
        self.preview_cache_order.clear();
        self.selected_meta = None;
        self.preview_error = None;
        self.push_log(LogLevel::Info, "已关闭当前归档");
        cx.notify();
    }

    pub fn generate_and_open_demo(&mut self, cx: &mut Context<Self>) {
        self.project_menu_open = false;
        if self.is_busy() {
            return;
        }
        self.start_progress_poller("生成演示归档 (AV1 + Alpha)", cx);
        self.push_log(
            LogLevel::Info,
            "正在合成 18 帧双分桶演示图像序列（12 帧延时日落 + 6 帧透明通道 PNG 徽章）并压缩为 .imgz...",
        );

        let demo_path = std::env::temp_dir().join("imgzip-showcase-demo.imgz");
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let p = demo_path.clone();
            let res = bg.spawn(async move { generate_demo_archive(&p) }).await;

            let _ = this.update(cx, |this, cx| {
                this.finish_progress();
                match res {
                    Ok(report) => {
                        this.push_log(
                            LogLevel::Success,
                            format!(
                                "演示归档已生成：{} 张照片，{} → {}（节省 {:.1}%，耗时 {} ms）",
                                report.photo_count,
                                format_bytes(report.original_total_bytes),
                                format_bytes(report.archive_total_bytes),
                                report.space_savings_percent,
                                report.elapsed_ms,
                            ),
                        );
                        this.open_archive_path(demo_path, cx);
                    }
                    Err(err) => {
                        this.push_log(LogLevel::Error, format!("生成演示归档失败：{err}"));
                        this.show_bottom_island = true;
                        this.unread_console_error = false;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub fn prompt_add_folder_to_pack(&mut self, cx: &mut Context<Self>) {
        if self.is_busy() {
            return;
        }
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let picked = bg
                .spawn(async move {
                    rfd::FileDialog::new()
                        .set_title("选择要压缩的照片文件夹")
                        .pick_folder()
                })
                .await;

            if let Some(dir) = picked {
                let _ = this.update(cx, |this, cx| {
                    this.enqueue_paths_for_pack(vec![dir], cx);
                });
            }
        })
        .detach();
    }

    pub fn prompt_add_files_to_pack(&mut self, cx: &mut Context<Self>) {
        if self.is_busy() {
            return;
        }
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let picked = bg
                .spawn(async move {
                    rfd::FileDialog::new()
                        .set_title("选择要压缩的照片文件")
                        .add_filter(
                            "支持的图片格式",
                            &["jpg", "jpeg", "png", "webp", "bmp", "tif", "tiff"],
                        )
                        .pick_files()
                })
                .await;

            if let Some(files) = picked {
                let _ = this.update(cx, |this, cx| {
                    this.enqueue_paths_for_pack(files, cx);
                });
            }
        })
        .detach();
    }

    pub fn prompt_pack_output_path(&mut self, cx: &mut Context<Self>) {
        let default_name = self
            .pack_config
            .output_path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "photos.imgz".to_string());

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let picked = bg
                .spawn(async move {
                    rfd::FileDialog::new()
                        .set_title("选择输出 .imgz 归档路径")
                        .set_file_name(&default_name)
                        .add_filter("imgzip 归档 (*.imgz)", &["imgz"])
                        .save_file()
                })
                .await;

            if let Some(mut path) = picked {
                if path.extension().is_none() {
                    path.set_extension("imgz");
                }
                let _ = this.update(cx, |this, cx| {
                    this.pack_config.output_path = Some(path);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn handle_dropped_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.project_menu_open = false;
        if paths.is_empty() {
            return;
        }
        if paths.len() == 1
            && paths[0]
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("imgz"))
        {
            self.open_archive_path(paths[0].clone(), cx);
            return;
        }

        self.active_tab = WorkspaceTab::PackStudio;
        self.enqueue_paths_for_pack(paths, cx);
    }

    fn enqueue_paths_for_pack(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        self.active_tab = WorkspaceTab::PackStudio;
        let existing_names: HashSet<String> = self
            .staging_items
            .iter()
            .map(|i| i.entry_name.clone())
            .collect();

        let suggested_out = if self.pack_config.output_path.is_none() {
            paths.first().map(|first| {
                let stem = first
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "archive".to_string());
                first
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(format!("{stem}.imgz"))
            })
        } else {
            None
        };

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let discovered = bg
                .spawn(async move {
                    let mut out = Vec::new();
                    let mut seen = existing_names;
                    for path in paths {
                        if path.is_dir() {
                            let dir_prefix = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            if let Ok(files) = discover_images_in_dir(&path, true) {
                                for (disk_path, rel_name) in files {
                                    let entry_name = if dir_prefix.is_empty() {
                                        rel_name
                                    } else {
                                        format!("{dir_prefix}/{rel_name}")
                                    };
                                    if !seen.insert(entry_name.clone()) {
                                        continue;
                                    }
                                    let fmt = disk_path
                                        .extension()
                                        .and_then(|e| e.to_str())
                                        .and_then(ImageFormatKind::from_extension)
                                        .unwrap_or(ImageFormatKind::Jpeg);
                                    let size_bytes =
                                        std::fs::metadata(&disk_path).map_or(0, |m| m.len());
                                    out.push(StagingItem {
                                        disk_path,
                                        entry_name,
                                        size_bytes,
                                        format: fmt,
                                    });
                                }
                            }
                        } else if path.is_file() {
                            let Some(fmt) = path
                                .extension()
                                .and_then(|e| e.to_str())
                                .and_then(ImageFormatKind::from_extension)
                            else {
                                continue;
                            };
                            let fname = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "photo.jpg".to_string());
                            let mut entry_name = fname.clone();
                            let mut suffix = 1usize;
                            while !seen.insert(entry_name.clone()) {
                                suffix += 1;
                                entry_name = format!("{suffix}_{fname}");
                            }
                            let size_bytes = std::fs::metadata(&path).map_or(0, |m| m.len());
                            out.push(StagingItem {
                                disk_path: path,
                                entry_name,
                                size_bytes,
                                format: fmt,
                            });
                        }
                    }
                    out
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                let added = discovered.len();
                this.staging_items.extend(discovered);
                if this.pack_config.output_path.is_none() {
                    this.pack_config.output_path = suggested_out;
                }
                if added > 0 {
                    this.push_log(
                        LogLevel::Info,
                        format!(
                            "已添加 {added} 张照片到打包队列（当前共 {} 张）",
                            this.staging_items.len()
                        ),
                    );
                } else {
                    this.push_log(
                        LogLevel::Warning,
                        "未在所选路径中发现新的支持图片（JPG/PNG/WebP/BMP/TIFF）",
                    );
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn start_pack_job(&mut self, cx: &mut Context<Self>) {
        if self.is_busy() {
            return;
        }
        if self.staging_items.is_empty() {
            self.push_log(LogLevel::Warning, "打包队列为空，请先添加照片或文件夹");
            self.active_tab = WorkspaceTab::PackStudio;
            cx.notify();
            return;
        }

        let Some(output_path) = self.pack_config.output_path.clone() else {
            self.prompt_pack_output_path(cx);
            return;
        };

        let files: Vec<(PathBuf, String)> = self
            .staging_items
            .iter()
            .map(|i| (i.disk_path.clone(), i.entry_name.clone()))
            .collect();
        let options = self.pack_config.to_pack_options();

        self.start_progress_poller(format!("正在打包 {} 张照片...", files.len()), cx);
        self.push_log(
            LogLevel::Info,
            format!(
                "开始压缩 {} 张照片 → {}（预设: {}，GOP: {}，智能排序: {}）",
                files.len(),
                output_path.display(),
                options.preset.as_str(),
                options.gop_size,
                if options.smart_sort { "开" } else { "关" },
            ),
        );
        self.show_bottom_island = true;
        self.unread_console_error = false;

        let shared = Arc::clone(&self.progress_shared);
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let out_bg = output_path.clone();
            let res = bg
                .spawn(async move {
                    let cb = |ev: ProgressEvent| {
                        if let Ok(mut guard) = shared.lock() {
                            guard.phase_label = format_phase(ev.phase).to_string();
                            guard.completed = ev.completed;
                            guard.total = ev.total;
                            guard.current_item = ev.item.unwrap_or_default();
                        }
                    };
                    pack_files(&files, &out_bg, options, Some(&cb))
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.finish_progress();
                match res {
                    Ok(report) => {
                        this.push_log(
                            LogLevel::Success,
                            format!(
                                "压缩完成！{} 张照片，{} → {}，节省 {:.1}%（{}），耗时 {:.2} s",
                                report.photo_count,
                                format_bytes(report.original_total_bytes),
                                format_bytes(report.archive_total_bytes),
                                report.space_savings_percent,
                                format_multiplier(
                                    report.original_total_bytes,
                                    report.archive_total_bytes
                                ),
                                report.elapsed_ms as f64 / 1000.0,
                            ),
                        );
                        this.open_archive_path(output_path, cx);
                    }
                    Err(err) => {
                        this.push_log(LogLevel::Error, format!("压缩失败：{err}"));
                        this.show_bottom_island = true;
                        this.unread_console_error = false;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub fn run_verify_archive(&mut self, cx: &mut Context<Self>) {
        self.project_menu_open = false;
        if self.is_busy() {
            return;
        }
        let Some(ref arch) = self.archive else {
            self.push_log(LogLevel::Warning, "请先打开一个 .imgz 归档后再执行 CRC32 校验");
            cx.notify();
            return;
        };
        let reader = Arc::clone(&arch.reader);
        let arch_name = arch.display_name.clone();

        self.start_progress_poller("CRC32 完整性校验...", cx);
        self.push_log(
            LogLevel::Info,
            format!("正在校验 {arch_name} 的全部数据块 CRC32..."),
        );

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let started = Instant::now();
            let res = bg.spawn(async move { reader.verify() }).await;
            let elapsed_ms = started.elapsed().as_millis() as u64;

            let _ = this.update(cx, |this, cx| {
                this.finish_progress();
                match res {
                    Ok(report) => {
                        this.push_log(
                            LogLevel::Success,
                            format!(
                                "CRC32 校验通过：{} 个视频块，{} 个 Alpha 块，元数据校验 {}（耗时 {} ms）",
                                report.verified_chunks,
                                report.verified_alpha_chunks,
                                if report.verified_metadata_blob { "通过" } else { "无" },
                                elapsed_ms
                            ),
                        );
                        this.active_modal = Some(ActiveModal::VerifyResult { report, elapsed_ms });
                    }
                    Err(err) => {
                        this.push_log(LogLevel::Error, format!("CRC32 校验失败：{err}"));
                        this.show_bottom_island = true;
                        this.unread_console_error = false;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn extract_single_selected_photo(&mut self, cx: &mut Context<Self>) {
        if self.is_busy() {
            return;
        }
        let Some(ref arch) = self.archive else {
            return;
        };
        let Some(entry_name) = self.selected_entry.clone() else {
            self.push_log(LogLevel::Warning, "请先选中一张照片");
            cx.notify();
            return;
        };
        let Some(entry) = arch.reader.get_entry(&entry_name).cloned() else {
            return;
        };

        let reader = Arc::clone(&arch.reader);
        let options = self.extract_config.to_extract_options();
        let target_ext = options.format.resolve(entry.orig_format).extension();
        let stem = Path::new(entry_basename(&entry.name))
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "photo".to_string());
        let suggested = format!("{stem}.{target_ext}");

        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let picked = bg
                .spawn(async move {
                    rfd::FileDialog::new()
                        .set_title("提取单张照片")
                        .set_file_name(&suggested)
                        .save_file()
                })
                .await;

            let Some(dest) = picked else {
                return;
            };

            let _ = this.update(cx, |this, cx| {
                this.start_progress_poller(
                    format!("正在提取 {}...", entry_basename(&entry_name)),
                    cx,
                );
            });

            let dest_bg = dest.clone();
            let name_bg = entry_name.clone();
            let res = bg
                .spawn(async move { reader.extract_entry_to_file(&name_bg, &dest_bg, &options) })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.finish_progress();
                match res {
                    Ok(bytes) => {
                        this.push_log(
                            LogLevel::Success,
                            format!(
                                "已提取 {} → {}（{}）",
                                entry_basename(&entry_name),
                                dest.display(),
                                format_bytes(bytes as u64)
                            ),
                        );
                    }
                    Err(err) => {
                        this.push_log(LogLevel::Error, format!("提取失败：{err}"));
                        this.show_bottom_island = true;
                        this.unread_console_error = false;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn execute_extract_modal(&mut self, mode: ExtractTargetMode, cx: &mut Context<Self>) {
        if self.is_busy() {
            return;
        }
        let Some(ref arch) = self.archive else {
            return;
        };

        let selected_names: Vec<String> = match mode {
            ExtractTargetMode::All => Vec::new(),
            ExtractTargetMode::Selected => {
                if !self.checked_entries.is_empty() {
                    self.checked_entries.iter().cloned().collect()
                } else if let Some(ref sel) = self.selected_entry {
                    vec![sel.clone()]
                } else {
                    Vec::new()
                }
            }
        };

        if matches!(mode, ExtractTargetMode::Selected) && selected_names.is_empty() {
            self.push_log(LogLevel::Warning, "请先勾选或选中至少一张照片");
            cx.notify();
            return;
        }

        let reader = Arc::clone(&arch.reader);
        let options = self.extract_config.to_extract_options();
        self.active_modal = None;

        let shared = Arc::clone(&self.progress_shared);
        let bg = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let picked_dir = bg
                .spawn(async move {
                    rfd::FileDialog::new()
                        .set_title("选择解压输出目录")
                        .pick_folder()
                })
                .await;

            let Some(out_dir) = picked_dir else {
                return;
            };

            let _ = this.update(cx, |this, cx| {
                let title = match mode {
                    ExtractTargetMode::All => "正在全部解压归档...".to_string(),
                    ExtractTargetMode::Selected => {
                        format!("正在提取 {} 张选中照片...", selected_names.len())
                    }
                };
                this.start_progress_poller(title, cx);
                this.show_bottom_island = true;
                this.unread_console_error = false;
            });

            let dir_bg = out_dir.clone();
            let res = bg
                .spawn(async move {
                    match mode {
                        ExtractTargetMode::All => {
                            let cb = |ev: ProgressEvent| {
                                if let Ok(mut guard) = shared.lock() {
                                    guard.phase_label = format_phase(ev.phase).to_string();
                                    guard.completed = ev.completed;
                                    guard.total = ev.total;
                                    guard.current_item = ev.item.unwrap_or_default();
                                }
                            };
                            reader.extract_all(&dir_bg, &options, Some(&cb))
                        }
                        ExtractTargetMode::Selected => {
                            let started = Instant::now();
                            let total = selected_names.len();
                            let mut total_bytes = 0u64;
                            for (idx, name) in selected_names.iter().enumerate() {
                                if let Ok(mut guard) = shared.lock() {
                                    guard.phase_label = "正在提取选中照片".to_string();
                                    guard.completed = idx;
                                    guard.total = total;
                                    guard.current_item = name.clone();
                                }
                                let dest =
                                    dir_bg.join(name.replace('/', std::path::MAIN_SEPARATOR_STR));
                                let n = reader.extract_entry_to_file(name, &dest, &options)?;
                                total_bytes += n as u64;
                            }
                            if let Ok(mut guard) = shared.lock() {
                                guard.completed = total;
                                guard.total = total;
                            }
                            Ok(imgzip_core::ExtractReport {
                                extracted_count: total,
                                total_output_bytes: total_bytes,
                                elapsed_ms: started.elapsed().as_millis() as u64,
                            })
                        }
                    }
                })
                .await;

            let _ = this.update(cx, |this, cx| {
                this.finish_progress();
                match res {
                    Ok(report) => {
                        this.push_log(
                            LogLevel::Success,
                            format!(
                                "解压完成：共 {} 张照片（{}），输出目录 {}，耗时 {:.2} s",
                                report.extracted_count,
                                format_bytes(report.total_output_bytes),
                                out_dir.display(),
                                report.elapsed_ms as f64 / 1000.0
                            ),
                        );
                    }
                    Err(err) => {
                        this.push_log(LogLevel::Error, format!("解压失败：{err}"));
                        this.show_bottom_island = true;
                        this.unread_console_error = false;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Focusable for ImgZipApp {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}
