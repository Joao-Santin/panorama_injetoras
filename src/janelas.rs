//! Área de trabalho de cada conta: as janelas abertas (qual tela cada uma
//! mostra, posição, tamanho e quem está na frente). Fica no servidor
//! (`/api/panorama/area-de-trabalho`), ligada à conta: ao entrar, em qualquer
//! computador, as janelas voltam como estavam.
//!
//! O desenho e o arrastar das janelas ficam em `area_trabalho.rs`.

use anyhow::Result;
use iced::{Point, Size};
use serde::{Deserialize, Serialize};

use crate::{api::Servidor, fontes::Fontes};

pub const CAMINHO: &str = "/api/panorama/area-de-trabalho";
/// Altura da barra de título, por onde a janela é arrastada.
pub const BARRA: f32 = 32.0;
pub const MIN_LARGURA: f32 = 280.0;
pub const MIN_ALTURA: f32 = 160.0;
/// Quanto da janela fica sempre à vista quando ela é arrastada para fora da área.
const SEMPRE_A_VISTA: f32 = 120.0;
/// Deslocamento de cada janela nova em relação à anterior (em cascata).
const CASCATA: f32 = 28.0;
const TAMANHO_NOVA: Size = Size::new(960.0, 600.0);

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Retangulo {
    pub x: f32,
    pub y: f32,
    pub largura: f32,
    pub altura: f32,
}

impl Retangulo {
    /// Com o tamanho mínimo e posição dentro da área (sempre dá para pegar a barra
    /// de título de volta). Sem área medida, só o tamanho mínimo.
    pub fn limitado(self, area: Option<Size>) -> Self {
        let num = |v: f32, padrao: f32| if v.is_finite() { v } else { padrao };
        let largura = num(self.largura, TAMANHO_NOVA.width).max(MIN_LARGURA);
        let altura = num(self.altura, TAMANHO_NOVA.height).max(MIN_ALTURA);
        let (mut x, mut y) = (num(self.x, 0.0), num(self.y, 0.0));
        if let Some(a) = area {
            let entre = |v: f32, min: f32, max: f32| v.min(max).max(min);
            x = entre(x, SEMPRE_A_VISTA - largura, (a.width - SEMPRE_A_VISTA).max(0.0));
            y = entre(y, 0.0, (a.height - BARRA).max(0.0));
        }
        Self { x, y, largura, altura }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Janela {
    pub id: u64,
    /// Tela mostrada (`resumo`, `necessidades`, ..., `configuracoes`). `None` = janela
    /// recém-criada, esperando escolher a tela na barra.
    #[serde(default)]
    pub tela: Option<String>,
    /// Posição e tamanho quando não está maximizada.
    #[serde(flatten)]
    pub ret: Retangulo,
    #[serde(default)]
    pub maximizada: bool,
    /// Encaixada numa parte da área (metade, quarto). Vale até ser arrastada para
    /// fora; `ret` guarda o tamanho de antes, para voltar a ele.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encaixe: Option<Encaixe>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Area {
    /// Na ordem de empilhamento: a última fica na frente.
    pub janelas: Vec<Janela>,
    /// "Magnetizar Janelas": soltar a janela numa borda encaixa ela ali.
    pub magnetizar: bool,
    /// Fonte e tamanho de cada tipo de texto (Configurações → Fontes); ficam aqui
    /// para também serem da conta.
    #[serde(skip_serializing_if = "Fontes::vazia")]
    pub fontes: Fontes,
}

impl Area {
    /// Área de quem ainda não tem uma: uma janela só, maximizada, com a tela dada
    /// (fica igual ao programa sem janelas).
    pub fn padrao(tela: &str) -> Self {
        let mut a = Self::default();
        a.criar(Some(tela), None);
        if let Some(j) = a.janelas.last_mut() {
            j.maximizada = true;
        }
        a
    }

    /// Arruma o que veio do servidor: ids únicos e tamanhos válidos.
    pub fn arrumada(mut self) -> Self {
        let mut ids = std::collections::HashSet::new();
        let mut proximo = self.janelas.iter().map(|j| j.id).max().unwrap_or(0);
        for j in &mut self.janelas {
            if !ids.insert(j.id) {
                proximo += 1;
                j.id = proximo;
                ids.insert(j.id);
            }
            j.ret = j.ret.limitado(None);
        }
        self
    }

    /// Alguma janela mostra a tela?
    pub fn mostra(&self, tela: &str) -> bool {
        self.janelas.iter().any(|j| j.tela.as_deref() == Some(tela))
    }

    pub fn na_frente(&self) -> Option<&Janela> {
        self.janelas.last()
    }

    fn posicao(&self, id: u64) -> Option<usize> {
        self.janelas.iter().position(|j| j.id == id)
    }

    fn janela_mut(&mut self, id: u64) -> Option<&mut Janela> {
        self.janelas.iter_mut().find(|j| j.id == id)
    }

    /// Põe a janela na frente das outras. `true` se mudou algo.
    pub fn trazer_para_frente(&mut self, id: u64) -> bool {
        match self.posicao(id) {
            Some(i) if i + 1 < self.janelas.len() => {
                let j = self.janelas.remove(i);
                self.janelas.push(j);
                true
            }
            _ => false,
        }
    }

    /// Cria uma janela na frente, em cascata a partir da que estava na frente.
    pub fn criar(&mut self, tela: Option<&str>, area: Option<Size>) {
        let (x, y) = match self.na_frente().filter(|j| !j.maximizada) {
            Some(f) => (f.ret.x + CASCATA, f.ret.y + CASCATA),
            None => (CASCATA * (self.janelas.len() % 8) as f32, CASCATA * (self.janelas.len() % 8) as f32),
        };
        let (largura, altura) = match area {
            Some(a) => (TAMANHO_NOVA.width.min(a.width * 0.85), TAMANHO_NOVA.height.min(a.height * 0.85)),
            None => (TAMANHO_NOVA.width, TAMANHO_NOVA.height),
        };
        let mut ret = Retangulo { x, y, largura, altura }.limitado(area);
        // A cascata chegou ao canto: recomeça do topo.
        if area.is_some_and(|a| ret.x + ret.largura > a.width || ret.y + ret.altura > a.height) {
            ret = Retangulo { x: 0.0, y: 0.0, ..ret };
        }
        let id = self.janelas.iter().map(|j| j.id).max().unwrap_or(0) + 1;
        self.janelas.push(Janela { id, tela: tela.map(str::to_string), ret, maximizada: false, encaixe: None });
    }

    /// Troca a tela da janela da frente (como trocar de aba). Sem janela nenhuma,
    /// cria uma. `true` se mudou algo.
    pub fn escolher_tela(&mut self, tela: &str, area: Option<Size>) -> bool {
        match self.janelas.last_mut() {
            Some(j) if j.tela.as_deref() == Some(tela) => false,
            Some(j) => {
                j.tela = Some(tela.to_string());
                true
            }
            None => {
                self.criar(Some(tela), area);
                true
            }
        }
    }

    /// Leva até a tela (ex.: clicar numa OP): traz para a frente a janela que já a
    /// mostra; se nenhuma mostra, troca a tela da janela da frente.
    pub fn ir_para(&mut self, tela: &str, area: Option<Size>) -> bool {
        match self.janelas.iter().rev().find(|j| j.tela.as_deref() == Some(tela)).map(|j| j.id) {
            Some(id) => self.trazer_para_frente(id),
            None => self.escolher_tela(tela, area),
        }
    }

    pub fn fechar(&mut self, id: u64) -> bool {
        let antes = self.janelas.len();
        self.janelas.retain(|j| j.id != id);
        self.janelas.len() != antes
    }

    /// Nova posição/tamanho depois de arrastar. Arrastar desfaz o "maximizada".
    pub fn mover(&mut self, id: u64, ret: Retangulo, area: Option<Size>) -> bool {
        let Some(j) = self.janela_mut(id) else { return false };
        let ret = ret.limitado(area);
        let mudou = j.ret != ret || j.maximizada || j.encaixe.is_some();
        j.ret = ret;
        j.maximizada = false;
        j.encaixe = None;
        mudou
    }

    /// Soltou a janela numa borda com "Magnetizar Janelas" ligado. O tamanho de
    /// antes (`ret`) fica guardado.
    pub fn encaixar(&mut self, id: u64, encaixe: Encaixe) -> bool {
        let Some(j) = self.janela_mut(id) else { return false };
        let mudou = j.encaixe != Some(encaixe) || j.maximizada;
        j.encaixe = Some(encaixe);
        j.maximizada = false;
        mudou
    }

    pub fn alternar_maximizada(&mut self, id: u64) -> bool {
        let Some(j) = self.janela_mut(id) else { return false };
        j.maximizada = !j.maximizada;
        self.trazer_para_frente(id);
        true
    }

    /// Esvazia as janelas das telas que a conta não pode mais abrir (elas ficam
    /// esperando outra tela). `true` se mudou alguma.
    pub fn manter(&mut self, pode: impl Fn(&str) -> bool) -> bool {
        let mut mudou = false;
        for j in &mut self.janelas {
            if j.tela.as_deref().is_some_and(|t| !pode(t)) {
                j.tela = None;
                mudou = true;
            }
        }
        mudou
    }
}

/// Distância da borda da área em que o cursor encaixa a janela.
const BORDA_ENCAIXE: f32 = 24.0;
/// Perto do canto (esta fração da borda), o encaixe é num quarto em vez de metade.
const FRACAO_CANTO: f32 = 0.25;

/// Parte da área em que a janela se encaixa.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Encaixe {
    Esquerda,
    Direita,
    Cima,
    Baixo,
    CimaEsquerda,
    CimaDireita,
    BaixoEsquerda,
    BaixoDireita,
}

impl Encaixe {
    /// Onde o cursor (relativo ao canto da área) encaixa a janela: encostado numa
    /// borda, a metade daquele lado; encostado perto de um canto, o quarto dele.
    pub fn da_posicao(p: Point, area: Size) -> Option<Self> {
        let (esq, dir) = (p.x <= BORDA_ENCAIXE, p.x >= area.width - BORDA_ENCAIXE);
        let (cima, baixo) = (p.y <= BORDA_ENCAIXE, p.y >= area.height - BORDA_ENCAIXE);
        // Em que parte da borda o cursor está: começo (-1), meio (0) ou fim (1).
        let parte = |v: f32, total: f32| {
            if v < total * FRACAO_CANTO {
                -1
            } else if v > total * (1.0 - FRACAO_CANTO) {
                1
            } else {
                0
            }
        };
        // (horizontal, vertical): -1 = esquerda/cima, 1 = direita/baixo, 0 = o lado todo.
        let (h, v) = match (esq, dir, cima, baixo) {
            (true, _, true, _) => (-1, -1),
            (_, true, true, _) => (1, -1),
            (true, _, _, true) => (-1, 1),
            (_, true, _, true) => (1, 1),
            (true, ..) => (-1, parte(p.y, area.height)),
            (_, true, ..) => (1, parte(p.y, area.height)),
            (_, _, true, _) => (parte(p.x, area.width), -1),
            (_, _, _, true) => (parte(p.x, area.width), 1),
            _ => return None,
        };
        Some(match (h, v) {
            (-1, -1) => Self::CimaEsquerda,
            (1, -1) => Self::CimaDireita,
            (-1, 1) => Self::BaixoEsquerda,
            (1, 1) => Self::BaixoDireita,
            (-1, _) => Self::Esquerda,
            (1, _) => Self::Direita,
            (_, -1) => Self::Cima,
            _ => Self::Baixo,
        })
    }

    /// A parte da área (relativa ao canto dela).
    pub fn retangulo(self, area: Size) -> Retangulo {
        let (l, a) = (area.width / 2.0, area.height / 2.0);
        let (x, y, largura, altura) = match self {
            Self::Esquerda => (0.0, 0.0, l, area.height),
            Self::Direita => (l, 0.0, l, area.height),
            Self::Cima => (0.0, 0.0, area.width, a),
            Self::Baixo => (0.0, a, area.width, a),
            Self::CimaEsquerda => (0.0, 0.0, l, a),
            Self::CimaDireita => (l, 0.0, l, a),
            Self::BaixoEsquerda => (0.0, a, l, a),
            Self::BaixoDireita => (l, a, l, a),
        };
        Retangulo { x, y, largura, altura }
    }
}

/// A área da conta da sessão; `None` se ela nunca gravou uma.
pub fn ler() -> Result<Option<Area>> {
    let v: Option<Area> = Servidor::new()?.get(CAMINHO)?;
    Ok(v.map(Area::arrumada))
}

#[cfg(test)]
mod testes {
    use super::*;

    const AREA: Size = Size::new(1200.0, 700.0);

    #[test]
    fn escolher_tela_troca_a_da_frente_sem_abrir_janela() {
        let mut a = Area::padrao("resumo");
        assert!(a.escolher_tela("ops", Some(AREA)));
        assert!(!a.escolher_tela("ops", Some(AREA)));
        assert_eq!(a.janelas.len(), 1, "só a janela inicial, como as abas de antes");
        assert_eq!(a.na_frente().unwrap().tela.as_deref(), Some("ops"));
    }

    #[test]
    fn janela_criada_espera_a_tela_e_abre_em_cascata() {
        let mut a = Area::default();
        a.criar(Some("resumo"), Some(AREA));
        a.criar(None, Some(AREA));
        assert_eq!(a.na_frente().unwrap().tela, None);
        assert_ne!(a.janelas[0].ret, a.janelas[1].ret);
        a.escolher_tela("ops", Some(AREA));
        assert_eq!(a.janelas[0].tela.as_deref(), Some("resumo"), "a de trás não muda");
        assert_eq!(a.janelas[1].tela.as_deref(), Some("ops"));
    }

    #[test]
    fn ir_para_traz_a_janela_que_ja_mostra_a_tela() {
        let mut a = Area::default();
        a.criar(Some("ops"), Some(AREA));
        a.criar(Some("resumo"), Some(AREA));
        assert!(a.ir_para("ops", Some(AREA)));
        assert_eq!(a.janelas.len(), 2);
        assert_eq!(a.na_frente().unwrap().tela.as_deref(), Some("ops"));
        assert!(a.ir_para("alertas", Some(AREA)));
        assert_eq!(a.na_frente().unwrap().tela.as_deref(), Some("alertas"), "nenhuma mostrava: troca a da frente");
    }

    #[test]
    fn sem_janelas_escolher_tela_cria_uma() {
        let mut a = Area::default();
        assert!(a.escolher_tela("ops", Some(AREA)));
        assert_eq!(a.janelas.len(), 1);
    }

    #[test]
    fn encaixe_pela_posicao_do_cursor() {
        let e = |x, y| Encaixe::da_posicao(Point::new(x, y), AREA);
        assert_eq!(e(600.0, 350.0), None, "longe das bordas não encaixa");
        assert_eq!(e(5.0, 350.0), Some(Encaixe::Esquerda));
        assert_eq!(e(1195.0, 350.0), Some(Encaixe::Direita));
        assert_eq!(e(600.0, -30.0), Some(Encaixe::Cima), "acima da área (na barra) conta como topo");
        assert_eq!(e(600.0, 695.0), Some(Encaixe::Baixo));
        assert_eq!(e(1195.0, 5.0), Some(Encaixe::CimaDireita));
        assert_eq!(e(1100.0, 5.0), Some(Encaixe::CimaDireita), "perto do canto, pelo topo");
        assert_eq!(e(5.0, 650.0), Some(Encaixe::BaixoEsquerda), "perto do canto, pela lateral");
        assert_eq!(Encaixe::CimaDireita.retangulo(AREA), Retangulo { x: 600.0, y: 0.0, largura: 600.0, altura: 350.0 });
        assert_eq!(Encaixe::Esquerda.retangulo(AREA), Retangulo { x: 0.0, y: 0.0, largura: 600.0, altura: 700.0 });
    }

    #[test]
    fn arrastar_desencaixa_e_o_tamanho_de_antes_fica_guardado() {
        let mut a = Area::default();
        a.criar(Some("ops"), Some(AREA));
        let (id, antes) = (a.janelas[0].id, a.janelas[0].ret);
        assert!(a.encaixar(id, Encaixe::Direita));
        assert_eq!(a.janelas[0].ret, antes);
        assert!(a.mover(id, Retangulo { x: 50.0, ..antes }, Some(AREA)));
        assert_eq!(a.janelas[0].encaixe, None);
    }

    #[test]
    fn a_barra_de_titulo_fica_sempre_a_vista() {
        let r = Retangulo { x: -5000.0, y: 9000.0, largura: 10.0, altura: f32::NAN }.limitado(Some(AREA));
        assert_eq!((r.largura, r.altura), (MIN_LARGURA, TAMANHO_NOVA.height));
        assert_eq!(r.x, SEMPRE_A_VISTA - MIN_LARGURA);
        assert_eq!(r.y, AREA.height - BARRA);
    }

    #[test]
    fn le_e_arruma_o_que_veio_do_servidor() {
        let a: Area = serde_json::from_str(
            r#"{"janelas":[{"id":1,"tela":"ops","x":0,"y":0,"largura":50,"altura":400},
                           {"id":1,"tela":"resumo","x":10,"y":10,"largura":800,"altura":400,"maximizada":true},
                           {"id":7,"x":20,"y":20,"largura":800,"altura":400}]}"#,
        )
        .unwrap();
        let a = a.arrumada();
        let r: Vec<_> = a.janelas.iter().map(|j| (j.id, j.tela.as_deref())).collect();
        assert_eq!(r, vec![(1, Some("ops")), (8, Some("resumo")), (7, None)]);
        assert_eq!(a.janelas[0].ret.largura, MIN_LARGURA);
        let v = serde_json::to_value(&a).unwrap();
        assert_eq!(v["janelas"][1]["largura"], 800.0, "posição e tamanho ficam no mesmo objeto");
    }

    #[test]
    fn sem_permissao_a_janela_fica_vazia_e_fechar_remove() {
        let mut a = Area::padrao("produtos");
        assert!(a.manter(|t| t != "produtos"));
        assert_eq!(a.janelas[0].tela, None);
        let id = a.janelas[0].id;
        assert!(a.mover(id, Retangulo { x: 10.0, y: 10.0, largura: 500.0, altura: 300.0 }, Some(AREA)));
        assert!(!a.janelas[0].maximizada);
        assert!(a.fechar(id));
        assert!(a.janelas.is_empty());
    }
}
