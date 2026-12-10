//! Fontes do programa: cada tipo de texto (títulos, células das tabelas, botões...)
//! tem uma fonte e um tamanho, escolhidos em Configurações → Fontes.
//!
//! São da conta (gravadas junto com as janelas, em `janelas::Area`) e valem na
//! hora, em todas as telas. Sem escolha, ficam como sempre foram.
//!
//! Dentro de um tipo, há textos um pouco maiores ou menores que o normal dele
//! (ex.: o título "Servidor" é 18 e o de um painel, 15). Cada texto guarda essa
//! diferença: mudar o tamanho do tipo muda todos na mesma medida.

use std::{
    collections::{BTreeMap, HashSet},
    sync::{LazyLock, Mutex, RwLock},
};

use iced::{
    Font,
    font::{Family, Weight},
    widget::{Text, TextEditor, TextInput},
};
use serde::{Deserialize, Serialize};

pub const MIN_TAMANHO: u16 = 6;
pub const MAX_TAMANHO: u16 = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tipo {
    TituloPrincipal,
    Titulos,
    Subtitulos,
    TituloJanela,
    Destaque,
    Abas,
    Botoes,
    CabecalhoTabela,
    CelulaTabela,
    Comum,
    Pequeno,
    Notas,
    Campos,
}

impl Tipo {
    /// Na ordem da tela de Configurações.
    pub const TODOS: [Tipo; 13] = [
        Self::TituloPrincipal,
        Self::Titulos,
        Self::Subtitulos,
        Self::TituloJanela,
        Self::Destaque,
        Self::Abas,
        Self::Botoes,
        Self::CabecalhoTabela,
        Self::CelulaTabela,
        Self::Comum,
        Self::Pequeno,
        Self::Notas,
        Self::Campos,
    ];

    pub fn nome(self) -> &'static str {
        match self {
            Self::TituloPrincipal => "Título principal",
            Self::Titulos => "Títulos",
            Self::Subtitulos => "Subtítulos",
            Self::TituloJanela => "Título das janelas",
            Self::Destaque => "Números em destaque",
            Self::Abas => "Barra de telas e subtelas",
            Self::Botoes => "Botões",
            Self::CabecalhoTabela => "Cabeçalho das tabelas",
            Self::CelulaTabela => "Células das tabelas",
            Self::Comum => "Texto comum",
            Self::Pequeno => "Texto pequeno",
            Self::Notas => "Notas",
            Self::Campos => "Campos de digitação",
        }
    }

    /// Onde aparece, para reconhecer na tela.
    pub fn exemplo(self) -> &'static str {
        match self {
            Self::TituloPrincipal => "Panorama de Injetados",
            Self::Titulos => "Títulos de painéis e formulários",
            Self::Subtitulos => "Grupo de OPs, Venda por Período, OP selecionada",
            Self::TituloJanela => "Barra de cima de cada janela",
            Self::Destaque => "Valores dos cartões do Resumo",
            Self::Abas => "Resumo · Necessidades · Produtos",
            Self::Botoes => "Atualizar, Salvar, Fechar...",
            Self::CabecalhoTabela => "Nomes das colunas",
            Self::CelulaTabela => "Valores das tabelas",
            Self::Comum => "Textos e rótulos em geral",
            Self::Pequeno => "Detalhes e textos secundários",
            Self::Notas => "Avisos miúdos e observações",
            Self::Campos => "Busca, filtros e campos de digitação",
        }
    }

    /// Aparece em negrito nas telas.
    pub fn negrito(self) -> bool {
        matches!(
            self,
            Self::TituloPrincipal
                | Self::Titulos
                | Self::Subtitulos
                | Self::TituloJanela
                | Self::Destaque
                | Self::CabecalhoTabela
        )
    }

    /// Tamanho que o tipo sempre teve.
    pub fn tamanho_padrao(self) -> u16 {
        match self {
            Self::TituloPrincipal => 26,
            Self::Titulos => 16,
            Self::Subtitulos | Self::Abas => 14,
            Self::Destaque => 28,
            Self::TituloJanela | Self::CelulaTabela | Self::Comum | Self::Campos => 13,
            Self::Botoes | Self::CabecalhoTabela | Self::Pequeno => 12,
            Self::Notas => 11,
        }
    }
}

/// Escolha de um tipo. `familia = None` = a fonte padrão do programa.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Estilo {
    #[serde(default)]
    pub familia: Option<String>,
    pub tamanho: u16,
}

/// O que a conta escolheu; o que não estiver aqui fica no padrão.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Fontes(pub BTreeMap<Tipo, Estilo>);

impl Fontes {
    /// Tudo no padrão.
    pub fn vazia(&self) -> bool {
        self.0.is_empty()
    }

    pub fn de(&self, t: Tipo) -> Estilo {
        self.0.get(&t).cloned().unwrap_or(Estilo { familia: None, tamanho: t.tamanho_padrao() })
    }

    /// Guarda a escolha; igual ao padrão, deixa de guardar.
    pub fn definir(&mut self, t: Tipo, e: Estilo) {
        let e = Estilo { tamanho: e.tamanho.clamp(MIN_TAMANHO, MAX_TAMANHO), ..e };
        if e.familia.is_none() && e.tamanho == t.tamanho_padrao() {
            self.0.remove(&t);
        } else {
            self.0.insert(t, e);
        }
    }
}

/// Uma opção da lista de fontes: `None` = a padrão do programa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpcaoFamilia(pub Option<String>);

impl std::fmt::Display for OpcaoFamilia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.as_deref().unwrap_or("Padrão do programa"))
    }
}

/// Os tamanhos que dá para escolher.
pub fn tamanhos() -> &'static [u16] {
    static T: LazyLock<Vec<u16>> = LazyLock::new(|| (MIN_TAMANHO..=MAX_TAMANHO).collect());
    &T
}

static ATUAIS: LazyLock<RwLock<Fontes>> = LazyLock::new(RwLock::default);

/// Passa a usar as fontes (ao entrar, ao mudar em Configurações e ao sair).
pub fn aplicar(f: Fontes) {
    if let Ok(mut a) = ATUAIS.write() {
        *a = f;
    }
}

/// O nome da família precisa viver o programa todo (`Font` guarda `&'static str`):
/// cada nome é guardado uma vez só.
fn nome_fixo(nome: &str) -> &'static str {
    static NOMES: LazyLock<Mutex<HashSet<&'static str>>> = LazyLock::new(Mutex::default);
    let mut nomes = NOMES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(n) = nomes.get(nome) {
        return n;
    }
    let n: &'static str = Box::leak(nome.to_string().into_boxed_str());
    nomes.insert(n);
    n
}

fn estilo(t: Tipo) -> Estilo {
    ATUAIS.read().map(|a| a.de(t)).unwrap_or(Estilo { familia: None, tamanho: t.tamanho_padrao() })
}

pub fn fonte(t: Tipo) -> Font {
    match estilo(t).familia {
        Some(f) => Font { family: Family::Name(nome_fixo(&f)), ..Font::DEFAULT },
        None => Font::DEFAULT,
    }
}

pub fn negrito(t: Tipo) -> Font {
    Font { weight: Weight::Bold, ..fonte(t) }
}

/// Tamanho de um texto do tipo que, no padrão, tem `base` (mantém a diferença
/// dele para o tamanho normal do tipo).
pub fn tamanho(t: Tipo, base: u16) -> f32 {
    let atual = estilo(t).tamanho as f32;
    (atual + base as f32 - t.tamanho_padrao() as f32).max(MIN_TAMANHO as f32)
}

/// Fonte e tamanho de um tipo de texto num widget.
pub trait ComFonte: Sized {
    /// `base` = o tamanho que este texto tem no padrão.
    fn fonte(self, t: Tipo, base: u16) -> Self;
    fn fonte_negrito(self, t: Tipo, base: u16) -> Self;
}

impl ComFonte for Text<'_> {
    fn fonte(self, t: Tipo, base: u16) -> Self {
        self.size(tamanho(t, base)).font(fonte(t))
    }

    fn fonte_negrito(self, t: Tipo, base: u16) -> Self {
        self.size(tamanho(t, base)).font(negrito(t))
    }
}

impl<Message: Clone> ComFonte for TextInput<'_, Message> {
    fn fonte(self, t: Tipo, base: u16) -> Self {
        self.size(tamanho(t, base)).font(fonte(t))
    }

    fn fonte_negrito(self, t: Tipo, base: u16) -> Self {
        self.size(tamanho(t, base)).font(negrito(t))
    }
}

impl<H: iced::advanced::text::Highlighter, Message> ComFonte for TextEditor<'_, H, Message> {
    fn fonte(self, t: Tipo, base: u16) -> Self {
        self.size(tamanho(t, base)).font(fonte(t))
    }

    fn fonte_negrito(self, t: Tipo, base: u16) -> Self {
        self.size(tamanho(t, base)).font(negrito(t))
    }
}

/// Famílias de fonte instaladas no computador, em ordem alfabética.
pub fn instaladas() -> Vec<String> {
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    let mut nomes: Vec<String> = db
        .faces()
        .filter_map(|f| f.families.first().map(|(n, _)| n.clone()))
        .filter(|n| !n.starts_with('@'))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    nomes.sort_by_key(|n| n.to_lowercase());
    nomes
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn igual_ao_padrao_nao_guarda() {
        let mut f = Fontes::default();
        f.definir(Tipo::Comum, Estilo { familia: None, tamanho: 13 });
        assert!(f.0.is_empty());
        f.definir(Tipo::Comum, Estilo { familia: Some("Arial".into()), tamanho: 99 });
        assert_eq!(f.de(Tipo::Comum).tamanho, MAX_TAMANHO);
        let v = serde_json::to_value(&f).unwrap();
        assert_eq!(v, serde_json::json!({ "comum": { "familia": "Arial", "tamanho": 48 } }));
    }

    #[test]
    fn mantem_a_diferenca_dentro_do_tipo() {
        // Este é o único teste que mexe nas fontes em uso.
        assert_eq!(tamanho(Tipo::Titulos, 18), 18.0, "sem escolha, o tamanho de sempre");
        let mut f = Fontes::default();
        f.definir(Tipo::Titulos, Estilo { familia: Some("Arial".into()), tamanho: 20 });
        aplicar(f);
        assert_eq!(tamanho(Tipo::Titulos, 18), 22.0, "o título que era 2 maior continua 2 maior");
        assert_eq!(fonte(Tipo::Titulos).family, Family::Name("Arial"));
        assert_eq!(fonte(Tipo::Comum), Font::DEFAULT);
        aplicar(Fontes::default());
        assert_eq!(nome_fixo("Arial").as_ptr(), nome_fixo("Arial").as_ptr());
    }
}
