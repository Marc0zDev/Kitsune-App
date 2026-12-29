//! Leitor de skins no formato `.ini` do Rainmeter (um subconjunto dele).
//!
//! Não executa ações, bangs, scripts nem plugins: uma skin só lê dados e desenha.

use crate::{
    config::{Look, SkinSettings},
    formula::{self, Expr},
};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
};

/// RGBA, cada canal de 0 a 255.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub [u8; 4]);

#[derive(Debug, Default)]
pub struct Metadata {
    pub name: Option<String>,
    pub author: Option<String>,
    pub information: Option<String>,
}

#[derive(Debug)]
pub struct Skin {
    pub metadata: Metadata,
    pub update_ms: u64,
    pub background: Option<Color>,
    pub measures: Vec<Measure>,
    pub meters: Vec<Meter>,
    /// Sombra nos textos, para continuarem legíveis sem o fundo.
    pub shadow: bool,
    /// O que a pessoa pode personalizar, na ordem do arquivo.
    pub variables: Vec<Variable>,
    /// Recursos do Rainmeter usados pela skin e não suportados aqui.
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VariableKind {
    Color,
    Font,
    Number,
    Text,
}

#[derive(Clone, Debug)]
pub struct Variable {
    /// Em minúsculas, como em `SkinSettings::variables`.
    pub key: String,
    /// Como está escrito no arquivo.
    pub label: String,
    /// Valor do arquivo, sem a personalização.
    pub value: String,
    pub kind: VariableKind,
}

#[derive(Debug)]
pub struct Measure {
    /// Em minúsculas.
    pub name: String,
    pub kind: MeasureKind,
    pub invert: bool,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub substitute: Vec<(String, String)>,
}

#[derive(Debug)]
pub enum MeasureKind {
    Time { format: String },
    Cpu,
    PhysicalMemory { total: bool },
    SwapMemory { total: bool },
    Disk { drive: String, total: bool },
    NetIn,
    NetOut,
    Uptime,
    Calc(Expr),
    Text(String),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Coord {
    Absolute(f32),
    /// `10r`: a partir do início do meter anterior.
    FromStart(f32),
    /// `10R`: a partir do fim do meter anterior.
    FromEnd(f32),
}

#[derive(Debug)]
pub struct Meter {
    /// Em minúsculas.
    pub name: String,
    /// Os invisíveis continuam ocupando lugar, porque outros podem se posicionar por eles.
    pub visible: bool,
    pub kind: MeterKind,
    pub x: Coord,
    pub y: Coord,
    pub w: Option<f32>,
    pub h: Option<f32>,
    pub background: Option<Color>,
    /// Índices em `Skin::measures`.
    pub measures: Vec<usize>,
}

#[derive(Debug)]
pub enum MeterKind {
    Text(TextMeter),
    Bar {
        color: Color,
        horizontal: bool,
    },
    Image {
        path: Option<PathBuf>,
        preserve_aspect: bool,
        alpha: u8,
    },
    Roundline(Roundline),
    Shape(Vec<Shape>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    AsIs,
    Upper,
    Lower,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextEffect {
    Shadow(Color),
    Border(Color),
}

#[derive(Debug)]
pub struct TextMeter {
    /// `None` mostra o valor da primeira measure.
    pub template: Option<String>,
    pub font: String,
    /// Em pontos.
    pub size: f32,
    pub color: Color,
    pub bold: bool,
    pub italic: bool,
    pub case: Case,
    pub align_x: Align,
    pub align_y: Align,
    /// Espaço a mais entre as letras.
    pub spacing: f32,
    /// Radianos, em sentido horário.
    pub angle: f32,
    pub effect: Option<TextEffect>,
    pub percentual: bool,
    pub auto_scale: bool,
    pub decimals: usize,
}

#[derive(Debug)]
pub struct Roundline {
    pub color: Color,
    /// Radianos, em sentido horário a partir da direita.
    pub start: f32,
    pub sweep: f32,
    pub inner: f32,
    pub outer: f32,
    /// Anel preenchido; senão, um ponteiro.
    pub solid: bool,
    pub width: f32,
}

#[derive(Debug)]
pub struct Shape {
    pub visible: bool,
    pub geometry: Geometry,
    pub fill: Color,
    pub stroke: Color,
    pub stroke_width: f32,
}

#[derive(Debug, PartialEq)]
pub enum Geometry {
    Rectangle {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
    },
    Ellipse {
        x: f32,
        y: f32,
        rx: f32,
        ry: f32,
    },
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
    },
}

impl TextMeter {
    /// Texto final; `values` traz (número, texto pronto, fração de 0 a 1) de cada measure.
    pub fn render(&self, values: &[(f64, Option<&str>, f64)]) -> String {
        let show = |&(number, text, fraction): &(f64, Option<&str>, f64)| match text {
            Some(text) => text.to_owned(),
            None if self.percentual => format!("{:.*}", self.decimals, fraction * 100.0),
            None if self.auto_scale => auto_scale(number, self.decimals),
            None => format!("{number:.*}", self.decimals),
        };
        let text = match &self.template {
            None => values.first().map(show).unwrap_or_default(),
            Some(template) => {
                let mut text = template.clone();
                // Do maior para o menor: %1 não pode engolir o começo de %10.
                for (i, value) in values.iter().enumerate().rev() {
                    text = text.replace(&format!("%{}", i + 1), &show(value));
                }
                text
            }
        };
        match self.case {
            Case::AsIs => text,
            Case::Upper => text.to_uppercase(),
            Case::Lower => text.to_lowercase(),
        }
    }
}

fn auto_scale(mut value: f64, decimals: usize) -> String {
    let mut unit = "";
    for next in ["k", "M", "G", "T"] {
        if value.abs() < 1024.0 {
            break;
        }
        value /= 1024.0;
        unit = next;
    }
    format!("{value:.decimals$} {unit}")
}

impl Skin {
    /// Com a personalização aplicada.
    pub fn load(path: &Path, settings: &SkinSettings) -> io::Result<Self> {
        let folder = path.parent().unwrap_or(Path::new(""));
        let mut ini = Ini::parse(&read_text(path)?);
        let mut vars = Variables::new(folder);
        ini.include(folder, &mut vars, 0);
        vars.add(&ini);
        for (key, value) in &settings.variables {
            vars.0.insert(key.clone(), value.clone());
        }
        let mut skin = Self::build(&ini, &vars, folder);
        skin.apply_look(settings.look);
        Ok(skin)
    }

    fn build(ini: &Ini, vars: &Variables, folder: &Path) -> Self {
        let mut warnings = Vec::new();
        let read = |name: &'static str| Section { ini, vars, name };
        let general = read("rainmeter");
        let meta = read("metadata");

        let mut measures: Vec<Measure> = Vec::new();
        for (name, _) in &ini.sections {
            let section = Section { ini, vars, name };
            let Some(kind) = section.get("measure") else {
                continue;
            };
            // Mesmo sem suporte ela entra na lista, vazia, para os meters não apontarem errado.
            let kind = measure_kind(&kind, &section).unwrap_or_else(|| {
                warnings.push(format!("[{name}] Measure={kind}"));
                MeasureKind::Text(String::new())
            });
            measures.push(Measure {
                name: name.clone(),
                kind,
                invert: section.flag("invertmeasure"),
                min: section.number("minvalue").map(f64::from),
                max: section.number("maxvalue").map(f64::from),
                substitute: section
                    .get("substitute")
                    .map_or(Vec::new(), |s| parse_substitute(&s)),
            });
        }

        let mut meters = Vec::new();
        for (name, _) in &ini.sections {
            let section = Section { ini, vars, name };
            let Some(kind) = section.get("meter") else {
                continue;
            };
            if section.flag("hidden") {
                continue;
            }
            let Some(kind) = meter_kind(&kind, &section, folder) else {
                warnings.push(format!("[{name}] Meter={kind}"));
                continue;
            };
            let bound = (1..).map_while(|i| {
                section.get(&if i == 1 {
                    "measurename".into()
                } else {
                    format!("measurename{i}")
                })
            });
            let bound = bound
                .filter_map(|m| {
                    measures
                        .iter()
                        .position(|known| known.name == m.to_lowercase())
                })
                .collect();
            meters.push(Meter {
                name: name.clone(),
                visible: true,
                kind,
                x: section.coord("x"),
                y: section.coord("y"),
                w: section.number("w"),
                h: section.number("h"),
                background: section.color("solidcolor"),
                measures: bound,
            });
        }

        Self {
            metadata: Metadata {
                name: meta.get("name"),
                author: meta.get("author"),
                information: meta.get("information"),
            },
            // -1 significa "atualizar só uma vez"; uma vez por minuto dá no mesmo na prática.
            update_ms: match general.number("update") {
                Some(ms) if ms > 0.0 => (ms as u64).max(100),
                Some(_) => 60_000,
                None => 1000,
            },
            background: general.color("solidcolor"),
            measures,
            meters,
            shadow: false,
            variables: customizable(ini),
            warnings,
        }
    }

    fn apply_look(&mut self, look: Look) {
        if look == Look::Full {
            return;
        }
        self.shadow = true;
        self.background = None;
        for (i, meter) in self.meters.iter_mut().enumerate() {
            if look == Look::NumbersOnly {
                meter.background = None;
                meter.visible =
                    matches!(meter.kind, MeterKind::Text(_)) && !meter.measures.is_empty();
            } else if i == 0 || is_background_name(&meter.name) {
                hide_panel(meter);
            }
        }
    }
}

fn is_background_name(name: &str) -> bool {
    ["background", "fundo", "panel", "painel", "backdrop"]
        .iter()
        .any(|word| name.contains(word))
        || name == "bg"
        || name.ends_with("bg")
}

/// Esconde o painel de um meter de fundo, mas não os enfeites que vêm junto com ele.
fn hide_panel(meter: &mut Meter) {
    let named = is_background_name(&meter.name);
    match &mut meter.kind {
        MeterKind::Shape(shapes) => {
            let area = |s: &Shape| match s.geometry {
                Geometry::Rectangle { w, h, .. } => w * h,
                _ => 0.0,
            };
            let largest = shapes.iter().map(area).fold(0.0, f32::max);
            for shape in shapes {
                // Molduras e camadas do painel têm quase o mesmo tamanho dele.
                if largest > 0.0 && area(shape) >= largest * 0.7 {
                    shape.visible = false;
                }
            }
        }
        MeterKind::Image { path, .. } if named || path.is_none() => meter.visible = false,
        _ if named => meter.background = None,
        _ => {}
    }
}

/// Variáveis simples; as que são fórmulas ou citam outras ficam de fora.
fn customizable(ini: &Ini) -> Vec<Variable> {
    let keys = ini
        .sections
        .iter()
        .find(|(name, _)| name == "variables")
        .map(|(_, keys)| keys);
    keys.into_iter()
        .flatten()
        .filter(|(key, value)| {
            !key.starts_with('@') && !value.contains('#') && !value.starts_with('(')
        })
        .map(|(key, value)| Variable {
            key: key.clone(),
            label: ini.labels.get(key).unwrap_or(key).replace('_', " "),
            value: value.clone(),
            kind: variable_kind(key, value),
        })
        .collect()
}

fn variable_kind(key: &str, value: &str) -> VariableKind {
    let has = |words: &[&str]| words.iter().any(|word| key.contains(word));
    if has(&["font", "fonte"]) && parse_number(value).is_none() {
        VariableKind::Font
    } else if parse_color(value).is_some()
        && (value.contains(',') || has(&["color", "colour", "cor"]))
    {
        VariableKind::Color
    } else if parse_number(value).is_some() {
        VariableKind::Number
    } else {
        VariableKind::Text
    }
}

fn measure_kind(kind: &str, s: &Section) -> Option<MeasureKind> {
    let total = s.flag("total");
    Some(match kind.to_lowercase().as_str() {
        "time" => MeasureKind::Time {
            format: s.get("format").unwrap_or("%H:%M:%S".into()),
        },
        "cpu" => MeasureKind::Cpu,
        "physicalmemory" => MeasureKind::PhysicalMemory { total },
        "swapmemory" | "memory" => MeasureKind::SwapMemory { total },
        "freediskspace" => MeasureKind::Disk {
            drive: s.get("drive").unwrap_or("C:".into()),
            total,
        },
        "netin" => MeasureKind::NetIn,
        "netout" => MeasureKind::NetOut,
        "uptime" => MeasureKind::Uptime,
        "calc" => MeasureKind::Calc(formula::parse(&s.get("formula")?)?),
        "string" => MeasureKind::Text(s.get("string").unwrap_or_default()),
        _ => return None,
    })
}

fn meter_kind(kind: &str, s: &Section, folder: &Path) -> Option<MeterKind> {
    const BLACK: Color = Color([0, 0, 0, 255]);
    Some(match kind.to_lowercase().as_str() {
        "string" => {
            let effect_color = s.color("fonteffectcolor").unwrap_or(BLACK);
            let style = s.get("stringstyle").unwrap_or_default().to_lowercase();
            let (align_x, align_y) = parse_align(&s.get("stringalign").unwrap_or_default());
            let text = s.get("text");
            let (prefix, postfix) = (s.get("prefix"), s.get("postfix"));
            let template = if prefix.is_some() || postfix.is_some() {
                let middle = text.unwrap_or("%1".into());
                Some(prefix.unwrap_or_default() + &middle + &postfix.unwrap_or_default())
            } else {
                text
            };
            MeterKind::Text(TextMeter {
                template,
                font: s.get("fontface").unwrap_or("Arial".into()),
                size: s.number("fontsize").unwrap_or(10.0).clamp(1.0, 1000.0),
                color: s.color("fontcolor").unwrap_or(BLACK),
                bold: style.contains("bold"),
                italic: style.contains("italic"),
                case: match s
                    .get("stringcase")
                    .unwrap_or_default()
                    .to_lowercase()
                    .as_str()
                {
                    "upper" => Case::Upper,
                    "lower" => Case::Lower,
                    _ => Case::AsIs,
                },
                align_x,
                align_y,
                spacing: character_spacing(&s.get("inlinesetting").unwrap_or_default()),
                angle: s.number("angle").unwrap_or(0.0),
                effect: match s
                    .get("stringeffect")
                    .unwrap_or_default()
                    .to_lowercase()
                    .as_str()
                {
                    "shadow" => Some(TextEffect::Shadow(effect_color)),
                    "border" => Some(TextEffect::Border(effect_color)),
                    _ => None,
                },
                percentual: s.flag("percentual"),
                auto_scale: s.get("autoscale").is_some_and(|v| v.trim() != "0"),
                decimals: s.number("numofdecimals").unwrap_or(0.0).clamp(0.0, 10.0) as usize,
            })
        }
        "bar" => MeterKind::Bar {
            color: s.color("barcolor").unwrap_or(Color([0, 128, 0, 255])),
            horizontal: s
                .get("barorientation")
                .is_some_and(|o| o.trim().eq_ignore_ascii_case("horizontal")),
        },
        "image" => MeterKind::Image {
            path: s.get("imagename").filter(|n| !n.is_empty()).map(|name| {
                folder
                    .join(s.get("imagepath").unwrap_or_default())
                    .join(name)
            }),
            preserve_aspect: s.flag("preserveaspectratio"),
            alpha: s.number("imagealpha").unwrap_or(255.0).clamp(0.0, 255.0) as u8,
        },
        "roundline" => MeterKind::Roundline(Roundline {
            color: s.color("linecolor").unwrap_or(BLACK),
            start: s.number("startangle").unwrap_or(0.0),
            sweep: s.number("rotationangle").unwrap_or(std::f32::consts::TAU),
            inner: s.number("linestart").unwrap_or(0.0),
            outer: s.number("linelength").unwrap_or(20.0),
            solid: s.flag("solid"),
            width: s.number("linewidth").unwrap_or(1.0),
        }),
        "shape" => {
            let shapes = (1..).map_while(|i| {
                s.get(&if i == 1 {
                    "shape".into()
                } else {
                    format!("shape{i}")
                })
            });
            MeterKind::Shape(shapes.filter_map(|text| parse_shape(&text)).collect())
        }
        _ => return None,
    })
}

fn parse_shape(text: &str) -> Option<Shape> {
    let mut parts = text.split('|').map(str::trim);
    let (kind, numbers) = parts.next()?.split_once(char::is_whitespace)?;
    let n: Vec<f32> = split_arguments(numbers)
        .iter()
        .filter_map(|a| parse_number(a))
        .collect();
    let at = |i: usize| n.get(i).copied();
    let geometry = match kind.to_lowercase().as_str() {
        "rectangle" => Geometry::Rectangle {
            x: at(0)?,
            y: at(1)?,
            w: at(2)?,
            h: at(3)?,
            radius: at(4).unwrap_or(0.0),
        },
        "ellipse" => Geometry::Ellipse {
            x: at(0)?,
            y: at(1)?,
            rx: at(2)?,
            ry: at(3).or(at(2))?,
        },
        "line" => Geometry::Line {
            x1: at(0)?,
            y1: at(1)?,
            x2: at(2)?,
            y2: at(3)?,
        },
        _ => return None,
    };
    let mut shape = Shape {
        visible: true,
        geometry,
        fill: Color([255, 255, 255, 255]),
        stroke: Color([0, 0, 0, 255]),
        stroke_width: 1.0,
    };
    for part in parts {
        let lower = part.to_lowercase();
        if let Some(color) = lower.strip_prefix("fill color") {
            shape.fill = parse_color(color)?;
        } else if let Some(color) = lower.strip_prefix("stroke color") {
            shape.stroke = parse_color(color)?;
        } else if let Some(width) = lower.strip_prefix("strokewidth") {
            shape.stroke_width = parse_number(width)?;
        }
    }
    Some(shape)
}

/// Separa por vírgulas, sem quebrar as que estão dentro de fórmulas.
fn split_arguments(text: &str) -> Vec<&str> {
    let mut depth = 0;
    text.split(|c| {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        c == ',' && depth == 0
    })
    .collect()
}

/// Número simples ou fórmula entre parênteses.
fn parse_number(text: &str) -> Option<f32> {
    let text = text.trim();
    let value = if text.starts_with('(') {
        formula::parse(text)?.eval(&|_| 0.0) as f32
    } else {
        text.parse().ok()?
    };
    value.is_finite().then_some(value)
}

/// `R,G,B[,A]` ou `RRGGBB[AA]`.
/// `CharacterSpacing | antes | depois`; soma os dois lados.
fn character_spacing(setting: &str) -> f32 {
    let mut parts = setting.split('|').map(str::trim);
    if !parts
        .next()
        .is_some_and(|name| name.eq_ignore_ascii_case("CharacterSpacing"))
    {
        return 0.0;
    }
    parts.take(2).filter_map(parse_number).sum()
}

pub fn parse_color(text: &str) -> Option<Color> {
    let text = text.trim();
    let mut color = [0, 0, 0, 255];
    if text.contains(',') {
        let parts: Vec<_> = split_arguments(text);
        if !(3..=4).contains(&parts.len()) {
            return None;
        }
        for (channel, part) in color.iter_mut().zip(parts) {
            *channel = parse_number(part)?.clamp(0.0, 255.0) as u8;
        }
    } else {
        if !matches!(text.len(), 6 | 8) || !text.is_ascii() {
            return None;
        }
        for (i, channel) in color.iter_mut().enumerate().take(text.len() / 2) {
            *channel = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok()?;
        }
    }
    Some(Color(color))
}

fn parse_align(text: &str) -> (Align, Align) {
    let text = text.trim().to_lowercase();
    let x = if text.starts_with("right") {
        Align::End
    } else if text.starts_with("center") {
        Align::Center
    } else {
        Align::Start
    };
    let y = if text.ends_with("bottom") {
        Align::End
    } else if matches!(text.as_str(), "leftcenter" | "rightcenter" | "centercenter") {
        Align::Center
    } else {
        Align::Start
    };
    (x, y)
}

/// `"de":"para","de2":"para2"`.
fn parse_substitute(text: &str) -> Vec<(String, String)> {
    let quoted: Vec<&str> = text.split('"').skip(1).step_by(2).collect();
    quoted
        .as_chunks::<2>()
        .0
        .iter()
        .filter(|pair| !pair[0].is_empty())
        .map(|pair| (pair[0].into(), pair[1].into()))
        .collect()
}

/// UTF-16 (o padrão do Rainmeter), UTF-8 ou, em último caso, ANSI.
pub(crate) fn read_text(path: &Path) -> io::Result<String> {
    let bytes = fs::read(path)?;
    Ok(match bytes.as_slice() {
        [0xFF, 0xFE, rest @ ..] => {
            let units: Vec<u16> = rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        }
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => match String::from_utf8(bytes) {
            Ok(text) => text,
            Err(e) => e.into_bytes().into_iter().map(char::from).collect(),
        },
    })
}

/// Seções e chaves em minúsculas, na ordem do arquivo.
#[derive(Default)]
struct Ini {
    sections: Vec<(String, Vec<(String, String)>)>,
    /// Grafia original de cada chave.
    labels: HashMap<String, String>,
}

impl Ini {
    fn parse(text: &str) -> Self {
        let mut ini = Self::default();
        let mut current = None;
        for line in text.lines().map(str::trim) {
            if line.starts_with(';') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                current = Some(ini.section_index(&name.trim().to_lowercase()));
            } else if let (Some(i), Some((key, value))) = (current, line.split_once('=')) {
                let value = value.trim();
                let value = value
                    .strip_prefix('"')
                    // Só tira as aspas externas; `"a":"b"` precisa continuar inteiro.
                    .and_then(|v| v.strip_suffix('"'))
                    .filter(|v| !v.contains('"'))
                    .unwrap_or(value);
                let key = key.trim();
                ini.labels
                    .entry(key.to_lowercase())
                    .or_insert_with(|| key.into());
                ini.set(i, key.to_lowercase(), value.into(), false);
            }
        }
        ini
    }

    fn section_index(&mut self, name: &str) -> usize {
        self.sections
            .iter()
            .position(|(n, _)| n == name)
            .unwrap_or_else(|| {
                self.sections.push((name.into(), Vec::new()));
                self.sections.len() - 1
            })
    }

    fn set(&mut self, section: usize, key: String, value: String, replace: bool) {
        let keys = &mut self.sections[section].1;
        match keys.iter_mut().find(|(k, _)| *k == key) {
            Some(existing) if replace => existing.1 = value,
            // Como na API de INI do Windows, vale a primeira ocorrência.
            Some(_) => {}
            None => keys.push((key, value)),
        }
    }

    fn get(&self, section: &str, key: &str) -> Option<&str> {
        let (_, keys) = self.sections.iter().find(|(n, _)| n == section)?;
        keys.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    /// Junta os arquivos dos `@Include`; o conteúdo deles sobrepõe o atual.
    fn include(&mut self, folder: &Path, vars: &mut Variables, depth: usize) {
        if depth > 8 {
            return;
        }
        vars.add(self);
        let files: Vec<String> = self
            .sections
            .iter()
            .flat_map(|(_, keys)| keys)
            .filter(|(key, _)| key.starts_with("@include"))
            .map(|(_, file)| vars.expand(file))
            .collect();
        for file in files {
            let Ok(text) = read_text(&folder.join(file)) else {
                continue;
            };
            let mut included = Self::parse(&text);
            included.include(folder, vars, depth + 1);
            self.labels.extend(included.labels);
            for (name, keys) in included.sections {
                let index = self.section_index(&name);
                for (key, value) in keys {
                    self.set(index, key, value, true);
                }
            }
        }
    }
}

struct Variables(HashMap<String, String>);

impl Variables {
    fn new(folder: &Path) -> Self {
        // `@Resources` fica na pasta raiz da skin, que pode estar acima do `.ini`.
        let resources = folder
            .ancestors()
            .take(4)
            .map(|dir| dir.join("@Resources"))
            .find(|dir| dir.is_dir())
            .unwrap_or_else(|| folder.join("@Resources"));
        let as_folder = |path: &Path| format!("{}\\", path.display());
        Self(HashMap::from([
            ("@".into(), as_folder(&resources)),
            ("currentpath".into(), as_folder(folder)),
            ("crlf".into(), "\n".into()),
        ]))
    }

    fn add(&mut self, ini: &Ini) {
        for (name, keys) in &ini.sections {
            if name == "variables" {
                self.0.extend(keys.iter().cloned());
            }
        }
    }

    fn expand(&self, text: &str) -> String {
        let mut text = text.to_owned();
        // Uma variável pode citar outra; o limite evita referências circulares.
        for _ in 0..8 {
            let next = self.expand_once(&text);
            if next == text || next.len() > 64 * 1024 {
                break;
            }
            text = next;
        }
        text
    }

    fn expand_once(&self, text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some(start) = rest.find('#') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            let value = after
                .find('#')
                .and_then(|end| Some((end, self.0.get(&after[..end].to_lowercase())?)));
            match value {
                Some((end, value)) => {
                    out.push_str(value);
                    rest = &after[end + 1..];
                }
                None => {
                    out.push('#');
                    rest = after;
                }
            }
        }
        out + rest
    }
}

/// Lê uma seção já com variáveis e `MeterStyle` aplicados.
struct Section<'a> {
    ini: &'a Ini,
    vars: &'a Variables,
    name: &'a str,
}

impl Section<'_> {
    fn get(&self, key: &str) -> Option<String> {
        let own = self.ini.get(self.name, key).map(str::to_owned);
        let value = own.or_else(|| {
            let styles = self
                .vars
                .expand(self.ini.get(self.name, "meterstyle")?)
                .to_lowercase();
            // Com vários estilos, o último vence.
            styles
                .rsplit('|')
                .find_map(|s| self.ini.get(s.trim(), key))
                .map(str::to_owned)
        })?;
        Some(self.vars.expand(&value))
    }

    fn number(&self, key: &str) -> Option<f32> {
        parse_number(&self.get(key)?)
    }

    fn flag(&self, key: &str) -> bool {
        self.number(key).is_some_and(|n| n != 0.0)
    }

    fn color(&self, key: &str) -> Option<Color> {
        parse_color(&self.get(key)?)
    }

    fn coord(&self, key: &str) -> Coord {
        let text = self.get(key).unwrap_or_default();
        let text = text.trim();
        let relative = |suffix| text.strip_suffix(suffix).and_then(parse_number);
        if let Some(n) = relative('r') {
            Coord::FromStart(n)
        } else if let Some(n) = relative('R') {
            Coord::FromEnd(n)
        } else {
            Coord::Absolute(parse_number(text).unwrap_or(0.0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(text: &str) -> Skin {
        let ini = Ini::parse(text);
        let mut vars = Variables::new(Path::new("C:\\skins\\x"));
        vars.add(&ini);
        Skin::build(&ini, &vars, Path::new("C:\\skins\\x"))
    }

    #[test]
    fn reads_a_typical_skin() {
        let skin = build(
            r#"
            [Rainmeter]
            Update=500
            [Metadata]
            Name=Teste
            [Variables]
            Size=20
            Main=255,122,26
            [Style]
            FontColor=#Main#,200
            StringAlign=RightBottom
            [MeasureCPU]
            Measure=CPU
            [MeterLabel]
            Meter=String
            MeterStyle=Style
            MeasureName=MeasureCPU
            Text="CPU: %1%"
            FontSize=(#Size# / 2 + 1)
            X=5
            Y=2R
            [MeterBar]
            Meter=Bar
            MeasureName=MeasureCPU
            BarOrientation=HORIZONTAL
            X=0r
            W=100
            "#,
        );
        assert_eq!(skin.update_ms, 500);
        assert_eq!(skin.metadata.name.as_deref(), Some("Teste"));
        assert!(skin.warnings.is_empty());
        let MeterKind::Text(text) = &skin.meters[0].kind else {
            panic!()
        };
        assert_eq!(text.color, Color([255, 122, 26, 200]));
        assert_eq!(text.size, 11.0);
        assert_eq!((text.align_x, text.align_y), (Align::End, Align::End));
        assert_eq!(skin.meters[0].y, Coord::FromEnd(2.0));
        assert_eq!(skin.meters[1].x, Coord::FromStart(0.0));
        assert_eq!(skin.meters[1].measures, [0]);
        assert_eq!(text.render(&[(42.4, None, 0.424)]), "CPU: 42%");
    }

    #[test]
    fn text_styling() {
        let skin = build(
            "[M]\nMeter=String\nText=a\nAngle=(-0.5)\nStringEffect=Shadow\nFontEffectColor=1,2,3\nInlineSetting=CharacterSpacing | 1 | 2.5",
        );
        let MeterKind::Text(text) = &skin.meters[0].kind else {
            panic!()
        };
        assert_eq!((text.spacing, text.angle), (3.5, -0.5));
        assert_eq!(text.effect, Some(TextEffect::Shadow(Color([1, 2, 3, 255]))));
    }

    #[test]
    fn formats_values() {
        let skin = build(
            "[M]\nMeter=String\nText=%1B de %2\nAutoScale=1\nNumOfDecimals=1\nStringCase=Upper",
        );
        let MeterKind::Text(text) = &skin.meters[0].kind else {
            panic!()
        };
        let values = [(1536.0, None, 0.0), (0.0, Some("abc"), 0.0)];
        assert_eq!(text.render(&values), "1.5 KB DE ABC");
    }

    #[test]
    fn unsupported_features_become_warnings() {
        let skin = build(
            "[A]\nMeasure=Plugin\n[B]\nMeasure=CPU\n[C]\nMeter=Histogram\n[D]\nMeter=Bar\nMeasureName=B",
        );
        assert_eq!(skin.warnings, ["[a] Measure=Plugin", "[c] Meter=Histogram"]);
        assert_eq!(skin.meters[0].measures, [1]);
    }

    #[test]
    fn shapes_and_colors() {
        let shape =
            parse_shape("Rectangle 0,0,(Max(10, 20)),5,3 | Fill Color FF000080 | StrokeWidth 0")
                .unwrap();
        assert_eq!(
            shape.geometry,
            Geometry::Rectangle {
                x: 0.0,
                y: 0.0,
                w: 20.0,
                h: 5.0,
                radius: 3.0
            }
        );
        assert_eq!(shape.fill, Color([255, 0, 0, 128]));
        assert_eq!(parse_color("300,0,0"), Some(Color([255, 0, 0, 255])));
        assert_eq!(parse_color("éééé"), None);
    }

    #[test]
    fn looks_hide_the_panel_but_keep_the_layout() {
        let text = "[Back]\nMeter=Shape\nShape=Rectangle 0,0,100,50\nShape2=Rectangle 5,5,4,40\n[Label]\nMeter=String\nText=CPU\n[Value]\nMeter=String\nMeasureName=M\nX=5R\n[M]\nMeasure=CPU";
        let mut skin = build(text);
        skin.apply_look(Look::NoBackground);
        let MeterKind::Shape(shapes) = &skin.meters[0].kind else {
            panic!()
        };
        assert_eq!(
            shapes.iter().map(|s| s.visible).collect::<Vec<_>>(),
            [false, true]
        );
        assert!(skin.shadow && skin.meters.iter().all(|m| m.visible));

        let mut skin = build(text);
        skin.apply_look(Look::NumbersOnly);
        assert_eq!(
            skin.meters.iter().map(|m| m.visible).collect::<Vec<_>>(),
            [false, false, true]
        );
    }

    #[test]
    fn lists_customizable_variables() {
        let skin = build(
            "[Variables]\nCor_Principal=255,0,0\nFonte=Arial\nTamanho=12\nNome=oi\nW=(1+2)\nZ=#W#",
        );
        let list: Vec<_> = skin
            .variables
            .iter()
            .map(|v| (v.label.as_str(), v.kind))
            .collect();
        assert_eq!(
            list,
            [
                ("Cor Principal", VariableKind::Color),
                ("Fonte", VariableKind::Font),
                ("Tamanho", VariableKind::Number),
                ("Nome", VariableKind::Text),
            ]
        );
    }

    #[test]
    fn circular_variables_do_not_hang() {
        build("[Variables]\nA=#B##B#\nB=#A##A#\n[M]\nMeter=String\nText=#A#");
    }

    #[test]
    fn substitute_pairs() {
        assert_eq!(
            parse_substitute(r#""a":"b","c":"""#),
            [("a".into(), "b".into()), ("c".into(), String::new())]
        );
    }
}
