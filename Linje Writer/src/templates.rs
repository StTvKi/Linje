use crate::locale::pick as tr;
use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::document::{AutomaticValue, Document, DocumentStyle, PaperSize, Settings, TitlePage};

#[derive(Clone, Copy)]
pub enum Template {
    Brief,
    Letter,
    ProjectReport,
    MagazineFeature,
    ShortStory,
    Runbook,
    ResearchNote,
}

impl Template {
    pub const ALL: [Self; 7] = [
        Self::Brief,
        Self::Letter,
        Self::ProjectReport,
        Self::MagazineFeature,
        Self::ShortStory,
        Self::Runbook,
        Self::ResearchNote,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Brief => tr("Decision Brief", "Beslutningsnotat"),
            Self::Letter => tr("Personal Letter", "Personlig brev"),
            Self::ProjectReport => tr("Project Report", "Prosjektrapport"),
            Self::MagazineFeature => tr("Magazine Feature", "Magasinartikkel"),
            Self::ShortStory => tr("Short Story", "Novelle"),
            Self::Runbook => tr("Operations Runbook", "Driftshåndbok"),
            Self::ResearchNote => tr("Research Note", "Forskningsnotat"),
        }
    }

    pub fn style(self) -> DocumentStyle {
        match self {
            Self::Brief => DocumentStyle::Contemporary,
            Self::Letter => DocumentStyle::Signature,
            Self::ProjectReport => DocumentStyle::Corporate,
            Self::MagazineFeature => DocumentStyle::Editorial,
            Self::ShortStory => DocumentStyle::Literary,
            Self::Runbook => DocumentStyle::Technical,
            Self::ResearchNote => DocumentStyle::Journal,
        }
    }

    pub fn document(self) -> Document {
        let mut settings = Settings {
            document_style: Some(self.style()),
            ..Settings::default()
        };
        let text = match self {
            Self::Brief => tr(
                "# [Decision]\n\n**Recommendation.** [What should we do and why?]\n\n## Options\n\n| Option | Benefit | Cost |\n| --- | --- | ---: |\n| [A] | [Benefit] | [Amount] |\n| [B] | [Benefit] | [Amount] |\n\n> [!NOTE]\n> [What could change the recommendation?]\n\n## Next step\n\n[Owner] will [action] by [date].\n",
                "# [Beslutning]\n\n**Anbefaling.** [Hva bør vi gjøre og hvorfor?]\n\n## Alternativer\n\n| Alternativ | Fordel | Kostnad |\n| --- | --- | ---: |\n| [A] | [Fordel] | [Beløp] |\n| [B] | [Fordel] | [Beløp] |\n\n> [!NOTE]\n> [Hva kan endre anbefalingen?]\n\n## Neste steg\n\n[Ansvarlig] skal [tiltak] innen [dato].\n",
            ),
            Self::Letter => {
                settings.header.right = AutomaticValue::Date.token().into();
                settings.footer.right.clear();
                "Dear [name],\n\nThank you for making time to meet last week. I especially appreciated hearing how you approached [specific detail].\n\nI’d like to follow up on [topic]. If you’re free next week, I’d be glad to continue the conversation.\n\nWarm regards,  \n[Your name]\n"
            }
            Self::ProjectReport => {
                *settings.title_mut(1) = TitlePage {
                    title: "Project Name".into(),
                    subtitle: "Progress and decisions".into(),
                    details: "[Team or owner]\n[Reporting period]".into(),
                    ..Default::default()
                };
                settings.header.left = AutomaticValue::Filename.token().into();
                settings.footer.left = AutomaticValue::Date.token().into();
                settings.numbered_headings = true;
                PROJECT_REPORT
            }
            Self::MagazineFeature => MAGAZINE_FEATURE,
            Self::ShortStory => {
                settings.layout.paper = PaperSize::A5;
                SHORT_STORY
            }
            Self::Runbook => RUNBOOK,
            Self::ResearchNote => RESEARCH_NOTE,
        };
        Document::from_template(settings, text.into())
    }
}

const PROJECT_REPORT: &str = r#"<!-- linje:title 1 -->

<!-- linje:contents -->

## Executive summary

**Decision requested.** Approve [next phase] by [date]. In two sentences, state what changed since the previous report and why the decision matters.

## Progress

| Milestone | Status | Evidence |
| --- | --- | --- |
| Pilot handover | Complete | Three teams signed off |
| Rollout review | At risk | Final feedback is pending |

> [!IMPORTANT]
> Record any change to scope, budget or deadline that requires a decision.

## Risks and next actions

- [ ] Confirm the rollout date with [owner].
- [ ] Close the remaining feedback item by [date].
- [ ] Record the decision and share it with the team.
"#;

const MAGAZINE_FEATURE: &str = include_str!("../../Shared/assets/feature.md");

const SHORT_STORY: &str = r#"# The Last Ferry

At six, the ferryman untied the boat and set the rope back on the pier. He was halfway across when he saw someone running down the hill. Even at that distance he could tell it was his daughter. She always ran with one hand closed, as if she were carrying a key.

He let the engine idle. On the far bank a lorry waited with its lights on.

* * *

By morning everyone in the village had a different version of why the ferry turned back. Only the ferryman knew what his daughter had been holding, and he put it in his coat pocket without looking at it again.
"#;

const RUNBOOK: &str = r#"# Low Disk Space

## When to use this runbook

Use this procedure when a volume has less than **10% free space**. Record the affected volume, the time and the person handling the alert.

> [!WARNING]
> Confirm the affected volume before moving files. Escalate if the data owner or retention policy is unclear.

## Confirm the alert

From the affected folder, check the volume and record the output.

```bash
df -h .
```

## Choose the next action

```mermaid
flowchart TD
A[Check free space] --> B{Below 10%?}
B -->|Yes| C[Review with data owner]
B -->|No| D[Record and close]
```

| Finding | Action |
| --- | --- |
| Expected growth | Ask the owner to arrange more capacity |
| Unexpected growth | Record the change and investigate with the owner |

## Verify and close

- [ ] Check free space again and record the result.
- [ ] Confirm the application can still write to the volume.
- [ ] Add the outcome to the incident record.
"#;

const RESEARCH_NOTE: &str = r#"# Does the New Intake Form Reduce Wait Times?

**Abstract.** Record the question, the sample and the main result. This example compares median wait times from two observation periods.

## Method

Time each request from arrival to its first response. Use the same daily time window for the baseline and pilot groups.[^sample]

## Results

| Period | Requests | Median wait (min) |
| --- | ---: | ---: |
| Baseline | 32 | 12 |
| Pilot | 29 | 9 |

Let $b$ be the baseline median and $p$ the pilot median. The relative reduction is:

$$
\frac{b - p}{b} \times 100 = 25\%
$$

## Interpretation

The pilot group waited three minutes less at the median. Record any changes in staffing or demand before attributing the result to the form.

[^sample]: Replace these example values with your data and cite the collection period and inclusion criteria here.
"#;

/// A built-in index or an absolute custom path can be passed to a new window
/// without copying the template contents into the process environment.
pub fn load(key: &std::ffi::OsStr) -> Result<Document, String> {
    if let Some(template) = key
        .to_str()
        .and_then(|s| s.parse::<usize>().ok())
        .and_then(|i| Template::ALL.get(i))
    {
        return Ok(template.document());
    }
    let path = PathBuf::from(key);
    if !path.is_absolute() {
        return Err(tr("Unknown template.", "Ukjent mal.").into());
    }
    Document::load(path)
        .map(|doc| Document::from_template(doc.settings_with_absolute_cover(), doc.text))
        .map_err(|error| {
            crate::locale::tr_format!(
                "Could not open the template. {error}",
                "Kunne ikke åpne malen. {error}"
            )
        })
}

pub fn custom(support: &Path) -> io::Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(support.join("Templates")) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut templates = Vec::new();
    for entry in entries {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_file()
            && path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        {
            templates.push(path);
        }
    }
    templates.sort();
    Ok(templates)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{markdown, paper::Paper};

    #[test]
    fn linje_only_lists_its_own_templates() {
        let root = std::env::temp_dir().join(format!("ark-templates-{}", std::process::id()));
        let support = root.join("Ark/Linje");
        let old = root.join("Ark/Templates");
        let current = support.join("Templates");
        fs::create_dir_all(&old).unwrap();
        fs::create_dir_all(&current).unwrap();
        fs::write(old.join("A.md"), "Old A").unwrap();
        fs::write(old.join("B.md"), "Old B").unwrap();
        fs::write(current.join("B.md"), "Current B").unwrap();
        assert_eq!(custom(&support).unwrap(), [current.join("B.md")]);
        assert!(old.join("B.md").is_file());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn built_in_templates_render_and_round_trip_as_markdown_with_their_own_style() {
        let directory =
            std::env::temp_dir().join(format!("linje-templates-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        for (template, style) in Template::ALL.into_iter().zip(DocumentStyle::ALL) {
            let mut document = template.document();
            let original_text = document.text.clone();
            let path = directory.join(format!("{}.md", template.name()));
            document.save_checked(path.clone(), None).unwrap();
            let saved = fs::read_to_string(&path).unwrap();
            if document.settings == Settings::default() {
                assert_eq!(saved, original_text);
            } else {
                let (metadata, markdown) = saved.split_once("\n-->\n\n").unwrap();
                assert!(metadata.starts_with("<!-- linje:document\n"));
                assert_eq!(markdown, original_text);
            }
            let restored = Document::load(path).unwrap();
            assert_eq!(restored.text, original_text);
            assert_eq!(restored.settings.style_id(), style);

            let blocks = markdown::parse(&restored.text, None);
            if matches!(template, Template::Runbook) {
                assert!(blocks.iter().any(|block| block.diagram().is_some()));
            }
            let paper = Paper::compose(&restored, &blocks, "Dec 8, 2026", None, Some("en"));
            let expected_pages = if matches!(template, Template::ProjectReport) {
                2
            } else {
                1
            };
            assert_eq!(paper.page_count(), expected_pages, "{}", template.name());
            let pdf = paper.pdf().unwrap();
            for page in 0..paper.page_count() {
                let text = crate::native::pdf_page_text(&pdf, page);
                assert!(
                    text.split_whitespace().count() > 4,
                    "{} page {}: {text}",
                    template.name(),
                    page + 1
                );
            }
        }
        fs::remove_dir_all(directory).unwrap();
    }
}
