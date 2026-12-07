use super::{Downloads, running};
use super::page::download_art;
use egui::{Ui, vec2};
use extensions::Ctx;
use i18n::t;
use model::DownloadStatus;
use ui::{Theme, icons, widgets as w};

impl Downloads {
    pub(super) fn active(&mut self, ui: &mut Ui, t: &Theme, ctx: &mut Ctx) {
        let running: Vec<_> = running(ctx.state).cloned().collect();
        if !running.is_empty() || !ctx.state.download_queue.is_empty() {
            w::section(ui, t, t!("Downloading"), None);
        }
        for download in &running {
            ui.push_id(download.app_id, |ui| self.active_card(ui, t, ctx, download));
            ui.add_space(8.0);
        }
        self.queued(ui, t, ctx, &running);
        finished_downloads(ui, t, ctx);
        ui.add_space(20.0);
    }

    fn active_card(&self, ui: &mut Ui, t: &Theme, ctx: &Ctx, download: &DownloadStatus) {
        w::card(t).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let columns = w::ReflowColumns::new(ui, "download layout", ui.spacing().item_spacing.x, 0.0);
            columns.show(ui, |ui, column| match column {
                w::Column::Main { width } => self.transfer_body(ui, t, ctx, download, width),
                w::Column::Side => {
                    ui.horizontal(|ui| transfer_buttons(ui, t, ctx, download));
                }
            });
        });
    }

    fn transfer_body(&self, ui: &mut Ui, t: &Theme, ctx: &Ctx, download: &DownloadStatus, width: f32) {
        ui.set_max_width(width);
        ui.horizontal_wrapped(|ui| {
            download_art(ui, t, download.app_id, vec2(184.0, 86.0));
            w::flow_group(ui, "download progress", |ui| self.transfer_status(ui, t, ctx, download));
        });
    }

    fn transfer_status(&self, ui: &mut Ui, t: &Theme, ctx: &Ctx, download: &DownloadStatus) {
        let name = ctx.state.app_name(download.app_id).unwrap_or_default();
        ui.label(w::text_bold(name, 17.0, t.text));
        ui.label(w::text_semibold(i18n::tr_dyn(download.activity()), 13.5, t.accent));
        let (_, bar) = ui.allocate_space(vec2(0.0, 6.0));
        ui.label(w::text(self.transfer_line(download), 12.5, t.text_dim));
        download_notes(ui, t, download);
        w::paint_progress(ui, t, download.fraction(), bar.with_max_x(ui.min_rect().right()));
    }

    fn transfer_line(&self, download: &DownloadStatus) -> String {
        // Updates show their transfer size. Verification shows the size of the files checked.
        let (done, total) = download.shown();
        if download.verifying() {
            return format!("{} / {}   ·   {}%", ui::bytes(done), ui::bytes(total), (download.fraction() * 100.0) as u32);
        }
        let left = download.download_total.saturating_sub(download.downloaded);
        let eta = if download.speed > 0 && !download.paused { ui::playtime(left / download.speed / 60 + 1) } else { "—".into() };
        format!(
            "{} / {}   ·   {}   ·   {}   ·   {}",
            ui::bytes(done),
            ui::bytes(total),
            t!("network {rate}", rate = self.rate(download.speed)),
            t!("disk {rate}", rate = format!("{}/s", ui::bytes(download.disk_speed))),
            t!("{time} left", time = eta),
        )
    }
}

fn transfer_buttons(ui: &mut Ui, t: &Theme, ctx: &Ctx, download: &DownloadStatus) {
    let app_id = download.app_id;
    let verifying = download.verifying();
    if w::icon_button(ui, t, icons::X, t!("Cancel"), false, 0).clicked() {
        ctx.send(if verifying { client::Command::CancelVerify { app_id } } else { client::Command::CancelDownload { app_id } });
    }
    if verifying {
        return;
    }
    let (icon, label, command) = if download.paused {
        (icons::PLAY, t!("Resume"), client::Command::ResumeDownload { app_id })
    } else {
        ("\u{E39E}", t!("Pause"), client::Command::PauseDownload { app_id })
    };
    if w::icon_button(ui, t, icon, label, false, 0).clicked() {
        ctx.send(command);
    }
}

fn finished_downloads(ui: &mut Ui, t: &Theme, ctx: &Ctx) {
    let finished: Vec<_> = ctx.state.downloads.values()
        .filter(|status| matches!(status.phase, model::DownloadPhase::Done | model::DownloadPhase::Failed))
        .collect();
    if finished.is_empty() {
        return;
    }
    ui.add_space(12.0);
    w::section(ui, t, t!("Finished this session"), None);
    for download in finished {
        finished_download_row(ui, t, ctx, download);
    }
}

fn finished_download_row(ui: &mut Ui, t: &Theme, ctx: &Ctx, download: &DownloadStatus) {
    let name = ctx.state.app_name(download.app_id).unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        let (icon, color) = if download.error.is_some() { (icons::WARNING, t.danger) } else { (icons::CHECK, t.play) };
        ui.label(w::text(icon, 16.0, color));
        ui.label(w::text_medium(name, 14.0, t.text));
        if let Some(error) = &download.error {
            ui.label(w::text(i18n::tr_dyn(error), 12.5, t.danger));
        } else {
            // What came over the network (an update's own size).
            let size = if download.download_total > 0 { download.download_total } else { download.disk_total };
            ui.label(w::text(ui::bytes(size), 12.5, t.text_faint));
        }
    });
    download_notes(ui, t, download);
}

/// Things that didn't stop the download but are worth knowing, like a part
/// the account's license doesn't include (Steam skips those too).
fn download_notes(ui: &mut Ui, t: &Theme, d: &DownloadStatus) {
    if d.notes.is_empty() {
        return;
    }
    let text = if d.notes.len() == 1 {
        t!("1 part of this game was skipped: {why}", why = d.notes[0])
    } else {
        t!("{n} parts of this game were skipped (your license doesn't include them)", n = d.notes.len())
    };
    ui.label(w::text(format!("{}  {text}", icons::INFO), 12.0, t.text_faint)).on_hover_text(d.notes.join("\n"));
}
