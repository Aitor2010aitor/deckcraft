use super::{Dialog, SlideApp, Value, json, theme};

/// What the Preferences dialog can change, as it was when the dialog opened.
pub(super) fn preferences_snapshot(app: &SlideApp) -> Value {
    json!({
        "dark": app.ui.brightness == theme::Brightness::Dark,
        "uiScale": app.ui.ui_scale,
        "language": app.ui.language,
        "prefs": serde_json::to_value(&app.session.prefs).unwrap_or(Value::Null),
    })
}

/// Puts back the settings the Preferences dialog opened with (Cancel, Esc, the close button).
pub(super) fn restore_preferences(app: &mut SlideApp, d: &Dialog) {
    let Some(before) = d.params.get("before") else { return };
    if let Some(dark) = before.get("dark").and_then(Value::as_bool)
        && dark != (app.ui.brightness == theme::Brightness::Dark)
    {
        let _ = app.run("view.dark", json!({ "on": dark }));
    }
    if let Some(scale) = before.get("uiScale").and_then(Value::as_f64) {
        app.ui.ui_scale = scale as f32;
    }
    // Written back as it was: `app.language` refuses a code this build doesn't offer, which the
    // setting keeps (`UiState::sanitized`).
    if let Some(language) = before.get("language").and_then(Value::as_str) {
        app.ui.language = language.to_string();
    }
    if let Some(prefs) = before.get("prefs").and_then(|p| serde_json::from_value(p.clone()).ok()) {
        app.session.prefs = prefs;
    }
}

/// Preferences › Interface language: follow the system, or one of the languages this build has
/// catalogs for, each named in itself. It applies at once, like the other controls here.
pub(super) fn language_row(app: &mut SlideApp, ui: &mut egui::Ui) {
    let auto = crate::i18n::AUTO;
    // A saved code this build doesn't offer follows the system, so it shows as System language.
    let name = |code: &str| crate::i18n::Lang::from_code(code).map_or_else(|| tl!("System language").to_string(), |l| l.name().to_string());
    let mut chosen = app.ui.language.clone();
    ui.horizontal(|ui| {
        ui.label(tl!("Interface language:"));
        let combo = craft_ui::ComboBox::from_id_salt("preferences.language").selected_text(name(&chosen)).width(160.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut chosen, auto.to_string(), name(auto));
            for lang in crate::i18n::Lang::all() {
                ui.selectable_value(&mut chosen, lang.code().to_string(), lang.name());
            }
        });
        combo.response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, tl!("Interface language")));
    });
    if chosen != app.ui.language {
        let _ = app.run("app.language", json!({ "language": chosen }));
    }
}

/// Preferences › Interface language, below the selector: the translation template, installing a
/// translation file, removing an installed language, and what the last of these did. A language
/// installed from a file is named in itself, like the built-in ones, and says how much of it is
/// translated.
pub(super) fn translation_row(app: &mut SlideApp, ui: &mut egui::Ui) {
    use crate::i18n::{Lang, Message, user};
    let current = Lang::from_pref(&app.ui.language).code();
    let installed = user::is_installed(current);
    ui.horizontal_wrapped(|ui| {
        if ui.button(tl!("Download translation template")).clicked() {
            let _ = app.run("app.downloadTranslationTemplate", json!({}));
        }
        if ui.button(tl!("Import translation")).clicked() {
            let _ = app.run("app.importTranslation", json!({}));
        }
        if installed && ui.button(tl!("Remove this language")).clicked() {
            let _ = app.run("app.removeLanguage", json!({ "code": current }));
        }
    });
    if installed && let Some((translated, total)) = user::coverage(current) {
        let line = Message::Fmt(
            "{translated} of {total} strings are translated; the rest show in English.",
            vec![("translated", translated.to_string()), ("total", total.to_string())],
        );
        ui.label(egui::RichText::new(line.shown()).small());
    }
    if let Some(report) = app.translation_report.clone() {
        let headline = egui::RichText::new(report.headline.shown());
        ui.label(if report.ok { headline } else { headline.color(ui.visuals().error_fg_color) });
        if !report.details.is_empty() {
            egui::ScrollArea::vertical().id_salt("preferences.translation.report").max_height(120.0).show(ui, |ui| {
                for detail in &report.details {
                    ui.label(egui::RichText::new(detail.shown()).small());
                }
            });
        }
    }
}
