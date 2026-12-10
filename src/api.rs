//! Cliente HTTP para o servidor `biplas_server_claude`. O servidor busca os
//! dados no eGestor e no Trello e guarda no banco; este programa só lê o que
//! está lá e grava os próprios dados (colunas, simulações, realizado parcial).

use std::{sync::OnceLock, time::Duration};

use anyhow::{Context, Result};
use reqwest::{
    Method,
    header::{HeaderMap, HeaderValue},
};
use serde::{Serialize, de::DeserializeOwned};

/// Endereço do servidor, sem o `/api` (aba Configurações, `BIPLAS_SERVER_URL` ou o padrão).
pub fn url_servidor() -> String {
    crate::config::url_servidor()
}

/// Identifica este programa aberto. O servidor devolve nos avisos de mudança,
/// e assim o programa ignora o aviso das mudanças que ele mesmo fez.
pub fn cliente_id() -> &'static str {
    static ID: OnceLock<String> = OnceLock::new();
    ID.get_or_init(|| {
        let agora = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        format!("panorama-{}-{}", std::process::id(), agora.as_nanos())
    })
}

/// Cliente HTTP que já manda o `x-api-key` (quando `BIPLAS_API_KEY` está
/// definida) e o `x-cliente-id`. `None` = sem tempo limite.
pub fn cliente_http(tempo_limite: Option<Duration>) -> Result<reqwest::blocking::Client> {
    let mut headers = HeaderMap::new();
    if let Ok(chave) = std::env::var("BIPLAS_API_KEY") {
        let mut valor = HeaderValue::from_str(chave.trim()).context("BIPLAS_API_KEY tem caracteres inválidos")?;
        valor.set_sensitive(true);
        headers.insert("x-api-key", valor);
    }
    headers.insert("x-cliente-id", HeaderValue::from_str(cliente_id()).expect("id só com ASCII"));
    // Quem está usando: vai para o histórico e para a lista de usuários ativos.
    // Codificado porque header só aceita ASCII ("João" → "Jo%C3%A3o").
    let codificado = |s: String| HeaderValue::from_str(&crate::historico::codificar(&s)).expect("codificado é ASCII");
    headers.insert("x-programa", HeaderValue::from_static(crate::historico::PROGRAMA));
    headers.insert("x-usuario", codificado(crate::conta::nome_em_uso()));
    if let Some(t) = crate::conta::token()
        && let Ok(mut valor) = HeaderValue::from_str(&format!("Bearer {t}"))
    {
        valor.set_sensitive(true);
        headers.insert(reqwest::header::AUTHORIZATION, valor);
    }
    headers.insert("x-maquina", codificado(crate::config::maquina()));
    Ok(reqwest::blocking::Client::builder().timeout(tempo_limite).default_headers(headers).build()?)
}

/// O servidor respondeu com erro. `msg` é só a mensagem dele (ex.: "Usuário ou senha incorretos.").
#[derive(Debug)]
pub struct ErroHttp {
    pub status: u16,
    pub msg: String,
    texto: String,
}

impl std::fmt::Display for ErroHttp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.texto)
    }
}

impl std::error::Error for ErroHttp {}

pub struct Servidor {
    http: reqwest::blocking::Client,
    raiz: String,
}

impl Servidor {
    pub fn new() -> Result<Self> {
        Ok(Self { http: cliente_http(Some(Duration::from_secs(60)))?, raiz: url_servidor() })
    }

    /// GET em `{raiz}{caminho}` (ex.: `/api/sync`).
    pub fn get<T: DeserializeOwned>(&self, caminho: &str) -> Result<T> {
        let resp = self.requisitar(Method::GET, caminho, None::<&()>)?;
        resp.json().with_context(|| format!("Resposta inválida do servidor em {caminho}"))
    }

    /// POST/PUT/DELETE em `{raiz}{caminho}`, com corpo JSON opcional.
    /// Devolve o corpo da resposta, se houver.
    pub fn enviar<C: Serialize>(&self, metodo: Method, caminho: &str, corpo: Option<&C>) -> Result<Option<serde_json::Value>> {
        let resp = self.requisitar(metodo, caminho, corpo)?;
        let texto = resp.text().with_context(|| format!("Resposta incompleta do servidor em {caminho}"))?;
        if texto.trim().is_empty() {
            return Ok(None);
        }
        Ok(Some(serde_json::from_str(&texto).with_context(|| format!("Resposta inválida do servidor em {caminho}"))?))
    }

    /// POST de um arquivo: o corpo são os bytes dele, com o tipo em `Content-Type`.
    /// Com mais tempo que o normal: o arquivo pode ser grande.
    pub fn enviar_arquivo(&self, caminho: &str, tipo: &str, bytes: Vec<u8>) -> Result<serde_json::Value> {
        let http = cliente_http(Some(Duration::from_secs(600)))?;
        let req = http.post(format!("{}{caminho}", self.raiz)).header(reqwest::header::CONTENT_TYPE, tipo).body(bytes);
        let resp = self.conferir(Method::POST, caminho, req)?;
        resp.json().with_context(|| format!("Resposta inválida do servidor em {caminho}"))
    }

    /// GET de um arquivo: os bytes como vieram.
    pub fn baixar(&self, caminho: &str) -> Result<Vec<u8>> {
        let http = cliente_http(Some(Duration::from_secs(600)))?;
        let resp = self.conferir(Method::GET, caminho, http.get(format!("{}{caminho}", self.raiz)))?;
        Ok(resp.bytes().with_context(|| format!("Resposta incompleta do servidor em {caminho}"))?.to_vec())
    }

    fn requisitar<C: Serialize>(&self, metodo: Method, caminho: &str, corpo: Option<&C>) -> Result<reqwest::blocking::Response> {
        let url = format!("{}{caminho}", self.raiz);
        let mut req = self.http.request(metodo.clone(), &url);
        if let Some(c) = corpo {
            req = req.json(c);
        }
        self.conferir(metodo, caminho, req)
    }

    /// Envia o pedido e transforma resposta de erro em [`ErroHttp`].
    fn conferir(&self, metodo: Method, caminho: &str, req: reqwest::blocking::RequestBuilder) -> Result<reqwest::blocking::Response> {
        let resp = req
            .send()
            .with_context(|| format!("Não consegui conectar ao servidor em {}. Ele está rodando?", self.raiz))?;
        let status = resp.status();
        if !status.is_success() {
            // O servidor responde {"erro": "..."}; mostra só a mensagem.
            let corpo = resp.text().unwrap_or_default();
            let msg = serde_json::from_str::<serde_json::Value>(&corpo)
                .ok()
                .and_then(|v| v["erro"].as_str().map(String::from))
                .unwrap_or(corpo);
            return Err(ErroHttp { status: status.as_u16(), texto: format!("{metodo} {caminho} → {status}: {msg}"), msg }.into());
        }
        Ok(resp)
    }
}
