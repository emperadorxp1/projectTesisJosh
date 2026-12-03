//! Adaptador de OpenAI Responses API (`POST /v1/responses`) para clasificación y respuestas.
//!
//! Verificado en la documentación oficial (2026-12-03, D-027): campos `model`, `instructions`,
//! `input`, `stream`, `max_output_tokens`, `store`, `reasoning.effort` y `text.format` con
//! `json_schema`; evento de streaming `response.output_text.delta` (texto en `delta`),
//! `response.completed` y `error`. Los demás eventos terminales (`response.failed`,
//! `response.incomplete`) no se pudieron confirmar: se tratan si llegan y, si el flujo termina
//! sin `response.completed`, la respuesta se da por fallida. Cancelar = cerrar la conexión.
//!
//! La clave solo vive en este adaptador; nunca se registra ni llega a la interfaz.

use std::io::{BufRead, BufReader};
use std::time::Duration;

use reqwest::blocking::Client;
use serde_json::{Value, json};

use crate::domain::ports::{LanguageModel, LlmError, LlmErrorKind, LlmRequest};

const ENDPOINT: &str = "https://api.openai.com/v1/responses";
const COMPLETE_TIMEOUT: Duration = Duration::from_secs(20);
const STREAM_TIMEOUT: Duration = Duration::from_secs(60);

pub struct OpenAiLanguageModel {
    key: String,
    client: Client,
}

impl OpenAiLanguageModel {
    pub fn new(key: String) -> Result<Self, LlmError> {
        let client = Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .build()
            .map_err(|e| LlmError::new(LlmErrorKind::Network, format!("cliente HTTP: {e}")))?;
        Ok(Self { key, client })
    }

    fn post(
        &self,
        body: &Value,
        timeout: Duration,
    ) -> Result<reqwest::blocking::Response, LlmError> {
        let resp = self
            .client
            .post(ENDPOINT)
            .bearer_auth(&self.key)
            .header("Content-Type", "application/json")
            .timeout(timeout)
            .body(body.to_string())
            .send()
            .map_err(map_transport)?;
        let status = resp.status().as_u16();
        if status >= 400 {
            let text = resp.text().unwrap_or_default();
            return Err(map_http_error(status, &text));
        }
        Ok(resp)
    }
}

/// Cuerpo de la petición (sin almacenamiento en OpenAI: `store: false`).
pub fn request_body(req: &LlmRequest, stream: bool) -> Value {
    let mut body = json!({
        "model": req.model,
        "instructions": req.instructions,
        "input": req.input,
        "max_output_tokens": req.max_output_tokens,
        "store": false,
        "stream": stream,
    });
    if let Some(effort) = req.reasoning_effort.as_deref().filter(|e| !e.is_empty()) {
        body["reasoning"] = json!({ "effort": effort });
    }
    if let Some((name, schema)) = &req.json_schema {
        body["text"] = json!({
            "format": { "type": "json_schema", "name": name, "schema": schema, "strict": true }
        });
    }
    body
}

fn map_transport(e: reqwest::Error) -> LlmError {
    if e.is_timeout() {
        LlmError::new(LlmErrorKind::Timeout, "OpenAI no respondió a tiempo")
    } else {
        LlmError::new(LlmErrorKind::Network, "no se pudo conectar con OpenAI")
    }
}

/// Error HTTP → error del dominio. El mensaje del proveedor no contiene la conversación.
pub fn map_http_error(status: u16, body: &str) -> LlmError {
    let provider_msg = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|v| v["error"]["message"].as_str().map(String::from))
        .unwrap_or_default();
    let (kind, msg) = match status {
        401 | 403 => (
            LlmErrorKind::Auth,
            "clave de OpenAI no válida o sin permisos",
        ),
        429 => (
            LlmErrorKind::RateLimit,
            "límite de uso o de gasto de OpenAI alcanzado",
        ),
        400 | 404 | 422 => (LlmErrorKind::Invalid, "OpenAI rechazó la petición"),
        _ if status >= 500 => (LlmErrorKind::Server, "OpenAI no está disponible"),
        _ => (LlmErrorKind::Invalid, "respuesta inesperada de OpenAI"),
    };
    let message = if provider_msg.is_empty() {
        format!("{msg} (HTTP {status})")
    } else {
        // Se acota: puede citar parámetros (p. ej. un modelo inexistente), nunca la conversación.
        // Con una clave errónea, OpenAI cita parte de ella: se redacta antes de mostrarla o
        // registrarla.
        let short: String = crate::logging::redact(&provider_msg)
            .chars()
            .take(200)
            .collect();
        format!("{msg} (HTTP {status}): {short}")
    };
    LlmError::new(kind, message)
}

/// Texto de una respuesta no streaming: concatena los `output_text` de los mensajes.
pub fn output_text(v: &Value) -> Result<String, LlmError> {
    if let Some(status) = v["status"].as_str()
        && status != "completed"
    {
        return Err(LlmError::new(
            LlmErrorKind::Invalid,
            format!("respuesta {status} de OpenAI"),
        ));
    }
    let mut out = String::new();
    for item in v["output"].as_array().into_iter().flatten() {
        if item["type"] != "message" {
            continue;
        }
        for c in item["content"].as_array().into_iter().flatten() {
            if c["type"] == "output_text"
                && let Some(t) = c["text"].as_str()
            {
                out.push_str(t);
            }
        }
    }
    if out.is_empty() {
        return Err(LlmError::new(
            LlmErrorKind::Invalid,
            "OpenAI devolvió una respuesta vacía",
        ));
    }
    Ok(out)
}

/// Lee un flujo SSE de la Responses API. Devuelve el texto completo, o error si llega un evento
/// de error, si `on_delta` cancela o si el flujo termina sin `response.completed`.
pub fn read_sse(
    reader: impl BufRead,
    on_delta: &mut dyn FnMut(&str) -> bool,
) -> Result<String, LlmError> {
    let mut text = String::new();
    let mut data = String::new();
    for line in reader.lines() {
        let line = line.map_err(|e| {
            if e.kind() == std::io::ErrorKind::TimedOut {
                LlmError::new(LlmErrorKind::Timeout, "OpenAI dejó de responder")
            } else {
                LlmError::new(LlmErrorKind::Network, "se cortó la conexión con OpenAI")
            }
        })?;
        if let Some(rest) = line.strip_prefix("data:") {
            data.push_str(rest.trim_start());
            continue;
        }
        if !line.is_empty() || data.is_empty() {
            continue; // `event:`, comentarios o líneas sueltas
        }
        let event: Value = match serde_json::from_str(&data) {
            Ok(v) => v,
            Err(_) => {
                data.clear();
                continue;
            }
        };
        data.clear();
        match event["type"].as_str().unwrap_or_default() {
            "response.output_text.delta" => {
                if let Some(d) = event["delta"].as_str() {
                    text.push_str(d);
                    if !on_delta(d) {
                        return Err(LlmError::new(
                            LlmErrorKind::Cancelled,
                            "respuesta cancelada",
                        ));
                    }
                }
            }
            "response.completed" => return Ok(text),
            "response.incomplete" => {
                return Err(LlmError::new(
                    LlmErrorKind::Invalid,
                    "respuesta incompleta de OpenAI",
                ));
            }
            "response.failed" => {
                let msg = event["response"]["error"]["message"]
                    .as_str()
                    .unwrap_or("error del modelo");
                return Err(LlmError::new(
                    LlmErrorKind::Server,
                    format!(
                        "OpenAI falló: {}",
                        msg.chars().take(200).collect::<String>()
                    ),
                ));
            }
            "error" => {
                let msg = event["message"]
                    .as_str()
                    .or(event["error"]["message"].as_str())
                    .unwrap_or("error de OpenAI");
                return Err(LlmError::new(
                    LlmErrorKind::Server,
                    format!("OpenAI: {}", msg.chars().take(200).collect::<String>()),
                ));
            }
            _ => {}
        }
    }
    Err(LlmError::new(
        LlmErrorKind::Invalid,
        "el flujo de OpenAI terminó sin completar",
    ))
}

impl LanguageModel for OpenAiLanguageModel {
    fn complete(&self, req: &LlmRequest) -> Result<String, LlmError> {
        let resp = self.post(&request_body(req, false), COMPLETE_TIMEOUT)?;
        let text = resp.text().map_err(map_transport)?;
        let v: Value = serde_json::from_str(&text)
            .map_err(|_| LlmError::new(LlmErrorKind::Invalid, "JSON no válido de OpenAI"))?;
        output_text(&v)
    }

    fn stream(
        &self,
        req: &LlmRequest,
        on_delta: &mut dyn FnMut(&str) -> bool,
    ) -> Result<String, LlmError> {
        let resp = self.post(&request_body(req, true), STREAM_TIMEOUT)?;
        // Al salir (incluida la cancelación) se suelta la respuesta y se cierra la conexión.
        read_sse(BufReader::new(resp), on_delta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(schema: bool) -> LlmRequest {
        LlmRequest {
            model: "gpt-6-luna".into(),
            instructions: "sistema".into(),
            input: "datos".into(),
            max_output_tokens: 200,
            reasoning_effort: Some("none".into()),
            json_schema: schema.then(|| ("clasificacion".into(), json!({"type": "object"}))),
        }
    }

    #[test]
    fn body_disables_storage_and_sets_schema() {
        let b = request_body(&req(true), true);
        assert_eq!(b["store"], false);
        assert_eq!(b["stream"], true);
        assert_eq!(b["reasoning"]["effort"], "none");
        assert_eq!(b["text"]["format"]["type"], "json_schema");
        assert_eq!(b["text"]["format"]["strict"], true);
        let plain = request_body(
            &LlmRequest {
                reasoning_effort: Some(String::new()),
                ..req(false)
            },
            false,
        );
        assert!(plain.get("text").is_none() && plain.get("reasoning").is_none());
    }

    #[test]
    fn parses_stream_deltas_until_completed() {
        let sse = "event: response.created\ndata: {\"type\":\"response.created\"}\n\n\
                   event: response.output_text.delta\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"Hola\"}\n\n\
                   : comentario\n\
                   data: {\"type\":\"response.output_text.delta\",\"delta\":\" mundo\"}\n\n\
                   data: {\"type\":\"response.completed\",\"response\":{}}\n\n";
        let mut seen = Vec::new();
        let text = read_sse(sse.as_bytes(), &mut |d| {
            seen.push(d.to_string());
            true
        })
        .unwrap();
        assert_eq!(text, "Hola mundo");
        assert_eq!(seen, ["Hola", " mundo"]);
    }

    #[test]
    fn stream_errors_cancellation_and_truncation() {
        let delta = "data: {\"type\":\"response.output_text.delta\",\"delta\":\"x\"}\n\n";
        let e = read_sse(delta.as_bytes(), &mut |_| false).unwrap_err();
        assert_eq!(e.kind, LlmErrorKind::Cancelled);
        let e = read_sse(delta.as_bytes(), &mut |_| true).unwrap_err();
        assert_eq!(e.kind, LlmErrorKind::Invalid, "sin response.completed");
        let err = "data: {\"type\":\"error\",\"message\":\"overloaded\"}\n\n";
        assert_eq!(
            read_sse(err.as_bytes(), &mut |_| true).unwrap_err().kind,
            LlmErrorKind::Server
        );
        let inc = "data: {\"type\":\"response.incomplete\"}\n\n";
        assert_eq!(
            read_sse(inc.as_bytes(), &mut |_| true).unwrap_err().kind,
            LlmErrorKind::Invalid
        );
    }

    #[test]
    fn maps_http_errors() {
        assert_eq!(map_http_error(401, "").kind, LlmErrorKind::Auth);
        let e = map_http_error(
            429,
            r#"{"error":{"message":"Rate limit reached","code":"rate_limit"}}"#,
        );
        assert_eq!(e.kind, LlmErrorKind::RateLimit);
        assert!(e.message.contains("Rate limit reached"));
        assert_eq!(map_http_error(503, "x").kind, LlmErrorKind::Server);
        assert_eq!(map_http_error(400, "{}").kind, LlmErrorKind::Invalid);
        let e = map_http_error(
            401,
            r#"{"error":{"message":"Incorrect API key provided: sk-proj-AbCdEf123. You can find your API key at https://platform.openai.com."}}"#,
        );
        assert!(!e.message.contains("AbCdEf123"), "{}", e.message);
        assert!(e.message.contains("sk-***"));
    }

    #[test]
    fn extracts_output_text() {
        let v = json!({"status":"completed","output":[
            {"type":"reasoning","summary":[]},
            {"type":"message","content":[{"type":"output_text","text":"{\"a\":1}"}]}
        ]});
        assert_eq!(output_text(&v).unwrap(), "{\"a\":1}");
        assert!(output_text(&json!({"status":"incomplete","output":[]})).is_err());
        assert!(output_text(&json!({"status":"completed","output":[]})).is_err());
    }
}
