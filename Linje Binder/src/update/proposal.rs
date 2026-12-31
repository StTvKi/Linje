//! Build a proposed document in memory, then reopen the result to verify approval.
use super::*;
use crate::locale::{pick as tr, tr_format};

impl Changes {
    pub fn has_match(&self, text: &str) -> bool {
        !self.find.is_empty()
            && (text.contains(&self.find)
                || self.ignore_case && !crate::search::matches(text, &self.find).is_empty())
    }

    pub fn match_count(&self, text: &str) -> usize {
        if self.find.is_empty() {
            0
        } else if self.ignore_case {
            crate::search::matches(text, &self.find).len()
        } else {
            text.matches(&self.find).count()
        }
    }

    fn replace_matches(&self, body: &mut String, details: &mut Vec<String>) {
        if self.find.is_empty() {
            return;
        }
        let ranges: Vec<_> = if self.ignore_case {
            crate::search::matches(body, &self.find)
                .into_iter()
                .map(|m| m.bytes)
                .collect()
        } else {
            body.match_indices(&self.find)
                .map(|(at, s)| at..at + s.len())
                .collect()
        };
        let Some(first) = ranges.first() else { return };
        let line = body[..first.start].rfind('\n').map_or(0, |i| i + 1);
        let mut result = String::with_capacity(body.len());
        let mut offset = 0;
        for range in &ranges {
            result.push_str(&body[offset..range.start]);
            result.push_str(&self.replacement);
            offset = range.end;
        }
        result.push_str(&body[offset..]);
        if *body == result {
            return;
        }
        details.push(format!(
            "{} × “{}” → “{}”",
            ranges.len(),
            self.find,
            self.replacement
        ));
        let sample = result[line..].lines().next().unwrap_or_default();
        details.push(tr_format!("Example · {sample}", "Eksempel · {sample}"));
        *body = result;
    }

    pub(super) fn propose_version(
        &self,
        source: &Source,
        pending_label: bool,
    ) -> io::Result<Option<Proposal>> {
        let original = source.read()?;
        source.verify_project()?;
        let mut doc = Document::from_markdown(&original);
        let mut stored = Properties::read(&doc)?;
        stored.heading = title(&doc, &source.path);
        let original_settings = doc.settings.clone();
        let mut before = source.resolve(&mut doc)?;
        // A shared approval action only applies to controlled files.
        if !self.managed(&before)
            && (self.status.is_some()
                || self.renew.is_some()
                || self.approval_date.is_some()
                || self.approved_by.is_some())
        {
            let mut local = self.shared();
            local.status = None;
            local.renew = None;
            local.approval_date = None;
            local.approved_by = None;
            if self.status.is_some() && local == Self::default() {
                return Ok(None);
            }
            return local.propose_version(source, false);
        }
        self.validate()?;
        let was_changed = before.changed(&doc, source);
        let mut details = vec![];

        self.follow_project(source, &mut doc, &mut before, &mut details)?;
        let mut body = doc.text.clone();
        if self.project_update {
            // A terminology or exception review must not sync unrelated documents.
            crate::terms::apply(&mut body, &self.terms, &mut details);
            if !self.sync_all
                && details.is_empty()
                && !(self.table == Table::Insert
                    && before.show_control.is_none()
                    && before.existing_labels.is_none())
                && !(self.log == Table::Insert
                    && before.show_log.is_none()
                    && !before.log_visible())
                && !(self.project_labels
                    && (before.existing_labels.is_some()
                        || before.log_rows.is_some()
                        || before.hidden_control.is_some()))
                && !(self.author.is_some() && !before.author.is_empty())
            {
                return Ok(None);
            }
        }
        let mut fields = before.clone();
        let rules = source.project.as_ref().map(|p| &p.rules);
        if let Some(choice) = self.document_control {
            fields.document_control = match choice {
                Setting::Inherit => None,
                Setting::Value(on) => Some(on),
            };
        }
        if fields.document_control != stored.document_control
            || fields.managed() != stored.managed()
        {
            let mode = match fields.document_control {
                None if self.document_control == Some(Setting::Inherit) => {
                    tr("Follow project", "Følg prosjektet")
                }
                _ if fields.managed() => tr("On", "På"),
                _ => tr("Off", "Av"),
            };
            details.push(tr_format!(
                "Document control · {mode}",
                "Dokumentstyring · {mode}"
            ));
        }
        if let Some(choice) = self.document_language {
            fields.override_language = matches!(choice, Setting::Value(_));
            fields.document_language = match choice {
                Setting::Inherit => rules
                    .and_then(|r| r.document_language)
                    .or(stored.document_language),
                Setting::Value(v) => Some(v),
            };
        }
        if let Some(choice) = self.date_format {
            fields.override_dates = matches!(choice, Setting::Value(_));
            fields.date_format = match choice {
                Setting::Inherit => rules.and_then(|r| r.date_format).or(stored.date_format),
                Setting::Value(v) => Some(v),
            };
        }
        if (fields.document_language, fields.override_language)
            != (stored.document_language, stored.override_language)
        {
            let value = fields
                .document_language
                .map_or(tr("As in file", "Som i filen"), |l| l.label());
            details.push(tr_format!(
                "Document language · {value}",
                "Dokumentspråk · {value}"
            ));
        }
        if (fields.date_format, fields.override_dates)
            != (stored.date_format, stored.override_dates)
        {
            let value = fields
                .date_format
                .map_or(tr("As in file", "Som i filen"), |f| f.label());
            details.push(tr_format!(
                "Document dates · {value}",
                "Datoformat i dokumentet · {value}"
            ));
        }

        self.record_layout(
            source,
            &original_settings,
            &doc.settings,
            stored.project != before.project,
            &mut fields,
            &mut details,
        );
        self.apply_properties(source, &mut fields, &mut details);
        self.replace_matches(&mut body, &mut details);
        if !self.project_update {
            crate::terms::apply(&mut body, &self.terms, &mut details);
        }
        if body != doc.text {
            let mut from_body = before.clone();
            control::read(&body, &mut from_body)?;
            // Changing adjacent prose may alter whether a log is the final block.
            // Protect its actual cells independently of the derived position.
            from_body.log_first = before.log_first;
            from_body.log_last = before.log_last;
            if from_body != before {
                return Err(io::Error::other(tr(
                    "The match changes document control or the change log. Edit those fields separately.",
                    "Treffet endrer dokumentstyring eller endringslogg. Rediger feltene separat.",
                )));
            }
            fields.heading = crate::library::title_from_body(&doc, &source.path, &body);
        }

        if fields.managed() {
            self.apply_status(
                &before,
                &mut fields,
                was_changed,
                pending_label,
                &mut details,
            );
        }
        if stored.status_names != fields.status_names {
            details.push(tr("Apply project status names", "Bruk prosjektets statusnavn").into());
        }
        control::update(
            &mut body,
            &mut fields,
            &before,
            source.project.as_deref(),
            self,
            &mut details,
        )?;
        // New control tables may establish the printed status vocabulary.
        // Expand linked margins only once the final document fields are known.
        let mut settings = doc.settings.clone();
        self.layout(&mut settings, &before, &mut fields, &mut details)?;
        if let Some(choice) = &self.cover {
            let previous = settings.title_page.clone();
            let title = &mut settings.title_page;
            title.enabled = !matches!(choice, CoverChange::Off);
            let label = match choice {
                CoverChange::Pdf(link) => {
                    let mut link = link.clone();
                    link.rebase(None, Some(&source.path))?;
                    let name = link.path.clone();
                    title.pdf = Some(link);
                    name
                }
                CoverChange::Generated => {
                    title.pdf = None;
                    if title.title.trim().is_empty()
                        && title.subtitle.trim().is_empty()
                        && title.details.trim().is_empty()
                    {
                        title.title = fields.display_title().to_owned();
                    }
                    tr("Generated", "Generert").to_owned()
                }
                CoverChange::Off => tr("Off", "Av").to_owned(),
            };
            if *title != previous {
                details.push(tr_format!("Cover · {label}", "Forside · {label}"));
            }
        }
        if self.cover.is_some()
            || self.status == Some(Stage::Approved)
            || settings.layout.paper != original_settings.layout.paper
            || settings.layout.landscape != original_settings.layout.landscape
        {
            for pdf in settings.active_covers(&body) {
                pdf.validate(Some(&source.path), &settings.layout)?;
            }
        }
        let mut text =
            Document::settings_update(&original, |s| *s = settings.clone())?.unwrap_or(original);
        if body != doc.text {
            text = replace_body(&text, &doc.text, &body, &settings)?;
        }
        // An approval can be the only edit, including after a table update.
        if details.is_empty() && !(self.renew.is_some() && was_changed) {
            return Ok(None);
        }
        stored.heading.clone_from(&fields.heading);
        stored.project_footer = fields.project_footer;
        if fields != stored {
            text = Document::with_metadata_field(&text, "studio", serde_json::to_value(&fields)?)?;
        }
        let mut approval = Approval::Unchanged;
        if fields.managed() && fields.status == Stage::Approved {
            // Use exactly the same table values, normalized dates and project
            // settings as the library will see when reopening this Markdown.
            let mut final_doc = Document::from_markdown(&text);
            let resolved = source.resolve(&mut final_doc)?;
            let needs_approval = resolved.changed(&final_doc, source);
            if self.status == Some(Stage::Approved) {
                let hash = resolved.approval_digest(&final_doc, source)?;
                if source
                    .reviewed_approval
                    .as_ref()
                    .is_some_and(|old| old != &hash)
                {
                    return Err(file_io::changed());
                }
                if hash.starts_with("v5:") {
                    details.push(
                        tr(
                            "Approval includes linked images",
                            "Godkjenningen omfatter tilknyttede bilder",
                        )
                        .into(),
                    );
                }
                fields.approved_hash = Some(hash);
                text =
                    Document::with_metadata_field(&text, "studio", serde_json::to_value(&fields)?)?;
                let mut reopened = Document::from_markdown(&text);
                let saved = source.resolve(&mut reopened)?;
                if saved.changed(&reopened, source) || saved.status != Stage::Approved {
                    return Err(io::Error::other(tr(
                        "Could not verify approval. No changes were saved.",
                        "Kunne ikke bekrefte godkjenningen. Ingen endringer ble lagret.",
                    )));
                }
                if !was_changed && before.status == Stage::Approved {
                    details.push(tr("Approve this version", "Godkjenn denne versjonen").into());
                }
                approval = Approval::Granted;
            } else if needs_approval {
                // Resolve the date before laying out the approved table. Only
                // affected approvals get renewed, even in a mixed batch.
                if let Some((day, name)) = &self.renew {
                    let mut renew = self.shared();
                    renew.renew = None;
                    renew.status = Some(Stage::Approved);
                    renew.approval_date = Some(day.clone());
                    renew.approved_by = Some(name.clone());
                    return renew.propose_version(source, false);
                }
                // A body or layout edit can invalidate approval only after layout.
                // Rebuild once without the stale approval, even without a status row.
                if fields.approved_hash.is_some() {
                    return self.propose_version(source, true);
                }
                details.push(
                    tr(
                        "This version needs a new approval.",
                        "Versjonen krever ny godkjenning.",
                    )
                    .into(),
                );
                approval = Approval::Needed;
            }
        }
        fs::OpenOptions::new().write(true).open(&source.path)?;
        Ok(Some(Proposal {
            reviewed_approval: fields
                .approved_hash
                .filter(|h| approval == Approval::Granted && h.starts_with("v5:")),
            text,
            details,
            approval,
        }))
    }

    fn follow_project(
        &self,
        source: &Source,
        doc: &mut Document,
        before: &mut Properties,
        details: &mut Vec<String>,
    ) -> io::Result<()> {
        if let Some(project) = &source.project
            && (self.follow_layout
                || self.reset_layout.contains(&true)
                || self.follow_header
                || self.follow_footer)
        {
            let overrides = before
                .layout_overrides
                .iter_mut()
                .chain([&mut before.custom_contents_depth]);
            for ((flag, reset), name) in overrides.zip(self.reset_layout).zip([
                tr("style & spacing", "stil og avstand"),
                tr("paper", "papir"),
                tr("orientation", "retning"),
                tr("heading numbers", "overskriftsnummerering"),
                tr("contents", "innholdsfortegnelse"),
                tr("contents depth", "overskriftsnivå i innholdsfortegnelsen"),
            ]) {
                if *flag && (self.follow_layout || reset) {
                    *flag = false;
                    details.push(tr_format!("Use project {name}", "Bruk prosjektets {name}"));
                }
            }
            if self.follow_header && before.custom_header {
                before.custom_header = false;
                if project.rules.header.is_none() && project.values.on_pages {
                    doc.settings.header = MarginFields::default();
                    before.header_template = None;
                }
                details.push(tr("Use project header", "Bruk prosjektets topptekst").into());
            }
            if self.follow_footer && before.custom_footer {
                before.custom_footer = false;
                if project.rules.footer.is_none() && project.values.on_pages {
                    doc.settings.footer = Settings::default().footer;
                    before.footer_template = None;
                }
                details.push(tr("Use project footer", "Bruk prosjektets bunntekst").into());
            }
            project.resolve(doc, before)?;
        }

        Ok(())
    }
    fn record_layout(
        &self,
        source: &Source,
        original_settings: &Settings,
        settings: &Settings,
        project_changed: bool,
        fields: &mut Properties,
        details: &mut Vec<String>,
    ) {
        if settings_differ(original_settings, settings) {
            details.push(tr_format!(
                "Project layout · {} · {} · {}",
                "Prosjektoppsett · {} · {} · {}",
                settings.style_id().label(),
                settings.layout.paper.label(),
                if settings.layout.landscape {
                    tr("Landscape", "Liggende")
                } else {
                    tr("Portrait", "Stående")
                }
            ));
        }
        if original_settings.contents_depth != settings.contents_depth
            && self.contents_depth.is_none()
        {
            details.push(tr_format!(
                "Project contents depth · {}",
                "Prosjektets innholdsdybde · {}",
                settings.contents_depth.label()
            ));
        }
        if let Some(depth) = self.contents_depth
            && !fields.custom_contents_depth
        {
            fields.custom_contents_depth = true;
            if source.project.is_some() {
                details.push(tr_format!(
                    "Document override · Contents through {}",
                    "Eget dokumentvalg · Innhold til og med {}",
                    depth.label()
                ));
            }
        }
        for (i, chosen) in [
            self.style.is_some()
                || self.measures.is_some()
                || self.measure_edits.iter().any(Option::is_some),
            self.paper.is_some(),
            self.landscape.is_some(),
            self.numbered.is_some(),
            self.contents.is_some(),
        ]
        .into_iter()
        .enumerate()
        {
            if chosen && !fields.layout_overrides[i] {
                fields.layout_overrides[i] = true;
                if source.project.is_some() {
                    details.push(tr_format!(
                        "Document override · {}",
                        "Eget dokumentvalg · {}",
                        [
                            tr("Style", "Stil"),
                            tr("Paper", "Papir"),
                            tr("Orientation", "Retning"),
                            tr("Heading numbers", "Overskriftsnummerering"),
                            tr("Contents", "Innhold")
                        ][i]
                    ));
                }
            }
        }
        if project_changed || settings != original_settings {
            if let Some(project) = &fields.project {
                details.push(tr_format!(
                    "Project · {}",
                    "Prosjekt · {}",
                    project
                        .fields()
                        .into_iter()
                        .filter(|v| !v.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · ")
                ));
            }
            if original_settings.header != settings.header {
                details.push(tr("Apply project header", "Bruk prosjektets topptekst").into())
            }
            if original_settings.footer != settings.footer {
                details.push(tr("Apply project footer", "Bruk prosjektets bunntekst").into())
            }
        }
    }
    fn apply_properties(
        &self,
        source: &Source,
        fields: &mut Properties,
        details: &mut Vec<String>,
    ) {
        for (name, value, slot, is_date) in [
            (
                tr("Document name", "Dokumentnavn"),
                &self.name,
                &mut fields.name,
                false,
            ),
            (
                tr("Author", "Forfatter"),
                &self.author,
                &mut fields.author,
                false,
            ),
            (
                tr("Document number", "Dokumentnummer"),
                &self.number,
                &mut fields.number,
                false,
            ),
            (tr("Owner", "Eier"), &self.owner, &mut fields.owner, false),
            (
                tr("Revision", "Revisjon"),
                &self.revision,
                &mut fields.revision,
                false,
            ),
            (
                tr("Revision date", "Revisjonsdato"),
                &self.revision_date,
                &mut fields.revision_date,
                true,
            ),
            (
                tr("Approved by", "Godkjent av"),
                &self.approved_by,
                &mut fields.approved_by,
                false,
            ),
            (
                tr("Approval date", "Godkjenningsdato"),
                &self.approval_date,
                &mut fields.approval_date,
                true,
            ),
            (tr("Tags", "Stikkord"), &self.tags, &mut fields.tags, false),
            (
                tr("Valid from", "Gyldig fra"),
                &self.valid_from,
                &mut fields.valid_from,
                true,
            ),
            (
                tr("Next review", "Neste gjennomgang"),
                &self.review_date,
                &mut fields.review_date,
                true,
            ),
        ] {
            if let Some(value) = value {
                let v = if is_date {
                    date(value).unwrap()
                } else {
                    value.trim().to_string()
                };
                if *slot != v {
                    let display = |value: &str| {
                        if is_date {
                            crate::library::display_date(label_value(value))
                        } else {
                            label_value(value).to_owned()
                        }
                    };
                    details.push(format!("{name} · {} → {}", display(slot), display(&v)));
                    *slot = v;
                }
            }
        }
        if self.header.is_some() && !fields.custom_header {
            fields.custom_header = true;
            if source.project.is_some() {
                details.push(tr("Use document header", "Bruk dokumentets topptekst").into())
            }
        }
        if self.footer.is_some() && !fields.custom_footer {
            fields.custom_footer = true;
            if source.project.is_some() {
                details.push(tr("Use document footer", "Bruk dokumentets bunntekst").into())
            }
        }
    }
    fn apply_status(
        &self,
        before: &Properties,
        fields: &mut Properties,
        was_changed: bool,
        pending_label: bool,
        details: &mut Vec<String>,
    ) {
        if let Some(status) = self.status {
            if fields.status != status || was_changed {
                let from = fields.status_name(was_changed).to_owned();
                fields.status = status;
                details.push(format!("Status · {from} → {}", fields.status_name(false)));
            }
            if status != Stage::Approved {
                if !fields.approval_date.is_empty() || !fields.approved_by.is_empty() {
                    details.push(
                        tr(
                            "Remove the previous approval name and date",
                            "Fjern tidligere navn og godkjenningsdato",
                        )
                        .into(),
                    );
                }
                fields.clear_approval();
            }
        }
        if self.status.is_none()
            && fields.status == Stage::Approved
            && (fields.author != before.author
                || fields.number != before.number
                || fields.revision != before.revision
                || fields.revision_date != before.revision_date
                || fields.valid_from != before.valid_from
                || fields.name != before.name)
        {
            fields.approved_hash = None;
        }
        if fields.status == Stage::Approved {
            if self.status == Some(Stage::Approved) {
                // The final hash is computed only after the approved wording has
                // been typeset and the complete result has been reopened.
                fields.approved_hash.get_or_insert_default();
            } else if pending_label || was_changed {
                fields.approved_hash = None;
            }
            if fields.approved_hash.is_none() {
                fields.clear_approval();
            }
        }
    }
}

fn replace_body(text: &str, original: &str, body: &str, settings: &Settings) -> io::Result<String> {
    // Document::from_markdown normalizes only files with uniform CRLF.
    // Mixed endings are already part of the body and must stay intact.
    let crlf = text.contains("\r\n") && text.split("\r\n").all(|part| !part.contains('\n'));
    let encoded = |s: &str| {
        if crlf {
            s.replace('\n', "\r\n")
        } else {
            s.to_owned()
        }
    };
    let prefix = text
        .strip_suffix(&encoded(original))
        .ok_or_else(|| io::Error::other(tr("Unrecognized line endings.", "Ukjent linjeskift.")))?;
    let text = format!("{prefix}{}", encoded(body));
    let after = Document::from_markdown(&text);
    if after.text != body
        || &after.settings != settings
        || after.text.starts_with("<!-- linje:document")
    {
        return Err(io::Error::other(tr(
            "Replacement would alter document settings.",
            "Erstatningen ville endret dokumentinnstillingene.",
        )));
    }

    Ok(text)
}
