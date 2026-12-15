//! The plugin runtime's message layer: JSON-RPC 2.0 over stdio (`SECURITY.md` §9.3,
//! Q-004 answered 2026-12-15: external processes only, JSON-RPC over stdio). Plugin
//! input and output are untrusted, so every message is parsed strictly and every
//! message the host sends is built from validated parts; a malformed message is
//! answered with the spec's error codes and never half-processed.
//!
//! Messages are one JSON value per line (newline-delimited JSON): the JSON-RPC 2.0
//! specification is transport agnostic and defines no framing for a stream, so the
//! frame is the host's choice. `serde_json` escapes newlines inside strings, so a
//! message can never span or end a frame early, and a reader needs one line. A frame
//! is bounded by `MAX_FRAME_BYTES` before it is parsed, so a plugin cannot make the
//! host buffer without limit.
//!
//! Batches are refused with "Invalid Request": one request, one reply keeps the host's
//! bookkeeping and per-message validation simple. Unknown members are ignored (the
//! specification does not forbid them) and the host never uses them. A request's id is
//! a string or an integer; `null` and fractional ids are refused, and the specification
//! discourages both. Methods starting with `rpc.` are reserved by the specification
//! and refused.
//!
//! The process host, per-call timeouts and OS resource limits (`SECURITY.md` §9.3) are
//! the next slice; this one has no I/O.

use serde_json::{Map, Value, json};

/// The largest message accepted from or sent to a plugin, in bytes, before its line
/// ends.
pub const MAX_FRAME_BYTES: usize = 1 << 20;

/// The longest method name accepted.
pub const MAX_METHOD_LEN: usize = 128;

/// The longest string request id accepted.
pub const MAX_ID_TEXT_LEN: usize = 64;

/// The specification's pre-defined error codes (`jsonrpc.org/specification`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ErrorCode {
    Parse,
    InvalidRequest,
    MethodNotFound,
    InvalidParams,
    Internal,
}

impl ErrorCode {
    pub fn value(self) -> i64 {
        match self {
            Self::Parse => -32700,
            Self::InvalidRequest => -32600,
            Self::MethodNotFound => -32601,
            Self::InvalidParams => -32602,
            Self::Internal => -32603,
        }
    }
}

/// The error member of a failed response.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct RpcError {
    code: i64,
    message: String,
    data: Option<Value>,
}

impl RpcError {
    /// An error response built from the specification's codes.
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code: code.value(),
            message: message.into(),
            data: None,
        }
    }

    /// A pre-defined error carries no data; an implementation-defined one may.
    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }

    pub fn code(&self) -> i64 {
        self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn data(&self) -> Option<&Value> {
        self.data.as_ref()
    }

    fn invalid_request(why: &str) -> Self {
        Self::new(ErrorCode::InvalidRequest, why)
    }
}

/// A request's id: the specification allows a string or a number and discourages
/// `null` and fractions; both are refused here and the reply repeats the id exactly.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum RequestId {
    Text(String),
    Number(i64),
}

impl RequestId {
    pub fn text(value: &str) -> Option<Self> {
        if value.is_empty() || value.len() > MAX_ID_TEXT_LEN || value.chars().any(char::is_control)
        {
            return None;
        }
        Some(Self::Text(value.to_owned()))
    }

    fn from_value(value: &Value) -> Option<Self> {
        match value {
            Value::String(text) => Self::text(text),
            Value::Number(number) => number.as_i64().map(Self::Number),
            _ => None,
        }
    }

    fn to_value(&self) -> Value {
        match self {
            Self::Text(text) => Value::String(text.clone()),
            Self::Number(number) => json!(number),
        }
    }
}

/// A method name as the specification defines it: a non-blank string; names
/// beginning with `rpc.` are reserved.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Method(String);

impl Method {
    pub fn new(name: &str) -> Option<Self> {
        if name.is_empty()
            || name.len() > MAX_METHOD_LEN
            || name.starts_with("rpc.")
            || name.chars().any(char::is_control)
        {
            return None;
        }
        Some(Self(name.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// One protocol message, already validated.
#[derive(Clone, PartialEq, Debug)]
pub enum Message {
    /// A call that expects a reply.
    Request {
        id: RequestId,
        method: Method,
        params: Option<Value>,
    },
    /// A call that does not: the receiver must not reply.
    Notification {
        method: Method,
        params: Option<Value>,
    },
    /// The reply to a request.
    Success { id: RequestId, result: Value },
    /// The reply that refuses a request, or a message that could not be read. The
    /// id is absent when the other side could not recover it and sent `null`.
    Failure {
        id: Option<RequestId>,
        error: RpcError,
    },
}

impl Message {
    fn to_value(&self) -> Value {
        let mut object = Map::new();
        object.insert("jsonrpc".to_owned(), json!("2.0"));
        match self {
            Self::Request { id, method, params } => {
                object.insert("id".to_owned(), id.to_value());
                object.insert("method".to_owned(), json!(method.as_str()));
                if let Some(params) = params {
                    object.insert("params".to_owned(), params.clone());
                }
            }
            Self::Notification { method, params } => {
                object.insert("method".to_owned(), json!(method.as_str()));
                if let Some(params) = params {
                    object.insert("params".to_owned(), params.clone());
                }
            }
            Self::Success { id, result } => {
                object.insert("id".to_owned(), id.to_value());
                object.insert("result".to_owned(), result.clone());
            }
            Self::Failure { id, error } => {
                object.insert(
                    "id".to_owned(),
                    match id {
                        Some(id) => id.to_value(),
                        None => Value::Null,
                    },
                );
                object.insert("error".to_owned(), error.to_value());
            }
        }
        Value::Object(object)
    }
}

impl RpcError {
    fn to_value(&self) -> Value {
        let mut object = Map::new();
        object.insert("code".to_owned(), json!(self.code));
        object.insert("message".to_owned(), json!(self.message));
        if let Some(data) = &self.data {
            object.insert("data".to_owned(), data.clone());
        }
        Value::Object(object)
    }
}

/// Why a message could not be encoded.
#[derive(Debug)]
pub enum EncodeError {
    /// The line would be longer than `MAX_FRAME_BYTES`, so the host must not send
    /// it: the other side refuses such a frame before parsing it.
    TooLong,
    /// `serde_json` refused the value.
    Json(serde_json::Error),
}

impl From<serde_json::Error> for EncodeError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

impl std::fmt::Display for EncodeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLong => {
                write!(
                    formatter,
                    "the message is longer than {MAX_FRAME_BYTES} bytes"
                )
            }
            Self::Json(error) => write!(formatter, "the message is not encodable: {error}"),
        }
    }
}

impl std::error::Error for EncodeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::TooLong => None,
            Self::Json(error) => Some(error),
        }
    }
}

/// Encodes one message as one line, trailing newline included. A string parameter
/// that holds a newline is escaped by `serde_json`, so the line is always one frame.
/// A line longer than `MAX_FRAME_BYTES` is refused, not truncated: the receiver
/// would refuse it anyway, and a host mistake should surface here.
pub fn encode(message: &Message) -> Result<String, EncodeError> {
    let mut line = serde_json::to_string(&message.to_value())?;
    if line.len() > MAX_FRAME_BYTES {
        return Err(EncodeError::TooLong);
    }
    line.push('\n');
    Ok(line)
}

/// Parses one frame, the line without its newline. Errors are the reply the host
/// sends back: "Parse error" for bytes that are not JSON or not UTF-8, "Invalid
/// Request" for JSON that is not a valid request, notification, or response.
pub fn decode(line: &[u8]) -> Result<Message, RpcError> {
    if line.len() > MAX_FRAME_BYTES {
        return Err(RpcError::new(
            ErrorCode::Parse,
            format!("the message is longer than {MAX_FRAME_BYTES} bytes"),
        ));
    }
    let text = std::str::from_utf8(line)
        .map_err(|_| RpcError::new(ErrorCode::Parse, "the message is not UTF-8"))?;
    let value: Value = serde_json::from_str(text)
        .map_err(|_| RpcError::new(ErrorCode::Parse, "the message is not JSON"))?;
    let Value::Object(object) = value else {
        return Err(RpcError::invalid_request(
            "a batch or a bare value is not a single message",
        ));
    };
    from_object(&object)
}

fn from_object(object: &Map<String, Value>) -> Result<Message, RpcError> {
    if object.get("jsonrpc") != Some(&json!("2.0")) {
        return Err(RpcError::invalid_request(r#"jsonrpc must be "2.0""#));
    }
    let has_id = object.contains_key("id");
    if let Some(method) = object.get("method") {
        let Some(method) = method.as_str().and_then(Method::new) else {
            return Err(RpcError::invalid_request("method is not a valid name"));
        };
        let params = params_of(object)?;
        return if has_id {
            let id = object
                .get("id")
                .and_then(RequestId::from_value)
                .ok_or_else(|| RpcError::invalid_request("id is not a string or an integer"))?;
            Ok(Message::Request { id, method, params })
        } else {
            Ok(Message::Notification { method, params })
        };
    }
    let result = object.get("result");
    let error = object.get("error");
    match (result, error) {
        (Some(_), Some(_)) => Err(RpcError::invalid_request(
            "result and error cannot both be present",
        )),
        (None, None) => Err(RpcError::invalid_request(
            "a response needs result or error",
        )),
        (Some(result), None) => Ok(Message::Success {
            id: response_id(object)?
                .ok_or_else(|| RpcError::invalid_request("a success needs the request's id"))?,
            result: result.clone(),
        }),
        (None, Some(error)) => Ok(Message::Failure {
            id: response_id(object)?,
            error: error_of(error)?,
        }),
    }
}

/// `params` is optional and, when present, is an array (by position) or an object
/// (by name), as the specification defines.
fn params_of(object: &Map<String, Value>) -> Result<Option<Value>, RpcError> {
    match object.get("params") {
        None => Ok(None),
        Some(params @ (Value::Array(_) | Value::Object(_))) => Ok(Some(params.clone())),
        Some(_) => Err(RpcError::invalid_request(
            "params is neither an array nor an object",
        )),
    }
}

/// A response's id is required; `null` says the other side could not recover the
/// request's id (the specification's case for a parse error or an invalid request).
fn response_id(object: &Map<String, Value>) -> Result<Option<RequestId>, RpcError> {
    match object.get("id") {
        None => Err(RpcError::invalid_request("a response needs an id")),
        Some(Value::Null) => Ok(None),
        Some(value) => RequestId::from_value(value)
            .map(Some)
            .ok_or_else(|| RpcError::invalid_request("id is not a string or an integer")),
    }
}

fn error_of(value: &Value) -> Result<RpcError, RpcError> {
    let Value::Object(error) = value else {
        return Err(RpcError::invalid_request("error is not an object"));
    };
    let Some(code) = error.get("code").and_then(Value::as_i64) else {
        return Err(RpcError::invalid_request("error.code is not an integer"));
    };
    let Some(message) = error.get("message").and_then(Value::as_str) else {
        return Err(RpcError::invalid_request("error.message is not a string"));
    };
    Ok(RpcError {
        code,
        message: message.to_owned(),
        data: error.get("data").cloned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(method: &str, params: Value) -> Message {
        Message::Request {
            id: RequestId::Number(1),
            method: Method::new(method).expect("method"),
            params: Some(params),
        }
    }

    fn roundtrip(message: &Message) -> Message {
        let line = encode(message).expect("encodes");
        let body = line.strip_suffix('\n').expect("ends with a newline");
        assert!(!body.contains('\n'), "one frame is one line");
        decode(body.as_bytes()).expect("decodes")
    }

    #[test]
    fn a_request_roundtrips() {
        let message = request("inventory.scan", json!({"target": "C:\\"}));
        assert_eq!(roundtrip(&message), message);
        let by_position = request("inventory.scan", json!(["C:\\"]));
        assert_eq!(roundtrip(&by_position), by_position);
        let without_params = Message::Request {
            id: RequestId::Text("call-1".to_owned()),
            method: Method::new("inventory.scan").expect("method"),
            params: None,
        };
        assert_eq!(roundtrip(&without_params), without_params);
    }

    #[test]
    fn a_notification_roundtrips_and_has_no_id() {
        let message = Message::Notification {
            method: Method::new("progress").expect("method"),
            params: Some(json!([1, 2])),
        };
        let line = encode(&message).expect("encodes");
        assert!(!line.contains("\"id\""), "a notification carries no id");
        assert_eq!(roundtrip(&message), message);
    }

    #[test]
    fn a_success_roundtrips() {
        let message = Message::Success {
            id: RequestId::Number(7),
            result: json!({"items": 12}),
        };
        assert_eq!(roundtrip(&message), message);
    }

    #[test]
    fn a_failure_roundtrips_with_and_without_an_id() {
        let with_id = Message::Failure {
            id: Some(RequestId::Text("x".to_owned())),
            error: RpcError::new(ErrorCode::MethodNotFound, "no such method"),
        };
        assert_eq!(roundtrip(&with_id), with_id);
        let without_id = Message::Failure {
            id: None,
            error: RpcError::new(ErrorCode::Parse, "not JSON"),
        };
        let line = encode(&without_id).expect("encodes");
        assert!(line.contains("\"id\":null"), "a lost id is null");
        assert_eq!(roundtrip(&without_id), without_id);
    }

    #[test]
    fn an_implementation_error_carries_data() {
        let message = Message::Failure {
            id: Some(RequestId::Number(1)),
            error: RpcError::new(ErrorCode::Internal, "failed").with_data(json!({"why": "io"})),
        };
        assert_eq!(roundtrip(&message), message);
    }

    #[test]
    fn a_newline_inside_a_string_stays_one_frame() {
        let message = request("echo", json!({"text": "a\nb"}));
        let line = encode(&message).expect("encodes");
        assert_eq!(
            line.matches('\n').count(),
            1,
            "only the trailing newline is raw"
        );
        assert_eq!(roundtrip(&message), message);
    }

    #[test]
    fn integer_ids_keep_their_value() {
        let message = Message::Success {
            id: RequestId::Number(i64::MAX),
            result: Value::Null,
        };
        assert_eq!(roundtrip(&message), message);
        let message = Message::Success {
            id: RequestId::Number(i64::MIN),
            result: Value::Null,
        };
        assert_eq!(roundtrip(&message), message);
    }

    #[test]
    fn error_codes_are_the_specifications() {
        assert_eq!(ErrorCode::Parse.value(), -32700);
        assert_eq!(ErrorCode::InvalidRequest.value(), -32600);
        assert_eq!(ErrorCode::MethodNotFound.value(), -32601);
        assert_eq!(ErrorCode::InvalidParams.value(), -32602);
        assert_eq!(ErrorCode::Internal.value(), -32603);
    }

    #[test]
    fn a_message_that_is_not_json_is_a_parse_error() {
        let error = decode(b"{").expect_err("refused");
        assert_eq!(error.code(), -32700);
        let error = decode(b"\xff\xfe").expect_err("refused");
        assert_eq!(error.code(), -32700);
    }

    #[test]
    fn a_batch_is_refused() {
        let error = decode(br#"[{"jsonrpc":"2.0","id":1,"method":"a"}]"#).expect_err("refused");
        assert_eq!(error.code(), -32600);
    }

    #[test]
    fn an_oversized_frame_is_refused_without_parsing_it() {
        let line = vec![b' '; MAX_FRAME_BYTES + 1];
        let error = decode(&line).expect_err("refused");
        assert_eq!(error.code(), -32700);
    }

    #[test]
    fn a_reply_longer_than_the_frame_limit_is_refused_at_encode() {
        let padding = |extra: usize| Message::Success {
            id: RequestId::text("1").expect("id"),
            result: Value::String("a".repeat(extra)),
        };
        let base = encode(&padding(0)).expect("encodes").len() - 1;
        let exact = padding(MAX_FRAME_BYTES - base);
        let line = encode(&exact).expect("exactly at the limit");
        assert_eq!(line.len(), MAX_FRAME_BYTES + 1);
        assert_eq!(decode(&line.as_bytes()[..MAX_FRAME_BYTES]), Ok(exact));
        assert!(matches!(
            encode(&padding(MAX_FRAME_BYTES - base + 1)),
            Err(EncodeError::TooLong)
        ));
    }

    #[test]
    fn a_wrong_or_missing_version_is_refused() {
        let error = decode(br#"{"jsonrpc":"1.0","id":1,"method":"a"}"#).expect_err("refused");
        assert_eq!(error.code(), -32600);
        assert_eq!(error.message(), r#"jsonrpc must be "2.0""#);
        let error = decode(br#"{"id":1,"method":"a"}"#).expect_err("refused");
        assert_eq!(error.code(), -32600);
    }

    #[test]
    fn a_null_or_fractional_id_is_refused() {
        let error = decode(br#"{"jsonrpc":"2.0","id":null,"method":"a"}"#).expect_err("refused");
        assert_eq!(error.code(), -32600);
        let error = decode(br#"{"jsonrpc":"2.0","id":1.5,"method":"a"}"#).expect_err("refused");
        assert_eq!(error.code(), -32600);
        let error = decode(br#"{"jsonrpc":"2.0","id":true,"method":"a"}"#).expect_err("refused");
        assert_eq!(error.code(), -32600);
    }

    #[test]
    fn an_invalid_method_is_refused() {
        for line in [
            br#"{"jsonrpc":"2.0","id":1,"method":""}"#.as_slice(),
            br#"{"jsonrpc":"2.0","id":1,"method":"rpc.echo"}"#.as_slice(),
            br#"{"jsonrpc":"2.0","id":1,"method":"a\u0000b"}"#.as_slice(),
            br#"{"jsonrpc":"2.0","id":1,"method":5}"#.as_slice(),
        ] {
            let error = decode(line).expect_err("refused");
            assert_eq!(error.code(), -32600);
        }
    }

    #[test]
    fn scalar_params_are_refused() {
        let error =
            decode(br#"{"jsonrpc":"2.0","id":1,"method":"a","params":5}"#).expect_err("refused");
        assert_eq!(error.code(), -32600);
    }

    #[test]
    fn a_response_needs_exactly_one_of_result_and_error() {
        let error = decode(br#"{"jsonrpc":"2.0","id":1}"#).expect_err("refused");
        assert_eq!(error.code(), -32600);
        let error = decode(
            br#"{"jsonrpc":"2.0","id":1,"result":null,"error":{"code":-32603,"message":"x"}}"#,
        )
        .expect_err("refused");
        assert_eq!(error.code(), -32600);
    }

    #[test]
    fn a_malformed_error_member_is_refused() {
        for line in [
            br#"{"jsonrpc":"2.0","id":1,"error":5}"#.as_slice(),
            br#"{"jsonrpc":"2.0","id":1,"error":{"message":"x"}}"#.as_slice(),
            br#"{"jsonrpc":"2.0","id":1,"error":{"code":-32603}}"#.as_slice(),
        ] {
            let error = decode(line).expect_err("refused");
            assert_eq!(error.code(), -32600);
        }
    }

    #[test]
    fn a_data_member_is_accepted_on_any_error() {
        let message =
            decode(br#"{"jsonrpc":"2.0","id":1,"error":{"code":-32603,"message":"x","data":1}}"#)
                .expect("a failure");
        let Message::Failure { error, .. } = message else {
            panic!("a failure");
        };
        assert_eq!(error.data(), Some(&json!(1)));
    }

    #[test]
    fn a_null_response_id_is_accepted() {
        let message =
            decode(br#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"not JSON"}}"#)
                .expect("a failure");
        assert_eq!(
            message,
            Message::Failure {
                id: None,
                error: RpcError::new(ErrorCode::Parse, "not JSON"),
            }
        );
        let error = decode(br#"{"jsonrpc":"2.0","result":null}"#).expect_err("refused");
        assert_eq!(error.code(), -32600);
    }

    #[test]
    fn unknown_members_are_ignored() {
        let message =
            decode(br#"{"jsonrpc":"2.0","id":1,"method":"a","extra":{"x":1}}"#).expect("a request");
        assert_eq!(
            message,
            Message::Request {
                id: RequestId::Number(1),
                method: Method::new("a").expect("method"),
                params: None,
            }
        );
    }

    #[test]
    fn an_implementation_defined_error_range_is_accepted() {
        let message = decode(
            br#"{"jsonrpc":"2.0","id":2,"error":{"code":-32050,"message":"slow","data":{"s":5}}}"#,
        )
        .expect("a failure");
        let Message::Failure { id, error } = message else {
            panic!("a failure");
        };
        assert_eq!(id, Some(RequestId::Number(2)));
        assert_eq!(error.code(), -32050);
        assert_eq!(error.data(), Some(&json!({"s": 5})));
    }

    #[test]
    fn a_control_character_in_a_text_id_is_refused() {
        assert_eq!(RequestId::text("a\nb"), None);
        assert_eq!(RequestId::text(""), None);
        assert_eq!(RequestId::text(&"a".repeat(MAX_ID_TEXT_LEN + 1)), None);
    }
}
