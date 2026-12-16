//! The AI study guide shown on the review screen: ways to use each phrase and study topics.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::repository::PhraseWithTranslations;

/// More phrases than this are left out of the request to keep it small and cheap.
pub const MAX_PHRASES: usize = 150;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PhraseTip {
    pub phrase: String,
    /// Different ways to use the phrase: example sentences, variations, register, collocations.
    pub ways_to_use: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct StudyTopic {
    pub title: String,
    pub description: String,
    pub related_phrases: Vec<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct StudyGuide {
    pub phrase_tips: Vec<PhraseTip>,
    pub study_topics: Vec<StudyTopic>,
}

/// JSON schema the model's answer must follow (Claude structured outputs).
pub fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "phrase_tips": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "phrase": { "type": "string" },
                        "ways_to_use": { "type": "array", "items": { "type": "string" } }
                    },
                    "required": ["phrase", "ways_to_use"],
                    "additionalProperties": false
                }
            },
            "study_topics": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" },
                        "description": { "type": "string" },
                        "related_phrases": { "type": "array", "items": { "type": "string" } }
                    },
                    "required": ["title", "description", "related_phrases"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["phrase_tips", "study_topics"],
        "additionalProperties": false
    })
}

pub fn system_prompt(explain_language: &str) -> String {
    format!(
        "You are a language tutor helping a learner who captured phrases while reading. \
         Write every explanation in {lang}; keep the phrases themselves in their original language.\n\
         For each phrase, give 2 to 4 short, concrete ways to use it: an example sentence in a new context, \
         a useful variation or collocation, and a note on register (formal, neutral, informal) or common mistakes \
         when relevant.\n\
         Then propose 3 to 6 study topics (grammar points, vocabulary themes, idioms) that these phrases suggest, \
         each with a one or two sentence description and the phrases that relate to it, copied exactly.\n\
         Reply only with JSON that matches this shape: \
         {{\"phrase_tips\": [{{\"phrase\": string, \"ways_to_use\": [string]}}], \
         \"study_topics\": [{{\"title\": string, \"description\": string, \"related_phrases\": [string]}}]}}.",
        lang = explain_language
    )
}

/// The user message: the phrases in reading order, each with its translation if there is
/// one, and the sentence it came from when the learner saved it.
pub fn user_prompt(phrases: &[PhraseWithTranslations]) -> String {
    let mut text = String::from("Phrases, in reading order:\n");
    for (i, p) in phrases.iter().take(MAX_PHRASES).enumerate() {
        match p.translations.first() {
            Some(t) => text.push_str(&format!("{}. {} — {}\n", i + 1, p.phrase.phrase, t.translated_text)),
            None => text.push_str(&format!("{}. {}\n", i + 1, p.phrase.phrase)),
        }
        if let Some(context) = &p.phrase.context {
            text.push_str(&format!("   Context: {}\n", context));
        }
    }
    text
}

/// Parses and checks the model's JSON answer.
pub fn parse(text: &str) -> Result<StudyGuide, String> {
    // Some models wrap JSON in a Markdown code fence; strip it if present.
    let trimmed = text.trim();
    let json_text = trimmed
        .strip_prefix("```json").or_else(|| trimmed.strip_prefix("```"))
        .and_then(|t| t.strip_suffix("```"))
        .unwrap_or(trimmed)
        .trim();
    let guide: StudyGuide = serde_json::from_str(json_text)
        .map_err(|e| format!("The study guide was not in the expected format: {}", e))?;
    if guide.phrase_tips.is_empty() && guide.study_topics.is_empty() {
        return Err("The study guide came back empty".into());
    }
    Ok(guide)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repository::{Phrase, Translation};

    fn phrase(id: i64, text: &str, translation: Option<&str>) -> PhraseWithTranslations {
        PhraseWithTranslations {
            phrase: Phrase {
                id,
                session_id: 1,
                phrase: text.into(),
                created_at: String::new(),
                translation_error: None,
                context: None,
            },
            translations: translation
                .map(|t| vec![Translation {
                    id,
                    phrase_id: id,
                    language_code: "ES".into(),
                    translated_text: t.into(),
                    created_at: String::new(),
                }])
                .unwrap_or_default(),
        }
    }

    const VALID: &str = r#"{
        "phrase_tips": [{"phrase": "plunges into the earth", "ways_to_use": ["The river plunges into the valley."]}],
        "study_topics": [{"title": "Verbs of motion", "description": "Verbs like plunge, dive, sink.", "related_phrases": ["plunges into the earth"]}]
    }"#;

    #[test]
    fn parses_a_valid_guide() {
        let guide = parse(VALID).unwrap();
        assert_eq!(guide.phrase_tips[0].phrase, "plunges into the earth");
        assert_eq!(guide.study_topics[0].title, "Verbs of motion");
    }

    #[test]
    fn strips_a_markdown_code_fence() {
        let fenced = format!("```json\n{}\n```", VALID);
        assert!(parse(&fenced).is_ok());
    }

    #[test]
    fn rejects_wrong_shape_and_empty_guides() {
        assert!(parse(r#"{"tips": []}"#).unwrap_err().contains("expected format"));
        assert!(parse("not json").is_err());
        assert!(parse(r#"{"phrase_tips": [], "study_topics": []}"#).unwrap_err().contains("empty"));
    }

    #[test]
    fn user_prompt_lists_phrases_in_order_with_translations() {
        let text = user_prompt(&[phrase(1, "first", Some("primero")), phrase(2, "second", None)]);
        assert!(text.contains("1. first — primero\n"));
        assert!(text.contains("2. second\n"));
    }

    #[test]
    fn user_prompt_includes_the_context_under_its_phrase() {
        let mut p = phrase(1, "plunges", Some("se hunde"));
        p.phrase.context = Some("The tower plunges into the earth.".into());
        let text = user_prompt(&[p]);
        assert!(text.contains("1. plunges — se hunde\n   Context: The tower plunges into the earth.\n"));
    }

    #[test]
    fn user_prompt_caps_the_number_of_phrases() {
        let many: Vec<_> = (0..(MAX_PHRASES as i64 + 10)).map(|i| phrase(i, &format!("p{}", i), None)).collect();
        let text = user_prompt(&many);
        assert_eq!(text.lines().count(), MAX_PHRASES + 1); // header + phrases
    }

    #[test]
    fn system_prompt_names_the_explanation_language() {
        assert!(system_prompt("Spanish").contains("Write every explanation in Spanish"));
    }

    #[test]
    fn schema_requires_both_sections() {
        let s = schema();
        assert_eq!(s["required"], json!(["phrase_tips", "study_topics"]));
        assert_eq!(s["additionalProperties"], json!(false));
    }
}
