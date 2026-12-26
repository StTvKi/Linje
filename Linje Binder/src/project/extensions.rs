//! Keep project extensions out of editable settings, document metadata and approvals.
//! Use Serde's declared fields so skipped defaults are still recognized as editable.
use super::*;
use crate::locale::{pick as tr, tr_format};
use serde::de::{DeserializeOwned, Visitor};
use serde_json::{Value, value::RawValue};
use std::collections::BTreeMap;

type Object = BTreeMap<String, Box<RawValue>>;

#[derive(Clone, Default)]
pub(super) struct Extensions {
    pub rows: Vec<(usize, String)>,
    fields: BTreeMap<&'static str, Object>,
}

impl Extensions {
    pub fn has_settings(&self) -> bool {
        !self.fields.is_empty()
    }

    // Only named records have extension fields. The documents map, for instance,
    // is user-editable data and deleted category assignments must stay deleted.
    pub fn extract(&mut self, json: &str) -> io::Result<Value> {
        let mut root = self.split::<Rules>("", json)?;
        for (key, raw) in &mut root {
            if key == "document_list" && raw.get() == "null" {
                return Err(io::Error::other(tr(
                    "Invalid document list",
                    "Ugyldig dokumentliste",
                )));
            }
            if raw.get() == "null" {
                continue;
            }
            let fields = match key.as_str() {
                "document_list" => {
                    self.split::<crate::membership::DocumentList>("document_list", raw.get())?
                }
                "header" => self.split::<MarginFields>("header", raw.get())?,
                "footer" => self.split::<MarginFields>("footer", raw.get())?,
                "measures" => self.split::<PageLayout>("measures", raw.get())?,
                "labels" => self.split::<control::Labels>("labels", raw.get())?,
                "categories" => {
                    self.split::<crate::categories::Categories>("categories", raw.get())?
                }
                "publication" => {
                    let mut fields =
                        self.split::<crate::publication::Publication>("publication", raw.get())?;
                    if let Some(metadata) = fields.get_mut("pdf_metadata") {
                        *metadata = serde_json::value::to_raw_value(
                            &self.split::<ark_desktop::pdf::Metadata>(
                                "pdf_metadata",
                                metadata.get(),
                            )?,
                        )?;
                    }
                    if let Some(cover) = fields.get_mut("cover") {
                        let mut title =
                            self.split::<ark_desktop::document::TitlePage>("cover", cover.get())?;
                        if let Some(pdf) = title.get_mut("pdf").filter(|p| p.get() != "null") {
                            *pdf = serde_json::value::to_raw_value(
                                &self.split::<ark_desktop::document::PdfCover>("pdf", pdf.get())?,
                            )?;
                        }
                        *cover = serde_json::value::to_raw_value(&title)?;
                    }
                    if let Some(margins) = fields.get_mut("margins") {
                        *margins = serde_json::value::to_raw_value(
                            &self.split::<crate::publication::FrontMargins>(
                                "margins",
                                margins.get(),
                            )?,
                        )?;
                    }
                    fields
                }
                _ => continue,
            };
            *raw = serde_json::value::to_raw_value(&fields)?;
        }
        Ok(serde_json::to_value(root)?)
    }

    fn split<T: DeserializeOwned>(&mut self, key: &'static str, json: &str) -> io::Result<Object> {
        let fields = Fields::of::<T>()?;
        let mut input = serde_json::Deserializer::from_str(json);
        let mut known = serde::Deserializer::deserialize_map(&mut input, UniqueFields)?;
        input.end()?;
        let unknown: Object = known
            .extract_if(.., |name, _| !fields.contains(&name.as_str()))
            .collect();
        if !unknown.is_empty() {
            self.fields.insert(key, unknown);
        }
        Ok(known)
    }

    pub fn encode(&self, rules: &Rules) -> io::Result<String> {
        if !self.has_settings() {
            return Ok(serde_json::to_string_pretty(rules)?);
        }
        let mut root: Object = serde_json::from_str(&serde_json::to_string(rules)?)?;
        for (&key, extra) in &self.fields {
            match key {
                "" => root.extend(extra.clone()),
                "document_list" if rules.document_list.is_none() => (),
                "pdf" => Self::edit(&mut root, "publication", |publication| {
                    Self::edit(publication, "cover", |cover| {
                        Self::edit(cover, "pdf", |pdf| {
                            pdf.extend(extra.clone());
                            Ok(())
                        })
                    })
                })?,
                "cover" | "margins" | "pdf_metadata" => {
                    Self::edit(&mut root, "publication", |publication| {
                        // Inherited margin defaults are omitted by the serializer.
                        if matches!(key, "margins" | "pdf_metadata")
                            && !publication.contains_key(key)
                        {
                            publication.insert(key.into(), RawValue::from_string("{}".into())?);
                        }
                        Self::edit(publication, key, |fields| {
                            fields.extend(extra.clone());
                            Ok(())
                        })
                    })?;
                }
                _ => Self::edit(&mut root, key, |fields| {
                    fields.extend(extra.clone());
                    Ok(())
                })?,
            }
        }
        Ok(serde_json::to_string_pretty(&root)?)
    }

    fn edit(
        parent: &mut Object,
        key: &str,
        update: impl FnOnce(&mut Object) -> io::Result<()>,
    ) -> io::Result<()> {
        let raw = parent
            .get_mut(key)
            .filter(|v| v.get() != "null")
            .ok_or_else(|| {
                io::Error::other(tr_format!(
                    "Cannot remove {key} because it contains unrecognized project settings.",
                    "Kan ikke fjerne {key} fordi det inneholder ukjente prosjektinnstillinger."
                ))
            })?;
        let mut fields = serde_json::from_str(raw.get())?;
        update(&mut fields)?;
        *raw = serde_json::value::to_raw_value(&fields)?;
        Ok(())
    }
}

// Collecting directly into a map would silently discard earlier values.
struct UniqueFields;
impl<'de> Visitor<'de> for UniqueFields {
    type Value = Object;

    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str(tr(
            "a project settings object",
            "et objekt med prosjektinnstillinger",
        ))
    }

    fn visit_map<M: serde::de::MapAccess<'de>>(self, mut map: M) -> Result<Object, M::Error> {
        let mut fields = Object::new();
        while let Some((key, raw)) = map.next_entry()? {
            if fields.insert(key, raw).is_some() {
                return Err(serde::de::Error::custom(tr(
                    "Duplicate project setting.",
                    "Duplisert prosjektinnstilling.",
                )));
            }
        }
        Ok(fields)
    }
}

// Derived Deserialize calls deserialize_struct with every recognized field,
// including options omitted by skip_serializing_if. Never infer keys from defaults.
#[derive(Default)]
struct Fields(Option<&'static [&'static str]>);
impl Fields {
    fn of<T: DeserializeOwned>() -> io::Result<&'static [&'static str]> {
        let mut fields = Self::default();
        let _ = T::deserialize(&mut fields);
        fields.0.ok_or_else(|| {
            io::Error::other(tr(
                "Expected named project settings.",
                "Forventet navngitte prosjektinnstillinger.",
            ))
        })
    }
}
impl<'de> serde::Deserializer<'de> for &mut Fields {
    type Error = serde::de::value::Error;
    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Self::Error> {
        self.0 = Some(fields);
        self.deserialize_any(visitor)
    }
    fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Self::Error> {
        Err(serde::de::Error::custom("Field inspection only"))
    }
    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 u8 u16 u32 u64 f32 f64 char str string bytes byte_buf
        option unit unit_struct newtype_struct seq tuple tuple_struct map enum identifier ignored_any
    }
}
