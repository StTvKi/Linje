use super::*;
use crate::locale::pick as tr;
use windows::{
    Win32::{Globalization::*, System::Com::*},
    core::{HSTRING, PWSTR},
};

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}
pub(super) struct NativeReview {
    checker: ISpellChecker,
    source: String,
    _apartment: Apartment,
}

impl NativeReview {
    pub(super) fn check(
        proofing: String,
        source: &str,
        language: ProofingLanguage,
        ignored: &HashSet<String>,
    ) -> Result<(Self, Vec<Match>), &'static str> {
        let unavailable = tr(
            "Windows spelling is unavailable.",
            "Stavekontroll er utilgjengelig i Windows.",
        );
        // Bind the checker to this UI thread. Drop COM objects before releasing the apartment.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED)
                .ok()
                .map_err(|_| unavailable)?;
            let apartment = Apartment;
            let factory: ISpellCheckerFactory =
                CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)
                    .map_err(|_| unavailable)?;
            let mut locale = [0u16; 85];
            let n = GetUserDefaultLocaleName(&mut locale);
            let system = String::from_utf16_lossy(&locale[..(n as usize).saturating_sub(1)]);
            let languages = match language {
                ProofingLanguage::Automatic => vec![system.as_str()],
                ProofingLanguage::Norwegian => vec!["nb-NO", "no-NO"],
                ProofingLanguage::English => vec!["en-US", "en-GB"],
            };
            let checker = languages
                .into_iter()
                .find_map(|tag| factory.CreateSpellChecker(&HSTRING::from(tag)).ok())
                .ok_or(tr(
                    "Install the spelling dictionary for this language in Windows Settings.",
                    "Installer ordlisten for dette språket i Windows-innstillingene.",
                ))?;
            let index = writing::utf16_index(source);
            let mut matches = Vec::new();
            let mut offset = 0;
            for paragraph in proofing.split_inclusive('\n') {
                if !paragraph.trim().is_empty() {
                    let errors = checker
                        .Check(&HSTRING::from(paragraph.replace('\0', " ")))
                        .map_err(|_| unavailable)?;
                    loop {
                        let mut error = None;
                        errors.Next(&mut error).ok().map_err(|_| unavailable)?;
                        let Some(error) = error else {
                            break;
                        };
                        let start = error.StartIndex().map_err(|_| unavailable)? as usize;
                        let len = error.Length().map_err(|_| unavailable)? as usize;
                        if let Some(found) = writing::from_utf16(&index, offset + start, len)
                            && !ignored.contains(&source[found.bytes.clone()].to_lowercase())
                        {
                            matches.push(found);
                        }
                    }
                }
                offset += paragraph.encode_utf16().count();
            }
            Ok((
                Self {
                    checker,
                    source: source.to_owned(),
                    _apartment: apartment,
                },
                matches,
            ))
        }
    }
    pub(super) fn suggestions(&self, found: &Match) -> Vec<String> {
        let mut results = Vec::new();
        unsafe {
            if let Ok(words) = self
                .checker
                .Suggest(&HSTRING::from(&self.source[found.bytes.clone()]))
            {
                for _ in 0..5 {
                    let mut item = [PWSTR::null()];
                    let mut fetched = 0;
                    if words.Next(&mut item, Some(&mut fetched)).is_err() || fetched == 0 {
                        break;
                    }
                    if let Ok(word) = item[0].to_string() {
                        results.push(word);
                    }
                    CoTaskMemFree(Some(item[0].0.cast()));
                }
            }
        }
        results
    }
}
