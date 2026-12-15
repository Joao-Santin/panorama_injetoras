//! Desenho do gráfico de colunas ou linhas (o iced não tem um pronto): eixo com números
//! redondos, quadro com os valores da fatia sob o mouse e, quando não cabe tudo, rolagem
//! para os lados com a roda do mouse ou arrastando (abre mostrando o mais recente).

use std::ops::Range;

use iced::{
    Color, Font, Point, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        graphics::text::Paragraph,
        text::{self, Paragraph as _},
    },
    alignment::Vertical,
    border,
    mouse::{self, Cursor},
    widget::canvas::{self, Event, Frame, Geometry, LineCap, LineJoin, Path, Stroke},
};
use serde::{Deserialize, Serialize};

use crate::{
    fmt,
    fontes::{self, Tipo},
};

/// Uma cor por série (claro, escuro). A ordem deixa vizinhas distinguíveis também por
/// daltônicos; não há nona cor.
const CORES: [(u32, u32); 8] = [
    (0x257DE0, 0x338CED),
    (0xF47230, 0xE76624),
    (0x00B894, 0x00A888),
    (0xF2A600, 0xD28E05),
    (0xEE7FAC, 0xE24D8B),
    (0x008A17, 0x0AAC23),
    (0x6A4CE2, 0x9887EF),
    (0xEC4647, 0xEB6263),
];
pub const MAX_SERIES: usize = CORES.len();

const COLUNA_MAX: f32 = 24.0;
/// Coluna mais fina antes de o gráfico passar a rolar para os lados.
const COLUNA_MIN: f32 = 6.0;
/// Espaço entre colunas da mesma fatia.
const VAO: f32 = 2.0;
/// Espaço entre os grupos de colunas.
const ENTRE_GRUPOS: f32 = 8.0;
const FATIA_MIN_LINHA: f32 = 6.0;
const RAIO_PONTO: f32 = 4.0;
/// A partir desta largura de fatia, a linha mostra todos os pontos.
const FATIA_COM_PONTOS: f32 = 22.0;
const BARRA_ROLAGEM: f32 = 10.0;

fn hex(c: u32) -> Color {
    Color::from_rgb8((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

fn escuro(t: &Theme) -> bool {
    t.extended_palette().is_dark
}

pub fn cor_da_serie(i: usize, t: &Theme) -> Color {
    let (claro, no_escuro) = CORES[i % CORES.len()];
    hex(if escuro(t) { no_escuro } else { claro })
}

/// Cores do que não é dado.
pub struct Tinta {
    pub fundo: Color,
    texto: Color,
    apagado: Color,
    grade: Color,
    eixo: Color,
}

impl Tinta {
    pub fn do_tema(t: &Theme) -> Self {
        let c = if escuro(t) {
            [0x191919, 0xEFEFEF, 0x9C9C9C, 0x303030, 0x474747]
        } else {
            [0xFFFFFF, 0x191919, 0x666666, 0xE7E7E7, 0xC2C2C2]
        };
        let [fundo, texto, apagado, grade, eixo] = c.map(hex);
        Self { fundo, texto, apagado, grade, eixo }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Forma {
    #[default]
    Coluna,
    Linha,
}

impl Forma {
    pub const TODAS: [Forma; 2] = [Self::Coluna, Self::Linha];

    pub fn rotulo(self) -> &'static str {
        match self {
            Self::Coluna => "Colunas",
            Self::Linha => "Linhas",
        }
    }
}

pub struct Serie {
    pub nome: String,
    pub unidade: String,
    /// Posição em `CORES`.
    pub cor: usize,
    /// Um valor por fatia.
    pub valores: Vec<f64>,
}

pub struct Grafico {
    pub forma: Forma,
    /// Nome de cada fatia embaixo do eixo.
    pub rotulos: Vec<String>,
    /// Nome de cada fatia no quadro que segue o mouse.
    pub titulos: Vec<String>,
    pub series: Vec<Serie>,
}

#[derive(Debug, Default)]
pub struct Estado {
    /// Quanto foi rolado para trás a partir do fim.
    do_fim: f32,
    /// Arrastando: onde o mouse estava no último movimento.
    arrasto: Option<f32>,
    mouse_dentro: bool,
}

/// Números do eixo: de 0 até cobrir `max`, de 1, 2 ou 5 × 10ⁿ em 10ⁿ, perto de `n` passos.
fn marcas(max: f64, n: usize) -> Vec<f64> {
    if !(max.is_finite() && max > 0.0) {
        return vec![0.0, 1.0];
    }
    let bruto = max / n.max(1) as f64;
    let base = 10f64.powf(bruto.log10().floor());
    let passo = [1.0, 2.0, 5.0].into_iter().map(|m| m * base).find(|p| *p >= bruto * 0.999_999).unwrap_or(10.0 * base);
    let passos = (max / passo - 1e-9).ceil().max(1.0) as usize;
    (0..=passos).map(|i| i as f64 * passo).collect()
}

/// Número sem casas sobrando: "0,5", "1.500".
fn numero(v: f64) -> String {
    if (v - v.round()).abs() < 1e-9 { fmt::num(v, 0) } else { fmt::num(v, 3).trim_end_matches('0').to_string() }
}

fn largura(s: &str, fonte: Font, tamanho: f32) -> f32 {
    Paragraph::with_text(text::Text {
        content: s,
        bounds: Size::INFINITE,
        size: tamanho.into(),
        line_height: text::LineHeight::default(),
        font: fonte,
        align_x: text::Alignment::Default,
        align_y: Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
    })
    .min_width()
}

/// Nome encurtado com "…" para caber.
fn encurtar(s: &str, max: usize) -> String {
    if s.chars().count() <= max { s.to_string() } else { s.chars().take(max - 1).collect::<String>().trim_end().to_string() + "…" }
}

/// Medidas do desenho para o tamanho da tela.
struct Medidas {
    /// Área das colunas e linhas.
    area: Rectangle,
    marcas: Vec<f64>,
    fatia: f32,
    /// Quanto do desenho não cabe na largura (0 = cabe tudo).
    sobra: f32,
    /// Letra do gráfico.
    fonte: Font,
    letra: f32,
}

impl Medidas {
    fn teto(&self) -> f64 {
        self.marcas.last().copied().unwrap_or(1.0)
    }

    fn y(&self, v: f64) -> f32 {
        self.area.y + self.area.height * (1.0 - (v / self.teto()) as f32)
    }

    /// Início da primeira fatia, já com a rolagem.
    fn x0(&self, e: &Estado) -> f32 {
        self.area.x - (self.sobra - e.do_fim.clamp(0.0, self.sobra))
    }
}

/// O que está à mostra agora.
struct Vista<'a> {
    m: &'a Medidas,
    tema: &'a Theme,
    x0: f32,
    visiveis: Range<usize>,
    /// Fatia sob o mouse.
    foco: Option<usize>,
}

impl Vista<'_> {
    fn centro(&self, i: usize) -> f32 {
        self.x0 + self.m.fatia * (i as f32 + 0.5)
    }
}

impl Grafico {
    fn medir(&self, tamanho: Size) -> Medidas {
        let (fonte, letra) = (fontes::fonte(Tipo::Pequeno), fontes::tamanho(Tipo::Pequeno, 12));
        // Negativo só com devolução lançada como venda: fica no zero, e o quadro mostra o valor.
        let max = self.series.iter().flat_map(|s| &s.valores).copied().fold(0.0, f64::max);
        let topo = letra + 8.0;
        let pe = letra + 14.0;
        let altura = |pe: f32| (tamanho.height - topo - pe).max(20.0);
        let marcas = marcas(max, (altura(pe) / 60.0).clamp(2.0, 8.0) as usize);
        let esquerda = marcas.iter().map(|v| largura(&numero(*v), fonte, letra)).fold(0.0, f32::max) + 10.0;
        let util = (tamanho.width - esquerda - 10.0).max(20.0);
        let n = self.rotulos.len().max(1) as f32;
        let k = self.series.len().max(1) as f32;
        let minima = match self.forma {
            Forma::Coluna => k * COLUNA_MIN + (k - 1.0) * VAO + ENTRE_GRUPOS,
            Forma::Linha => FATIA_MIN_LINHA,
        };
        let fatia = (util / n).max(minima);
        let sobra = fatia * n - util;
        let sobra = if sobra < 0.5 { 0.0 } else { sobra };
        let pe = if sobra > 0.0 { pe + BARRA_ROLAGEM } else { pe };
        Medidas { area: Rectangle::new(Point::new(esquerda, topo), Size::new(util, altura(pe))), marcas, fatia, sobra, fonte, letra }
    }

    /// Fatia embaixo do mouse.
    fn sob_o_mouse(&self, m: &Medidas, e: &Estado, p: Point) -> Option<usize> {
        if p.x < m.area.x || p.x > m.area.x + m.area.width {
            return None;
        }
        let i = ((p.x - m.x0(e)) / m.fatia).floor();
        (i >= 0.0 && (i as usize) < self.rotulos.len()).then_some(i as usize)
    }

    fn largura_coluna(&self, m: &Medidas) -> f32 {
        let k = self.series.len().max(1) as f32;
        ((m.fatia - ENTRE_GRUPOS - (k - 1.0) * VAO) / k).clamp(1.0, COLUNA_MAX)
    }

    fn colunas(&self, f: &mut Frame, v: &Vista) {
        let m = v.m;
        let w = self.largura_coluna(m);
        let k = self.series.len() as f32;
        let grupo = k * w + (k - 1.0) * VAO;
        let base = m.y(0.0);
        for i in v.visiveis.clone() {
            let esquerda = v.centro(i) - grupo / 2.0;
            for (j, s) in self.series.iter().enumerate().filter(|(_, s)| s.valores[i] > 0.0) {
                // Venda pequena perto de uma enorme ainda aparece, com 1 ponto de altura.
                let h = (base - m.y(s.valores[i])).max(1.0);
                let r = 4f32.min(w / 2.0).min(h);
                let canto = Point::new(esquerda + j as f32 * (w + VAO), base - h);
                let cor = cor_da_serie(s.cor, v.tema);
                let cor = if v.foco.is_some_and(|x| x != i) { cor.scale_alpha(0.55) } else { cor };
                f.fill(&Path::new(|b| b.rounded_rectangle(canto, Size::new(w, h), border::top(r))), cor);
            }
        }
    }

    fn linhas(&self, f: &mut Frame, v: &Vista) {
        let m = v.m;
        let fundo = Tinta::do_tema(v.tema).fundo;
        // Um ponto a mais de cada lado, para a linha sair da área em vez de acabar nela.
        let trecho = v.visiveis.start.saturating_sub(1)..(v.visiveis.end + 1).min(self.rotulos.len());
        let todos = m.fatia >= FATIA_COM_PONTOS || self.rotulos.len() == 1;
        for s in &self.series {
            let ponto = |i: usize| Point::new(v.centro(i), m.y(s.valores[i].max(0.0)));
            let cor = cor_da_serie(s.cor, v.tema);
            let linha = Path::new(|b| {
                for (n, i) in trecho.clone().enumerate() {
                    if n == 0 { b.move_to(ponto(i)) } else { b.line_to(ponto(i)) }
                }
            });
            let traco = Stroke::default().with_width(2.0).with_color(cor).with_line_cap(LineCap::Round).with_line_join(LineJoin::Round);
            f.stroke(&linha, traco);
            for i in trecho.clone().filter(|i| todos || v.foco == Some(*i)) {
                let r = if v.foco == Some(i) { RAIO_PONTO + 1.0 } else { RAIO_PONTO };
                f.fill(&Path::circle(ponto(i), r + 2.0), fundo);
                f.fill(&Path::circle(ponto(i), r), cor);
            }
        }
    }

    /// Onde fica e o que diz o quadro da fatia `i`, com o centro em `x`.
    fn quadro(&self, m: &Medidas, tela: Size, x: f32, i: usize) -> Quadro {
        let (fonte, negrito) = (m.fonte, fontes::negrito(Tipo::Pequeno));
        let linhas: Vec<(usize, String, String)> = self
            .series
            .iter()
            .map(|s| (s.cor, format!("{} {}", fmt::qtd(s.valores[i]), s.unidade).trim_end().to_string(), encurtar(&s.nome, 42)))
            .collect();
        let valor = linhas.iter().map(|(_, v, _)| largura(v, negrito, m.letra)).fold(0.0, f32::max);
        let nome = linhas.iter().map(|(_, _, n)| largura(n, fonte, m.letra)).fold(0.0, f32::max);
        let altura_linha = m.letra * 1.5;
        let w = (32.0 + valor + nome).max(largura(&self.titulos[i], fonte, m.letra)) + 20.0;
        let h = altura_linha * (linhas.len() + 1) as f32 + 16.0;
        // À direita da fatia; sem espaço, à esquerda.
        let afasta = (m.fatia / 2.0).min(60.0) + 10.0;
        let direita = x + afasta;
        let px = if direita + w <= tela.width { direita } else { x - afasta - w };
        let canto = Point::new(px.min(tela.width - w - 1.0).max(1.0), m.area.y);
        Quadro { ret: Rectangle::new(canto, Size::new(w, h)), linhas, altura_linha, valor }
    }
}

struct Quadro {
    ret: Rectangle,
    /// (cor, valor, nome)
    linhas: Vec<(usize, String, String)>,
    altura_linha: f32,
    /// Largura da coluna dos valores.
    valor: f32,
}

impl<Message> canvas::Program<Message> for Grafico {
    type State = Estado;

    fn update(&self, e: &mut Estado, evento: &Event, bounds: Rectangle, cursor: Cursor) -> Option<canvas::Action<Message>> {
        let Event::Mouse(evento) = evento else { return None };
        let dentro = cursor.is_over(bounds);
        let sobra = |e: &mut Estado| {
            let s = self.medir(bounds.size()).sobra;
            // A janela ou os dados podem ter mudado desde a última rolagem.
            e.do_fim = e.do_fim.clamp(0.0, s);
            s
        };
        match evento {
            mouse::Event::WheelScrolled { delta } if dentro => {
                let max = sobra(e);
                if max <= 0.0 {
                    return None;
                }
                let anda = match delta {
                    mouse::ScrollDelta::Lines { x, y } => (x + y) * 60.0,
                    mouse::ScrollDelta::Pixels { x, y } => x + y,
                };
                e.do_fim = (e.do_fim + anda).clamp(0.0, max);
                Some(canvas::Action::request_redraw().and_capture())
            }
            mouse::Event::ButtonPressed(mouse::Button::Left) if dentro && sobra(e) > 0.0 => {
                e.arrasto = cursor.position().map(|p| p.x);
                Some(canvas::Action::request_redraw().and_capture())
            }
            mouse::Event::ButtonReleased(mouse::Button::Left) => {
                e.arrasto.take().map(|_| canvas::Action::request_redraw().and_capture())
            }
            mouse::Event::CursorMoved { position } => {
                if let Some(x) = e.arrasto {
                    let max = sobra(e);
                    e.do_fim = (e.do_fim + position.x - x).clamp(0.0, max);
                    e.arrasto = Some(position.x);
                }
                // Redesenha também ao sair, para o quadro sumir.
                let antes = std::mem::replace(&mut e.mouse_dentro, dentro);
                (dentro || antes || e.arrasto.is_some()).then(canvas::Action::request_redraw)
            }
            mouse::Event::CursorLeft => {
                e.mouse_dentro = false;
                Some(canvas::Action::request_redraw())
            }
            _ => None,
        }
    }

    fn draw(&self, e: &Estado, renderer: &Renderer, t: &Theme, bounds: Rectangle, cursor: Cursor) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, bounds.size());
        if self.rotulos.is_empty() || self.series.is_empty() {
            return vec![f.into_geometry()];
        }
        let m = self.medir(bounds.size());
        let tinta = Tinta::do_tema(t);
        let (area, x0, n) = (m.area, m.x0(e), self.rotulos.len());
        let primeira = ((area.x - x0) / m.fatia).floor().max(0.0) as usize;
        let ultima = (((area.x + area.width - x0) / m.fatia).ceil() as usize).min(n);
        let foco = cursor.position_in(bounds).filter(|_| e.arrasto.is_none()).and_then(|p| self.sob_o_mouse(&m, e, p));
        let v = Vista { m: &m, tema: t, x0, visiveis: primeira.min(ultima)..ultima, foco };
        let quadro = foco.map(|i| self.quadro(&m, bounds.size(), v.centro(i), i));

        let escrever = |f: &mut Frame, s: &str, p: Point, x: text::Alignment, y: Vertical, cor: Color, fonte: Font| {
            f.fill_text(canvas::Text {
                content: s.to_string(),
                position: p,
                color: cor,
                size: m.letra.into(),
                font: fonte,
                align_x: x,
                align_y: y,
                ..canvas::Text::default()
            });
        };
        let fio = |cor: Color| Stroke::default().with_width(1.0).with_color(cor);

        // Os textos são desenhados por cima de tudo: os que ficariam sob o quadro não saem.
        let coberto = |r: Rectangle| quadro.as_ref().is_some_and(|q| q.ret.intersects(&r));

        for marca in &m.marcas {
            let y = m.y(*marca).round() + 0.5;
            let cor = if *marca == 0.0 { tinta.eixo } else { tinta.grade };
            f.stroke(&Path::line(Point::new(area.x, y), Point::new(area.x + area.width, y)), fio(cor));
            let r = Rectangle::new(Point::new(0.0, y - m.letra * 0.65), Size::new(area.x - 8.0, m.letra * 1.3));
            if !coberto(r) {
                escrever(&mut f, &numero(*marca), Point::new(area.x - 8.0, y), text::Alignment::Right, Vertical::Center, tinta.apagado, m.fonte);
            }
        }

        // A grade numa camada própria: no mesmo desenho, ela sairia por cima do que é recortado.
        let mut camadas = vec![f.into_geometry()];
        let mut f = Frame::new(renderer, bounds.size());

        // Com folga para os pontos da linha não serem cortados no topo e no zero.
        let folga = RAIO_PONTO + 3.0;
        let recorte = Rectangle { y: area.y - folga, height: area.height + 2.0 * folga, ..area };
        f.with_clip(recorte, |f| match self.forma {
            Forma::Coluna => self.colunas(f, &v),
            Forma::Linha => {
                if let Some(i) = foco {
                    let x = v.centro(i);
                    f.stroke(&Path::line(Point::new(x, area.y), Point::new(x, area.y + area.height)), fio(tinta.eixo));
                }
                self.linhas(f, &v);
            }
        });

        // Texto centrado em `x`, só se couber na área e não ficar sob o quadro.
        let no_centro = |f: &mut Frame, s: &str, x: f32, y: f32, cor: Color| {
            let w = largura(s, m.fonte, m.letra);
            let r = Rectangle::new(Point::new(x - w / 2.0, y), Size::new(w, m.letra * 1.3));
            if r.x >= area.x - 4.0 && r.x + w <= bounds.width && !coberto(r) {
                escrever(f, s, Point::new(x, y), text::Alignment::Center, Vertical::Top, cor, m.fonte);
            }
        };

        // Nomes das fatias: pula de tantos em tantos para não encostarem. Contados do fim,
        // para o mais recente sempre ter nome.
        let maior = v.visiveis.clone().map(|i| largura(&self.rotulos[i], m.fonte, m.letra)).fold(0.0, f32::max);
        let pulo = ((maior + 12.0) / m.fatia).ceil().max(1.0) as usize;
        for i in v.visiveis.clone().filter(|i| (n - 1 - i) % pulo == 0) {
            no_centro(&mut f, &self.rotulos[i], v.centro(i), area.y + area.height + 7.0, tinta.apagado);
        }

        // Com uma série só, o valor em cima de cada fatia, se todos couberem.
        if let [s] = self.series.as_slice() {
            let textos: Vec<(usize, String)> =
                v.visiveis.clone().filter(|i| s.valores[*i] != 0.0).map(|i| (i, numero(s.valores[i]))).collect();
            if textos.iter().all(|(_, t)| largura(t, m.fonte, m.letra) + 6.0 <= m.fatia) {
                let sobe = if self.forma == Forma::Linha { RAIO_PONTO + 3.0 } else { 2.0 };
                for (i, t) in textos {
                    no_centro(&mut f, &t, v.centro(i), m.y(s.valores[i].max(0.0)) - sobe - m.letra * 1.3, tinta.texto);
                }
            }
        }

        if m.sobra > 0.0 {
            let total = m.fatia * n as f32;
            let (y, w) = (bounds.height - 5.0, (area.width * area.width / total).max(30.0));
            let x = area.x + (area.width - w) * (1.0 - e.do_fim.clamp(0.0, m.sobra) / m.sobra);
            let barra = |x: f32, w: f32| Path::rounded_rectangle(Point::new(x, y), Size::new(w, 4.0), 2.0.into());
            f.fill(&barra(area.x, area.width), tinta.grade);
            f.fill(&barra(x, w), tinta.apagado);
        }

        camadas.push(f.into_geometry());
        if let (Some(q), Some(i)) = (quadro, foco) {
            let mut f = Frame::new(renderer, bounds.size());
            let caixa = Path::rounded_rectangle(q.ret.position(), q.ret.size(), 6.0.into());
            f.fill(&caixa, tinta.fundo);
            f.stroke(&caixa, fio(tinta.eixo));
            let negrito = fontes::negrito(Tipo::Pequeno);
            let mut p = q.ret.position() + Vector::new(10.0, 8.0);
            escrever(&mut f, &self.titulos[i], p, text::Alignment::Left, Vertical::Top, tinta.apagado, m.fonte);
            for (cor, valor, nome) in &q.linhas {
                p.y += q.altura_linha;
                let y = p.y + m.letra * 0.65;
                f.stroke(
                    &Path::line(Point::new(p.x, y), Point::new(p.x + 14.0, y)),
                    Stroke::default().with_width(3.0).with_color(cor_da_serie(*cor, t)).with_line_cap(LineCap::Round),
                );
                let fim_do_valor = p.x + 22.0 + q.valor;
                escrever(&mut f, valor, Point::new(fim_do_valor, p.y), text::Alignment::Right, Vertical::Top, tinta.texto, negrito);
                escrever(&mut f, nome, Point::new(fim_do_valor + 10.0, p.y), text::Alignment::Left, Vertical::Top, tinta.apagado, m.fonte);
            }
            camadas.push(f.into_geometry());
        }
        camadas
    }

    fn mouse_interaction(&self, e: &Estado, _bounds: Rectangle, _cursor: Cursor) -> mouse::Interaction {
        if e.arrasto.is_some() { mouse::Interaction::Grabbing } else { mouse::Interaction::default() }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn eixo_com_numeros_redondos() {
        assert_eq!(marcas(2310.0, 5), [0.0, 500.0, 1000.0, 1500.0, 2000.0, 2500.0]);
        assert_eq!(marcas(1000.0, 5), [0.0, 200.0, 400.0, 600.0, 800.0, 1000.0], "o maior valor na última marca");
        assert_eq!(marcas(0.0, 5), [0.0, 1.0], "sem vendas ainda há eixo");
        assert_eq!((numero(0.5), numero(1500.0)), ("0,5".to_string(), "1.500".to_string()));
    }

    fn grafico(forma: Forma, fatias: usize, series: usize) -> Grafico {
        Grafico {
            forma,
            rotulos: (0..fatias).map(|i| i.to_string()).collect(),
            titulos: (0..fatias).map(|i| i.to_string()).collect(),
            series: (0..series)
                .map(|cor| Serie { nome: "X".into(), unidade: "UN".into(), cor, valores: (0..fatias).map(|i| i as f64).collect() })
                .collect(),
        }
    }

    #[test]
    fn rola_quando_nao_cabe_e_comeca_no_mais_recente() {
        let tela = Size::new(900.0, 400.0);
        assert_eq!(grafico(Forma::Coluna, 12, 3).medir(tela).sobra, 0.0);
        let g = grafico(Forma::Coluna, 365, 3);
        let m = g.medir(tela);
        assert!(m.sobra > 0.0 && g.largura_coluna(&m) >= COLUNA_MIN - 0.01);
        let fim = Point::new(m.area.x + m.area.width - 1.0, 100.0);
        let comeco = Point::new(m.area.x + 1.0, 100.0);
        let mut e = Estado::default();
        assert_eq!(g.sob_o_mouse(&m, &e, fim), Some(364));
        e.do_fim = m.sobra;
        assert_eq!(g.sob_o_mouse(&m, &e, comeco), Some(0));
        assert_eq!(g.sob_o_mouse(&m, &e, Point::new(2.0, 100.0)), None, "em cima do eixo");
    }
}
