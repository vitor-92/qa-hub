//! A minimal server-sent events parser for the agents service's stream.

/// One dispatched event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseMessage {
    /// `message` when the stream gave no `event:` field.
    pub event: String,
    pub data: String,
    pub id: Option<String>,
}

/// Feeds bytes in as they arrive and returns complete events. Lines are split
/// on `\n` (with an optional `\r`) before they are decoded, so a UTF-8
/// character cut between two chunks is never decoded in halves.
#[derive(Debug, Default)]
pub struct SseParser {
    pending: Vec<u8>,
    event: Option<String>,
    data: Vec<String>,
    id: Option<String>,
}

impl SseParser {
    pub fn push(&mut self, chunk: &[u8]) -> Vec<SseMessage> {
        self.pending.extend_from_slice(chunk);
        let mut messages = Vec::new();
        while let Some(end) = self.pending.iter().position(|byte| *byte == b'\n') {
            let mut line: Vec<u8> = self.pending.drain(..=end).collect();
            line.pop();
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            let line = String::from_utf8_lossy(&line);
            if let Some(message) = self.line(&line) {
                messages.push(message);
            }
        }
        messages
    }

    fn line(&mut self, line: &str) -> Option<SseMessage> {
        if line.is_empty() {
            if self.data.is_empty() {
                self.event = None;
                return None;
            }
            return Some(SseMessage {
                event: self.event.take().unwrap_or_else(|| "message".to_owned()),
                data: std::mem::take(&mut self.data).join("\n"),
                id: self.id.clone(),
            });
        }
        if line.starts_with(':') {
            return None; // a comment, such as a keep-alive
        }
        let (field, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match field {
            "event" => self.event = Some(value.to_owned()),
            "data" => self.data.push(value.to_owned()),
            "id" => self.id = Some(value.to_owned()),
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_events_split_across_chunks() {
        let mut parser = SseParser::default();
        assert!(parser.push(b"event: progress\r\nda").is_empty());
        let messages =
            parser.push(b"ta: {\"a\":1}\r\n\r\n: keep-alive\n\nevent: done\ndata: x\ndata: y\n\n");
        assert_eq!(
            messages,
            [
                SseMessage {
                    event: "progress".into(),
                    data: "{\"a\":1}".into(),
                    id: None
                },
                SseMessage {
                    event: "done".into(),
                    data: "x\ny".into(),
                    id: None
                },
            ]
        );
    }

    #[test]
    fn keeps_multibyte_characters_cut_between_chunks() {
        let mut parser = SseParser::default();
        let bytes = "data: ação\n\n".as_bytes();
        let (first, second) = bytes.split_at(8);
        assert!(parser.push(first).is_empty());
        let messages = parser.push(second);
        assert_eq!(messages[0].data, "ação");
        assert_eq!(messages[0].event, "message");
    }
}
