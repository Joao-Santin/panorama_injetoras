//! Histórico das ações dos usuários e programas abertos agora, lidos do
//! servidor (`/api/historico` e `/api/clientes`). Quem grava o histórico é o
//! servidor, a cada ação; aqui só se lê e se descreve.

use std::collections::HashMap;

use anyhow::Result;
use chrono::{DateTime, Local};
use serde::Deserialize;
use serde_json::Value;

use crate::{api::Servidor, colunas, fmt, modelo::Produto};

pub const PROGRAMA: &str = "panorama";
/// Registros por página do histórico.
pub const POR_PAGINA: usize = 100;

#[derive(Debug, Clone, Deserialize)]
pub struct Registro {
    pub id: i64,
    pub em: String,
    pub usuario: Option<String>,
    pub maquina: Option<String>,
    pub ip: Option<String>,
    pub acao: String,
    #[serde(default)]
    pub detalhe: Value,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClienteAtivo {
    pub usuario: Option<String>,
    pub maquina: Option<String>,
    pub ip: Option<String>,
    pub cliente_id: Option<String>,
    pub conectado_em: String,
}

/// Codifica para a URL (percent-encoding UTF-8).
pub fn codificar(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Uma página do histórico do panorama: de `usuario` (ou de todos), antes do id `antes_de`.
pub fn buscar(usuario: Option<&str>, antes_de: Option<i64>) -> Result<Vec<Registro>> {
    let mut caminho = format!("/api/historico?programa={PROGRAMA}&limite={POR_PAGINA}");
    if let Some(u) = usuario {
        caminho.push_str(&format!("&usuario={}", codificar(u)));
    }
    if let Some(id) = antes_de {
        caminho.push_str(&format!("&antes_de={id}"));
    }
    Servidor::new()?.get(&caminho)
}

pub fn usuarios() -> Result<Vec<String>> {
    Servidor::new()?.get(&format!("/api/historico/usuarios?programa={PROGRAMA}"))
}

pub fn ativos() -> Result<Vec<ClienteAtivo>> {
    Servidor::new()?.get(&format!("/api/clientes?programa={PROGRAMA}"))
}

/// Data e hora local, ex.: "11/11/2026 14:05:09". Se não entender, mostra como veio.
pub fn hora_local(iso: &str) -> String {
    DateTime::parse_from_rfc3339(iso)
        .map(|d| d.with_timezone(&Local).format("%d/%m/%Y %H:%M:%S").to_string())
        .unwrap_or_else(|_| iso.to_string())
}

/// Texto da ação, ex.: "Realizado parcial da OP 1323, item 1 (TAMPA): 10 → 12".
pub fn descrever(r: &Registro, produtos: Option<&HashMap<i64, Produto>>) -> String {
    let d = &r.detalhe;
    let produto = |v: &Value| {
        let cod = v.as_i64().unwrap_or(0);
        produtos.and_then(|p| p.get(&cod)).map_or_else(|| format!("produto {cod}"), |p| p.descricao.clone())
    };
    let qtd = |v: &Value| v.as_f64().map_or_else(|| "—".to_string(), fmt::qtd);
    match r.acao.as_str() {
        "parcial" => {
            let antes = qtd(&d["anterior"]);
            let mut depois = if d["realizado"].is_null() { "apagado".to_string() } else { qtd(&d["realizado"]) };
            let grupos: Vec<crate::parcial::Grupo> = serde_json::from_value(d["grupos"].clone()).unwrap_or_default();
            if !grupos.is_empty() {
                depois.push_str(&format!(" ({})", crate::parcial::composicao(&grupos)));
            } else if let (Some(v), Some(q)) = (d["volumes"].as_f64(), d["qtd_volume"].as_f64()) {
                depois.push_str(&format!(" ({}V×{})", fmt::qtd(v), fmt::qtd(q)));
            }
            format!(
                "Realizado parcial da OP {}, item {} ({}): {antes} → {depois}",
                d["op"].as_i64().unwrap_or(0),
                d["linha"].as_i64().unwrap_or(0) + 1,
                produto(&d["cod_produto"]),
            )
        }
        "simulacao_criada" => format!("Criou simulação: {} × {}", qtd(&d["quantidade"]), produto(&d["cod_produto"])),
        "simulacao_excluida" => format!("Excluiu simulação: {} × {}", qtd(&d["quantidade"]), produto(&d["cod_produto"])),
        "sync" => {
            let fonte = match d["fonte"].as_str() {
                Some("egestor") => "eGestor",
                Some("trello") => "Trello",
                Some(f) => f,
                None => "?",
            };
            let ja = if d["iniciada"] == false { " (já estava em andamento)" } else { "" };
            format!("Pediu atualização do {fonte}{ja}")
        }
        "colunas" | "coluna_personalizada" => colunas::descrever_mudanca(d["tabela"].as_str().unwrap_or(""), &d["antes"], &d["depois"]),
        "conta_criada" if d["admin"] == true => "Criou a conta de administrador".to_string(),
        "conta_criada" => format!("Pediu uma conta: {}", d["usuario"].as_str().unwrap_or("?")),
        "entrou" => "Entrou no programa".to_string(),
        "conta_excluida" => format!("Excluiu a conta {}", d["usuario"].as_str().unwrap_or("?")),
        "conta_alterada" => descrever_conta_alterada(d),
        "perfil_criado" | "perfil_atualizado" | "perfil_excluido" => crate::perfis::descrever_mudanca(&r.acao, d),
        "dado_op_criado" | "dado_op_alterado" | "dado_op_excluido" => crate::qualidade::descrever_mudanca(&r.acao, d, produtos),
        "checklist_criada" | "checklist_alterada" | "checklist_excluida" => crate::checklists::descrever_mudanca(&r.acao, d),
        "fiqi_criada" | "fiqi_alterada" | "fiqi_excluida" => crate::fiqi::descrever_mudanca(&r.acao, d),
        outra => format!("{outra}: {d}"),
    }
}

/// Ex.: "Autorizou Ana; liberou Produtos; bloqueou Alertas".
fn descrever_conta_alterada(d: &Value) -> String {
    let usuario = d["usuario"].as_str().unwrap_or("?");
    let telas = |v: &Value| -> Vec<String> {
        v.as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect()
    };
    let (antes, depois) = (telas(&d["telas"]["antes"]), telas(&d["telas"]["depois"]));
    let nomes = |lista: Vec<&String>| lista.iter().map(|t| crate::conta::nome_da_tela(t)).collect::<Vec<_>>().join(", ");
    let mut partes = Vec::new();
    match (d["aprovado"]["antes"].as_bool(), d["aprovado"]["depois"].as_bool()) {
        (Some(false), Some(true)) => partes.push(format!("Autorizou {usuario}")),
        (Some(true), Some(false)) => partes.push(format!("Tirou a autorização de {usuario}")),
        _ => partes.push(format!("Permissões de {usuario}")),
    }
    let liberou: Vec<&String> = depois.iter().filter(|t| !antes.contains(t)).collect();
    let bloqueou: Vec<&String> = antes.iter().filter(|t| !depois.contains(t)).collect();
    if !liberou.is_empty() {
        partes.push(format!("liberou {}", nomes(liberou)));
    }
    if !bloqueou.is_empty() {
        partes.push(format!("bloqueou {}", nomes(bloqueou)));
    }
    partes.join("; ")
}

#[cfg(test)]
mod testes {
    use serde_json::json;

    use super::*;

    fn reg(acao: &str, detalhe: Value) -> Registro {
        Registro { id: 1, em: String::new(), usuario: None, maquina: None, ip: None, acao: acao.into(), detalhe }
    }

    #[test]
    fn descreve_as_acoes() {
        let p = reg("parcial", json!({"op": 1323, "linha": 0, "cod_produto": 7, "anterior": null, "realizado": 12.0}));
        assert_eq!(descrever(&p, None), "Realizado parcial da OP 1323, item 1 (produto 7): — → 12");
        let p = reg("parcial", json!({"op": 5, "linha": 2, "cod_produto": 7, "anterior": 3.0, "realizado": null}));
        assert!(descrever(&p, None).ends_with("3 → apagado"));
        let p = reg(
            "parcial",
            json!({"op": 5, "linha": 0, "cod_produto": 7, "anterior": 4000.0, "realizado": 8500.0, "volumes": 17.0, "qtd_volume": 500.0}),
        );
        assert!(descrever(&p, None).ends_with("4.000 → 8.500 (17V×500)"), "{}", descrever(&p, None));
        let p = reg(
            "parcial",
            json!({"op": 5, "linha": 0, "cod_produto": 7, "anterior": null, "realizado": 5000.0,
                   "grupos": [{"volumes": 1.0, "qtd_volume": 2000.0}, {"volumes": 3.0, "qtd_volume": 1000.0}]}),
        );
        assert!(descrever(&p, None).ends_with("— → 5.000 (1V×2.000 + 3V×1.000)"), "{}", descrever(&p, None));
        assert_eq!(descrever(&reg("sync", json!({"fonte": "trello", "iniciada": true})), None), "Pediu atualização do Trello");
        assert!(descrever(&reg("sync", json!({"fonte": "egestor", "iniciada": false})), None).contains("já estava"));
        assert_eq!(
            descrever(&reg("simulacao_criada", json!({"cod_produto": 9, "quantidade": 100.0})), None),
            "Criou simulação: 100 × produto 9"
        );
        let alterada = json!({
            "usuario": "Ana",
            "aprovado": {"antes": false, "depois": true},
            "telas": {"antes": ["resumo", "alertas"], "depois": ["resumo", "produtos"]},
        });
        assert_eq!(descrever(&reg("conta_alterada", alterada), None), "Autorizou Ana; liberou Produtos; bloqueou Alertas");
    }

    #[test]
    fn descreve_mudanca_de_colunas() {
        let antes = json!([["Material", true], ["Codigo", true], ["Unidade", false]]);
        let depois = json!([["Material", true], ["Codigo", false], ["Unidade", true]]);
        let t = descrever(&reg("colunas", json!({"tabela": "necessidades", "antes": antes, "depois": depois})), None);
        assert!(t.starts_with("Colunas de Necessidades: mostrou "), "{t}");
        assert!(t.contains("ocultou "), "{t}");
        assert!(!t.contains("ordem"), "{t}");
    }

    #[test]
    fn codifica_para_url() {
        assert_eq!(codificar("João Silva"), "Jo%C3%A3o%20Silva");
        assert_eq!(codificar("abc-1"), "abc-1");
    }
}
