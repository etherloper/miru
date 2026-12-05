//! Settings: the TMDB key field, update checks and installs, and the About details.

use crate::config::KeySource;
use crate::updates::{self, Release, Version};

use super::*;
use crate::text_edit::{self, KeyOutcome, TextEdit};

/// Which key the Metadata settings are editing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyKind {
    Tmdb,
    Mdblist,
}

/// Where an update stands.
#[derive(Clone, PartialEq, Default)]
pub(super) enum UpdateState {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading {
        release: Release,
        progress: f32,
    },
    /// Downloaded and verified; installing closes Miru, installs and starts it again.
    Ready {
        release: Release,
        installer: PathBuf,
    },
    Failed(SharedString),
    /// Downloading or starting the installer failed; the release is kept for a retry.
    DownloadFailed {
        release: Release,
        message: SharedString,
    },
}

/// `MIRU_PREVIEW_UPDATE=1`: pretend an update is available and simulate downloading it, to
/// check the update UI without a real release.
fn preview_mode() -> bool {
    std::env::var_os("MIRU_PREVIEW_UPDATE").is_some()
}

/// The pretend update offered in preview mode: the next patch version.
fn preview_release() -> UpdateState {
    let Version(major, minor, patch) = Version::current();
    UpdateState::Available(Release {
        version: Version(major, minor, patch + 1),
        notes: "Preview of the update notice.".into(),
        installer_url: String::new(),
        installer_name: "preview-setup.exe".into(),
        size: 0,
        sha256: None,
    })
}

impl LibraryView {
    // ---- TMDB key -----------------------------------------------------------------------

    /// Rebuilds the TMDB client after the key changed, then syncs so titles waiting for
    /// metadata are looked up with it.
    fn apply_tmdb_key(&mut self, cx: &mut Context<Self>) {
        let key = crate::config::tmdb_key(&self.paths, self.settings.tmdb_key.as_deref());
        self.tmdb_source = key.as_ref().map(|(_, source)| *source);
        self.tmdb = key.map(|(key, _)| Tmdb::new(&key));
        self.start_sync(cx);
        cx.notify();
    }

    fn start_key_edit(&mut self, kind: KeyKind, cx: &mut Context<Self>) {
        self.key_draft = Some((kind, TextEdit::secret()));
        self.key_focus_pending = true;
        cx.notify();
    }

    fn save_key(&mut self, cx: &mut Context<Self>) {
        let Some((kind, draft)) = self.key_draft.take() else {
            return;
        };
        let key = draft.text().trim().to_string();
        if !key.is_empty() {
            match kind {
                KeyKind::Tmdb => {
                    self.update_settings(|s| s.tmdb_key = Some(key), cx);
                    self.apply_tmdb_key(cx);
                }
                KeyKind::Mdblist => {
                    self.update_settings(|s| s.mdblist_key = Some(key), cx);
                    self.refresh_open_ratings(cx);
                }
            }
        }
        cx.notify();
    }

    fn remove_key(&mut self, kind: KeyKind, cx: &mut Context<Self>) {
        match kind {
            KeyKind::Tmdb => {
                self.update_settings(|s| s.tmdb_key = None, cx);
                self.apply_tmdb_key(cx);
            }
            KeyKind::Mdblist => self.update_settings(|s| s.mdblist_key = None, cx),
        }
    }

    pub(super) fn on_key_field_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((_, draft)) = &mut self.key_draft else {
            return;
        };
        let k = &event.keystroke;
        match k.key.as_str() {
            "enter" => {
                self.save_key(cx);
                window.focus(&self.focus, cx);
            }
            "escape" => {
                self.key_draft = None;
                window.focus(&self.focus, cx);
            }
            _ => {
                if draft.handle_key(k, cx) == KeyOutcome::Unhandled {
                    return;
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Rows for the Metadata section: the TMDB key (where it comes from, or your own).
    pub(super) fn metadata_rows(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<SettingsRow> {
        let tmdb_description = match self.tmdb_source {
            Some(KeySource::Settings) => "Using the key you added.",
            Some(KeySource::Environment) => "Using the key from your .env file.",
            None => {
                "Add a TMDB key to get posters, artwork and details. Without one, artwork comes \
                 from your folders only. Keys are free at themoviedb.org."
            }
        };
        vec![setting_row(
            "TMDB key",
            Some(tmdb_description),
            Some(self.key_control(KeyKind::Tmdb, window, cx)),
        )]
    }

    /// The edit field (while adding a key) or the Add/Change and Remove buttons.
    pub(super) fn key_control(
        &self,
        kind: KeyKind,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let has_key = match kind {
            KeyKind::Tmdb => self.settings.tmdb_key.is_some(),
            KeyKind::Mdblist => self.settings.mdblist_key.is_some(),
        };
        let editing = self.key_draft.as_ref().filter(|(k, _)| *k == kind);
        match editing {
            Some((_, draft)) => {
                let focused = self.key_focus.is_focused(window);
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(text_edit::mouse_handlers(
                        div()
                            .id(("key-field", kind as usize))
                            .track_focus(&self.key_focus)
                            .on_key_down(cx.listener(Self::on_key_field_key))
                            .w(px(240.))
                            .h(px(36.))
                            .px_3()
                            .flex()
                            .items_center()
                            .rounded(px(8.))
                            .bg(rgba(0xffffff0d))
                            .border_1()
                            .border_color(if focused {
                                rgba(0xffffff4d)
                            } else {
                                theme::glass_border()
                            })
                            .text_sm()
                            .overflow_hidden()
                            .cursor_text()
                            // Shown masked: it is a secret, even if only an API key.
                            .child(draft.element(
                                "Paste your key",
                                theme::text(),
                                theme::text_tertiary(),
                                focused,
                            )),
                        &self.key_focus,
                        |this: &mut Self| this.key_draft.as_mut().map(|(_, edit)| edit),
                        cx,
                    ))
                    .child(small_button(
                        ("key-save", kind as usize),
                        "Save",
                        false,
                        cx.listener(|this, _, window, cx| {
                            this.save_key(cx);
                            window.focus(&this.focus, cx);
                        }),
                    ))
                    .child(small_button(
                        ("key-cancel", kind as usize),
                        "Cancel",
                        false,
                        cx.listener(|this, _, _, cx| {
                            this.key_draft = None;
                            cx.notify();
                        }),
                    ))
                    .into_any_element()
            }
            None => div()
                .flex()
                .gap_2()
                .child(small_button(
                    ("key-edit", kind as usize),
                    if has_key { "Change key" } else { "Add key" },
                    false,
                    cx.listener(move |this, _, _, cx| this.start_key_edit(kind, cx)),
                ))
                .when(has_key, |d| {
                    d.child(small_button(
                        ("key-remove", kind as usize),
                        "Remove",
                        false,
                        cx.listener(move |this, _, _, cx| this.remove_key(kind, cx)),
                    ))
                })
                .into_any_element(),
        }
    }

    // ---- updates ------------------------------------------------------------------------

    /// Checks on every launch when automatic checks are on.
    pub(super) fn auto_check_for_updates(&mut self, cx: &mut Context<Self>) {
        if preview_mode() {
            self.update = preview_release();
            return;
        }
        if self.settings.auto_update && updates::UPDATE_REPO.is_some() {
            self.check_for_updates(cx);
        }
    }

    pub(super) fn check_for_updates(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = updates::UPDATE_REPO else {
            return;
        };
        if matches!(
            self.update,
            UpdateState::Checking | UpdateState::Downloading { .. }
        ) {
            return;
        }
        self.update = UpdateState::Checking;
        cx.notify();
        if preview_mode() {
            // Pretend to check, then offer the pretend update again.
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(900))
                    .await;
                this.update(cx, |view, cx| {
                    view.update = preview_release();
                    cx.notify();
                })
                .ok();
            })
            .detach();
            return;
        }
        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { updates::check(repo, Version::current()) })
                .await;
            this.update(cx, |view, cx| {
                view.update = match found {
                    Ok(Some(release)) => {
                        tracing::info!(version = %release.version, "update available");
                        UpdateState::Available(release)
                    }
                    Ok(None) => UpdateState::UpToDate,
                    Err(e) => {
                        tracing::warn!("update check failed: {e:#}");
                        UpdateState::Failed(format!("Couldn't check for updates: {e:#}").into())
                    }
                };
                view.update_settings(|s| s.update_checked_at = unix_now(), cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn download_update(&mut self, cx: &mut Context<Self>) {
        let release = match &self.update {
            UpdateState::Available(release) | UpdateState::DownloadFailed { release, .. } => {
                release.clone()
            }
            _ => return,
        };
        if preview_mode() {
            self.simulate_download(release, cx);
            return;
        }
        self.update = UpdateState::Downloading {
            release: release.clone(),
            progress: 0.,
        };
        cx.notify();
        let dir = std::env::temp_dir().join("miru-update");
        let (progress_tx, progress_rx) = async_channel::unbounded::<f32>();
        // Progress arrives from the download thread; show it as it comes.
        cx.spawn(async move |this, cx| {
            while let Ok(progress) = progress_rx.recv().await {
                let alive = this.update(cx, |view, cx| {
                    if let UpdateState::Downloading { progress: p, .. } = &mut view.update {
                        *p = progress;
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    return;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let job_release = release.clone();
            let downloaded = cx
                .background_executor()
                .spawn(async move {
                    updates::download(&job_release, &dir, |p| {
                        let _ = progress_tx.try_send(p);
                    })
                })
                .await;
            this.update(cx, |view, cx| {
                view.update = match downloaded {
                    Ok(installer) => UpdateState::Ready { release, installer },
                    Err(e) => {
                        tracing::warn!("update download failed: {e:#}");
                        UpdateState::DownloadFailed {
                            release,
                            message: format!("Download failed: {e:#}").into(),
                        }
                    }
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn install_update(&mut self, cx: &mut Context<Self>) {
        let UpdateState::Ready { installer, release } = &self.update else {
            return;
        };
        let started = if preview_mode() {
            Err(anyhow::anyhow!(
                "this is only a preview, so there is nothing to install"
            ))
        } else {
            updates::open_installer(installer)
        };
        match started {
            Ok(()) => cx.quit(),
            Err(e) => {
                self.update = UpdateState::DownloadFailed {
                    release: release.clone(),
                    message: format!("Couldn't start the installer: {e:#}").into(),
                };
                cx.notify();
            }
        }
    }

    /// Preview mode: fills the progress over a few seconds, then reports the update ready.
    fn simulate_download(&mut self, release: Release, cx: &mut Context<Self>) {
        self.update = UpdateState::Downloading {
            release: release.clone(),
            progress: 0.,
        };
        cx.notify();
        cx.spawn(async move |this, cx| {
            for step in 1..=40 {
                cx.background_executor()
                    .timer(Duration::from_millis(80))
                    .await;
                let alive = this.update(cx, |view, cx| {
                    if let UpdateState::Downloading { progress, .. } = &mut view.update {
                        *progress = step as f32 / 40.;
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    return;
                }
            }
            this.update(cx, |view, cx| {
                view.update = UpdateState::Ready {
                    release,
                    installer: PathBuf::from("preview-setup.exe"),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The About card: the app with its version, the update status, and links, in a compact
    /// layout (header, update row, auto-check, links and small print).
    pub(super) fn about_rows(&self, cx: &mut Context<Self>) -> Vec<SettingsRow> {
        let header = div()
            .flex()
            .items_center()
            .gap_4()
            .px_5()
            .py_4()
            .border_b_1()
            .border_color(theme::glass_border())
            .child(
                // The app icon: the ensō, white on black.
                div()
                    .size(px(44.))
                    .flex_shrink_0()
                    .rounded(px(11.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgba(0x000000ff))
                    .border_1()
                    .border_color(theme::glass_border())
                    .child(icon("icons/enso.svg", 26., theme::text())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .child(
                        div()
                            .flex()
                            .items_baseline()
                            .gap_2()
                            .child(
                                div()
                                    .font_family(theme::FONT_DISPLAY)
                                    .text_size(px(17.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Miru"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(theme::text_tertiary())
                                    .child(concat!("v", env!("CARGO_PKG_VERSION"))),
                            ),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme::text_secondary())
                            .child("A local media player for your movies and shows."),
                    ),
            );

        let mut rows = vec![
            SettingsRow::new("Miru version", header),
            SettingsRow::new(
                "update check for updates version",
                self.update_status_row(cx),
            ),
        ];
        if updates::UPDATE_REPO.is_some() {
            let auto = toggle(
                "update-auto",
                self.settings.auto_update,
                cx.listener(|this, _, _, cx| this.update_settings(|s| s.auto_update ^= true, cx)),
            );
            rows.push(SettingsRow::new(
                "Check automatically for updates every time Miru starts",
                compact_row(
                    "Check automatically",
                    "Every time Miru starts.",
                    Some(auto.into_any_element()),
                ),
            ));
        }
        rows.push(SettingsRow::plain(self.about_links()));
        rows
    }

    /// The update status with whatever it offers: a refresh or download icon, a progress bar
    /// while downloading, or "Restart".
    fn update_status_row(&self, cx: &mut Context<Self>) -> AnyElement {
        if updates::UPDATE_REPO.is_none() {
            return compact_row("Updates", "This build doesn't check for updates.", None)
                .into_any_element();
        }
        let current = Version::current();
        let checked = last_checked(self.settings.update_checked_at);
        let (title, detail, control): (String, String, Option<AnyElement>) = match &self.update {
            UpdateState::Idle => ("Updates".into(), checked, None),
            UpdateState::Checking => (
                "Checking for updates…".into(),
                "Asking GitHub for the latest release.".into(),
                None,
            ),
            UpdateState::UpToDate => ("You're up to date".into(), checked, None),
            UpdateState::Available(release) => (
                format!("Version {} is available", release.version),
                // Release notes are GitHub markdown (e.g. a "Full Changelog" link), which reads
                // badly as plain text.
                format!("You have {current}."),
                None,
            ),
            UpdateState::Downloading { release, progress } => (
                format!("Downloading version {}", release.version),
                format!("{}%", (progress * 100.).round()),
                Some(
                    div()
                        .w(px(140.))
                        .child(theme::progress_bar(*progress, 4.))
                        .into_any_element(),
                ),
            ),
            UpdateState::Ready { release, .. } => (
                format!("Version {} is ready", release.version),
                "Miru will close, update and reopen.".into(),
                Some(
                    theme::compact_button(
                        "update-install",
                        Some("icons/restart.svg"),
                        "Restart",
                        cx.listener(|this, _, _, cx| this.install_update(cx)),
                    )
                    .into_any_element(),
                ),
            ),
            UpdateState::Failed(message) => (
                "Couldn't check for updates".into(),
                message.to_string(),
                None,
            ),
            UpdateState::DownloadFailed { message, .. } => {
                ("The download failed".into(), message.to_string(), None)
            }
        };
        let controls = div()
            .flex()
            .items_center()
            .gap_3()
            .children(control)
            .children(self.update_icon_button(cx))
            .into_any_element();
        // A new version reads as good news: its title is green.
        let label_color = match self.update {
            UpdateState::Available(_) => theme::success(),
            _ => theme::text(),
        };
        compact_row_colored(&title, &detail, Some(controls), label_color).into_any_element()
    }

    /// Links to the project, the data folder, and the small print.
    fn about_links(&self) -> AnyElement {
        let chip = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .tab_index(0)
                .focus_visible(theme::focus_ring)
                .h(px(28.))
                .px_3()
                .flex()
                .items_center()
                .rounded_full()
                .border_1()
                .border_color(theme::glass_border())
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme::text_secondary())
                .cursor_pointer()
                .hover(|s| s.bg(theme::glass_hover()).text_color(theme::text()))
                .child(label)
        };
        let url_chip = |id: &'static str, label: &'static str, url: String| {
            chip(id, label).on_click(move |_, _, cx| cx.open_url(&url))
        };
        let data_dir = self.paths.db.parent().map(std::path::Path::to_path_buf);
        let data_label = data_dir
            .as_ref()
            .map(|d| format!("Data: {}", d.display()))
            .unwrap_or_default();
        let repo = updates::UPDATE_REPO.map(|r| format!("https://github.com/{r}"));
        div()
            .flex()
            .flex_col()
            .gap_3()
            .px_5()
            .py_4()
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .when_some(repo, |d, repo| {
                        d.child(url_chip("about-github", "GitHub", repo.clone()))
                            .child(url_chip(
                                "about-releases",
                                "Release notes",
                                format!("{repo}/releases"),
                            ))
                            .child(url_chip(
                                "about-issues",
                                "Report a problem",
                                format!("{repo}/issues"),
                            ))
                    })
                    .child(
                        chip("about-data", "Open data folder").on_click(move |_, _, cx| {
                            if let Some(dir) = &data_dir {
                                cx.reveal_path(dir);
                            }
                        }),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .text_xs()
                    .text_color(theme::text_tertiary())
                    .child("GPL-3.0 License · © 2026 etherloper")
                    .child(data_label)
                    // TMDB requires apps using its API to say so.
                    .child(
                        "Posters, artwork and details come from TMDB. This product uses the TMDB \
                         API but is not endorsed or certified by TMDB.",
                    ),
            )
            .into_any_element()
    }

    /// The borderless icon beside the update status: refresh to check for a new version, or a
    /// download arrow once one is available (or its download failed). None while busy.
    fn update_icon_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (icon_path, tooltip): (&'static str, SharedString) = match &self.update {
            UpdateState::Idle | UpdateState::UpToDate | UpdateState::Failed(_) => {
                ("icons/refresh.svg", "Check for updates".into())
            }
            UpdateState::Available(release) => (
                "icons/download.svg",
                format!("Download version {}", release.version).into(),
            ),
            UpdateState::DownloadFailed { .. } => ("icons/download.svg", "Try again".into()),
            UpdateState::Checking | UpdateState::Downloading { .. } | UpdateState::Ready { .. } => {
                return None;
            }
        };
        let download = icon_path == "icons/download.svg";
        // Green when there is something to download, so it reads as good news.
        let (rest, hover) = if download {
            (theme::success(), theme::success_hover())
        } else {
            (theme::text_secondary(), theme::text())
        };
        Some(
            theme::colored_icon_button(
                "update-icon",
                icon_path,
                34.,
                true,
                rest,
                hover,
                cx.listener(move |this, _, _, cx| {
                    if download {
                        this.download_update(cx);
                    } else {
                        this.check_for_updates(cx);
                    }
                }),
            )
            .tooltip(theme::text_tooltip_owned(tooltip))
            .into_any_element(),
        )
    }
}

/// "Last checked 3 hours ago." from a unix time (0 = never).
fn last_checked(at: i64) -> String {
    if at <= 0 {
        return "Not checked yet.".into();
    }
    let secs = (unix_now() - at).max(0);
    let ago = match secs {
        0..60 => "just now".to_string(),
        60..3600 => plural(secs / 60, "minute"),
        3600..86_400 => plural(secs / 3600, "hour"),
        _ => plural(secs / 86_400, "day"),
    };
    format!("Last checked {ago}.")
}

fn plural(n: i64, unit: &str) -> String {
    if n == 1 {
        format!("1 {unit} ago")
    } else {
        format!("{n} {unit}s ago")
    }
}

/// A tighter settings row: label and one line of detail, with an optional control.
fn compact_row(label: &str, detail: &str, control: Option<AnyElement>) -> impl IntoElement {
    compact_row_colored(label, detail, control, theme::text())
}

/// [`compact_row`] with the label in `label_color`.
fn compact_row_colored(
    label: &str,
    detail: &str,
    control: Option<AnyElement>,
    label_color: gpui::Rgba,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_6()
        .px_5()
        .py_3()
        .border_b_1()
        .border_color(theme::glass_border())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(label_color)
                        .child(label.to_string()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::text_secondary())
                        .child(detail.to_string()),
                ),
        )
        .children(control)
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl LibraryView {
    /// The sidebar's update control, which runs the whole update in place. Collapsed, it is a
    /// round download button with a violet dot; expanded, a small card that also says what is
    /// happening. Clicking downloads, a ring fills with the progress, then a restart icon
    /// installs. A failed download offers a retry. `None` when no update is waiting.
    pub(super) fn update_button(
        &self,
        collapsed: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (title, detail, action): (String, String, Option<UpdateAction>) = match &self.update {
            UpdateState::Available(release) => (
                "Update available".into(),
                format!("Version {} · click to download", release.version),
                Some(UpdateAction::Download),
            ),
            UpdateState::Downloading { progress, .. } => (
                format!("Downloading {}%", (progress * 100.).round()),
                String::new(),
                None,
            ),
            UpdateState::Ready { release, .. } => (
                "Restart to update".into(),
                format!("Version {} is ready", release.version),
                Some(UpdateAction::Install),
            ),
            UpdateState::DownloadFailed { .. } => (
                "Update failed".into(),
                "Click to try again".into(),
                Some(UpdateAction::Download),
            ),
            _ => return None,
        };
        let progress = match &self.update {
            UpdateState::Downloading { progress, .. } => Some(self.glide_fill(*progress, window)),
            _ => None,
        };
        let ready = matches!(self.update, UpdateState::Ready { .. });
        let failed = matches!(self.update, UpdateState::DownloadFailed { .. });
        let badge = update_badge(if collapsed { 40. } else { 32. }, progress, ready, failed);
        let tooltip: SharedString = match &self.update {
            UpdateState::DownloadFailed { message, .. } => message.clone(),
            _ if detail.is_empty() => title.clone().into(),
            _ => format!("{title} · {detail}").into(),
        };

        // Hovering anywhere on the control lights up its badge.
        let control = if collapsed {
            div()
                .id("nav-update")
                .group(UPDATE_GROUP)
                .tab_index(0)
                .focus_visible(theme::focus_ring)
                .mb_2()
                .flex()
                .justify_center()
                .child(badge)
        } else {
            div()
                .id("nav-update")
                .group(UPDATE_GROUP)
                .tab_index(0)
                .focus_visible(theme::focus_ring)
                .mx_3()
                .mb_2()
                // Lines the badge up with the navigation icons above it.
                .px(px(5.))
                .py_1()
                .flex()
                .items_center()
                .gap_3()
                .child(badge)
                // One line; the details are in the tooltip.
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .child(title),
                )
                .tooltip(theme::text_tooltip_owned(tooltip.clone()))
        };
        let control = self.side_tip(collapsed, control, "nav-update", tooltip, cx);
        let control =
            match action {
                Some(action) => control.cursor_pointer().on_click(cx.listener(
                    move |this, _, _, cx| match action {
                        UpdateAction::Download => this.download_update(cx),
                        UpdateAction::Install => this.install_update(cx),
                    },
                )),
                None => control,
            };
        Some(control.into_any_element())
    }
}

/// The round part of the update control: a download (or, when ready, restart) arrow with a
/// violet dot; while downloading, a ring filling around it instead.
const UPDATE_GROUP: &str = "update-control";

fn update_badge(size: f32, progress: Option<f32>, ready: bool, failed: bool) -> impl IntoElement {
    let icon_size = size * 0.5;
    // Just the icon, no background: it brightens on hover. A waiting download is green; a
    // restart once it is ready gets a violet dot on its corner, and a retry a red one.
    let path = if ready {
        "icons/restart.svg"
    } else if failed {
        "icons/refresh.svg"
    } else {
        "icons/download.svg"
    };
    // A download waiting is good news, in the same green as in Settings.
    let download = progress.is_none() && !ready && !failed;
    let (rest, hover) = if progress.is_some() {
        (theme::text_secondary(), theme::text_secondary())
    } else if download {
        (theme::success(), theme::success_hover())
    } else {
        (rgba(0xd8d8deff), theme::text())
    };
    let glyph = svg()
        .path(path)
        .size(px(icon_size))
        .text_color(rest)
        .group_hover(UPDATE_GROUP, move |s| s.text_color(hover));
    // The green download needs no dot; restart and retry keep theirs.
    let dot = (progress.is_none() && !download).then(|| {
        div()
            .absolute()
            .top(px(-3.))
            .right(px(-4.))
            .size(px(9.))
            .rounded_full()
            .border_2()
            .border_color(theme::bg())
            .bg(if failed {
                theme::danger()
            } else {
                theme::accent()
            })
    });
    let ring = progress.map(|p| {
        gpui::canvas(
            |_, _, _| {},
            move |bounds, _, window, _| {
                let radius = f32::from(bounds.size.width) / 2. - 1.5;
                let center = bounds.center();
                if let Some(track) = arc(center, radius, 1.) {
                    window.paint_path(track, rgba(0xffffff26));
                }
                if let Some(done) = arc(center, radius, p.clamp(0., 1.)) {
                    window.paint_path(done, theme::text());
                }
            },
        )
        .absolute()
        .inset_0()
    });
    div()
        .relative()
        .size(px(size))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .children(ring)
        .child(
            div()
                .relative()
                .size(px(icon_size))
                .child(glyph)
                .children(dot),
        )
        .into_any_element()
}

/// A clockwise arc from the top of a circle, covering `fraction` of it, as a stroked path.
fn arc(
    center: gpui::Point<gpui::Pixels>,
    radius: f32,
    fraction: f32,
) -> Option<gpui::Path<gpui::Pixels>> {
    if fraction <= 0.001 {
        return None;
    }
    let steps = ((fraction * 72.).ceil() as usize).max(2);
    let mut path = gpui::PathBuilder::stroke(px(2.5));
    for i in 0..=steps {
        let angle = -std::f32::consts::FRAC_PI_2
            + std::f32::consts::TAU * fraction * i as f32 / steps as f32;
        let point = gpui::point(
            center.x + px(radius * angle.cos()),
            center.y + px(radius * angle.sin()),
        );
        if i == 0 {
            path.move_to(point);
        } else {
            path.line_to(point);
        }
    }
    path.build().ok()
}

impl LibraryView {
    /// Download progress as drawn: it eases toward the real value every frame, so the fill
    /// glides instead of jumping each time a chunk arrives.
    fn glide_fill(&self, target: f32, window: &mut Window) -> f32 {
        let (shown, at) = self.update_fill.get();
        let dt = at.elapsed().as_secs_f32().min(0.1);
        let next = if target < shown {
            target // a new download starting over
        } else {
            shown + (target - shown) * (1. - (-dt / FILL_EASE_SECS).exp())
        };
        self.update_fill.set((next, Instant::now()));
        if (target - next).abs() > 0.001 {
            window.request_animation_frame();
        }
        next
    }
}

/// Time constant of the download fill's easing (seconds).
const FILL_EASE_SECS: f32 = 0.15;

#[derive(Clone, Copy)]
enum UpdateAction {
    Download,
    Install,
}
