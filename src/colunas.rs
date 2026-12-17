//! Colunas configuráveis das tabelas (quais aparecem, em que ordem e com que
//! cores). A configuração de cada tabela fica no banco do servidor, separada
//! por usuário.

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::formula::{self, Formato, Termo};

/// Uma coluna de uma tabela configurável.
pub trait Coluna: Copy + PartialEq + std::fmt::Debug + Serialize + DeserializeOwned + 'static {
    /// Ordem padrão, com a visibilidade padrão de cada coluna.
    const PADRAO: &'static [(Self, bool)];
    /// Nome da tabela no servidor (`/api/panorama/colunas/{TABELA}`).
    const TABELA: &'static str;

    /// Nome da coluna. O das personalizadas está na configuração: use `ConfigColunas::rotulo`.
    fn rotulo(self) -> &'static str;

    /// Coluna que não pode ser ocultada.
    fn obrigatoria(self) -> bool;

    /// Coluna com número, que pode entrar na fórmula de uma coluna personalizada.
    fn numerica(self) -> bool;

    /// A coluna personalizada de número `id`.
    fn personalizada(id: u64) -> Self;

    /// Número da coluna personalizada (`None` = coluna do programa).
    fn id_personalizada(self) -> Option<u64>;

    /// Colunas do programa que podem entrar numa fórmula, na ordem padrão.
    fn numericas() -> Vec<Self> {
        Self::PADRAO.iter().map(|(c, _)| *c).filter(|c| c.numerica()).collect()
    }
}

/// Coluna criada pelo usuário: um nome e uma conta entre colunas numéricas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound = "C: Coluna")]
pub struct ColunaPersonalizada<C> {
    pub id: u64,
    pub nome: String,
    pub formula: Vec<Termo<C>>,
    #[serde(default)]
    pub formato: Formato,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColunaNec {
    Material,
    Codigo,
    CodigoProprio,
    Categoria,
    Unidade,
    Necessidade,
    Estoque,
    EstoqueMinimo,
    Saldo,
    Falta,
    ComprarComMinimo,
    CustoUnit,
    CustoNecessidade,
    CustoFalta,
    ControlaEstoque,
    NumOps,
    ListaOps,
    NumProdutos,
    Tags,
    NecessidadeSimulacao,
    SaldoAposSimulacao,
    SaldoAposOpsESimulacao,
    ConsumoParcial,
    EstoqueFisicoReal,
    /// Consumo nos pedidos de venda concluídos do período do filtro, com as composições.
    VendaPeriodo,
    /// Coluna criada pelo usuário (ver `ConfigColunas::personalizadas`).
    Personalizada(u64),
}

impl Coluna for ColunaNec {
    const PADRAO: &'static [(Self, bool)] = &[
        (Self::Material, true),
        (Self::CodigoProprio, true),
        (Self::Categoria, true),
        (Self::Unidade, true),
        (Self::Necessidade, true),
        (Self::Estoque, true),
        (Self::ConsumoParcial, true),
        (Self::EstoqueFisicoReal, true),
        (Self::Saldo, true),
        (Self::NecessidadeSimulacao, true),
        (Self::SaldoAposSimulacao, true),
        (Self::SaldoAposOpsESimulacao, true),
        (Self::Falta, true),
        (Self::ComprarComMinimo, true),
        (Self::CustoUnit, true),
        (Self::CustoFalta, true),
        (Self::NumOps, true),
        (Self::VendaPeriodo, true),
        (Self::Codigo, false),
        (Self::EstoqueMinimo, false),
        (Self::CustoNecessidade, false),
        (Self::ControlaEstoque, false),
        (Self::ListaOps, false),
        (Self::NumProdutos, false),
        (Self::Tags, false),
    ];
    const TABELA: &'static str = "necessidades";

    fn rotulo(self) -> &'static str {
        match self {
            Self::Material => "Material",
            Self::Codigo => "Cód. eGestor",
            Self::CodigoProprio => "Cód. próprio",
            Self::Categoria => "Categoria",
            Self::Unidade => "Un.",
            Self::Necessidade => "Necessidade",
            Self::Estoque => "Estoque",
            Self::EstoqueMinimo => "Estoque mínimo",
            Self::Saldo => "Saldo após OPs",
            Self::Falta => "Falta",
            Self::ComprarComMinimo => "Comprar c/ mín.",
            Self::CustoUnit => "Custo un.",
            Self::CustoNecessidade => "Custo necessidade",
            Self::CustoFalta => "Custo falta",
            Self::ControlaEstoque => "Controla estoque",
            Self::NumOps => "Nº OPs",
            Self::ListaOps => "OPs (lista)",
            Self::NumProdutos => "Nº produtos",
            Self::Tags => "Tags (palavras-chave)",
            Self::NecessidadeSimulacao => "Necessidade em Simulação",
            Self::SaldoAposSimulacao => "Saldo após Simulação",
            Self::SaldoAposOpsESimulacao => "Saldo após OPs e Simulação",
            Self::ConsumoParcial => "Consumo Parcial",
            Self::EstoqueFisicoReal => "Estoque Físico Real",
            Self::VendaPeriodo => "Venda por Período",
            Self::Personalizada(_) => "Coluna personalizada",
        }
    }

    /// A coluna Material é a que abre o detalhe do material.
    fn obrigatoria(self) -> bool {
        self == Self::Material
    }

    fn numerica(self) -> bool {
        match self {
            Self::Necessidade
            | Self::Estoque
            | Self::EstoqueMinimo
            | Self::Saldo
            | Self::Falta
            | Self::ComprarComMinimo
            | Self::CustoUnit
            | Self::CustoNecessidade
            | Self::CustoFalta
            | Self::NumOps
            | Self::NumProdutos
            | Self::NecessidadeSimulacao
            | Self::SaldoAposSimulacao
            | Self::SaldoAposOpsESimulacao
            | Self::ConsumoParcial
            | Self::EstoqueFisicoReal
            | Self::VendaPeriodo => true,
            Self::Material
            | Self::Codigo
            | Self::CodigoProprio
            | Self::Categoria
            | Self::Unidade
            | Self::ControlaEstoque
            | Self::ListaOps
            | Self::Tags
            | Self::Personalizada(_) => false,
        }
    }

    fn personalizada(id: u64) -> Self {
        Self::Personalizada(id)
    }

    fn id_personalizada(self) -> Option<u64> {
        match self {
            Self::Personalizada(id) => Some(id),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ColunaProd {
    Codigo,
    CodigoProprio,
    Descricao,
    Categoria,
    Composicao,
    Unidade,
    Estoque,
    EstoqueMinimo,
    PesoLiquido,
    PrecoCusto,
    PrecoVenda,
    Tags,
    /// Soma das quantidades do produto nas OPs em aberto.
    ProgProd,
    ProduzidoParcial,
    /// ProgProd − Produzido Parcial.
    AProduzir,
    /// Soma das quantidades nos pedidos de venda em orçamento.
    Vendas,
    /// Os pedidos de venda em orçamento abertos nas composições (venda direta + o que
    /// vai do item em tudo que foi vendido).
    VendaComposicao,
    EstoqueReal,
    /// Quanto do item já está montado no estoque dos produtos que o levam na composição.
    EstoqueAgregado,
    /// Consumo nos pedidos de venda concluídos do período do filtro, com as composições.
    VendaPeriodo,
    /// Coluna criada pelo usuário (ver `ConfigColunas::personalizadas`).
    Personalizada(u64),
}

impl Coluna for ColunaProd {
    const PADRAO: &'static [(Self, bool)] = &[
        (Self::Codigo, true),
        (Self::CodigoProprio, true),
        (Self::Descricao, true),
        (Self::Categoria, true),
        (Self::Composicao, true),
        (Self::Unidade, true),
        (Self::Estoque, true),
        (Self::ProgProd, true),
        (Self::ProduzidoParcial, true),
        (Self::AProduzir, true),
        (Self::EstoqueReal, true),
        (Self::EstoqueAgregado, true),
        (Self::Vendas, true),
        (Self::VendaComposicao, true),
        (Self::VendaPeriodo, true),
        (Self::EstoqueMinimo, true),
        (Self::PesoLiquido, true),
        (Self::PrecoCusto, true),
        (Self::PrecoVenda, true),
        (Self::Tags, true),
    ];
    const TABELA: &'static str = "produtos";

    fn rotulo(self) -> &'static str {
        match self {
            Self::Codigo => "Cód.",
            Self::CodigoProprio => "Cód. próprio",
            Self::Descricao => "Descrição",
            Self::Categoria => "Categoria",
            Self::Composicao => "Composição",
            Self::Unidade => "Un.",
            Self::Estoque => "Estoque",
            Self::EstoqueMinimo => "Est. mín.",
            Self::PesoLiquido => "Peso líq. (kg)",
            Self::PrecoCusto => "Preço custo",
            Self::PrecoVenda => "Preço venda",
            Self::Tags => "Tags",
            Self::ProgProd => "ProgProd",
            Self::ProduzidoParcial => "Produzido Parcial",
            Self::AProduzir => "À produzir",
            Self::EstoqueReal => "Estoque real",
            Self::EstoqueAgregado => "Estoque Agregado",
            Self::Vendas => "Vendas",
            Self::VendaComposicao => "Venda Composição",
            Self::VendaPeriodo => "Venda por Período",
            Self::Personalizada(_) => "Coluna personalizada",
        }
    }

    /// A coluna Descrição é a que abre a composição do produto.
    fn obrigatoria(self) -> bool {
        self == Self::Descricao
    }

    fn numerica(self) -> bool {
        match self {
            Self::Estoque
            | Self::EstoqueMinimo
            | Self::PesoLiquido
            | Self::PrecoCusto
            | Self::PrecoVenda
            | Self::ProgProd
            | Self::ProduzidoParcial
            | Self::AProduzir
            | Self::Vendas
            | Self::VendaComposicao
            | Self::VendaPeriodo
            | Self::EstoqueReal
            | Self::EstoqueAgregado => true,
            Self::Codigo
            | Self::CodigoProprio
            | Self::Descricao
            | Self::Categoria
            | Self::Composicao
            | Self::Unidade
            | Self::Tags
            | Self::Personalizada(_) => false,
        }
    }

    fn personalizada(id: u64) -> Self {
        Self::Personalizada(id)
    }

    fn id_personalizada(self) -> Option<u64> {
        match self {
            Self::Personalizada(id) => Some(id),
            _ => None,
        }
    }
}

/// Mudança pedida no painel "Configurar colunas".
/// Descreve a mudança de configuração de colunas guardada no histórico
/// (`antes`/`depois` = configuração inteira como o servidor guarda; registros
/// antigos têm só a lista `colunas`; `null` = padrão).
pub fn descrever_mudanca(tabela: &str, antes: &serde_json::Value, depois: &serde_json::Value) -> String {
    match tabela {
        ColunaNec::TABELA => descrever::<ColunaNec>("Necessidades", antes, depois),
        ColunaProd::TABELA => descrever::<ColunaProd>("Produtos", antes, depois),
        outra => format!("Alterou as colunas de {outra}"),
    }
}

fn descrever<C: Coluna>(nome: &str, antes: &serde_json::Value, depois: &serde_json::Value) -> String {
    let ler = |v: &serde_json::Value| {
        let v = if v.is_object() { v.clone() } else { serde_json::json!({ "colunas": v }) };
        ConfigColunas::<C>::do_servidor(v)
    };
    let (a, d) = (ler(antes), ler(depois));
    let visivel = |cfg: &ConfigColunas<C>, c: C| cfg.colunas.iter().any(|(x, v)| *x == c && *v);
    // Uma personalizada excluída só tem nome na configuração de antes.
    let nome_de = |c: C| if d.tem(c) { d.rotulo(c).to_string() } else { a.rotulo(c).to_string() };
    let nomes = |lista: Vec<C>| lista.into_iter().map(nome_de).collect::<Vec<_>>().join(", ");
    let nas_duas = |c: &C| a.tem(*c) && d.tem(*c);

    let mut partes = Vec::new();
    for p in &d.personalizadas {
        match a.personalizadas.iter().find(|x| x.id == p.id) {
            None => partes.push(format!("criou a coluna {} = {}", p.nome, formula::texto(&p.formula))),
            Some(x) if x.nome != p.nome => partes.push(format!("renomeou a coluna {} para {}", x.nome, p.nome)),
            Some(x) if x != p => partes.push(format!("mudou a fórmula da coluna {} para {}", p.nome, formula::texto(&p.formula))),
            Some(_) => {}
        }
    }
    for x in a.personalizadas.iter().filter(|x| !d.personalizadas.iter().any(|p| p.id == x.id)) {
        partes.push(format!("excluiu a coluna {}", x.nome));
    }
    let mostrou: Vec<C> = d.visiveis().filter(nas_duas).filter(|&c| !visivel(&a, c)).collect();
    let ocultou: Vec<C> = a.visiveis().filter(nas_duas).filter(|&c| !visivel(&d, c)).collect();
    let ordem = |cfg: &ConfigColunas<C>| cfg.colunas.iter().map(|(c, _)| *c).filter(nas_duas).collect::<Vec<_>>();
    if !mostrou.is_empty() {
        partes.push(format!("mostrou {}", nomes(mostrou)));
    }
    if !ocultou.is_empty() {
        partes.push(format!("ocultou {}", nomes(ocultou)));
    }
    if ordem(&a) != ordem(&d) {
        partes.push("mudou a ordem".to_string());
    }
    let mudou_cor: Vec<C> = d.colunas.iter().map(|(c, _)| *c).filter(|&c| a.cor_de(c) != d.cor_de(c)).collect();
    if !mudou_cor.is_empty() {
        partes.push(format!("mudou as cores de {}", nomes(mudou_cor)));
    }
    let mut unidades: Vec<&str> = a.casas.iter().chain(&d.casas).map(|(u, _)| u.as_str()).collect();
    unidades.sort_unstable();
    unidades.dedup();
    let casas = |n: Option<u8>| match n {
        None => "automático".to_string(),
        Some(1) => "1 casa".to_string(),
        Some(n) => format!("{n} casas"),
    };
    let mudou_casas: Vec<String> = unidades
        .into_iter()
        .filter(|u| a.casas_de(u) != d.casas_de(u))
        .map(|u| format!("{u} → {}", casas(d.casas_de(u))))
        .collect();
    if !mudou_casas.is_empty() {
        partes.push(format!("mudou as casas decimais de {}", mudou_casas.join(", ")));
    }
    if partes.is_empty() {
        partes.push("sem mudança visível".to_string());
    }
    format!("Colunas de {nome}: {}", partes.join("; "))
}

/// Cor guardada como "#RRGGBB".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "String", try_from = "String")]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    /// Lê "#RRGGBB" ou "RRGGBB".
    pub fn do_hex(s: &str) -> Option<Self> {
        let h = s.trim().trim_start_matches('#');
        if h.len() != 6 || !h.is_ascii() {
            return None;
        }
        let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
        Some(Self(byte(0)?, byte(2)?, byte(4)?))
    }

    pub fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
}

impl From<Rgb> for String {
    fn from(c: Rgb) -> Self {
        c.hex()
    }
}

impl TryFrom<String> for Rgb {
    type Error = String;
    fn try_from(s: String) -> Result<Self, String> {
        Self::do_hex(&s).ok_or_else(|| format!("cor inválida: {s}"))
    }
}

impl From<Rgb> for iced::Color {
    fn from(c: Rgb) -> Self {
        iced::Color::from_rgb8(c.0, c.1, c.2)
    }
}

/// Cores escolhidas para uma coluna; `None` = a cor padrão do tema.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorColuna {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fundo: Option<Rgb>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texto: Option<Rgb>,
}

impl CorColuna {
    pub fn padrao(self) -> bool {
        self == Self::default()
    }

    pub fn de(self, alvo: Alvo) -> Option<Rgb> {
        match alvo {
            Alvo::Fundo => self.fundo,
            Alvo::Texto => self.texto,
        }
    }
}

/// Qual cor da coluna se escolhe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Alvo {
    Fundo,
    Texto,
}

#[derive(Debug, Clone, Copy)]
pub enum AcaoColuna {
    Visivel(usize, bool),
    Mover(usize, usize),
    MostrarTodas,
    /// Cor da coluna `usize` (posição em `colunas`); `None` = padrão.
    Cor(usize, Alvo, Option<Rgb>),
    Padrao,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound = "C: Coluna")]
pub struct ConfigColunas<C> {
    pub colunas: Vec<(C, bool)>,
    /// Só as colunas com alguma cor escolhida.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cores: Vec<(C, CorColuna)>,
    /// Colunas criadas pelos usuários, iguais para todos (vêm do servidor); cada uma também
    /// está em `colunas`, onde cada usuário decide a posição e se aparece.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub personalizadas: Vec<ColunaPersonalizada<C>>,
    /// Casas decimais dos números de cada linha pela Un. dela (ex.: ("UN", 0), ("KG", 3)).
    /// Só as unidades configuradas; as outras ficam como sempre (inteiro se redondo, senão 3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub casas: Vec<(String, u8)>,
}

impl<C: Coluna> Default for ConfigColunas<C> {
    fn default() -> Self {
        Self { colunas: C::PADRAO.to_vec(), cores: Vec::new(), personalizadas: Vec::new(), casas: Vec::new() }
    }
}

/// Maior número de casas decimais que se pode escolher para uma Un.
pub const MAX_CASAS: u8 = 6;

/// Un. como chave da configuração de casas: sem espaços nas pontas e em maiúsculas
/// ("kg " e "KG" são a mesma).
pub fn chave_unidade(unidade: &str) -> String {
    unidade.trim().to_uppercase()
}

impl<C: Coluna> ConfigColunas<C> {
    /// A partir do que o servidor guardou (`null` se nunca foi configurada);
    /// se não houver ou for inválido, usa o padrão.
    /// Quem nunca arrumou as colunas recebe só as personalizadas (de todos os usuários), sem `colunas`.
    pub fn do_servidor(salva: serde_json::Value) -> Self {
        use serde_json::json;
        let colunas = match &salva["colunas"] {
            serde_json::Value::Null => serde_json::to_value(C::PADRAO).unwrap_or_default(),
            c => c.clone(),
        };
        // Cores inválidas não fazem perder a ordem, a visibilidade nem as personalizadas.
        let ler = |campos: &[&str]| {
            let mut v = json!({ "colunas": colunas });
            for &c in campos.iter().filter(|c| !salva[**c].is_null()) {
                v[c] = salva[c].clone();
            }
            serde_json::from_value::<Self>(v)
        };
        let cfg = ler(&["cores", "personalizadas", "casas"])
            .or_else(|_| ler(&["cores", "personalizadas"]))
            .or_else(|_| ler(&["personalizadas"]))
            .or_else(|_| ler(&[]))
            .unwrap_or_default();
        cfg.normalizada()
    }

    /// Tira repetições, garante as colunas obrigatórias e acrescenta as colunas que não
    /// existiam quando a configuração foi salva: no fim, com a visibilidade padrão delas.
    /// Personalizadas sem definição saem; definições fora da lista entram no fim, ocultas.
    fn normalizada(mut self) -> Self {
        let mut ids = Vec::new();
        self.personalizadas.retain(|p| {
            let nova = !ids.contains(&p.id);
            ids.push(p.id);
            nova
        });
        let mut vistas = Vec::new();
        self.colunas.retain(|(c, _)| {
            let nova = !vistas.contains(c) && c.id_personalizada().is_none_or(|id| ids.contains(&id));
            vistas.push(*c);
            nova
        });
        for &(c, visivel) in C::PADRAO {
            if !vistas.contains(&c) {
                self.colunas.push((c, visivel));
            }
        }
        for &id in &ids {
            let c = C::personalizada(id);
            if !vistas.contains(&c) {
                self.colunas.push((c, false));
            }
        }
        let colunas = &self.colunas;
        self.cores.retain(|(c, _)| colunas.iter().any(|(x, _)| x == c));
        for (c, v) in self.colunas.iter_mut() {
            if c.obrigatoria() {
                *v = true;
            }
        }
        let mut com_cor = Vec::new();
        self.cores.retain(|(c, cor)| {
            let fica = !cor.padrao() && !com_cor.contains(c);
            com_cor.push(*c);
            fica
        });
        self
    }

    /// A coluna está na lista (visível ou não).
    pub fn tem(&self, c: C) -> bool {
        self.colunas.iter().any(|(x, _)| *x == c)
    }

    /// Nome da coluna, inclusive das personalizadas.
    pub fn rotulo(&self, c: C) -> &str {
        match self.personalizada(c) {
            Some(p) => &p.nome,
            None => c.rotulo(),
        }
    }

    /// Definição da coluna personalizada (`None` para as colunas do programa).
    pub fn personalizada(&self, c: C) -> Option<&ColunaPersonalizada<C>> {
        let id = c.id_personalizada()?;
        self.personalizadas.iter().find(|p| p.id == id)
    }

    /// Por que o nome não serve para uma coluna personalizada (`ignorar` = a que está sendo editada).
    pub fn problema_no_nome(&self, nome: &str, ignorar: Option<u64>) -> Option<String> {
        let nome = nome.trim();
        if nome.is_empty() {
            return Some("Dê um nome para a coluna.".into());
        }
        let igual = |outro: &str| outro.trim().to_lowercase() == nome.to_lowercase();
        let do_programa = C::PADRAO.iter().any(|(c, _)| igual(c.rotulo()));
        let outra = self.personalizadas.iter().any(|p| Some(p.id) != ignorar && igual(&p.nome));
        (do_programa || outra).then(|| format!("Já existe uma coluna chamada \"{nome}\"."))
    }

    /// Cria (`id` = `None`) ou altera uma coluna personalizada e devolve o número dela.
    /// A criada entra visível, logo depois da última coluna visível.
    pub fn salvar_personalizada(&mut self, id: Option<u64>, nome: &str, formula: Vec<Termo<C>>, formato: Formato) -> u64 {
        let nome = nome.trim().to_string();
        if let Some(p) = id.and_then(|id| self.personalizadas.iter_mut().find(|p| p.id == id)) {
            *p = ColunaPersonalizada { id: p.id, nome, formula, formato };
            return p.id;
        }
        // Número que nunca se repete, nem com uma coluna já excluída que ficou num perfil.
        let agora = u64::try_from(chrono::Utc::now().timestamp_millis()).unwrap_or(0);
        let id = self.personalizadas.iter().map(|p| p.id + 1).max().unwrap_or(0).max(agora);
        self.personalizadas.push(ColunaPersonalizada { id, nome, formula, formato });
        let depois = self.colunas.iter().rposition(|(_, v)| *v).map_or(0, |i| i + 1);
        self.colunas.insert(depois, (C::personalizada(id), true));
        id
    }

    pub fn excluir_personalizada(&mut self, id: u64) {
        self.personalizadas.retain(|p| p.id != id);
        let c = C::personalizada(id);
        self.colunas.retain(|(x, _)| *x != c);
        self.cores.retain(|(x, _)| *x != c);
    }

    /// Usa as colunas personalizadas de `atual` (as de todos os usuários, como estão agora):
    /// as criadas depois desta configuração entram ocultas e as excluídas saem. Assim um
    /// perfil antigo não desfaz uma fórmula alterada nem traz de volta uma coluna excluída.
    pub fn com_personalizadas_de(mut self, atual: &Self) -> Self {
        self.personalizadas = atual.personalizadas.clone();
        self.normalizada()
    }

    /// Cores da coluna (padrão se nenhuma foi escolhida).
    pub fn cor_de(&self, c: C) -> CorColuna {
        self.cores.iter().find(|(x, _)| *x == c).map(|(_, cor)| *cor).unwrap_or_default()
    }

    pub fn definir_cor(&mut self, c: C, alvo: Alvo, cor: Option<Rgb>) {
        let mut nova = self.cor_de(c);
        match alvo {
            Alvo::Fundo => nova.fundo = cor,
            Alvo::Texto => nova.texto = cor,
        }
        self.definir_cores(c, nova);
    }

    /// Troca as duas cores da coluna de uma vez (ex.: para desfazer uma edição).
    pub fn definir_cores(&mut self, c: C, cor: CorColuna) {
        self.cores.retain(|(x, _)| *x != c);
        if !cor.padrao() {
            self.cores.push((c, cor));
        }
    }

    /// Aplica a mudança (quem chama envia a nova configuração ao servidor).
    pub fn aplicar(&mut self, acao: AcaoColuna) {
        match acao {
            AcaoColuna::Visivel(i, v) => self.definir_visivel(i, v),
            AcaoColuna::Mover(i, destino) => self.mover(i, destino),
            AcaoColuna::MostrarTodas => self.mostrar_todas(),
            AcaoColuna::Cor(i, alvo, cor) => {
                if let Some(&(c, _)) = self.colunas.get(i) {
                    self.definir_cor(c, alvo, cor);
                }
            }
            // Volta a ordem e a visibilidade; as cores ficam (cada uma tem o seu "Padrão").
            // As personalizadas também ficam, ocultas.
            // As casas por Un. também ficam: têm a subtela delas.
            AcaoColuna::Padrao => {
                *self = Self {
                    cores: std::mem::take(&mut self.cores),
                    personalizadas: std::mem::take(&mut self.personalizadas),
                    casas: std::mem::take(&mut self.casas),
                    ..Self::default()
                }
                .normalizada()
            }
        }
    }

    /// Casas decimais escolhidas para a Un.; `None` = como sempre.
    pub fn casas_de(&self, unidade: &str) -> Option<u8> {
        let chave = chave_unidade(unidade);
        self.casas.iter().find(|(u, _)| *u == chave).map(|(_, n)| *n)
    }

    pub fn definir_casas(&mut self, unidade: &str, casas: Option<u8>) {
        let chave = chave_unidade(unidade);
        self.casas.retain(|(u, _)| *u != chave);
        if let Some(n) = casas {
            self.casas.push((chave, n.min(MAX_CASAS)));
            self.casas.sort();
        }
    }

    pub fn visiveis(&self) -> impl Iterator<Item = C> + '_ {
        self.colunas.iter().filter(|(_, v)| *v).map(|(c, _)| *c)
    }

    pub fn definir_visivel(&mut self, i: usize, visivel: bool) {
        if let Some((c, v)) = self.colunas.get_mut(i) {
            *v = visivel || c.obrigatoria();
        }
    }

    /// Move a coluna `i` para a posição `destino` (limitada aos extremos).
    pub fn mover(&mut self, i: usize, destino: usize) {
        if i < self.colunas.len() {
            let destino = destino.min(self.colunas.len() - 1);
            let item = self.colunas.remove(i);
            self.colunas.insert(destino, item);
        }
    }

    pub fn mostrar_todas(&mut self) {
        for (_, v) in self.colunas.iter_mut() {
            *v = true;
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn mover_e_ocultar() {
        let mut c = ConfigColunas::<ColunaNec>::default();
        c.mover(0, 3);
        assert_eq!(c.colunas[3].0, ColunaNec::Material);
        c.mover(3, 99);
        assert_eq!(c.colunas.last().unwrap().0, ColunaNec::Material);
        let ultima = c.colunas.len() - 1;
        c.definir_visivel(ultima, false);
        assert!(c.colunas[ultima].1, "Material não pode ser ocultada");
        c.definir_visivel(0, false);
        assert!(!c.colunas[0].1);
    }

    #[test]
    fn descricao_do_produto_nao_pode_ser_ocultada() {
        let mut c = ConfigColunas::<ColunaProd>::default();
        let i = c.colunas.iter().position(|(c, _)| *c == ColunaProd::Descricao).unwrap();
        c.definir_visivel(i, false);
        assert!(c.colunas[i].1);
    }

    #[test]
    fn colunas_novas_entram_no_fim_com_a_visibilidade_padrao() {
        let salvo = ConfigColunas {
            colunas: vec![(ColunaNec::Tags, true), (ColunaNec::Material, true), (ColunaNec::Saldo, false)],
            ..ConfigColunas::default()
        };
        let c = salvo.normalizada();

        // A escolha salva é mantida.
        assert_eq!(c.colunas[..3], [(ColunaNec::Tags, true), (ColunaNec::Material, true), (ColunaNec::Saldo, false)]);
        let visivel = |alvo| c.colunas.iter().find(|(x, _)| *x == alvo).unwrap().1;
        assert!(visivel(ColunaNec::SaldoAposOpsESimulacao), "padrão visível");
        assert!(!visivel(ColunaNec::ListaOps), "padrão oculta");
        assert_eq!(c.colunas.len(), ColunaNec::PADRAO.len());
    }

    #[test]
    fn formato_guardado_no_servidor_nao_mudou() {
        let salvo = serde_json::json!({"colunas": [["Material", true], ["Tags", false]]});
        let c: ConfigColunas<ColunaNec> = serde_json::from_value(salvo.clone()).unwrap();
        assert_eq!(c.colunas, [(ColunaNec::Material, true), (ColunaNec::Tags, false)]);
        assert_eq!(serde_json::to_value(&c).unwrap(), salvo);
    }

    #[test]
    fn cores_por_coluna() {
        let mut c = ConfigColunas::<ColunaProd>::default();
        let i = c.colunas.iter().position(|(c, _)| *c == ColunaProd::Estoque).unwrap();
        c.aplicar(AcaoColuna::Cor(i, Alvo::Fundo, Some(Rgb(255, 238, 170))));
        c.aplicar(AcaoColuna::Cor(i, Alvo::Texto, Some(Rgb(0, 0, 128))));
        let salvo = serde_json::to_value(&c).unwrap();
        assert_eq!(salvo["cores"], serde_json::json!([["Estoque", {"fundo": "#FFEEAA", "texto": "#000080"}]]));
        let lida = ConfigColunas::<ColunaProd>::do_servidor(salvo);
        assert_eq!(lida.cor_de(ColunaProd::Estoque).fundo, Some(Rgb(255, 238, 170)));

        // "Restaurar padrão" não apaga as cores; "Padrão" de cada cor, sim.
        c.aplicar(AcaoColuna::Padrao);
        assert!(!c.cor_de(ColunaProd::Estoque).padrao());
        let i = c.colunas.iter().position(|(c, _)| *c == ColunaProd::Estoque).unwrap();
        c.aplicar(AcaoColuna::Cor(i, Alvo::Fundo, None));
        c.aplicar(AcaoColuna::Cor(i, Alvo::Texto, None));
        assert!(c.cores.is_empty());
        assert!(serde_json::to_value(&c).unwrap().get("cores").is_none());
    }

    #[test]
    fn cor_invalida_nao_perde_a_ordem() {
        let salvo = serde_json::json!({"colunas": [["Tags", true]], "cores": [["Tags", {"fundo": "azul"}]]});
        let c = ConfigColunas::<ColunaProd>::do_servidor(salvo);
        assert_eq!(c.colunas[0], (ColunaProd::Tags, true));
        assert!(c.cores.is_empty());
        assert_eq!(Rgb::do_hex("#0a0B0c"), Some(Rgb(10, 11, 12)));
        assert_eq!(Rgb::do_hex("#12345"), None);
    }

    #[test]
    fn descreve_mudanca_de_cor() {
        let antes = serde_json::json!({"colunas": [["Tags", true]]});
        let depois = serde_json::json!({"colunas": [["Tags", true]], "cores": [["Tags", {"fundo": "#FFEEAA"}]]});
        assert_eq!(descrever_mudanca("produtos", &antes, &depois), "Colunas de Produtos: mudou as cores de Tags");
    }

    #[test]
    fn sem_configuracao_no_servidor_usa_o_padrao() {
        assert_eq!(ConfigColunas::<ColunaProd>::do_servidor(serde_json::Value::Null), ConfigColunas::default());
        let invalida = serde_json::json!({"colunas": [["NaoExiste", true]]});
        assert_eq!(ConfigColunas::<ColunaProd>::do_servidor(invalida), ConfigColunas::default());
    }

    fn estoque_menos_vendas() -> Vec<Termo<ColunaProd>> {
        use crate::formula::Operador;
        vec![Termo::Coluna(ColunaProd::Estoque), Termo::Operador(Operador::Subtracao), Termo::Coluna(ColunaProd::Vendas)]
    }

    #[test]
    fn criar_alterar_e_excluir_coluna_personalizada() {
        let mut c = ConfigColunas::<ColunaProd>::default();
        let id = c.salvar_personalizada(None, "  Necessidade ", estoque_menos_vendas(), Formato::Quantidade);
        let col = ColunaProd::Personalizada(id);
        assert_eq!(c.rotulo(col), "Necessidade");
        // Entra visível, logo depois da última visível (todas são, então no fim).
        assert_eq!(c.colunas.last(), Some(&(col, true)));

        // Vai e volta do servidor igual.
        let salvo = serde_json::to_value(&c).unwrap();
        assert_eq!(salvo["personalizadas"][0]["nome"], "Necessidade");
        assert_eq!(ConfigColunas::<ColunaProd>::do_servidor(salvo), c);

        assert_eq!(c.salvar_personalizada(Some(id), "Disponível", estoque_menos_vendas(), Formato::Decimal), id);
        assert_eq!(c.rotulo(col), "Disponível");
        assert_eq!(c.personalizadas.len(), 1);

        let i = c.colunas.iter().position(|(x, _)| *x == col).unwrap();
        c.aplicar(AcaoColuna::Cor(i, Alvo::Fundo, Some(Rgb(1, 2, 3))));
        c.excluir_personalizada(id);
        assert!(!c.tem(col));
        assert!(c.cores.is_empty() && c.personalizadas.is_empty());
        assert_eq!(c, ConfigColunas::default());
    }

    #[test]
    fn nome_da_coluna_personalizada() {
        let mut c = ConfigColunas::<ColunaProd>::default();
        let id = c.salvar_personalizada(None, "Necessidade", estoque_menos_vendas(), Formato::Quantidade);
        assert!(c.problema_no_nome("  ", None).is_some());
        assert!(c.problema_no_nome("estoque", None).is_some(), "nome de coluna do programa");
        assert!(c.problema_no_nome("NECESSIDADE", None).is_some(), "outra personalizada");
        assert_eq!(c.problema_no_nome("Necessidade", Some(id)), None, "a própria, sendo editada");
        assert_eq!(c.problema_no_nome("Sobra", None), None);
    }

    #[test]
    fn personalizada_sem_definicao_sai_e_definicao_sem_lugar_entra_oculta() {
        let salvo = serde_json::json!({
            "colunas": [["Descricao", true], [{"Personalizada": 7}, true], [{"Personalizada": 8}, true]],
            "personalizadas": [{"id": 8, "nome": "Oito", "formula": [{"Coluna": "Estoque"}]},
                               {"id": 9, "nome": "Nove", "formula": [{"Coluna": "Vendas"}]}],
        });
        let c = ConfigColunas::<ColunaProd>::do_servidor(salvo);
        assert!(!c.tem(ColunaProd::Personalizada(7)));
        assert_eq!(c.colunas[1], (ColunaProd::Personalizada(8), true));
        assert_eq!(c.colunas.last(), Some(&(ColunaProd::Personalizada(9), false)));
        assert_eq!(c.personalizadas[0].formato, Formato::Quantidade, "formato padrão");
    }

    #[test]
    fn perfil_antigo_usa_as_formulas_atuais() {
        let mut atual = ConfigColunas::<ColunaProd>::default();
        let id = atual.salvar_personalizada(None, "Necessidade", estoque_menos_vendas(), Formato::Quantidade);
        let perfil = atual.clone();
        atual.salvar_personalizada(Some(id), "Necessidade", vec![Termo::Coluna(ColunaProd::Estoque)], Formato::Moeda);
        let nova = atual.salvar_personalizada(None, "Nova", estoque_menos_vendas(), Formato::Quantidade);

        let c = perfil.clone().com_personalizadas_de(&atual);
        assert_eq!(c.personalizada(ColunaProd::Personalizada(id)).unwrap().formato, Formato::Moeda);
        assert_eq!(c.colunas.last(), Some(&(ColunaProd::Personalizada(nova), false)));
        // "Restaurar padrão" também não apaga as personalizadas.
        let mut p = c.clone();
        p.aplicar(AcaoColuna::Padrao);
        assert_eq!(p.personalizadas.len(), 2);
        assert!(p.tem(ColunaProd::Personalizada(nova)));
        // Excluída por alguém depois do perfil: some também do perfil.
        atual.excluir_personalizada(id);
        let c = perfil.com_personalizadas_de(&atual);
        assert!(!c.tem(ColunaProd::Personalizada(id)) && c.personalizada(ColunaProd::Personalizada(id)).is_none());
    }

    #[test]
    fn personalizadas_de_outro_usuario_chegam_ocultas() {
        let def = serde_json::json!([{"id": 5, "nome": "Necessidade", "formula": [{"Coluna": "Estoque"}], "formato": "Quantidade"}]);
        // Quem nunca arrumou as colunas: padrão + a personalizada, oculta.
        let c = ConfigColunas::<ColunaProd>::do_servidor(serde_json::json!({ "personalizadas": def }));
        assert_eq!(c.colunas.len(), ColunaProd::PADRAO.len() + 1);
        assert_eq!(c.colunas.last(), Some(&(ColunaProd::Personalizada(5), false)));
        assert_eq!(c.rotulo(ColunaProd::Personalizada(5)), "Necessidade");
        // Quem já arrumou: a disposição fica e a nova entra no fim, oculta; cor inválida não a perde.
        let salvo = serde_json::json!({"colunas": [["Estoque", true]], "cores": "x", "personalizadas": def});
        let c = ConfigColunas::<ColunaProd>::do_servidor(salvo);
        assert_eq!(c.colunas[0], (ColunaProd::Estoque, true));
        assert!(c.tem(ColunaProd::Personalizada(5)) && c.visiveis().all(|x| x != ColunaProd::Personalizada(5)));
    }

    #[test]
    fn descreve_colunas_personalizadas() {
        let antes = ConfigColunas::<ColunaProd>::default();
        let mut depois = antes.clone();
        let id = depois.salvar_personalizada(None, "Necessidade", estoque_menos_vendas(), Formato::Quantidade);
        let v = |c: &ConfigColunas<ColunaProd>| serde_json::to_value(c).unwrap();
        assert_eq!(descrever_mudanca("produtos", &v(&antes), &v(&depois)), "Colunas de Produtos: criou a coluna Necessidade = Estoque − Vendas");
        let mut renomeada = depois.clone();
        renomeada.salvar_personalizada(Some(id), "Sobra", estoque_menos_vendas(), Formato::Quantidade);
        assert_eq!(descrever_mudanca("produtos", &v(&depois), &v(&renomeada)), "Colunas de Produtos: renomeou a coluna Necessidade para Sobra");
        assert_eq!(descrever_mudanca("produtos", &v(&depois), &v(&antes)), "Colunas de Produtos: excluiu a coluna Necessidade");
    }

    #[test]
    fn so_colunas_com_numero_entram_na_formula() {
        assert!(ColunaProd::numericas().contains(&ColunaProd::Vendas));
        assert!(!ColunaProd::numericas().contains(&ColunaProd::Descricao));
        assert!(ColunaNec::numericas().contains(&ColunaNec::Saldo));
        assert!(!ColunaNec::numericas().iter().any(|c| c.id_personalizada().is_some()));
    }

    #[test]
    fn casas_por_unidade_gravam_voltam_e_aparecem_no_historico() {
        let antes = ConfigColunas::<ColunaProd>::default();
        let mut c = antes.clone();
        c.definir_casas("un", Some(0));
        c.definir_casas(" KG ", Some(3));
        assert_eq!((c.casas_de("UN"), c.casas_de("kg"), c.casas_de("PC")), (Some(0), Some(3), None));
        c.definir_casas("KG", Some(99));
        assert_eq!(c.casas_de("KG"), Some(MAX_CASAS));

        let salvo = serde_json::to_value(&c).unwrap();
        assert_eq!(ConfigColunas::<ColunaProd>::do_servidor(salvo.clone()).casas, c.casas);
        // "Restaurar padrão" não apaga as casas.
        let mut p = c.clone();
        p.aplicar(AcaoColuna::Padrao);
        assert_eq!(p.casas, c.casas);

        c.definir_casas("KG", None);
        assert_eq!(c.casas_de("KG"), None);
        let v = |c: &ConfigColunas<ColunaProd>| serde_json::to_value(c).unwrap();
        assert_eq!(descrever_mudanca("produtos", &v(&antes), &v(&c)), "Colunas de Produtos: mudou as casas decimais de UN → 0 casas");
    }
}
