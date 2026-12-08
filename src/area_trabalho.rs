//! Widget da área de trabalho: janelas empilhadas que se arrastam pela barra de
//! título, mudam de tamanho pelas bordas direita e de baixo (e pelo canto) e vêm
//! para a frente ao clicar.
//!
//! Enquanto arrasta, a posição fica só aqui dentro (o programa não é redesenhado
//! a cada movimento do mouse); ao soltar, avisa a nova posição (`ao_mudar`).
//!
//! Com "Magnetizar Janelas" ligado, arrastar até uma borda mostra onde a janela
//! vai se encaixar (metade daquele lado; perto de um canto, o quarto dele) e, ao
//! soltar, avisa o encaixe (`ao_encaixar`). Arrastar uma janela encaixada para
//! fora volta ao tamanho que ela tinha antes.
//!
//! O estado de cada janela (rolagem, campo com o cursor...) é guardado pelo id
//! dela, então trocar quem está na frente ou fechar uma não bagunça as outras.

use std::collections::HashMap;

use iced::{
    Element, Event, Point, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout,
        mouse::{
            self,
            click::{self, Click},
        },
        overlay, renderer,
        widget::{Operation, Tree, tree},
    },
};

use crate::janelas::{BARRA, Encaixe, Retangulo};

/// Largura da faixa da borda que muda o tamanho.
const BORDA: f32 = 6.0;
/// Tamanho do canto de baixo à direita que muda largura e altura juntas.
const CANTO: f32 = 16.0;
/// Quanto o mouse precisa andar para uma janela encaixada se soltar.
const SOLTAR_ENCAIXE: f32 = 4.0;

pub struct JanelaVista<'a, Message> {
    pub id: u64,
    pub ret: Retangulo,
    pub maximizada: bool,
    pub encaixe: Option<Encaixe>,
    pub conteudo: Element<'a, Message>,
}

#[derive(Debug, Clone, Copy)]
struct Info {
    id: u64,
    ret: Retangulo,
    maximizada: bool,
    encaixe: Option<Encaixe>,
}

pub struct AreaDeTrabalho<'a, Message> {
    info: Vec<Info>,
    conteudos: Vec<Element<'a, Message>>,
    ao_focar: Box<dyn Fn(u64) -> Message + 'a>,
    ao_mudar: Box<dyn Fn(u64, Retangulo) -> Message + 'a>,
    ao_maximizar: Box<dyn Fn(u64) -> Message + 'a>,
    ao_medir: Box<dyn Fn(Size) -> Message + 'a>,
    /// `Some` = "Magnetizar Janelas" ligado.
    ao_encaixar: Option<Box<dyn Fn(u64, Encaixe) -> Message + 'a>>,
}

impl<'a, Message> AreaDeTrabalho<'a, Message> {
    /// `janelas` na ordem de empilhamento: a última fica na frente.
    pub fn new(
        janelas: Vec<JanelaVista<'a, Message>>,
        ao_focar: impl Fn(u64) -> Message + 'a,
        ao_mudar: impl Fn(u64, Retangulo) -> Message + 'a,
        ao_maximizar: impl Fn(u64) -> Message + 'a,
        ao_medir: impl Fn(Size) -> Message + 'a,
    ) -> Self {
        let (info, conteudos) = janelas
            .into_iter()
            .map(|j| (Info { id: j.id, ret: j.ret, maximizada: j.maximizada, encaixe: j.encaixe }, j.conteudo))
            .unzip();
        Self {
            info,
            conteudos,
            ao_focar: Box::new(ao_focar),
            ao_mudar: Box::new(ao_mudar),
            ao_maximizar: Box::new(ao_maximizar),
            ao_medir: Box::new(ao_medir),
            ao_encaixar: None,
        }
    }

    /// Liga o "Magnetizar Janelas": soltar numa borda encaixa a janela.
    pub fn magnetizar(mut self, ao_encaixar: impl Fn(u64, Encaixe) -> Message + 'a) -> Self {
        self.ao_encaixar = Some(Box::new(ao_encaixar));
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tipo {
    Mover,
    Redimensionar { largura: bool, altura: bool },
}

impl Tipo {
    fn cursor(self) -> mouse::Interaction {
        match self {
            Tipo::Mover => mouse::Interaction::Grabbing,
            Tipo::Redimensionar { largura: true, altura: true } => mouse::Interaction::ResizingDiagonallyDown,
            Tipo::Redimensionar { largura: true, .. } => mouse::Interaction::ResizingHorizontally,
            Tipo::Redimensionar { .. } => mouse::Interaction::ResizingVertically,
        }
    }
}

/// Arrasto em andamento.
#[derive(Debug, Clone, Copy)]
struct Gesto {
    id: u64,
    tipo: Tipo,
    inicio: Point,
    /// Onde a janela estava ao apertar o botão.
    inicial: Retangulo,
    /// Base do arrasto (muda quando a janela encaixada volta ao tamanho de antes).
    original: Retangulo,
    atual: Retangulo,
    /// Janela encaixada sendo arrastada: o tamanho de antes, para voltar a ele
    /// assim que o mouse andar.
    restaurar: Option<Size>,
    /// Onde a janela vai se encaixar se for solta agora.
    alvo: Option<Encaixe>,
}

impl Gesto {
    fn novo(id: u64, tipo: Tipo, inicio: Point, atual: Retangulo) -> Self {
        Self { id, tipo, inicio, inicial: atual, original: atual, atual, restaurar: None, alvo: None }
    }
}

/// Posição e tamanho (relativos à área) de um retângulo da tela.
fn relativo(b: Rectangle, origem: Vector) -> Retangulo {
    Retangulo { x: b.x - origem.x, y: b.y - origem.y, largura: b.width, altura: b.height }
}

#[derive(Default)]
struct Estado {
    /// Id de cada filho de `tree.children`, na mesma ordem.
    ids: Vec<u64>,
    gesto: Option<Gesto>,
    ultimo_clique: Option<(u64, Click)>,
    medida: Option<Size>,
}

/// Que borda (ou canto) da janela está sob o cursor.
fn borda(b: Rectangle, p: Point) -> Option<Tipo> {
    if !b.contains(p) {
        return None;
    }
    let (dir, baixo) = (b.x + b.width - p.x, b.y + b.height - p.y);
    let canto = dir <= CANTO && baixo <= CANTO;
    let largura = canto || dir <= BORDA;
    let altura = canto || baixo <= BORDA;
    (largura || altura).then_some(Tipo::Redimensionar { largura, altura })
}

fn na_barra(b: Rectangle, p: Point) -> bool {
    b.contains(p) && p.y < b.y + BARRA
}

impl<Message> AreaDeTrabalho<'_, Message> {
    /// Onde a janela `i` fica, relativo ao canto da área.
    fn retangulo(&self, i: usize, estado: &Estado, area: Size) -> Rectangle {
        let j = self.info[i];
        if j.maximizada {
            return Rectangle::new(Point::ORIGIN, area);
        }
        let ret = match (estado.gesto, j.encaixe) {
            (Some(g), _) if g.id == j.id => g.atual.limitado(Some(area)),
            (_, Some(e)) => e.retangulo(area),
            _ => j.ret.limitado(Some(area)),
        };
        Rectangle { x: ret.x, y: ret.y, width: ret.largura, height: ret.altura }
    }

    /// A janela mais à frente sob o cursor.
    fn de_cima(&self, layout: Layout<'_>, cursor: mouse::Cursor) -> Option<usize> {
        let p = cursor.position()?;
        let n = self.info.len();
        layout.children().collect::<Vec<_>>().iter().rev().position(|l| l.bounds().contains(p)).map(|k| n - 1 - k)
    }

    fn cursor_de(&self, i: usize, de_cima: Option<usize>, cursor: mouse::Cursor, estado: &Estado) -> mouse::Cursor {
        if estado.gesto.is_none() && de_cima == Some(i) { cursor } else { mouse::Cursor::Unavailable }
    }
}

impl<Message> Widget<Message, Theme, Renderer> for AreaDeTrabalho<'_, Message> {
    fn size(&self) -> Size<iced::Length> {
        Size::new(iced::Length::Fill, iced::Length::Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Estado>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Estado { ids: self.info.iter().map(|i| i.id).collect(), ..Estado::default() })
    }

    fn children(&self) -> Vec<Tree> {
        self.conteudos.iter().map(Tree::new).collect()
    }

    /// Reaproveita o estado de cada janela pelo id, não pela posição na pilha.
    fn diff(&self, tree: &mut Tree) {
        let estado = tree.state.downcast_mut::<Estado>();
        let mut antigos: HashMap<u64, Tree> = estado.ids.drain(..).zip(tree.children.drain(..)).collect();
        tree.children = self
            .info
            .iter()
            .zip(&self.conteudos)
            .map(|(j, conteudo)| match antigos.remove(&j.id) {
                Some(mut t) => {
                    t.diff(conteudo);
                    t
                }
                None => Tree::new(conteudo),
            })
            .collect();
        estado.ids = self.info.iter().map(|i| i.id).collect();
        if estado.gesto.is_some_and(|g| !estado.ids.contains(&g.id)) {
            estado.gesto = None;
        }
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let area = limits.max();
        let filhos = (0..self.info.len())
            .map(|i| {
                let r = self.retangulo(i, tree.state.downcast_ref::<Estado>(), area);
                let limites = layout::Limits::new(r.size(), r.size());
                self.conteudos[i]
                    .as_widget_mut()
                    .layout(&mut tree.children[i], renderer, &limites)
                    .move_to(r.position())
            })
            .collect();
        layout::Node::with_children(area, filhos)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn Operation) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            for ((filho, t), l) in self.conteudos.iter_mut().zip(&mut tree.children).zip(layout.children()) {
                filho.as_widget_mut().operate(t, l, renderer, operation);
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let area = layout.bounds();
        let origem = Vector::new(area.x, area.y);
        {
            let estado = tree.state.downcast_mut::<Estado>();
            if estado.medida != Some(area.size()) {
                estado.medida = Some(area.size());
                shell.publish((self.ao_medir)(area.size()));
            }

            // Arrastando: o mouse é só do arrasto; o teclado segue para as janelas.
            if let Some(g) = &mut estado.gesto
                && let Event::Mouse(e) = event
            {
                match e {
                    mouse::Event::CursorMoved { .. } => {
                        if let Some(p) = cursor.position() {
                            // Encaixada: ao começar a andar, volta ao tamanho de antes,
                            // com o cursor no mesmo ponto (proporcional) da barra.
                            if let Some(tam) = g.restaurar
                                && p.distance(g.inicio) >= SOLTAR_ENCAIXE
                            {
                                let o = g.original;
                                let fracao = ((g.inicio.x - origem.x - o.x) / o.largura).clamp(0.0, 1.0);
                                g.original = Retangulo {
                                    x: g.inicio.x - origem.x - fracao * tam.width,
                                    y: o.y,
                                    largura: tam.width,
                                    altura: tam.height,
                                };
                                g.restaurar = None;
                            }
                            if g.restaurar.is_none() {
                                let d = p - g.inicio;
                                let o = g.original;
                                g.atual = match g.tipo {
                                    Tipo::Mover => Retangulo { x: o.x + d.x, y: o.y + d.y, ..o },
                                    Tipo::Redimensionar { largura, altura } => Retangulo {
                                        largura: if largura { o.largura + d.x } else { o.largura },
                                        altura: if altura { o.altura + d.y } else { o.altura },
                                        ..o
                                    },
                                };
                            }
                            g.alvo = match (g.tipo, &self.ao_encaixar) {
                                (Tipo::Mover, Some(_)) => Encaixe::da_posicao(p - origem, area.size()),
                                _ => None,
                            };
                            shell.invalidate_layout();
                            shell.request_redraw();
                        }
                    }
                    mouse::Event::ButtonReleased(mouse::Button::Left) => {
                        let g = *g;
                        estado.gesto = None;
                        match (g.alvo, &self.ao_encaixar) {
                            (Some(alvo), Some(ao_encaixar)) => shell.publish(ao_encaixar(g.id, alvo)),
                            _ if g.restaurar.is_none() && g.atual != g.inicial => {
                                shell.publish((self.ao_mudar)(g.id, g.atual.limitado(Some(area.size()))));
                            }
                            _ => {}
                        }
                        shell.invalidate_layout();
                        shell.request_redraw();
                    }
                    _ => {}
                }
                shell.capture_event();
                return;
            }
        }

        let de_cima = self.de_cima(layout, cursor);
        let clique = matches!(event, Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)));
        let posicao = cursor.position();

        if clique && let (Some(i), Some(p)) = (de_cima, posicao) {
            let Info { id, maximizada, .. } = self.info[i];
            if i + 1 < self.info.len() {
                shell.publish((self.ao_focar)(id));
            }
            let b = layout.children().nth(i).map(|l| l.bounds()).unwrap_or_default();
            if !maximizada && let Some(tipo) = borda(b, p) {
                tree.state.downcast_mut::<Estado>().gesto = Some(Gesto::novo(id, tipo, p, relativo(b, origem)));
                shell.capture_event();
                return;
            }
        }

        // As janelas, da frente para trás; só a de cima vê o cursor.
        for (i, ((filho, t), l)) in
            self.conteudos.iter_mut().zip(&mut tree.children).zip(layout.children()).enumerate().rev()
        {
            let c = if de_cima == Some(i) { cursor } else { mouse::Cursor::Unavailable };
            filho.as_widget_mut().update(t, event, l, c, renderer, clipboard, shell, viewport);
            if shell.is_event_captured() {
                return;
            }
        }

        // Clique na barra de título (fora dos botões dela): arrasta; duplo clique maximiza.
        if clique && let (Some(i), Some(p)) = (de_cima, posicao) {
            let Info { id, ret, maximizada, encaixe } = self.info[i];
            let b = layout.children().nth(i).map(|l| l.bounds()).unwrap_or_default();
            if na_barra(b, p) {
                let estado = tree.state.downcast_mut::<Estado>();
                let anterior = estado.ultimo_clique.filter(|(j, _)| *j == id).map(|(_, c)| c);
                let novo = Click::new(p, mouse::Button::Left, anterior);
                estado.ultimo_clique = Some((id, novo));
                if novo.kind() == click::Kind::Double {
                    shell.publish((self.ao_maximizar)(id));
                } else if !maximizada {
                    let mut g = Gesto::novo(id, Tipo::Mover, p, relativo(b, origem));
                    if encaixe.is_some() {
                        g.restaurar = Some(Size::new(ret.largura, ret.altura));
                    }
                    estado.gesto = Some(g);
                }
            }
            // A janela é opaca: o clique não passa para o que está atrás.
            shell.capture_event();
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let estado = tree.state.downcast_ref::<Estado>();
        if let Some(g) = estado.gesto {
            return g.tipo.cursor();
        }
        let (Some(i), Some(p)) = (self.de_cima(layout, cursor), cursor.position()) else {
            return mouse::Interaction::None;
        };
        let l = layout.children().nth(i).expect("um layout por janela");
        let maximizada = self.info[i].maximizada;
        if !maximizada && let Some(tipo) = borda(l.bounds(), p) {
            return tipo.cursor();
        }
        match self.conteudos[i].as_widget().mouse_interaction(&tree.children[i], l, cursor, viewport, renderer) {
            mouse::Interaction::None if na_barra(l.bounds(), p) && !maximizada => mouse::Interaction::Grab,
            mouse::Interaction::None => mouse::Interaction::Idle,
            outro => outro,
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::Renderer as _;
        let estado = tree.state.downcast_ref::<Estado>();
        let de_cima = self.de_cima(layout, cursor);
        for (i, ((filho, t), l)) in self.conteudos.iter().zip(&tree.children).zip(layout.children()).enumerate() {
            let Some(visivel) = l.bounds().intersection(viewport) else { continue };
            let c = self.cursor_de(i, de_cima, cursor, estado);
            // Uma camada por janela: a de trás não aparece por cima da da frente.
            renderer.with_layer(visivel, |r| filho.as_widget().draw(t, r, theme, style, l, c, &visivel));
        }
        // Onde a janela vai se encaixar se for solta agora, por cima de tudo.
        if let Some(alvo) = estado.gesto.and_then(|g| g.alvo) {
            let area = layout.bounds();
            let r = alvo.retangulo(area.size());
            let quadro = Rectangle { x: area.x + r.x, y: area.y + r.y, width: r.largura, height: r.altura }.shrink(6.0);
            let cor = theme.extended_palette().primary.base.color;
            renderer.with_layer(*viewport, |r| {
                r.fill_quad(
                    renderer::Quad {
                        bounds: quadro,
                        border: iced::Border { color: cor, width: 2.0, radius: 8.0.into() },
                        ..renderer::Quad::default()
                    },
                    iced::Color { a: 0.22, ..cor },
                );
            });
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        overlay::from_children(&mut self.conteudos, tree, layout, renderer, viewport, translation)
    }
}

impl<'a, Message: 'a> From<AreaDeTrabalho<'a, Message>> for Element<'a, Message> {
    fn from(a: AreaDeTrabalho<'a, Message>) -> Self {
        Element::new(a)
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn bordas_e_canto() {
        let b = Rectangle { x: 100.0, y: 100.0, width: 400.0, height: 300.0 };
        assert_eq!(borda(b, Point::new(300.0, 250.0)), None, "no meio não redimensiona");
        assert_eq!(borda(b, Point::new(498.0, 250.0)), Some(Tipo::Redimensionar { largura: true, altura: false }));
        assert_eq!(borda(b, Point::new(300.0, 398.0)), Some(Tipo::Redimensionar { largura: false, altura: true }));
        assert_eq!(borda(b, Point::new(490.0, 390.0)), Some(Tipo::Redimensionar { largura: true, altura: true }));
        assert!(na_barra(b, Point::new(300.0, 110.0)));
        assert!(!na_barra(b, Point::new(300.0, 140.0)));
    }
}
