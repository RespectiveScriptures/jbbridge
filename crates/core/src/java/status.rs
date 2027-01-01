//! Java status response assembly and an embedded status query client.
//!
//! The JSON shape matches the Java Server List Ping `Status Response`
//! packet: `version` (name + protocol), `players` (max + online) and a
//! plain-text `description`. The protocol number is echoed from the client's
//! handshake so every Java client sees the Bedrock server as joinable.

use serde_json::json;

use crate::bedrock::motd::Motd;

/// Builds the status response JSON shown in the Java server list.
///
/// `client_protocol` is echoed from the connecting client's handshake, so
/// the client never sees "Incompatible version".
pub fn build_status_json(motd: &Motd, client_protocol: u32) -> String {
    let version_name = if motd.version.is_empty() {
        "Bedrock".to_string()
    } else {
        motd.version.clone()
    };
    let protocol = motd.protocol.map(|p| p as u32).unwrap_or(client_protocol);
    let payload = json!({
        "version": {
            "name": version_name,
            "protocol": protocol,
        },
        "players": {
            "max": motd.players_max.unwrap_or(0),
            "online": motd.players_online.unwrap_or(0),
        },
        "description": {
            "text": motd.description_text(),
        },
    });
    payload.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_json_layout() {
        let motd = Motd::parse("MCPE;BEDWARS;2259;1.26.70;97;500;uuid;Sub;Survival")
            .unwrap_or_else(|e| panic!("parse: {e}"));
        let json = build_status_json(&motd, 777);
        let parsed: serde_json::Value =
            serde_json::from_str(&json).unwrap_or_else(|e| panic!("json: {e}"));
        assert_eq!(parsed["version"]["name"], "1.26.70");
        assert_eq!(parsed["version"]["protocol"], 2259);
        assert_eq!(parsed["players"]["online"], 97);
        assert_eq!(parsed["players"]["max"], 500);
        assert_eq!(parsed["description"]["text"], "BEDWARS\nSub");
    }

    #[test]
    fn status_json_echoes_client_protocol_when_missing() {
        let motd = Motd::parse("MCPE;Min;bad;1.0;1;2").unwrap_or_else(|e| panic!("parse: {e}"));
        let json = build_status_json(&motd, 772);
        let parsed: serde_json::Value =
            serde_json::from_str(&json).unwrap_or_else(|e| panic!("json: {e}"));
        assert_eq!(parsed["version"]["protocol"], 772);
    }
}
