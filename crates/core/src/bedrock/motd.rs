//! Bedrock MOTD decoding.
//!
//! Bedrock servers return their status payload inside the RakNet pong as
//! either a semicolon-delimited string (the classic `MCPE;...` layout) or a
//! JSON object (newer servers). Both shapes decode into the same [`Motd`]
//! struct; unknown or malformed fields become `None` instead of errors where
//! the information is optional.

use serde::Deserialize;

use crate::error::MotdError;

/// Decoded Bedrock server status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Motd {
    /// Primary server name (first line of the server list entry).
    pub name: String,
    /// Optional secondary line shown under the name.
    pub second_line: Option<String>,
    /// Bedrock protocol number (e.g. 2259 for 1.26.70).
    pub protocol: Option<i64>,
    /// Bedrock version string (e.g. "1.26.70").
    pub version: String,
    /// Number of players currently online.
    pub players_online: Option<i64>,
    /// Maximum number of players.
    pub players_max: Option<i64>,
    /// Game mode reported by the server (e.g. "Survival").
    pub gamemode: Option<String>,
}

/// JSON-shaped MOTD payload (field names per the Bedrock JSON MOTD format).
#[derive(Debug, Deserialize)]
struct MotdJson {
    #[serde(default)]
    name: serde_json::Value,
    #[serde(default)]
    protocol: Option<i64>,
    #[serde(default)]
    version: serde_json::Value,
    #[serde(default)]
    players: Option<PlayersJson>,
    #[serde(default)]
    gamemode: Option<String>,
}

/// Player counts inside a JSON-shaped MOTD.
#[derive(Debug, Deserialize)]
struct PlayersJson {
    #[serde(default)]
    online: Option<i64>,
    #[serde(default)]
    max: Option<i64>,
}

/// Extracts the display text out of a MOTD JSON value that may be a plain
/// string or a nested object (`{"raw": ...}`, `{"text": ...}`).
fn json_display_text(value: &serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Object(map) => map
            .get("raw")
            .or_else(|| map.get("text"))
            .and_then(json_display_text),
        _ => None,
    }
}

impl Motd {
    /// Parses a raw pong MOTD payload in either supported format.
    ///
    /// Semicolon payloads are detected by the leading `MCPE` marker (with
    /// lenient fallback for servers that omit it but carry enough fields).
    /// Everything else is tried as JSON.
    ///
    /// # Errors
    ///
    /// Returns [`MotdError::Empty`] for empty payloads and
    /// [`MotdError::Unrecognized`] when neither format matches.
    ///
    /// # Examples
    ///
    /// ```
    /// use jbbridge_core::bedrock::motd::Motd;
    ///
    /// let motd = Motd::parse("MCPE;BEDWARS;2259;1.26.70;10;100;uuid;Sub;Survival")?;
    /// assert_eq!(motd.name, "BEDWARS");
    /// assert_eq!(motd.gamemode.as_deref(), Some("Survival"));
    /// # Ok::<(), jbbridge_core::BridgeError>(())
    /// ```
    pub fn parse(payload: &str) -> Result<Motd, MotdError> {
        let trimmed = payload.trim();
        if trimmed.is_empty() {
            return Err(MotdError::Empty);
        }
        if let Some(motd) = Self::parse_semicolon(trimmed) {
            return Ok(motd);
        }
        Self::parse_json(trimmed)
    }

    /// Semicolon layout: `MCPE;<name>;<protocol>;<version>;<online>;<max>;
    /// <uuid>;<second line>;<gamemode>[;...]`.
    ///
    /// Fields after the header are optional; a payload with at least four
    /// semicolon-separated fields is considered semicolon style.
    fn parse_semicolon(payload: &str) -> Option<Motd> {
        let fields: Vec<&str> = payload.split(';').collect();
        let is_semicolon = fields.first().is_some_and(|f| *f == "MCPE") || fields.len() >= 4;
        if !is_semicolon {
            return None;
        }
        // Field 0 is the edition marker, 1 the name, 2 protocol, 3 version,
        // 4 online, 5 max, 6 uuid (unused), 7 second line, 8 gamemode.
        let name = fields.get(1).copied().unwrap_or_default().to_string();
        let protocol = fields.get(2).and_then(|f| f.trim().parse::<i64>().ok());
        let version = fields.get(3).copied().unwrap_or_default().to_string();
        let players_online = fields.get(4).and_then(|f| f.trim().parse::<i64>().ok());
        let players_max = fields.get(5).and_then(|f| f.trim().parse::<i64>().ok());
        let second_line = fields
            .get(7)
            .map(|f| f.to_string())
            .filter(|f| !f.is_empty());
        let gamemode = fields
            .get(8)
            .map(|f| f.to_string())
            .filter(|f| !f.is_empty());
        Some(Motd {
            name,
            second_line,
            protocol,
            version,
            players_online,
            players_max,
            gamemode,
        })
    }

    /// JSON layout per the newer Bedrock MOTD format.
    fn parse_json(payload: &str) -> Result<Motd, MotdError> {
        let Ok(parsed) = serde_json::from_str::<MotdJson>(payload) else {
            return Err(MotdError::Unrecognized);
        };
        let name = json_display_text(&parsed.name).unwrap_or_default();
        let version = json_display_text(&parsed.version).unwrap_or_default();
        Ok(Motd {
            name,
            second_line: None,
            protocol: parsed.protocol,
            version,
            players_online: parsed.players.as_ref().and_then(|p| p.online),
            players_max: parsed.players.as_ref().and_then(|p| p.max),
            gamemode: parsed.gamemode,
        })
    }

    /// Renders the MOTD as Java server list description text.
    ///
    /// The second line, when present, is joined with a newline.
    pub fn description_text(&self) -> String {
        match &self.second_line {
            Some(second) => format!("{}\n{}", self.name, second),
            None => self.name.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_semicolon_layout() {
        let motd =
            Motd::parse("MCPE;BEDWARS & NEW GAME!;2259;1.26.70;9743;50000;uuid;Second;Survival")
                .unwrap_or_else(|e| panic!("parse failed: {e}"));
        assert_eq!(motd.name, "BEDWARS & NEW GAME!");
        assert_eq!(motd.protocol, Some(2259));
        assert_eq!(motd.version, "1.26.70");
        assert_eq!(motd.players_online, Some(9743));
        assert_eq!(motd.players_max, Some(50000));
        assert_eq!(motd.second_line.as_deref(), Some("Second"));
        assert_eq!(motd.gamemode.as_deref(), Some("Survival"));
    }

    #[test]
    fn semicolon_missing_optional_fields_still_parses() {
        let motd = Motd::parse("MCPE;Min;19132;1.21.0;3;50")
            .unwrap_or_else(|e| panic!("parse failed: {e}"));
        assert_eq!(motd.name, "Min");
        assert_eq!(motd.protocol, Some(19132));
        assert_eq!(motd.second_line, None);
        assert_eq!(motd.gamemode, None);
    }

    #[test]
    fn parses_json_layout() {
        let payload = r#"{"name":"Hive Games","protocol":2259,"version":"1.26.70","players":{"online":1234,"max":20000},"gamemode":"Survival"}"#;
        let motd = Motd::parse(payload).unwrap_or_else(|e| panic!("parse failed: {e}"));
        assert_eq!(motd.name, "Hive Games");
        assert_eq!(motd.players_online, Some(1234));
        assert_eq!(motd.players_max, Some(20000));
        assert_eq!(motd.gamemode.as_deref(), Some("Survival"));
    }

    #[test]
    fn parses_json_nested_name() {
        let payload =
            r#"{"name":{"raw":"Nested"},"version":{"raw":"9.9.9"},"players":{"online":1,"max":2}}"#;
        let motd = Motd::parse(payload).unwrap_or_else(|e| panic!("parse failed: {e}"));
        assert_eq!(motd.name, "Nested");
        assert_eq!(motd.version, "9.9.9");
    }

    #[test]
    fn rejects_empty_payload() {
        let err = Motd::parse("   ").unwrap_err();
        assert!(matches!(err, MotdError::Empty));
    }

    #[test]
    fn rejects_unrecognized_payload() {
        let err = Motd::parse("just one field").unwrap_err();
        assert!(matches!(err, MotdError::Unrecognized));
    }

    #[test]
    fn description_joins_second_line() {
        let motd = Motd::parse("MCPE;Line1;2259;1.26.70;1;2;uuid;Line2;Survival")
            .unwrap_or_else(|e| panic!("parse failed: {e}"));
        assert_eq!(motd.description_text(), "Line1\nLine2");
    }
}
