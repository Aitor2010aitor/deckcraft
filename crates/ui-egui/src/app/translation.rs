//! Preferences › Interface language: the translation template, installing a translation file and
//! removing an installed language. What a file may contain and how it is checked is in
//! [`crate::i18n::user`]; this is the part that talks to the host (pickers, files, downloads, what
//! is kept for the next start) and remembers what the dialog says about the last try.

use super::{SlideApp, Value, json};
use crate::i18n::{self, Message, user};

/// The file name the template is offered under.
const TEMPLATE_NAME: &str = "deckcraft-translation-template.json";

/// What the last template export, import or removal did, for Preferences to show. A long list of
/// problems reads better there than in a toast that fades.
#[derive(Clone, Debug)]
pub(crate) struct TranslationReport {
    pub(crate) ok: bool,
    pub(crate) headline: Message,
    pub(crate) details: Vec<Message>,
}

fn joined(messages: &[Message]) -> String {
    messages.iter().map(Message::english).collect::<Vec<_>>().join("; ")
}

impl SlideApp {
    fn report_translation(&mut self, ok: bool, headline: Message, details: Vec<Message>) {
        self.translation_report = Some(TranslationReport { ok, headline, details });
    }

    /// Reports a failure and returns its English text, for the command's error.
    fn translation_failed(&mut self, headline: &'static str, details: Vec<Message>) -> String {
        let text = if details.is_empty() { Message::Fmt(headline, vec![]).english() } else { joined(&details) };
        self.report_translation(false, Message::Fmt(headline, vec![]), details);
        text
    }

    /// `app.downloadTranslationTemplate`: hands the template out as a file. With a `path` it is
    /// written there; otherwise the save picker asks (desktop) or the browser downloads it.
    pub(crate) fn download_translation_template(&mut self, p: &Value) -> Result<Value, String> {
        let bytes = match user::template() {
            Ok(text) => text.into_bytes(),
            Err(why) => return Err(self.translation_failed("The translation template could not be created.", vec![why])),
        };
        let path = match p.get("path").and_then(Value::as_str) {
            Some(path) if self.services.write.is_some() => Some(path.to_string()),
            _ => match self.services.pick_save.as_mut() {
                Some(pick) => match pick(TEMPLATE_NAME) {
                    Some(path) => Some(path),
                    None => return Ok(Value::Null),
                },
                None => None,
            },
        };
        let saved = match path {
            Some(path) => {
                let written = self.services.write.as_mut().map(|w| w(&path, &bytes)).unwrap_or_else(|| Err("this window can't write files".into()));
                if let Err(e) = written {
                    return Err(
                        self.translation_failed("The translation template could not be saved.", vec![Message::Fmt("{error}", vec![("error", e)])])
                    );
                }
                path
            }
            None => match self.services.download.as_mut() {
                Some(dl) => {
                    dl(TEMPLATE_NAME, &bytes);
                    TEMPLATE_NAME.to_string()
                }
                None => return Err(self.translation_failed("The translation template needs a file picker, which this window doesn't have.", vec![])),
            },
        };
        let headline = Message::Fmt("Saved the translation template: {name}", vec![("name", saved.clone())]);
        self.set_status_message(headline.clone());
        self.report_translation(true, headline, vec![]);
        Ok(json!({ "saved": saved }))
    }

    /// `app.importTranslation`: installs a translation file. `text` is the file's content, `path`
    /// a file to read; without either the picker asks (the browser's picker delivers the file
    /// later, through the inbox).
    pub(crate) fn import_translation(&mut self, p: &Value) -> Result<Value, String> {
        if let Some(text) = p.get("text").and_then(Value::as_str) {
            return self.install_translation(text.as_bytes());
        }
        let path = match p.get("path").and_then(Value::as_str) {
            Some(path) => path.to_string(),
            None => {
                if let Some(pick) = self.services.pick_open.as_mut() {
                    match pick("translation") {
                        Some(path) => path,
                        None => return Ok(Value::Null),
                    }
                } else if self.services.open_async.is_some() {
                    let id = self.begin_external_file("translation");
                    if let Some(open) = self.services.open_async.as_mut() {
                        open("translation", id);
                    }
                    return Ok(Value::Null);
                } else {
                    return Err(self.translation_failed("Importing a translation needs a file picker, which this window doesn't have.", vec![]));
                }
            }
        };
        let bytes = self.read_translation_file(&path)?;
        self.install_translation(&bytes)
    }

    /// The bytes of a translation file picked on this machine. A file larger than any translation
    /// is refused before it is read.
    fn read_translation_file(&mut self, path: &str) -> Result<Vec<u8>, String> {
        #[cfg(not(target_arch = "wasm32"))]
        if std::fs::metadata(path).is_ok_and(|m| m.len() > user::MAX_BYTES as u64) {
            let limit = (user::MAX_BYTES >> 20).to_string();
            let why = Message::Fmt("The file is too large to be a translation (limit {limit} MB).", vec![("limit", limit)]);
            return Err(self.translation_failed("The translation was not installed.", vec![why]));
        }
        let read = match self.services.read.as_ref() {
            Some(read) => read(path),
            None => std::fs::read(path).map_err(|e| e.to_string()),
        };
        read.map_err(|e| self.translation_failed("The translation file could not be read.", vec![Message::Fmt("{error}", vec![("error", e)])]))
    }

    /// Checks `bytes` and installs the language they hold, keeping it for the next start when the
    /// host can. What was wrong with a file that is refused goes to the report, readably.
    pub(crate) fn install_translation(&mut self, bytes: &[u8]) -> Result<Value, String> {
        match user::import(bytes) {
            Ok(done) => {
                let mut details = Vec::new();
                if let Some(store) = self.services.store_language.as_mut()
                    && let Err(e) = store(&done.code, Some(&done.catalog))
                {
                    details.push(Message::Fmt("It could not be kept for the next start: {error}", vec![("error", e)]));
                }
                details.extend(done.warnings.iter().cloned());
                let template = if done.replaced {
                    "Updated {name}: {translated} of {total} strings translated."
                } else {
                    "Installed {name}: {translated} of {total} strings translated."
                };
                let headline = Message::Fmt(
                    template,
                    vec![("name", done.name.clone()), ("translated", done.translated.to_string()), ("total", done.total.to_string())],
                );
                self.set_status_message(headline.clone());
                let result = json!({
                    "code": done.code, "name": done.name, "translated": done.translated, "total": done.total,
                    "replaced": done.replaced, "warnings": details.iter().map(Message::english).collect::<Vec<_>>(),
                });
                self.report_translation(true, headline, details);
                Ok(result)
            }
            Err(problems) => Err(self.translation_failed("The translation was not installed.", problems)),
        }
    }

    /// `app.removeLanguage`: removes an installed language (never a built-in one). If it is the
    /// interface language, the interface follows the system again.
    pub(crate) fn remove_language(&mut self, p: &Value) -> Result<Value, String> {
        let code = p.get("code").and_then(Value::as_str).ok_or("missing `code`")?.to_string();
        let name = i18n::Lang::from_code(&code).map(|l| l.name().to_string());
        if !user::remove(&code) {
            return Err(format!("`{code}` is not an installed language"));
        }
        if self.ui.language == code {
            self.ui.language = i18n::AUTO.to_string();
        }
        let mut details = Vec::new();
        if let Some(store) = self.services.store_language.as_mut()
            && let Err(e) = store(&code, None)
        {
            details.push(Message::Fmt("It could not be forgotten for the next start: {error}", vec![("error", e)]));
        }
        let headline = Message::Fmt("Removed {name}.", vec![("name", name.unwrap_or_else(|| code.clone()))]);
        self.set_status_message(headline.clone());
        self.report_translation(true, headline, details);
        Ok(json!({ "removed": code }))
    }
}
