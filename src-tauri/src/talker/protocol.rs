//! Gemini Live (`v1beta` BidiGenerateContent) messages: client messages as JSON values, server
//! messages parsed into the few events Manox uses. Unknown fields are ignored.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde::Deserialize;
use serde_json::{Value, json};

pub const ENDPOINT: &str = "wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent";

pub const SYSTEM_INSTRUCTION: &str = "Ты голосовой помощник Manox. Отвечай по-русски, коротко и разговорно: одна-две фразы, без списков и разметки.";

pub struct SetupParams<'a> {
    pub model: &'a str,
    /// Empty: server default voice.
    pub voice: &'a str,
    /// Push-to-talk turns automatic activity detection off; the client sends activityStart/End.
    pub push_to_talk: bool,
    pub resume_handle: Option<&'a str>,
}

pub fn setup(p: &SetupParams) -> Value {
    let mut generation = json!({ "responseModalities": ["AUDIO"] });
    if !p.voice.is_empty() {
        generation["speechConfig"] =
            json!({ "voiceConfig": { "prebuiltVoiceConfig": { "voiceName": p.voice } } });
    }
    let mut resumption = json!({});
    if let Some(h) = p.resume_handle {
        resumption["handle"] = json!(h);
    }
    let realtime = if p.push_to_talk {
        json!({ "automaticActivityDetection": { "disabled": true } })
    } else {
        json!({})
    };
    json!({ "setup": {
        "model": format!("models/{}", p.model),
        "generationConfig": generation,
        "systemInstruction": { "parts": [{ "text": SYSTEM_INSTRUCTION }] },
        "realtimeInputConfig": realtime,
        "inputAudioTranscription": {},
        "outputAudioTranscription": {},
        "sessionResumption": resumption,
        "contextWindowCompression": { "slidingWindow": {} },
    }})
}

/// 16 kHz mono PCM16 as `realtimeInput.audio`.
pub fn audio(pcm: &[i16]) -> Value {
    let bytes: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
    json!({ "realtimeInput": { "audio": { "data": B64.encode(bytes), "mimeType": "audio/pcm;rate=16000" } } })
}

pub fn activity_start() -> Value {
    json!({ "realtimeInput": { "activityStart": {} } })
}

pub fn activity_end() -> Value {
    json!({ "realtimeInput": { "activityEnd": {} } })
}

/// A complete user text turn (used by the self-test).
pub fn text_turn(text: &str) -> Value {
    json!({ "clientContent": { "turns": [{ "role": "user", "parts": [{ "text": text }] }], "turnComplete": true } })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerEvent {
    SetupComplete,
    /// 24 kHz mono PCM16 little-endian.
    Audio(Vec<u8>),
    InputText(String),
    OutputText(String),
    Interrupted,
    TurnComplete,
    GoAway,
    Resumption(String),
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServerMessage {
    setup_complete: Option<Value>,
    server_content: Option<ServerContent>,
    go_away: Option<Value>,
    session_resumption_update: Option<ResumptionUpdate>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ServerContent {
    model_turn: Option<Content>,
    input_transcription: Option<Transcription>,
    output_transcription: Option<Transcription>,
    #[serde(default)]
    interrupted: bool,
    #[serde(default)]
    turn_complete: bool,
}

#[derive(Deserialize)]
struct Content {
    #[serde(default)]
    parts: Vec<Part>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Part {
    inline_data: Option<Blob>,
}

#[derive(Deserialize)]
struct Blob {
    data: String,
}

#[derive(Deserialize)]
struct Transcription {
    #[serde(default)]
    text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ResumptionUpdate {
    new_handle: Option<String>,
    #[serde(default)]
    resumable: bool,
}

/// One server message can carry several events; they come out in the order they apply.
pub fn parse(text: &str) -> Vec<ServerEvent> {
    let Ok(msg) = serde_json::from_str::<ServerMessage>(text) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if msg.setup_complete.is_some() {
        out.push(ServerEvent::SetupComplete);
    }
    if let Some(c) = msg.server_content {
        if let Some(t) = c.input_transcription.filter(|t| !t.text.is_empty()) {
            out.push(ServerEvent::InputText(t.text));
        }
        if let Some(t) = c.output_transcription.filter(|t| !t.text.is_empty()) {
            out.push(ServerEvent::OutputText(t.text));
        }
        for part in c.model_turn.map(|m| m.parts).unwrap_or_default() {
            if let Some(bytes) = part.inline_data.and_then(|b| B64.decode(b.data).ok()) {
                out.push(ServerEvent::Audio(bytes));
            }
        }
        if c.interrupted {
            out.push(ServerEvent::Interrupted);
        }
        if c.turn_complete {
            out.push(ServerEvent::TurnComplete);
        }
    }
    if let Some(u) = msg.session_resumption_update
        && u.resumable
        && let Some(h) = u.new_handle.filter(|h| !h.is_empty())
    {
        out.push(ServerEvent::Resumption(h));
    }
    if msg.go_away.is_some() {
        out.push(ServerEvent::GoAway);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn talker_setup_push_to_talk() {
        let v = setup(&SetupParams {
            model: "gemini-live-1",
            voice: "",
            push_to_talk: true,
            resume_handle: None,
        });
        let s = &v["setup"];
        assert_eq!(s["model"], "models/gemini-live-1");
        assert_eq!(
            s["generationConfig"]["responseModalities"],
            json!(["AUDIO"])
        );
        assert!(
            s["generationConfig"].get("speechConfig").is_none(),
            "default voice omitted"
        );
        assert_eq!(
            s["realtimeInputConfig"]["automaticActivityDetection"]["disabled"],
            true
        );
        assert_eq!(s["inputAudioTranscription"], json!({}));
        assert_eq!(s["outputAudioTranscription"], json!({}));
        assert_eq!(s["sessionResumption"], json!({}));
        assert_eq!(
            s["contextWindowCompression"],
            json!({ "slidingWindow": {} })
        );
        assert!(
            s["systemInstruction"]["parts"][0]["text"]
                .as_str()
                .unwrap()
                .contains("по-русски")
        );
    }

    #[test]
    fn talker_setup_always_listening_with_voice_and_handle() {
        let v = setup(&SetupParams {
            model: "m",
            voice: "Puck",
            push_to_talk: false,
            resume_handle: Some("h1"),
        });
        let s = &v["setup"];
        assert_eq!(s["realtimeInputConfig"], json!({}), "server VAD");
        assert_eq!(
            s["generationConfig"]["speechConfig"]["voiceConfig"]["prebuiltVoiceConfig"]["voiceName"],
            "Puck"
        );
        assert_eq!(s["sessionResumption"]["handle"], "h1");
    }

    #[test]
    fn talker_client_messages() {
        let a = audio(&[1, -2]);
        assert_eq!(
            a["realtimeInput"]["audio"]["mimeType"],
            "audio/pcm;rate=16000"
        );
        assert_eq!(
            B64.decode(a["realtimeInput"]["audio"]["data"].as_str().unwrap())
                .unwrap(),
            vec![1, 0, 0xfe, 0xff]
        );
        assert_eq!(
            activity_start(),
            json!({"realtimeInput":{"activityStart":{}}})
        );
        assert_eq!(activity_end(), json!({"realtimeInput":{"activityEnd":{}}}));
        let t = text_turn("hi");
        assert_eq!(t["clientContent"]["turnComplete"], true);
        assert_eq!(t["clientContent"]["turns"][0]["parts"][0]["text"], "hi");
    }

    #[test]
    fn talker_parse_fixtures() {
        assert_eq!(
            parse(r#"{"setupComplete":{}}"#),
            vec![ServerEvent::SetupComplete]
        );
        let audio = format!(
            r#"{{"serverContent":{{"modelTurn":{{"parts":[{{"inlineData":{{"mimeType":"audio/pcm;rate=24000","data":"{}"}}}}]}}}}}}"#,
            B64.encode([1u8, 2, 3, 4])
        );
        assert_eq!(parse(&audio), vec![ServerEvent::Audio(vec![1, 2, 3, 4])]);
        assert_eq!(
            parse(r#"{"serverContent":{"inputTranscription":{"text":"Привет"}}}"#),
            vec![ServerEvent::InputText("Привет".into())]
        );
        assert_eq!(
            parse(
                r#"{"serverContent":{"outputTranscription":{"text":"Тест"},"turnComplete":true}}"#
            ),
            vec![
                ServerEvent::OutputText("Тест".into()),
                ServerEvent::TurnComplete
            ]
        );
        assert_eq!(
            parse(r#"{"serverContent":{"interrupted":true}}"#),
            vec![ServerEvent::Interrupted]
        );
        assert_eq!(
            parse(
                r#"{"serverContent":{"generationComplete":true,"turnComplete":true},"usageMetadata":{"totalTokenCount":5}}"#
            ),
            vec![ServerEvent::TurnComplete]
        );
        assert_eq!(
            parse(r#"{"goAway":{"timeLeft":"10s"}}"#),
            vec![ServerEvent::GoAway]
        );
        assert_eq!(
            parse(r#"{"sessionResumptionUpdate":{"newHandle":"abc","resumable":true}}"#),
            vec![ServerEvent::Resumption("abc".into())]
        );
        // A non-resumable point carries no usable handle.
        assert_eq!(
            parse(r#"{"sessionResumptionUpdate":{"resumable":false}}"#),
            vec![]
        );
        assert_eq!(parse("not json"), vec![]);
    }
}
