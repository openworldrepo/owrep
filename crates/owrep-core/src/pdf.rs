//! Sets a document in pages: lines, footnotes at the foot of the page they belong to, tables and
//! page numbers. Alegreya for Latin, Greek and Cyrillic letters, Amiri for Arabic ones and the Noto fonts
//! of the smaller scripts of the catalog are built in. Chinese, Japanese and the rest come from the system.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use cosmic_text::{
    fontdb, Align as Side, Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, Weight, Wrap,
};
use krilla::action::LinkAction;
use krilla::annotation::{LinkAnnotation, Target};
use krilla::color::rgb;
use krilla::destination::XyzDestination;
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::metadata::Metadata;
use krilla::num::NormalizedF32;
use krilla::outline::{Outline, OutlineNode};
use krilla::page::PageSettings;
use krilla::paint::Fill;
use krilla::text::{Font, GlyphId, KrillaGlyph};

use crate::document::{by_script, Align, Document, Item, Paragraph, Run};
use crate::{Error, Result};

const FONTS: [&[u8]; 14] = [
    include_bytes!("../data/fonts/Alegreya-Regular.ttf"),
    include_bytes!("../data/fonts/Alegreya-Bold.ttf"),
    include_bytes!("../data/fonts/Alegreya-Italic.ttf"),
    include_bytes!("../data/fonts/Alegreya-BoldItalic.ttf"),
    include_bytes!("../data/fonts/NotoSansCoptic-Regular.ttf"),
    include_bytes!("../data/fonts/NotoSansDevanagari-Regular.ttf"),
    include_bytes!("../data/fonts/NotoSansSyriac-Regular.ttf"),
    include_bytes!("../data/fonts/NotoSerifEthiopic-Regular.ttf"),
    include_bytes!("../data/fonts/NotoSerifHebrew-Regular.ttf"),
    include_bytes!("../data/fonts/NotoSerifTibetan-Regular.ttf"),
    include_bytes!("../data/fonts/Amiri-Regular.ttf"),
    include_bytes!("../data/fonts/Amiri-Bold.ttf"),
    include_bytes!("../data/fonts/Amiri-Italic.ttf"),
    include_bytes!("../data/fonts/Amiri-BoldItalic.ttf"),
];

/// A4 in points.
const PAGE: (f32, f32) = (595.28, 841.89);
const MARGIN: f32 = 71.0;
const WIDTH: f32 = PAGE.0 - 2.0 * MARGIN;
const BOTTOM: f32 = PAGE.1 - MARGIN;
const BODY: f32 = 12.0;
const NOTE: f32 = 9.5;
/// Arabic letters are smaller than Latin ones of the same size.
const ARABIC: f32 = 1.25;
const INDENT: f32 = 26.0;
const INK: (u8, u8, u8) = (17, 17, 17);
const LINK: (u8, u8, u8) = (27, 59, 143);
const RULE: (u8, u8, u8) = (150, 150, 150);
const COLORS: [(u8, u8, u8); 4] = [(255, 224, 138), (191, 229, 195), (188, 216, 247), (247, 198, 214)];

enum Mark {
    Glyphs {
        font: fontdb::ID,
        weight: Weight,
        size: f32,
        ink: (u8, u8, u8),
        x: f32,
        y: f32,
        glyphs: Vec<KrillaGlyph>,
        text: Arc<str>,
    },
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        ink: (u8, u8, u8),
    },
    Link {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        to: String,
    },
}

impl Mark {
    fn moved(mut self, by_x: f32, by_y: f32) -> Mark {
        match &mut self {
            Mark::Glyphs { x, y, .. } | Mark::Rect { x, y, .. } | Mark::Link { x, y, .. } => {
                *x += by_x;
                *y += by_y;
            }
        }
        self
    }
}

/// What cannot be torn apart by a page: a line, or a row of a table.
#[derive(Default)]
struct Slab {
    height: f32,
    marks: Vec<Mark>,
    notes: Vec<usize>,
    /// Space above, dropped at the top of a page.
    gap: f32,
    /// Room that has to be left for what follows, as after a heading.
    keep: f32,
    heading: Option<(u8, String)>,
}

/// What a run looks like, kept by number beside its glyphs.
#[derive(Default, Clone)]
struct Look {
    shift: f32,
    underline: bool,
    strike: bool,
    color: Option<usize>,
    link: Option<String>,
    note: Option<usize>,
    arabic: bool,
}

struct Setter {
    fonts: FontSystem,
    /// The Latin form of a sign. Between digits the font takes the one for Arabic.
    signs: HashMap<(fontdb::ID, char), u16>,
    /// Letters that no font here has. They are empty boxes on the page.
    lacking: Vec<char>,
}

struct Shape {
    x: f32,
    width: f32,
    size: f32,
    strong: bool,
    align: Align,
}

impl Setter {
    fn new() -> Setter {
        let mut db = fontdb::Database::new();
        for font in FONTS {
            db.load_font_data(font.to_vec());
        }
        db.load_system_fonts();
        #[cfg(target_os = "android")]
        db.load_fonts_dir("/system/fonts");
        #[cfg(target_os = "ios")]
        db.load_fonts_dir("/System/Library/Fonts");
        db.set_serif_family("Alegreya");
        db.set_sans_serif_family("Alegreya");
        let mut setter = Setter {
            fonts: FontSystem::new_with_locale_and_db("en-US".into(), db),
            signs: HashMap::new(),
            lacking: Vec::new(),
        };
        for n in 0..4 {
            let run = Run { text: "a.a,a:a;a!a".into(), strong: n % 2 == 1, em: n > 1, ..Run::default() };
            let shape = Shape { x: 0.0, width: WIDTH, size: BODY, strong: false, align: Align::Start };
            setter.lines(&[run], false, &shape);
        }
        setter
    }

    fn lines(&mut self, runs: &[Run], rtl: bool, shape: &Shape) -> Vec<Slab> {
        let base = Attrs::new().family(Family::Name("Alegreya"));
        let mut looks: Vec<Look> = vec![Look::default()];
        let mut spans: Vec<(String, Attrs<'_>)> = Vec::new();
        // The direction is the one of the paragraph, whatever letter it starts with.
        let sign = if rtl { "\u{200f}" } else { "\u{200e}" };
        let size = shape.size * if rtl { ARABIC } else { 1.0 };
        let metrics = |arabic: bool, scale: f32| {
            let size = shape.size * if arabic { ARABIC } else { 1.0 };
            Metrics::new(size * scale, size * if arabic { 1.65 } else { 1.45 })
        };
        let start = |spans: &mut Vec<(String, Attrs<'_>)>| {
            spans.push((sign.into(), base.clone().metrics(metrics(rtl, 1.0))))
        };
        start(&mut spans);
        for run in runs {
            let number = run.note.map(|n| (n + 1).to_string());
            let raised = number.is_some() || run.sup;
            let shift = if raised {
                shape.size * 0.36
            } else if run.sub {
                shape.size * -0.16
            } else {
                0.0
            };
            looks.push(Look {
                shift,
                underline: run.underline || run.link.is_some(),
                strike: run.strike,
                color: run.color,
                link: run.link.clone(),
                note: run.note,
                arabic: false,
            });
            looks.push(Look { arabic: true, ..looks[looks.len() - 1].clone() });
            let scale = if raised || run.sub { 0.66 } else { 1.0 };
            let text = number.as_deref().unwrap_or(&run.text);
            for (arabic, piece) in by_script(text) {
                let weight = if run.strong || shape.strong { Weight::BOLD } else { Weight::NORMAL };
                let style = if run.em { Style::Italic } else { Style::Normal };
                let attrs = base
                    .clone()
                    .family(Family::Name(if arabic { "Amiri" } else { "Alegreya" }))
                    .weight(weight)
                    .style(style)
                    .metrics(metrics(arabic, scale))
                    .metadata(looks.len() - 2 + usize::from(arabic));
                // A line that the writer broke is a paragraph of its own for the layout.
                for (n, part) in piece.split('\n').enumerate() {
                    if n > 0 {
                        spans.push(("\n".into(), attrs.clone()));
                        start(&mut spans);
                    }
                    spans.push((part.into(), attrs.clone()));
                }
            }
        }
        let align = match (shape.align, rtl) {
            (Align::Start, false) | (Align::End, true) => Side::Left,
            (Align::Start, true) | (Align::End, false) => Side::Right,
            (Align::Center, _) => Side::Center,
            (Align::Justify, _) => Side::Justified,
        };
        let mut buffer = Buffer::new(&mut self.fonts, metrics(rtl, 1.0));
        buffer.set_wrap(Wrap::WordOrGlyph);
        buffer.set_size(Some(shape.width), None);
        let given = spans.iter().map(|(text, attrs)| (text.as_str(), attrs.clone()));
        buffer.set_rich_text(given, &base, Shaping::Advanced, Some(align));
        buffer.shape_until_scroll(&mut self.fonts, false);

        let mut slabs = Vec::new();
        let mut text: (usize, Arc<str>) = (usize::MAX, "".into());
        for line in buffer.layout_runs() {
            if text.0 != line.line_i {
                text = (line.line_i, line.text.into());
            }
            let mut slab = Slab { height: line.line_height, ..Slab::default() };
            let base_line = line.line_y - line.line_top;
            let (mut under, mut words) = (Vec::new(), Vec::<Mark>::new());
            let mut last: Option<(fontdb::ID, Weight, usize, f32)> = None;
            // Words from the right come in the order in which they are read.
            let mut glyphs: Vec<_> = line.glyphs.iter().collect();
            glyphs.sort_by(|a, b| a.x.total_cmp(&b.x));
            for (n, glyph) in glyphs.iter().enumerate() {
                let look = &looks[glyph.metadata.min(looks.len() - 1)];
                let next = glyphs.get(n + 1).map_or(glyph.x + glyph.w, |g| g.x);
                let advance = (next - glyph.x).max(0.0);
                if let Some(note) = look.note.filter(|note| !slab.notes.contains(note)) {
                    slab.notes.push(note);
                }
                let x = shape.x + glyph.x;
                let strip = |y: f32, h: f32, ink| Mark::Rect { x, y, w: advance, h, ink };
                if let Some(color) = look.color {
                    under.push(strip(base_line - size * 0.85, size * 1.15, COLORS[color % 4]));
                }
                let ink = if look.link.is_some() { LINK } else { INK };
                if look.underline {
                    under.push(strip(base_line + size * 0.14, 0.6, ink));
                }
                if look.strike {
                    under.push(strip(base_line - size * 0.26, 0.6, ink));
                }
                if let Some(to) = &look.link {
                    under.push(Mark::Link {
                        x,
                        y: base_line - size * 0.8,
                        w: advance,
                        h: size,
                        to: to.clone(),
                    });
                }
                // The signs of direction have no look on the page.
                if line.text[glyph.start..glyph.end].chars().all(|c| matches!(c, '\u{200e}' | '\u{200f}')) {
                    last = None;
                    continue;
                }
                let key = (glyph.font_id, glyph.font_weight, glyph.metadata, glyph.font_size);
                let mut id = glyph.glyph_id;
                if id == 0 {
                    for c in line.text[glyph.start..glyph.end].chars().filter(|c| !c.is_whitespace()) {
                        if !self.lacking.contains(&c) {
                            self.lacking.push(c);
                        }
                    }
                }
                if let Some(sign @ ('.' | ',' | ':' | ';' | '!')) =
                    line.text[glyph.start..].chars().next().filter(|_| !look.arabic)
                {
                    if line.text[..glyph.start].ends_with(|c: char| c.is_alphabetic()) {
                        self.signs.entry((glyph.font_id, sign)).or_insert(id);
                    }
                    id = self.signs.get(&(glyph.font_id, sign)).copied().unwrap_or(id);
                }
                let part = KrillaGlyph::new(
                    GlyphId::new(u32::from(id)),
                    advance / glyph.font_size,
                    glyph.x_offset,
                    glyph.y_offset,
                    0.0,
                    glyph.start..glyph.end,
                    None,
                );
                match words.last_mut() {
                    Some(Mark::Glyphs { glyphs, .. }) if last == Some(key) => glyphs.push(part),
                    _ => words.push(Mark::Glyphs {
                        font: glyph.font_id,
                        weight: glyph.font_weight,
                        size: glyph.font_size,
                        ink,
                        x,
                        y: base_line - look.shift,
                        glyphs: vec![part],
                        text: text.1.clone(),
                    }),
                }
                last = Some(key);
            }
            slab.marks = under.into_iter().chain(words).collect();
            slabs.push(slab);
        }
        slabs
    }

    fn paragraph(&mut self, line: &Paragraph, x: f32, width: f32, size: f32) -> Vec<Slab> {
        let depth = line.mark.as_ref().map_or(0, |m| m.depth + 1) as f32;
        let inset = (depth * INDENT + if line.quote { INDENT } else { 0.0 }).min(width / 2.0);
        let end = if line.quote { INDENT } else { 0.0 };
        let left = x + if line.rtl { end } else { inset };
        let size = size * [1.0, 1.4, 1.2, 1.08][usize::from(line.heading.min(3))];
        let shape =
            Shape { x: left, width: width - inset - end, size, strong: line.heading > 0, align: line.align };
        let mut slabs = self.lines(&line.runs, line.rtl, &shape);
        if let Some(mark) = &line.mark {
            let sign = mark.number.map(|n| format!("{n}.")).or_else(|| mark.bullet.then(|| "•".into()));
            if let Some(sign) = sign {
                let at = if line.rtl { left + shape.width } else { left - INDENT };
                // From the outer side of the text, with a small gap to it.
                let shape = Shape { x: at, width: INDENT, size, strong: false, align: Align::Start };
                let run = Run { text: sign, ..Run::default() };
                if let (Some(sign), Some(first)) =
                    (self.lines(&[run], line.rtl, &shape).pop(), slabs.first_mut())
                {
                    let lower =
                        first_line(&first.marks).zip(first_line(&sign.marks)).map_or(0.0, |(a, b)| a - b);
                    first.marks.extend(sign.marks.into_iter().map(|m| m.moved(0.0, lower)));
                }
            }
        }
        if let Some(first) = slabs.first_mut() {
            first.gap = match line.heading {
                0 if line.mark.is_some() => 3.0,
                0 => 7.0,
                _ => 16.0,
            };
            if line.heading > 0 {
                first.keep = 60.0;
                first.heading = Some((line.heading, line.text()));
            }
        }
        slabs
    }

    fn table(&mut self, rows: &[Vec<crate::document::Cell>], out: &mut Vec<Slab>) {
        let columns = rows.iter().map(Vec::len).max().unwrap_or(1).max(1);
        let width = WIDTH / columns as f32;
        let rtl =
            rows.iter().flatten().flat_map(|c| &c.lines).find(|l| !l.runs.is_empty()).is_some_and(|l| l.rtl);
        for (n, row) in rows.iter().enumerate() {
            let mut slab = Slab { gap: if n == 0 { 10.0 } else { 0.0 }, ..Slab::default() };
            for (column, cell) in row.iter().enumerate() {
                let place = if rtl { columns - 1 - column } else { column };
                let x = MARGIN + place as f32 * width;
                let mut y = 4.0;
                for line in &cell.lines {
                    let mut line = line.clone();
                    line.runs.iter_mut().for_each(|r| r.strong |= cell.head);
                    for part in self.paragraph(&line, x + 5.0, width - 10.0, BODY * 0.92) {
                        slab.marks.extend(part.marks.into_iter().map(|m| m.moved(0.0, y)));
                        slab.notes.extend(part.notes);
                        y += part.height;
                    }
                }
                slab.height = slab.height.max(y + 4.0);
            }
            if slab.height > BOTTOM - MARGIN {
                // Longer than a page: its cells follow each other as plain text.
                for line in row.iter().flat_map(|c| &c.lines) {
                    out.extend(self.paragraph(line, MARGIN, WIDTH, BODY));
                }
                continue;
            }
            let height = slab.height;
            let mut rule = |x, y, w, h| slab.marks.push(Mark::Rect { x, y, w, h, ink: RULE });
            if n == 0 {
                rule(MARGIN, 0.0, WIDTH, 0.6);
            }
            rule(MARGIN, height - 0.6, WIDTH, 0.6);
            for column in 0..=columns {
                rule(MARGIN + column as f32 * width - 0.3, 0.0, 0.6, height);
            }
            out.push(slab);
        }
        out.push(Slab { height: 6.0, ..Slab::default() });
    }
}

fn first_line(marks: &[Mark]) -> Option<f32> {
    marks.iter().find_map(|m| if let Mark::Glyphs { y, .. } = m { Some(*y) } else { None })
}

#[derive(Default)]
struct Sheet {
    marks: Vec<Mark>,
    headings: Vec<(u8, String, f32)>,
}

/// Fills pages from above with text and from below with the notes on it.
fn fill(slabs: Vec<Slab>, mut notes: Vec<Vec<Slab>>) -> Vec<Sheet> {
    let mut sheets = Vec::new();
    let mut sheet = Sheet::default();
    let mut y = MARGIN;
    let mut foot: Vec<Slab> = Vec::new();
    let mut waiting: VecDeque<Slab> = VecDeque::new();
    let tall =
        |foot: &[Slab]| foot.iter().map(|s| s.height).sum::<f32>() + if foot.is_empty() { 0.0 } else { 14.0 };
    let turn =
        |sheet: &mut Sheet, foot: &mut Vec<Slab>, waiting: &mut VecDeque<Slab>, sheets: &mut Vec<Sheet>| {
            let mut at = BOTTOM - tall(foot) + 14.0;
            if !foot.is_empty() {
                sheet.marks.push(Mark::Rect { x: MARGIN, y: at - 8.0, w: WIDTH / 3.0, h: 0.5, ink: RULE });
            }
            for slab in foot.drain(..) {
                sheet.marks.extend(slab.marks.into_iter().map(|m| m.moved(0.0, at)));
                at += slab.height;
            }
            sheets.push(std::mem::take(sheet));
            // What was left of a long note stands at the foot of the next page.
            while let Some(slab) = waiting.pop_front() {
                if tall(foot) + slab.height > (BOTTOM - MARGIN) * 0.7 {
                    waiting.push_front(slab);
                    break;
                }
                foot.push(slab);
            }
        };
    for slab in slabs {
        let own: Vec<Slab> = slab.notes.iter().flat_map(|n| std::mem::take(&mut notes[*n])).collect();
        let least = own.first().map_or(0.0, |n| n.height + if foot.is_empty() { 14.0 } else { 0.0 });
        let gap = if y > MARGIN { slab.gap } else { 0.0 };
        let mut top = y + gap;
        while top + slab.height + slab.keep + least + tall(&foot) > BOTTOM && (y > MARGIN || !foot.is_empty())
        {
            turn(&mut sheet, &mut foot, &mut waiting, &mut sheets);
            y = MARGIN;
            top = MARGIN;
            if slab.height + least + tall(&foot) > BOTTOM - MARGIN && waiting.is_empty() {
                break;
            }
        }
        if let Some((level, text)) = slab.heading {
            sheet.headings.push((level, text, top));
        }
        sheet.marks.extend(slab.marks.into_iter().map(|m| m.moved(0.0, top)));
        y = top + slab.height;
        for note in own {
            if waiting.is_empty()
                && y + tall(&foot) + note.height + if foot.is_empty() { 14.0 } else { 0.0 } <= BOTTOM
            {
                foot.push(note);
            } else {
                waiting.push_back(note);
            }
        }
    }
    loop {
        turn(&mut sheet, &mut foot, &mut waiting, &mut sheets);
        if foot.is_empty() {
            return sheets;
        }
    }
}

/// Letters of a document that no font here has.
pub(crate) fn lacking(document: &Document) -> String {
    let mut setter = Setter::new();
    set(document, &mut setter);
    setter.lacking.iter().collect()
}

fn set(document: &Document, setter: &mut Setter) -> Vec<Sheet> {
    let mut slabs = Vec::new();
    if !document.title.is_empty() {
        let run = Run { text: document.title.clone(), ..Run::default() };
        let arabic = by_script(&document.title).first().is_some_and(|p| p.0);
        let shape = Shape { x: MARGIN, width: WIDTH, size: BODY * 1.7, strong: true, align: Align::Center };
        slabs.extend(setter.lines(&[run], arabic, &shape));
        slabs.push(Slab { height: 12.0, ..Slab::default() });
    }
    for item in &document.items {
        match item {
            Item::Line(line) => slabs.extend(setter.paragraph(line, MARGIN, WIDTH, BODY)),
            Item::Table(rows) => setter.table(rows, &mut slabs),
            Item::Rule => {
                let mark = Mark::Rect { x: MARGIN + WIDTH / 3.0, y: 10.0, w: WIDTH / 3.0, h: 0.6, ink: RULE };
                slabs.push(Slab { height: 20.0, marks: vec![mark], ..Slab::default() });
            }
        }
    }
    if let Some((heading, lines)) = &document.entries {
        let rtl = by_script(heading).first().is_some_and(|p| p.0);
        let run = Run { text: heading.clone(), ..Run::default() };
        slabs.extend(setter.paragraph(
            &Paragraph { heading: 1, rtl, runs: vec![run], ..Paragraph::default() },
            MARGIN,
            WIDTH,
            BODY,
        ));
        for line in lines {
            slabs.extend(setter.paragraph(line, MARGIN, WIDTH, BODY));
        }
    }
    let notes = document.notes.iter().enumerate().map(|(n, note)| {
        let mut note = note.clone();
        let number = Run { text: (n + 1).to_string(), sup: true, ..Run::default() };
        note.runs.splice(0..0, [number, Run { text: " ".into(), ..Run::default() }]);
        setter.paragraph(&note, MARGIN, WIDTH, NOTE)
    });
    let notes = notes.collect();
    fill(slabs, notes)
}

pub(crate) fn write(document: &Document) -> Result<Vec<u8>> {
    let mut setter = Setter::new();
    let sheets = set(document, &mut setter);
    let mut pdf = krilla::Document::new();
    let mut fonts: HashMap<fontdb::ID, Option<Font>> = HashMap::new();
    let mut outline = Outline::new();
    let color = |(r, g, b): (u8, u8, u8)| Fill {
        paint: rgb::Color::new(r, g, b).into(),
        opacity: NormalizedF32::ONE,
        rule: Default::default(),
    };
    let size =
        PageSettings::from_wh(PAGE.0, PAGE.1).ok_or_else(|| Error::Invalid("the page has no size".into()))?;
    for (n, mut sheet) in sheets.into_iter().enumerate() {
        let number = Run { text: (n + 1).to_string(), ..Run::default() };
        let shape = Shape { x: MARGIN, width: WIDTH, size: 10.0, strong: false, align: Align::Center };
        for slab in setter.lines(&[number], false, &shape) {
            sheet.marks.extend(slab.marks.into_iter().map(|m| m.moved(0.0, BOTTOM + 24.0)));
        }
        for (level, text, y) in sheet.headings {
            // The contents list only the headings of the first two levels.
            if level <= 2 && !text.trim().is_empty() {
                outline.push_child(OutlineNode::new(text, XyzDestination::new(n, Point::from_xy(MARGIN, y))));
            }
        }
        let mut page = pdf.start_page_with(size.clone());
        let mut links = Vec::new();
        let mut surface = page.surface();
        for mark in sheet.marks {
            match mark {
                Mark::Rect { x, y, w, h, ink } => {
                    let mut path = PathBuilder::new();
                    if let Some(rect) = Rect::from_xywh(x, y, w, h) {
                        path.push_rect(rect);
                    }
                    if let Some(path) = path.finish() {
                        surface.set_fill(Some(color(ink)));
                        surface.draw_path(&path);
                    }
                }
                Mark::Link { x, y, w, h, to } => links.push((x, y, w, h, to)),
                Mark::Glyphs { font, weight, size, ink, x, y, glyphs, text } => {
                    let known = fonts.entry(font).or_insert_with(|| {
                        let data = setter.fonts.get_font(font, weight)?.data().to_vec();
                        Font::new(data.into(), setter.fonts.db().face(font)?.index)
                    });
                    if let Some(font) = known {
                        surface.set_fill(Some(color(ink)));
                        surface.draw_glyphs(Point::from_xy(x, y), &glyphs, font.clone(), &text, size, false);
                    }
                }
            }
        }
        surface.finish();
        for (x, y, w, h, to) in links {
            let sound = to.starts_with("http") || to.starts_with("mailto:");
            if let Some(rect) = Rect::from_xywh(x, y, w, h).filter(|_| sound) {
                let target = Target::Action(LinkAction::new(to).into());
                page.add_annotation(LinkAnnotation::new(rect, target).into());
            }
        }
        page.finish();
    }
    pdf.set_outline(outline);
    pdf.set_metadata(Metadata::new().title(document.title.clone()).creator("owrep".into()));
    pdf.finish().map_err(|e| Error::Invalid(format!("the PDF could not be made: {e:?}")))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::document::{Document, Manner, Paper};
    use crate::{Library, Style};

    /// Set `OWREP_TRY` to a folder to look at the files.
    #[test]
    fn a_document_becomes_every_kind_of_file() {
        let library = Library::open(std::env::temp_dir().join("owrep-document")).unwrap();
        let text = |t: &str| json!({"type": "text", "text": t});
        let marked = |t: &str, m: &str| json!({"type": "text", "text": t, "marks": [{"type": m, "attrs": {"href": "https://openworldrepo.com", "color": 1}}]});
        let line = |c: Vec<serde_json::Value>| json!({"type": "paragraph", "content": c});
        let note = |t: &str| json!({"type": "footnote", "attrs": {"text": t, "cite": {"id": "owr-000001", "edition": "owr-000001.grc.1", "spot": {"label": "1.23"}, "day": "2026-12-30"}}});
        let own =
            json!({"type": "footnote", "attrs": {"text": "Müellifin kendi notu & <işaret>.", "cite": null}});
        let long =
            "Hadis ilminde isnad, metnin kimden ve hangi yolla geldiğini gösteren zincirdir. ".repeat(9);
        let arabic = "الإِسْنَادُ مِنَ الدِّينِ، وَلَوْلَا الإِسْنَادُ لَقَالَ من شاء ما شاء. ".repeat(8);
        let cell = |k: &str, t: &str| json!({"type": k, "content": [line(vec![text(t)])]});
        let mut content = vec![
            json!({"type": "heading", "attrs": {"level": 1}, "content": [text("Giriş")]}),
            line(vec![
                text(&long),
                marked("Kalın", "strong"),
                text(" "),
                marked("eğik", "em"),
                text(" "),
                marked("altı çizili", "underline"),
                text(" "),
                marked("işaretli", "mark"),
                text(" "),
                marked("site", "link"),
                note(""),
                own.clone(),
            ]),
            json!({"type": "blockquote", "content": [json!({"type": "paragraph", "attrs": {"dir": "rtl", "align": "justify"}, "content": [text(&arabic), note("Bk. ayrıca.")]})]}),
            json!({"type": "bullet_list", "content": [
                {"type": "list_item", "content": [line(vec![text("Birinci")]), {"type": "ordered_list", "attrs": {"order": 3}, "content": [{"type": "list_item", "content": [line(vec![text("iç liste")])]}]}]},
                {"type": "list_item", "content": [line(vec![text("ikinci")])]}]}),
            json!({"type": "ordered_list", "content": [{"type": "list_item", "content": [line(vec![text("أولا")])]}, {"type": "list_item", "content": [line(vec![text("ثانيا")])]}]}),
            json!({"type": "table", "content": [
                {"type": "table_row", "content": [cell("table_header", "Eser"), cell("table_header", "Müellif")]},
                {"type": "table_row", "content": [cell("table_cell", "صحيح البخاري"), cell("table_cell", "Buhârî | ö. 256")]}]}),
            json!({"type": "horizontal_rule"}),
        ];
        for n in 0..14 {
            content.push(
                json!({"type": "heading", "attrs": {"level": 2}, "content": [text(&format!("Bölüm {n}"))]}),
            );
            content.push(line(vec![text(&long), note(&long.repeat(if n == 5 { 12 } else { 1 }))]));
        }
        let tree = json!({"type": "doc", "content": content});
        let manner =
            Manner { library: &library, style: Style::Isnad, names: "tr", bibliography: Some("Kaynakça") };
        let document = Document::read("İsnad üzerine", &tree, manner);
        assert_eq!(document.notes.len(), 17);
        let md = String::from_utf8(document.write(Paper::Md).unwrap()).unwrap();
        assert!(md.contains("[^1]: Homeros, *İlyada*, 1.23.") && md.contains("> الإِسْنَادُ"), "{md}");
        assert!(md.contains("    3. iç liste") && md.contains("## Kaynakça"), "{md}");
        let html = String::from_utf8(document.write(Paper::Html).unwrap()).unwrap();
        for tag in ["ul", "ol", "li", "blockquote", "table", "p", "tr"] {
            let count = |t: String| html.matches(&t).count();
            assert_eq!(
                count(format!("<{tag}>")) + count(format!("<{tag} ")),
                count(format!("</{tag}>")),
                "{tag}"
            );
        }
        assert!(html.contains("&lt;işaret&gt;"));
        let pdf = document.write(Paper::Pdf).unwrap();
        assert!(pdf.starts_with(b"%PDF") && pdf.len() < 400_000, "{}", pdf.len());
        let docx = document.write(Paper::Docx).unwrap();
        assert!(docx.starts_with(b"PK"));
        // A parenthetical style names the source in the text.
        let document = Document::read("", &tree, Manner { style: Style::Apa, ..manner });
        assert_eq!(document.notes.len(), 16);
        if let Some(folder) = std::env::var_os("OWREP_TRY").map(std::path::PathBuf::from) {
            for (name, data) in
                [("a.pdf", pdf), ("a.docx", docx), ("a.md", md.into()), ("a.html", html.into())]
            {
                std::fs::write(folder.join(name), data).unwrap();
            }
        }
    }
}
