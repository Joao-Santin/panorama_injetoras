//! Subtela "FIQI - Ficha Inspeção Qualidade Individual" da aba Qualidade
//! (`/api/panorama/fiqi` no servidor).
//!
//! Cada FIQI tem um nome, as ferramentas necessárias (produtos do cadastro), o
//! que inspecionar na peça, como operar a máquina, observações e anexos (fotos
//! dos produtos, de como fazer, desenhos técnicos...). Cada registro de Dados
//! P/ OP escolhe a FIQI dos seus produtos.
//!
//! Os anexos vão para o servidor assim que são escolhidos (ficam guardados no
//! banco, e todos os programas veem); a FIQI guarda só quais são. Fotos aparecem
//! aqui mesmo; PDF e outros abrem no programa padrão do Windows. Os arquivos
//! baixados ficam na memória enquanto o programa está aberto (não mudam no servidor).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use anyhow::{Context, Result, bail};
use iced::{
    Alignment::Center,
    ContentFit, Element,
    Length::{Fill, FillPortion},
    Task,
    widget::{Column, button, column, container, image, row, scrollable, space, text, text_editor, text_input},
};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    api::{ErroHttp, Servidor},
    filtro::Busca,
    fontes::{ComFonte, Tipo},
    historico,
    modelo::Produto,
    qualidade::{buscar, rotulo},
    versoes::{self, Versao, Visor},
};

const CAMINHO: &str = "/api/panorama/fiqi";
/// Maior arquivo aceito pelo servidor.
const MAX_ANEXO: u64 = 40 * 1024 * 1024;
/// Resultados mostrados na busca de ferramentas.
const MAX_FERRAMENTAS_BUSCA: usize = 60;
/// Ferramentas mostradas no cartão da lista (o resto vira "+N").
const MAX_FERRAMENTAS_CARTAO: usize = 5;
/// Tamanho das miniaturas dos anexos.
const MINIATURA: (f32, f32) = (200.0, 150.0);
/// Maior descrição de anexo aceita pelo servidor.
const MAX_DESCRICAO_ANEXO: usize = 500;
/// Extensões que o seletor de arquivos mostra (as que o servidor aceita).
const EXTENSOES: [&str; 10] = ["jpg", "jpeg", "jfif", "png", "gif", "bmp", "webp", "tif", "tiff", "pdf"];

// ================================================================ dados ===

/// Arquivo anexado, como a FIQI guarda (sem os bytes).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Anexo {
    pub id: i64,
    pub nome: String,
    pub tipo: String,
    #[serde(default)]
    pub tamanho: i64,
    /// O que o anexo mostra (ex.: "vista de frente"). Vazia = sem descrição.
    #[serde(default)]
    pub descricao: String,
}

impl Anexo {
    /// Foto que dá para mostrar aqui (TIFF e PDF abrem fora).
    fn imagem(&self) -> bool {
        self.tipo.starts_with("image/") && self.tipo != "image/tiff"
    }

    fn rotulo_tipo(&self) -> &'static str {
        match self.tipo.as_str() {
            "application/pdf" => "PDF",
            t if t.starts_with("image/") => "Imagem",
            _ => "Arquivo",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Fiqi {
    pub id: i64,
    pub nome: String,
    #[serde(default)]
    pub ferramentas: Vec<i64>,
    #[serde(default)]
    pub inspecao: String,
    #[serde(default)]
    pub operacao: String,
    #[serde(default)]
    pub observacoes: String,
    #[serde(default)]
    pub anexos: Vec<Anexo>,
    pub atualizado_em: String,
    #[serde(default)]
    pub atualizado_por: Option<String>,
    /// 1, 2, 3... (ver `versoes`).
    #[serde(default = "versoes::versao_padrao")]
    pub versao: u32,
}

/// O que se envia ao criar ou alterar.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Campos {
    pub nome: String,
    pub ferramentas: Vec<i64>,
    pub inspecao: String,
    pub operacao: String,
    pub observacoes: String,
    /// Anexos já enviados, na ordem, com a descrição de cada um.
    pub anexos: Vec<AnexoCampo>,
}

/// Anexo como vai na FIQI: o id do arquivo já enviado e a descrição.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AnexoCampo {
    pub id: i64,
    pub descricao: String,
}

pub fn listar() -> Result<Vec<Fiqi>> {
    Servidor::new()?.get(CAMINHO)
}

/// Cria (`id = None`) ou troca tudo da FIQI.
pub fn gravar(id: Option<i64>, c: &Campos) -> Result<()> {
    let srv = Servidor::new()?;
    match id {
        None => srv.enviar(Method::POST, CAMINHO, Some(c))?,
        Some(id) => srv.enviar(Method::PUT, &format!("{CAMINHO}/{id}"), Some(c))?,
    };
    Ok(())
}

pub fn excluir(id: i64) -> Result<()> {
    Servidor::new()?.enviar(Method::DELETE, &format!("{CAMINHO}/{id}"), None::<&()>)?;
    Ok(())
}

/// Tipo do arquivo pela extensão (`None` = não aceito).
fn tipo_do_arquivo(nome: &str) -> Option<&'static str> {
    let ext = nome.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase())?;
    Some(match ext.as_str() {
        "jpg" | "jpeg" | "jfif" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        "tif" | "tiff" => "image/tiff",
        "pdf" => "application/pdf",
        _ => return None,
    })
}

/// Envia o arquivo ao servidor. Devolve o anexo criado e os bytes (para já mostrar).
fn enviar_anexo(caminho: &Path) -> Result<(Anexo, Vec<u8>)> {
    let nome = caminho.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "arquivo".into());
    let Some(tipo) = tipo_do_arquivo(&nome) else {
        bail!("\"{nome}\" não é um tipo aceito. Envie fotos (JPG, PNG, GIF, BMP, WEBP, TIFF) ou PDF.");
    };
    let tamanho = std::fs::metadata(caminho).with_context(|| format!("não consegui ler \"{nome}\""))?.len();
    if tamanho > MAX_ANEXO {
        bail!("\"{nome}\" passa de {} MB.", MAX_ANEXO / (1024 * 1024));
    }
    let bytes = std::fs::read(caminho).with_context(|| format!("não consegui ler \"{nome}\""))?;
    enviar_bytes(&nome, tipo, bytes)
}

/// Envia os bytes de um arquivo (lido do disco ou colado) com este nome e tipo.
fn enviar_bytes(nome: &str, tipo: &str, bytes: Vec<u8>) -> Result<(Anexo, Vec<u8>)> {
    if bytes.len() as u64 > MAX_ANEXO {
        bail!("\"{nome}\" passa de {} MB.", MAX_ANEXO / (1024 * 1024));
    }
    let rota = format!("{CAMINHO}/anexos?nome={}", historico::codificar(nome));
    let r = Servidor::new()?.enviar_arquivo(&rota, tipo, bytes.clone())?;
    let anexo: Anexo = serde_json::from_value(r).context("resposta inválida do servidor ao enviar o anexo")?;
    Ok((anexo, bytes))
}

/// O que havia na área de transferência ao colar.
#[derive(Debug, Clone)]
pub enum Colado {
    /// Print ou imagem copiada, já em PNG.
    Imagem(Vec<u8>),
    /// Arquivos copiados no Explorer.
    Arquivos(Vec<PathBuf>),
    /// Nem imagem nem arquivo (ex.: só texto).
    Nada,
}

/// Lê a área de transferência do Windows: arquivos copiados (vão como estão) ou imagem.
fn ler_area_de_transferencia() -> Result<Colado> {
    let mut area = arboard::Clipboard::new().context("não consegui abrir a área de transferência")?;
    if let Ok(arquivos) = area.get().file_list()
        && !arquivos.is_empty()
    {
        return Ok(Colado::Arquivos(arquivos));
    }
    match area.get_image() {
        Ok(img) => Ok(Colado::Imagem(png(img.width, img.height, img.bytes.into_owned())?)),
        Err(arboard::Error::ContentNotAvailable) => Ok(Colado::Nada),
        Err(e) => Err(anyhow::anyhow!("não consegui ler a imagem da área de transferência: {e}")),
    }
}

/// Pixels RGBA em PNG.
fn png(largura: usize, altura: usize, rgba: Vec<u8>) -> Result<Vec<u8>> {
    let img = ::image::RgbaImage::from_raw(largura as u32, altura as u32, rgba).context("a imagem colada está inválida")?;
    let mut saida = std::io::Cursor::new(Vec::new());
    img.write_to(&mut saida, ::image::ImageFormat::Png).context("não consegui converter a imagem colada")?;
    Ok(saida.into_inner())
}

/// Nome do print colado, ex.: "print_2026-12-10_14-32-05.png".
fn nome_do_print() -> String {
    chrono::Local::now().format("print_%Y-%m-%d_%H-%M-%S.png").to_string()
}

fn baixar_anexo(id: i64) -> Result<Vec<u8>> {
    Servidor::new()?.baixar(&format!("{CAMINHO}/anexos/{id}"))
}

/// Grava o arquivo numa pasta temporária e abre no programa padrão do Windows.
fn abrir_fora(anexo: &Anexo, bytes: Option<Arc<Vec<u8>>>) -> Result<()> {
    let bytes = match bytes {
        Some(b) => b,
        None => Arc::new(baixar_anexo(anexo.id)?),
    };
    let pasta = std::env::temp_dir().join("panorama_fiqi");
    std::fs::create_dir_all(&pasta).with_context(|| format!("não consegui criar {}", pasta.display()))?;
    let nome: String = anexo.nome.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { '_' } else { c }).collect();
    let arquivo = pasta.join(format!("{}_{nome}", anexo.id));
    std::fs::write(&arquivo, bytes.as_slice()).with_context(|| format!("não consegui gravar {}", arquivo.display()))?;
    std::process::Command::new("explorer").arg(&arquivo).spawn().context("não consegui abrir o arquivo")?;
    Ok(())
}

/// "1,2 MB", "350 KB".
fn tamanho(bytes: i64) -> String {
    let b = bytes.max(0) as f64;
    if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / (1024.0 * 1024.0)).replace('.', ",")
    } else {
        format!("{} KB", (b / 1024.0).ceil() as i64)
    }
}

/// Texto do histórico para `fiqi_criada`, `fiqi_alterada` e `fiqi_excluida`.
pub fn descrever_mudanca(acao: &str, d: &Value) -> String {
    let verbo = match acao {
        "fiqi_criada" => "Criou",
        "fiqi_alterada" => "Alterou",
        _ => "Excluiu",
    };
    let plural = |n: u64, um: &str, varios: &str| if n == 1 { format!("1 {um}") } else { format!("{n} {varios}") };
    let partes: Vec<String> = [
        d["ferramentas"].as_u64().map(|n| plural(n, "ferramenta", "ferramentas")),
        d["anexos"].as_u64().map(|n| plural(n, "anexo", "anexos")),
    ]
    .into_iter()
    .flatten()
    .collect();
    let partes = if partes.is_empty() { String::new() } else { format!(" ({})", partes.join(", ")) };
    let versao = d["versao"].as_u64().map_or_else(String::new, |v| format!(" · versão {}", versoes::rotulo(v as u32)));
    format!("{verbo} a FIQI \"{}\"{partes}{versao}", d["nome"].as_str().unwrap_or("?"))
}

// =============================================================== estado ===

/// Arquivo de um anexo baixado (ou enviado) nesta sessão.
#[derive(Debug, Clone)]
enum Arquivo {
    Carregando,
    Imagem(image::Handle),
    /// PDF e o que não se mostra aqui: os bytes, para abrir fora.
    Outro(Arc<Vec<u8>>),
    Erro(String),
}

impl Arquivo {
    fn novo(anexo: &Anexo, bytes: Vec<u8>) -> Self {
        if anexo.imagem() { Self::Imagem(image::Handle::from_bytes(bytes)) } else { Self::Outro(Arc::new(bytes)) }
    }

    fn bytes(&self) -> Option<Arc<Vec<u8>>> {
        match self {
            Self::Imagem(image::Handle::Bytes(_, b)) => Some(Arc::new(b.to_vec())),
            Self::Outro(b) => Some(b.clone()),
            _ => None,
        }
    }
}

/// Subsubtela "Criar FIQI" / "Editar FIQI".
#[derive(Default)]
struct Formulario {
    /// `None` = FIQI nova.
    id: Option<i64>,
    versao: u32,
    nome: String,
    /// Na ordem em que foram escolhidas.
    ferramentas: Vec<i64>,
    busca_ferramenta: String,
    inspecao: text_editor::Content,
    operacao: text_editor::Content,
    observacoes: text_editor::Content,
    anexos: Vec<Anexo>,
    /// Arquivos sendo enviados agora.
    enviando: usize,
    erro: Option<String>,
}

impl Formulario {
    fn de(f: &Fiqi) -> Self {
        Self {
            id: Some(f.id),
            versao: f.versao,
            nome: f.nome.clone(),
            ferramentas: f.ferramentas.clone(),
            inspecao: text_editor::Content::with_text(&f.inspecao),
            operacao: text_editor::Content::with_text(&f.operacao),
            observacoes: text_editor::Content::with_text(&f.observacoes),
            anexos: f.anexos.clone(),
            ..Self::default()
        }
    }

    /// Os campos para enviar, ou o que falta.
    fn campos(&self) -> Result<Campos, &'static str> {
        let nome = self.nome.trim().to_string();
        if nome.is_empty() {
            return Err("Dê um nome para a FIQI (ex.: o código e a descrição do produto).");
        }
        if self.enviando > 0 {
            return Err("Espere terminar de enviar os anexos.");
        }
        Ok(Campos {
            nome,
            ferramentas: self.ferramentas.clone(),
            inspecao: self.inspecao.text().trim().to_string(),
            operacao: self.operacao.text().trim().to_string(),
            observacoes: self.observacoes.text().trim().to_string(),
            anexos: self.anexos.iter().map(|a| AnexoCampo { id: a.id, descricao: a.descricao.trim().to_string() }).collect(),
        })
    }
}

/// Anexo aberto em tamanho grande, com os outros do mesmo lugar para passar.
struct VisorAnexo {
    anexos: Vec<Anexo>,
    atual: usize,
}

#[derive(Default)]
pub struct Fiqis {
    lista: Vec<Fiqi>,
    carregado: bool,
    erro: Option<String>,
    busca: String,
    form: Option<Formulario>,
    /// Subsubtela "Versões" de uma FIQI.
    versoes: Option<Visor<Fiqi>>,
    /// FIQI com a exclusão pedida (o segundo clique confirma).
    excluir: Option<i64>,
    gravando: bool,
    /// Arquivos dos anexos já baixados ou enviados, por id (não mudam no servidor).
    arquivos: HashMap<i64, Arquivo>,
    visor: Option<VisorAnexo>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Lista(Result<Vec<Fiqi>, String>),
    Atualizar,
    Busca(String),
    Novo,
    Editar(i64),
    /// Abre uma FIQI nova com tudo o que esta tem (para usar de base).
    Duplicar(i64),
    Voltar,
    Versoes(i64),
    VersoesLidas(Result<Vec<Versao<Fiqi>>, String>),
    VersaoEscolhida(usize),
    FecharVersoes,
    /// Pede (ou cancela, com `None`) a exclusão.
    Excluir(Option<i64>),
    ConfirmarExcluir(i64),
    Gravado(Result<(), String>),
    Nome(String),
    BuscaFerramenta(String),
    AdicionarFerramenta(i64),
    RemoverFerramenta(i64),
    Inspecao(text_editor::Action),
    Operacao(text_editor::Action),
    Observacoes(text_editor::Action),
    /// Abre o seletor de arquivos do Windows.
    EscolherAnexos,
    ArquivosEscolhidos(Vec<PathBuf>),
    /// Cola da área de transferência (print ou arquivos copiados). `pelo_botao` = avisa se
    /// não houver nada para colar (pelo Ctrl+V fica quieto: pode ser texto num campo).
    Colar { pelo_botao: bool },
    Colado(bool, Result<Colado, String>),
    AnexoEnviado(Result<(Anexo, Vec<u8>), String>),
    RemoverAnexo(i64),
    /// Texto da descrição do anexo (vazio = sem descrição).
    DescricaoAnexo(i64, String),
    /// Muda o anexo de lugar (`true` = para trás).
    MoverAnexo(i64, bool),
    /// Abre em tamanho grande o anexo `usize` da lista.
    AbrirAnexo(Vec<Anexo>, usize),
    VisorIr(usize),
    FecharVisor,
    ArquivoLido(i64, Result<Vec<u8>, String>),
    /// Abre o anexo no programa padrão do Windows.
    AbrirFora(Anexo),
    AbertoFora(Result<(), String>),
    Salvar,
}

/// Roda `f` fora da interface; o erro do servidor vem só com a mensagem dele.
fn tarefa<T: Send + 'static>(
    f: impl FnOnce() -> Result<T> + Send + 'static,
    msg: impl FnOnce(Result<T, String>) -> Msg + Send + 'static,
) -> Task<Msg> {
    let (tx, rx) = futures::channel::oneshot::channel();
    std::thread::spawn(move || {
        let r = f().map_err(|e| match e.downcast_ref::<ErroHttp>() {
            Some(h) => h.msg.clone(),
            None => format!("{e:#}"),
        });
        let _ = tx.send(r);
    });
    Task::perform(rx, move |r| msg(r.unwrap_or_else(|_| Err("a tarefa foi interrompida".into()))))
}

pub fn carregar() -> Task<Msg> {
    tarefa(listar, Msg::Lista)
}

impl Fiqis {
    /// As FIQI criadas (vazia até carregar).
    pub fn lista(&self) -> &[Fiqi] {
        &self.lista
    }

    /// Baixa os arquivos dos anexos que ainda não estão aqui (só as fotos, que aparecem
    /// em miniatura; os outros só quando abertos).
    fn baixar<'a>(&mut self, anexos: impl IntoIterator<Item = &'a Anexo>, tambem_outros: bool) -> Task<Msg> {
        let mut tarefas = Vec::new();
        for a in anexos {
            if (a.imagem() || tambem_outros) && !self.arquivos.contains_key(&a.id) {
                self.arquivos.insert(a.id, Arquivo::Carregando);
                let id = a.id;
                tarefas.push(tarefa(move || baixar_anexo(id), move |r| Msg::ArquivoLido(id, r)));
            }
        }
        Task::batch(tarefas)
    }

    pub fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Lista(Ok(lista)) => {
                self.lista = lista;
                self.carregado = true;
                self.erro = None;
            }
            Msg::Lista(Err(e)) => self.erro = Some(format!("Não consegui ler as FIQI: {e}")),
            Msg::Atualizar => return carregar(),
            Msg::Busca(s) => self.busca = s,
            Msg::Novo => self.form = Some(Formulario::default()),
            Msg::Editar(id) | Msg::Duplicar(id) => {
                let duplicar = matches!(msg, Msg::Duplicar(_));
                let Some(f) = self.lista.iter().find(|f| f.id == id) else { return Task::none() };
                let mut form = Formulario::de(f);
                if duplicar {
                    form.id = None;
                    form.versao = 1;
                    form.nome = format!("{} (cópia)", f.nome);
                }
                let anexos = form.anexos.clone();
                self.form = Some(form);
                return self.baixar(&anexos, false);
            }
            Msg::Voltar => self.form = None,
            Msg::Versoes(id) => {
                self.versoes = Some(Visor::novo(id));
                return tarefa(move || versoes::listar(&format!("{CAMINHO}/{id}")), Msg::VersoesLidas);
            }
            Msg::VersoesLidas(r) => {
                if let Some(v) = &mut self.versoes {
                    v.carregou(r);
                }
            }
            Msg::VersaoEscolhida(p) => {
                if let Some(v) = &mut self.versoes {
                    v.escolher(p);
                }
            }
            Msg::FecharVersoes => self.versoes = None,
            Msg::Excluir(pedido) => self.excluir = pedido,
            Msg::ConfirmarExcluir(id) => {
                self.excluir = None;
                self.gravando = true;
                return tarefa(move || excluir(id), Msg::Gravado);
            }
            Msg::Gravado(r) => {
                self.gravando = false;
                match r {
                    Ok(()) => self.form = None,
                    Err(e) => match &mut self.form {
                        Some(f) => f.erro = Some(e),
                        None => self.erro = Some(e),
                    },
                }
                return carregar();
            }
            Msg::AbrirAnexo(anexos, i) => {
                let Some(a) = anexos.get(i).cloned() else { return Task::none() };
                self.visor = Some(VisorAnexo { anexos, atual: i });
                return self.baixar([&a], true);
            }
            Msg::VisorIr(i) => {
                let Some(v) = &mut self.visor else { return Task::none() };
                let Some(a) = v.anexos.get(i).cloned() else { return Task::none() };
                v.atual = i;
                return self.baixar([&a], true);
            }
            Msg::FecharVisor => self.visor = None,
            Msg::ArquivoLido(id, r) => {
                let anexo = self.todos_anexos().find(|a| a.id == id).cloned();
                let arquivo = match (r, anexo) {
                    (Ok(bytes), Some(a)) => Arquivo::novo(&a, bytes),
                    (Ok(bytes), None) => Arquivo::Outro(Arc::new(bytes)),
                    (Err(e), _) => Arquivo::Erro(e),
                };
                self.arquivos.insert(id, arquivo);
            }
            Msg::AbrirFora(a) => {
                let bytes = self.arquivos.get(&a.id).and_then(Arquivo::bytes);
                return tarefa(move || abrir_fora(&a, bytes), Msg::AbertoFora);
            }
            Msg::AbertoFora(Ok(())) => {}
            Msg::AbertoFora(Err(e)) => match &mut self.form {
                Some(f) => f.erro = Some(format!("Não consegui abrir o anexo: {e}")),
                None => self.erro = Some(format!("Não consegui abrir o anexo: {e}")),
            },
            Msg::Colado(pelo_botao, r) => {
                let Some(f) = &mut self.form else { return Task::none() };
                match r {
                    Ok(Colado::Arquivos(caminhos)) => return self.update(Msg::ArquivosEscolhidos(caminhos)),
                    Ok(Colado::Imagem(png)) => {
                        f.erro = None;
                        f.enviando += 1;
                        let nome = nome_do_print();
                        return tarefa(move || enviar_bytes(&nome, "image/png", png), Msg::AnexoEnviado);
                    }
                    Ok(Colado::Nada) if pelo_botao => {
                        f.erro = Some(
                            "A área de transferência não tem imagem nem arquivo. Tire um print (Win+Shift+S ou PrintScreen) \
                             ou copie um arquivo e cole de novo."
                                .into(),
                        );
                    }
                    Ok(Colado::Nada) => {}
                    Err(e) => f.erro = Some(format!("Não consegui colar: {e}")),
                }
            }
            Msg::AnexoEnviado(r) => {
                let Some(f) = &mut self.form else { return Task::none() };
                f.enviando = f.enviando.saturating_sub(1);
                match r {
                    Ok((anexo, bytes)) => {
                        self.arquivos.insert(anexo.id, Arquivo::novo(&anexo, bytes));
                        f.anexos.push(anexo);
                    }
                    Err(e) => f.erro = Some(format!("Não consegui enviar o anexo: {e}")),
                }
            }
            msg => {
                let Some(f) = &mut self.form else { return Task::none() };
                match msg {
                    Msg::Nome(s) => f.nome = s,
                    Msg::BuscaFerramenta(s) => f.busca_ferramenta = s,
                    Msg::AdicionarFerramenta(cod) => {
                        if !f.ferramentas.contains(&cod) {
                            f.ferramentas.push(cod);
                        }
                    }
                    Msg::RemoverFerramenta(cod) => f.ferramentas.retain(|&c| c != cod),
                    Msg::Inspecao(a) => f.inspecao.perform(a),
                    Msg::Operacao(a) => f.operacao.perform(a),
                    Msg::Observacoes(a) => f.observacoes.perform(a),
                    Msg::EscolherAnexos => {
                        // O seletor do Windows bloqueia: abre numa thread.
                        return tarefa(
                            || {
                                Ok(rfd::FileDialog::new()
                                    .set_title("Escolher fotos, desenhos ou PDFs para a FIQI")
                                    .add_filter("Fotos e PDF", &EXTENSOES)
                                    .pick_files()
                                    .unwrap_or_default())
                            },
                            |r| Msg::ArquivosEscolhidos(r.unwrap_or_default()),
                        );
                    }
                    Msg::Colar { pelo_botao } => {
                        return tarefa(ler_area_de_transferencia, move |r| Msg::Colado(pelo_botao, r));
                    }
                    Msg::ArquivosEscolhidos(caminhos) => {
                        f.erro = None;
                        f.enviando += caminhos.len();
                        return Task::batch(
                            caminhos.into_iter().map(|c| tarefa(move || enviar_anexo(&c), Msg::AnexoEnviado)),
                        );
                    }
                    Msg::RemoverAnexo(id) => f.anexos.retain(|a| a.id != id),
                    Msg::DescricaoAnexo(id, s) => {
                        if let Some(a) = f.anexos.iter_mut().find(|a| a.id == id) {
                            a.descricao = s.chars().take(MAX_DESCRICAO_ANEXO).collect();
                        }
                    }
                    Msg::MoverAnexo(id, para_tras) => {
                        if let Some(p) = f.anexos.iter().position(|a| a.id == id) {
                            let destino = if para_tras { p.checked_sub(1) } else { Some(p + 1).filter(|&d| d < f.anexos.len()) };
                            if let Some(d) = destino {
                                f.anexos.swap(p, d);
                            }
                        }
                    }
                    Msg::Salvar => match f.campos() {
                        Ok(c) => {
                            f.erro = None;
                            self.gravando = true;
                            let id = f.id;
                            return tarefa(move || gravar(id, &c), Msg::Gravado);
                        }
                        Err(e) => f.erro = Some(e.to_string()),
                    },
                    _ => {}
                }
            }
        }
        Task::none()
    }

    /// Anexos que aparecem em algum lugar agora (lista, formulário, versões, visor).
    fn todos_anexos(&self) -> impl Iterator<Item = &Anexo> {
        let versoes = self.versoes.iter().flat_map(|v| v.versoes.iter().flatten().flatten()).flat_map(|v| &v.dados.anexos);
        self.lista
            .iter()
            .flat_map(|f| &f.anexos)
            .chain(self.form.iter().flat_map(|f| &f.anexos))
            .chain(self.visor.iter().flat_map(|v| &v.anexos))
            .chain(versoes)
    }

    // ============================================================= view ===

    pub fn view<'a>(&'a self, produtos: Option<&'a HashMap<i64, Produto>>) -> Element<'a, Msg> {
        if let Some(v) = &self.visor {
            return self.view_visor(v);
        }
        if let Some(v) = &self.versoes {
            let nome = v.versoes.as_ref().and_then(|r| r.as_ref().ok()).and_then(|l| l.first()).map_or("", |x| x.dados.nome.as_str());
            return v.view(format!("Versões da FIQI \"{nome}\""), Msg::FecharVersoes, Msg::VersaoEscolhida, |f| {
                self.view_detalhes(f, produtos, true)
            });
        }
        match &self.form {
            Some(f) => self.view_form(f, produtos),
            None => self.view_lista(produtos),
        }
    }

    fn view_lista<'a>(&'a self, produtos: Option<&'a HashMap<i64, Produto>>) -> Element<'a, Msg> {
        let mut col = column![
            row![
                text("FIQI - Ficha Inspeção Qualidade Individual").fonte_negrito(Tipo::Titulos, 15),
                text_input("Buscar FIQI, ferramenta ou texto...", &self.busca).on_input(Msg::Busca).fonte(Tipo::Campos, 13).width(320),
                space::horizontal(),
                button(text("Atualizar").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::secondary).on_press(Msg::Atualizar),
                button(text("Criar FIQI").fonte(Tipo::Botoes, 13)).padding([4, 12]).style(button::primary).on_press(Msg::Novo),
            ]
            .spacing(10)
            .align_y(Center),
            text(
                "Ferramentas necessárias, o que inspecionar na peça, como operar a máquina, observações e anexos \
                 (fotos, desenhos técnicos...). Escolha a FIQI de cada produto em Dados P/ OP."
            )
            .fonte(Tipo::Pequeno, 12)
            .style(text::secondary),
        ]
        .spacing(8);
        if let Some(e) = &self.erro {
            col = col.push(text(e.as_str()).fonte(Tipo::Comum, 13).style(text::danger));
        }
        if !self.carregado {
            return col.push(text("Carregando...").fonte(Tipo::Comum, 13).style(text::secondary)).into();
        }
        if self.lista.is_empty() {
            return col
                .push(
                    container(
                        column![
                            text("Nenhuma FIQI criada ainda.").fonte(Tipo::Subtitulos, 14),
                            button(text("Criar FIQI").fonte(Tipo::Botoes, 13)).style(button::primary).on_press(Msg::Novo),
                        ]
                        .spacing(10)
                        .align_x(Center),
                    )
                    .center_x(Fill)
                    .padding(30),
                )
                .into();
        }

        let busca = Busca::nova(&self.busca);
        let mut cartoes = column![].spacing(8);
        let mut algum = false;
        for f in &self.lista {
            let ferramentas: Vec<String> = f.ferramentas.iter().map(|&c| rotulo(produtos, c)).collect();
            let campos = [f.nome.as_str(), f.inspecao.as_str(), f.operacao.as_str(), f.observacoes.as_str()]
                .into_iter()
                .chain(ferramentas.iter().map(String::as_str));
            if busca.nota(campos).is_none() {
                continue;
            }
            algum = true;
            cartoes = cartoes.push(self.view_cartao(f, produtos));
        }
        if !algum {
            cartoes = cartoes.push(text("Nenhuma FIQI encontrada.").fonte(Tipo::Comum, 13).style(text::secondary));
        }
        col.push(scrollable(cartoes.padding(iced::Padding::ZERO.right(16))).height(Fill)).into()
    }

    fn view_cartao<'a>(&'a self, f: &'a Fiqi, produtos: Option<&'a HashMap<i64, Produto>>) -> Element<'a, Msg> {
        let id = f.id;
        let livre = !self.gravando;
        let acoes = if self.excluir == Some(id) {
            row![
                text("Excluir esta FIQI?").fonte(Tipo::Pequeno, 12),
                button(text("Confirmar exclusão").fonte(Tipo::Botoes, 12))
                    .padding([4, 10])
                    .style(button::danger)
                    .on_press_maybe(livre.then_some(Msg::ConfirmarExcluir(id))),
                button(text("Cancelar").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::text).on_press(Msg::Excluir(None)),
            ]
        } else {
            row![
                button(text("Editar").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::secondary).on_press(Msg::Editar(id)),
                button(text("Duplicar").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::text).on_press(Msg::Duplicar(id)),
                button(text("Versões").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::text).on_press(Msg::Versoes(id)),
                button(text("Excluir").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::text).on_press(Msg::Excluir(Some(id))),
            ]
        }
        .spacing(6)
        .align_y(Center);
        let topo = row![
            text(f.nome.as_str()).fonte_negrito(Tipo::Subtitulos, 14),
            container(text(format!("Versão {}", versoes::rotulo(f.versao))).fonte(Tipo::Pequeno, 12)).padding([2, 8]).style(container::bordered_box),
            space::horizontal(),
            acoes,
        ]
        .spacing(10)
        .align_y(Center);
        let quem = f.atualizado_por.as_deref().map_or_else(String::new, |u| format!(" por {u}"));
        let col = column![
            topo,
            self.view_detalhes(f, produtos, false),
            text(format!("Atualizado em {}{quem}", historico::hora_local(&f.atualizado_em))).fonte(Tipo::Notas, 11).style(text::secondary),
        ]
        .spacing(6);
        container(col).padding([10, 12]).width(Fill).style(container::rounded_box).into()
    }

    /// O conteúdo da FIQI, só para ler. `completo` = tudo (nas versões); senão um resumo (no cartão).
    fn view_detalhes<'a>(&'a self, f: &'a Fiqi, produtos: Option<&HashMap<i64, Produto>>, completo: bool) -> Element<'a, Msg> {
        let mut col = Column::new().spacing(8);
        if completo {
            col = col.push(text(f.nome.as_str()).fonte_negrito(Tipo::Subtitulos, 15));
        }

        let n = f.ferramentas.len();
        let max = if completo { usize::MAX } else { MAX_FERRAMENTAS_CARTAO };
        let mut ferramentas = Column::new().spacing(2).push(
            text(match n {
                0 => "Ferramentas necessárias: nenhuma".to_string(),
                1 => "Ferramentas necessárias (1)".to_string(),
                n => format!("Ferramentas necessárias ({n})"),
            })
            .fonte_negrito(Tipo::Pequeno, 12),
        );
        for &cod in f.ferramentas.iter().take(max) {
            ferramentas = ferramentas.push(text(rotulo(produtos, cod)).fonte(Tipo::Comum, 13));
        }
        if n > max {
            ferramentas = ferramentas.push(text(format!("+ {} ferramentas", n - max)).fonte(Tipo::Pequeno, 12).style(text::secondary));
        }
        col = col.push(ferramentas);

        for (titulo, conteudo) in [("Inspeção", &f.inspecao), ("Operação", &f.operacao), ("Observações", &f.observacoes)] {
            if conteudo.is_empty() {
                continue;
            }
            let mostrado = if completo { conteudo.clone() } else { resumo(conteudo) };
            col = col.push(column![text(titulo).fonte_negrito(Tipo::Pequeno, 12), text(mostrado).fonte(Tipo::Comum, 13)].spacing(2));
        }

        if !f.anexos.is_empty() {
            let titulo = text(format!("Anexos ({})", f.anexos.len())).fonte_negrito(Tipo::Pequeno, 12);
            let corpo: Element<'a, Msg> = if completo {
                self.view_miniaturas(&f.anexos, false)
            } else {
                // No cartão, só os nomes (clicar abre): as fotos baixam quando abertas.
                iced::widget::Row::with_children(f.anexos.iter().enumerate().map(|(i, a)| {
                    let rotulo = if a.descricao.is_empty() { a.nome.clone() } else { format!("{} — {}", a.nome, a.descricao.chars().take(40).collect::<String>()) };
                    button(text(rotulo).fonte(Tipo::Pequeno, 12))
                        .padding([2, 8])
                        .style(button::secondary)
                        .on_press(Msg::AbrirAnexo(f.anexos.clone(), i))
                        .into()
                }))
                .spacing(6)
                .wrap()
                .into()
            };
            col = col.push(column![titulo, corpo].spacing(4));
        }
        col.into()
    }

    /// Miniaturas dos anexos; clicar abre grande. `editar` = com os botões de mover e tirar.
    fn view_miniaturas<'a>(&'a self, anexos: &'a [Anexo], editar: bool) -> Element<'a, Msg> {
        let (largura, altura) = MINIATURA;
        let n = anexos.len();
        iced::widget::Row::with_children(anexos.iter().enumerate().map(|(i, a)| {
            let quadro: Element<'a, Msg> = match self.arquivos.get(&a.id) {
                Some(Arquivo::Imagem(h)) => image(h.clone()).content_fit(ContentFit::Cover).width(largura).height(altura).into(),
                Some(Arquivo::Carregando) if a.imagem() => aviso_quadro("Carregando..."),
                Some(Arquivo::Erro(_)) => aviso_quadro("Não carregou"),
                _ => aviso_quadro(a.rotulo_tipo()),
            };
            let quadro = button(container(quadro).width(largura).height(altura).center_x(largura).center_y(altura))
                .padding(0)
                .style(button::text)
                .on_press(Msg::AbrirAnexo(anexos.to_vec(), i));
            let nome: String = a.nome.chars().take(26).collect();
            let mut cartao = column![
                quadro,
                text(nome).fonte(Tipo::Pequeno, 12),
                text(format!("{} · {}", a.rotulo_tipo(), tamanho(a.tamanho))).fonte(Tipo::Notas, 11).style(text::secondary),
            ]
            .spacing(3)
            .width(largura);
            if !editar && !a.descricao.is_empty() {
                cartao = cartao.push(text(a.descricao.as_str()).fonte(Tipo::Comum, 12));
            }
            if editar {
                let id = a.id;
                let mut descricao = row![
                    text_input("Descrição (opcional)...", &a.descricao)
                        .on_input(move |s| Msg::DescricaoAnexo(id, s))
                        .fonte(Tipo::Campos, 12)
                        .width(Fill),
                ]
                .spacing(2)
                .align_y(Center);
                if !a.descricao.is_empty() {
                    descricao = descricao.push(
                        button(text("×").fonte(Tipo::Botoes, 12)).padding([2, 6]).style(button::text).on_press(Msg::DescricaoAnexo(id, String::new())),
                    );
                }
                cartao = cartao.push(descricao);
                cartao = cartao.push(
                    row![
                        button(text("◀").fonte(Tipo::Botoes, 11)).padding([2, 8]).style(button::text).on_press_maybe((i > 0).then_some(Msg::MoverAnexo(id, true))),
                        button(text("▶").fonte(Tipo::Botoes, 11))
                            .padding([2, 8])
                            .style(button::text)
                            .on_press_maybe((i + 1 < n).then_some(Msg::MoverAnexo(id, false))),
                        space::horizontal(),
                        button(text("Tirar").fonte(Tipo::Botoes, 11)).padding([2, 8]).style(button::text).on_press(Msg::RemoverAnexo(id)),
                    ]
                    .align_y(Center),
                );
            }
            container(cartao).padding(6).style(container::bordered_box).into()
        }))
        .spacing(8)
        .wrap()
        .into()
    }

    fn view_visor<'a>(&'a self, v: &'a VisorAnexo) -> Element<'a, Msg> {
        let n = v.anexos.len();
        let i = v.atual.min(n.saturating_sub(1));
        let Some(a) = v.anexos.get(i) else {
            return button(text("← Voltar").fonte(Tipo::Botoes, 12)).style(button::text).on_press(Msg::FecharVisor).into();
        };
        let topo = row![
            button(text("← Voltar").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::text).on_press(Msg::FecharVisor),
            text(a.nome.as_str()).fonte_negrito(Tipo::Titulos, 15),
            text(format!("{} de {n} · {} · {}", i + 1, a.rotulo_tipo(), tamanho(a.tamanho))).fonte(Tipo::Pequeno, 12).style(text::secondary),
            space::horizontal(),
            button(text("◀ Anterior").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::secondary).on_press_maybe((i > 0).then(|| Msg::VisorIr(i - 1))),
            button(text("Próximo ▶").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::secondary).on_press_maybe((i + 1 < n).then(|| Msg::VisorIr(i + 1))),
            button(text("Abrir no programa padrão").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::primary).on_press(Msg::AbrirFora(a.clone())),
        ]
        .spacing(10)
        .align_y(Center);
        let corpo: Element<'a, Msg> = match self.arquivos.get(&a.id) {
            Some(Arquivo::Imagem(h)) => image(h.clone()).content_fit(ContentFit::Contain).width(Fill).height(Fill).into(),
            Some(Arquivo::Erro(e)) => text(format!("Não consegui baixar o anexo: {e}")).fonte(Tipo::Comum, 13).style(text::danger).into(),
            Some(Arquivo::Outro(_)) => column![
                text(format!("{} não aparece aqui.", a.rotulo_tipo())).fonte(Tipo::Subtitulos, 14),
                button(text("Abrir no programa padrão").fonte(Tipo::Botoes, 13)).style(button::primary).on_press(Msg::AbrirFora(a.clone())),
            ]
            .spacing(10)
            .align_x(Center)
            .into(),
            _ => text("Carregando...").fonte(Tipo::Comum, 13).style(text::secondary).into(),
        };
        let erro = self.erro.as_deref().filter(|e| e.starts_with("Não consegui abrir"));
        let mut col = column![topo].spacing(10);
        if !a.descricao.is_empty() {
            col = col.push(text(a.descricao.as_str()).fonte(Tipo::Comum, 14));
        }
        if let Some(e) = erro {
            col = col.push(text(e).fonte(Tipo::Comum, 13).style(text::danger));
        }
        col.push(container(corpo).center(Fill).style(container::bordered_box)).into()
    }

    fn view_form<'a>(&'a self, f: &'a Formulario, produtos: Option<&'a HashMap<i64, Produto>>) -> Element<'a, Msg> {
        let titulo = row![
            button(text("← Voltar").fonte(Tipo::Botoes, 12)).padding([4, 10]).style(button::text).on_press(Msg::Voltar),
            text(if f.id.is_some() { "Editar FIQI" } else { "Criar FIQI" }).fonte_negrito(Tipo::Titulos, 16),
            text(match f.id {
                Some(_) => format!("versão {} · salvar com alterações cria a {}", versoes::rotulo(f.versao), versoes::rotulo(f.versao + 1)),
                None => "será a versão 1.0".to_string(),
            })
            .fonte(Tipo::Pequeno, 12)
            .style(text::secondary),
        ]
        .spacing(10)
        .align_y(Center);
        let campo = |rotulo: &'a str, conteudo: Element<'a, Msg>| column![text(rotulo).fonte_negrito(Tipo::Comum, 13), conteudo].spacing(4);

        // ---- Nome e ferramentas
        let mut escolhidas = Column::new().spacing(4);
        if f.ferramentas.is_empty() {
            escolhidas = escolhidas.push(text("Nenhuma ferramenta escolhida.").fonte(Tipo::Pequeno, 12).style(text::secondary));
        }
        for &cod in &f.ferramentas {
            escolhidas = escolhidas.push(
                row![
                    text(rotulo(produtos, cod)).fonte(Tipo::Comum, 13).width(Fill),
                    button(text("Tirar").fonte(Tipo::Botoes, 11)).padding([2, 8]).style(button::text).on_press(Msg::RemoverFerramenta(cod)),
                ]
                .spacing(6)
                .align_y(Center),
            );
        }
        let mut resultados = Column::new().spacing(2);
        match produtos {
            None => resultados = resultados.push(text("Sem dados do eGestor para buscar produtos.").fonte(Tipo::Pequeno, 12).style(text::warning)),
            Some(p) if !f.busca_ferramenta.trim().is_empty() => {
                let achados = buscar(p, &f.busca_ferramenta, MAX_FERRAMENTAS_BUSCA, |c| f.ferramentas.contains(&c));
                if achados.is_empty() {
                    resultados = resultados.push(text("Nenhum produto encontrado.").fonte(Tipo::Pequeno, 12).style(text::secondary));
                }
                for prod in achados {
                    resultados = resultados.push(
                        button(text(rotulo(produtos, prod.codigo)).fonte(Tipo::Comum, 13))
                            .width(Fill)
                            .padding([3, 8])
                            .style(button::text)
                            .on_press(Msg::AdicionarFerramenta(prod.codigo)),
                    );
                }
            }
            Some(_) => resultados = resultados.push(text("Digite para buscar e clique no produto para adicionar.").fonte(Tipo::Pequeno, 12).style(text::secondary)),
        }
        let esquerda = column![
            campo(
                "Nome da FIQI",
                text_input("Ex.: 2100016 — Tampa preta", &f.nome).on_input(Msg::Nome).on_submit(Msg::Salvar).fonte(Tipo::Campos, 13).into(),
            ),
            text(format!("Ferramentas necessárias ({})", f.ferramentas.len())).fonte_negrito(Tipo::Subtitulos, 14),
            container(scrollable(escolhidas.padding(iced::Padding::ZERO.right(16))).height(FillPortion(2))).padding(8).style(container::bordered_box),
            text_input("Buscar produto por código ou descrição...", &f.busca_ferramenta).on_input(Msg::BuscaFerramenta).fonte(Tipo::Campos, 13),
            scrollable(resultados.padding(iced::Padding::ZERO.right(16))).height(FillPortion(3)),
        ]
        .spacing(8)
        .width(FillPortion(2));

        // ---- Textos e anexos
        let editor = |conteudo: &'a text_editor::Content, dica: &'a str, msg: fn(text_editor::Action) -> Msg| -> Element<'a, Msg> {
            text_editor(conteudo).placeholder(dica).on_action(msg).fonte(Tipo::Campos, 13).height(150).into()
        };
        let mut anexos = column![
            row![
                button(text("Adicionar fotos / arquivos...").fonte(Tipo::Botoes, 13)).padding([6, 14]).style(button::secondary).on_press(Msg::EscolherAnexos),
                button(text("Colar print (Ctrl+V)").fonte(Tipo::Botoes, 13))
                    .padding([6, 14])
                    .style(button::secondary)
                    .on_press(Msg::Colar { pelo_botao: true }),
                text(match f.enviando {
                    0 => "Fotos (JPG, PNG, GIF, BMP, WEBP, TIFF) ou PDF, até 40 MB cada. Ctrl+V cola um print ou arquivos copiados. \
                          Vão para o servidor na hora."
                        .to_string(),
                    1 => "Enviando 1 arquivo...".to_string(),
                    n => format!("Enviando {n} arquivos..."),
                })
                .fonte(Tipo::Pequeno, 12)
                .style(if f.enviando > 0 { text::warning } else { text::secondary }),
            ]
            .spacing(10)
            .align_y(Center),
        ]
        .spacing(8);
        if f.anexos.is_empty() {
            anexos = anexos.push(text("Nenhum anexo.").fonte(Tipo::Pequeno, 12).style(text::secondary));
        } else {
            anexos = anexos.push(self.view_miniaturas(&f.anexos, true));
        }

        let mut direita = column![
            campo("Inspeção", editor(&f.inspecao, "Tudo o que precisa ser inspecionado na peça...", Msg::Inspecao)),
            campo("Operação", editor(&f.operacao, "Tudo o que precisa ser feito para operar a máquina...", Msg::Operacao)),
            campo("Observações", editor(&f.observacoes, "Observações...", Msg::Observacoes)),
            campo(if f.anexos.is_empty() { "Anexos" } else { "Anexos (clique para ver grande)" }, anexos.into()),
        ]
        .spacing(14);
        if let Some(e) = &f.erro {
            direita = direita.push(text(e.as_str()).fonte(Tipo::Comum, 13).style(text::danger));
        }
        let pode_salvar = !self.gravando && f.enviando == 0;
        direita = direita.push(
            row![
                button(text(if self.gravando { "Salvando..." } else { "Salvar" }).fonte(Tipo::Botoes, 13))
                    .padding([6, 16])
                    .style(button::primary)
                    .on_press_maybe(pode_salvar.then_some(Msg::Salvar)),
                button(text("Cancelar").fonte(Tipo::Botoes, 13)).padding([6, 16]).style(button::text).on_press(Msg::Voltar),
            ]
            .spacing(8),
        );
        let direita = scrollable(direita.padding(iced::Padding::ZERO.right(16))).width(FillPortion(3)).height(Fill);

        column![titulo, row![esquerda, direita].spacing(24).height(Fill)].spacing(12).into()
    }
}

/// Quadro da miniatura sem foto (PDF, carregando...).
fn aviso_quadro<'a>(s: &'a str) -> Element<'a, Msg> {
    text(s).fonte(Tipo::Pequeno, 12).style(text::secondary).into()
}

/// As 3 primeiras linhas (até 240 caracteres), com "..." se tiver mais.
fn resumo(s: &str) -> String {
    let linhas: Vec<&str> = s.lines().take(3).collect();
    let mut r: String = linhas.join("\n").chars().take(240).collect();
    if r.chars().count() < s.chars().count() {
        r.push_str("...");
    }
    r
}

#[cfg(test)]
mod testes {
    use super::*;
    use serde_json::json;

    #[test]
    fn le_a_fiqi_do_servidor() {
        let f: Fiqi = serde_json::from_value(json!({
            "id": 3, "nome": "Tampa", "ferramentas": [10, 11], "inspecao": "Rebarba", "operacao": "", "observacoes": "",
            "anexos": [{"id": 7, "nome": "frente.jpg", "tipo": "image/jpeg", "tamanho": 2048}],
            "criado_em": "2026-12-10T12:00:00Z", "atualizado_em": "2026-12-10T12:00:00Z", "atualizado_por": "ana", "versao": 2
        }))
        .unwrap();
        assert_eq!((f.id, f.ferramentas.len(), f.anexos.len(), f.versao), (3, 2, 1, 2));
        assert!(f.anexos[0].imagem());
    }

    #[test]
    fn formulario_confere_os_campos() {
        let mut f = Formulario::default();
        assert!(f.campos().is_err(), "sem nome");
        f.nome = "  Tampa ".into();
        f.anexos.push(Anexo { id: 9, nome: "d.pdf".into(), tipo: "application/pdf".into(), tamanho: 1, descricao: " cota do furo ".into() });
        f.enviando = 1;
        assert!(f.campos().is_err(), "ainda enviando");
        f.enviando = 0;
        let c = f.campos().unwrap();
        assert_eq!(c.nome, "Tampa");
        assert_eq!(c.anexos, [AnexoCampo { id: 9, descricao: "cota do furo".into() }]);
    }

    #[test]
    fn tipos_de_arquivo() {
        assert_eq!(tipo_do_arquivo("Foto.JPG"), Some("image/jpeg"));
        assert_eq!(tipo_do_arquivo("desenho.pdf"), Some("application/pdf"));
        assert_eq!(tipo_do_arquivo("planilha.xlsx"), None);
        assert!(!Anexo { id: 1, nome: "a.tif".into(), tipo: "image/tiff".into(), tamanho: 0, descricao: String::new() }.imagem(), "TIFF abre fora");
    }

    #[test]
    fn print_vira_png() {
        let p = png(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
        assert!(p.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png(2, 2, vec![0; 4]).is_err(), "pixels faltando");
        assert!(nome_do_print().starts_with("print_") && nome_do_print().ends_with(".png"));
    }

    #[test]
    fn tamanho_e_resumo() {
        assert_eq!(tamanho(1500), "2 KB");
        assert_eq!(tamanho(3 * 1024 * 1024 + 300_000), "3,3 MB");
        assert_eq!(resumo("a\nb"), "a\nb");
        assert_eq!(resumo("a\nb\nc\nd"), "a\nb\nc...");
    }

    #[test]
    fn descreve_no_historico() {
        let d = json!({"nome": "Tampa", "ferramentas": 2, "anexos": 1, "versao": 3});
        assert_eq!(descrever_mudanca("fiqi_alterada", &d), "Alterou a FIQI \"Tampa\" (2 ferramentas, 1 anexo) · versão 1.2");
    }
}
