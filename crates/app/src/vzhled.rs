//! Vzhled na jednom místě: barvy, mřížka 4 bodů, velikosti písma a zaoblení.
use eframe::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, vec2};
use jadro::t;
use std::sync::Arc;

pub const POZADI: Color32 = Color32::from_rgb(34, 34, 31);
pub const PANEL: Color32 = Color32::from_rgb(28, 28, 26);
/// Neutrální šedá za fotografií, aby neovlivnila posouzení barev.
pub const PLATNO: Color32 = Color32::from_rgb(20, 20, 20);
pub const POLE: Color32 = Color32::from_rgb(17, 17, 16);
pub const PRVEK: Color32 = Color32::from_rgb(47, 47, 43);
pub const PRVEK_NAD: Color32 = Color32::from_rgb(58, 58, 53);
pub const PRVEK_VYBRANY: Color32 = Color32::from_rgb(78, 78, 72);
pub const LINKA: Color32 = Color32::from_rgb(52, 52, 48);
pub const TEXT: Color32 = Color32::from_rgb(241, 241, 236);
pub const TEXT2: Color32 = Color32::from_rgb(172, 172, 165);
pub const TEXT3: Color32 = Color32::from_rgb(138, 138, 131);
pub const MODRA: Color32 = Color32::from_rgb(50, 130, 240);
pub const MODRA_NAD: Color32 = Color32::from_rgb(76, 148, 246);
/// Světlejší modrá pro čáry a ikony na tmavém pozadí.
pub const MODRA_SVETLA: Color32 = Color32::from_rgb(96, 165, 250);
pub const VAROVANI: Color32 = Color32::from_rgb(232, 178, 82);
pub const CHYBA: Color32 = Color32::from_rgb(240, 113, 103);
pub const HOTOVO: Color32 = Color32::from_rgb(108, 194, 134);

pub const M: f32 = 4.;
/// Výška běžného ovládacího prvku.
pub const RADEK: f32 = 28.;
pub const RADIUS: u8 = 7;
pub const RADIUS_KARTY: u8 = 10;
pub const LISTA: f32 = 48.;
pub const STAVOVY: f32 = 26.;
pub const OKRAJ: f32 = 16.;

pub const TUCNE: &str = "Tučné";

pub fn pismo(v: f32) -> FontId {
    FontId::proportional(v)
}
pub fn tucne(v: f32) -> FontId {
    FontId::new(v, FontFamily::Name(TUCNE.into()))
}
pub fn zaklad() -> FontId {
    pismo(13.)
}
pub fn male() -> FontId {
    pismo(12.)
}

/// Najde v balíku písem řez se zadanou tučností, bez kurzívy a zúžení.
fn rez(data: &[u8], vaha: u16) -> Option<u32> {
    let u16_ = |o: usize| Some(u16::from_be_bytes(data.get(o..o + 2)?.try_into().ok()?));
    let u32_ = |o: usize| Some(u32::from_be_bytes(data.get(o..o + 4)?.try_into().ok()?) as usize);
    if data.get(..4)? != b"ttcf" {
        return Some(0);
    }
    (0..u32_(8)?.min(64)).find_map(|i| {
        let o = u32_(12 + 4 * i)?;
        (0..u16_(o + 4)? as usize).find_map(|k| {
            let z = o + 12 + 16 * k;
            if data.get(z..z + 4)? != b"OS/2" {
                return None;
            }
            let t = u32_(z + 8)?;
            (u16_(t + 4)? == vaha && u16_(t + 6)? == 5 && u16_(t + 62)? & 1 == 0)
                .then_some(i as u32)
        })
    })
}

/// Stejné písmo jako OnZy: Helvetica Neue z macOS. Má úplnou češtinu i číslice stejné šířky.
/// Když v systému chybí, zůstane písmo vestavěné v egui.
fn pisma() -> egui::FontDefinitions {
    let mut f = egui::FontDefinitions::default();
    #[cfg(windows)]
    let zaloha = f.families[&FontFamily::Proportional].clone();
    #[cfg(unix)]
    let mut zaloha = f.families[&FontFamily::Proportional].clone();
    // Znaky kláves ⌘ ⇧ a šipky v Helvetice nejsou.
    #[cfg(unix)]
    for (k, soubor) in ["LucidaGrande.ttc", "Apple Symbols.ttf"]
        .into_iter()
        .enumerate()
    {
        if let Ok(d) = std::fs::read(format!("/System/Library/Fonts/{soubor}")) {
            f.font_data
                .insert(soubor.into(), Arc::new(egui::FontData::from_owned(d)));
            zaloha.insert(k, soubor.into());
        }
    }
    #[cfg(unix)]
    let soubor = std::fs::read("/System/Library/Fonts/HelveticaNeue.ttc").unwrap_or_default();
    for (rodina, jmeno, vaha) in [
        (FontFamily::Proportional, "Základní", 400),
        (FontFamily::Name(TUCNE.into()), "Střední", 500),
    ] {
        #[cfg(windows)]
        let soubor = {
            let nacti = |j: &str| std::fs::read(std::path::Path::new(r"C:\Windows\Fonts").join(j));
            if vaha == 400 {
                nacti("segoeui.ttf")
            } else {
                nacti("seguisb.ttf").or_else(|_| nacti("segoeuib.ttf"))
            }
            .unwrap_or_default()
        };
        let mut poradi = zaloha.clone();
        if let Some(i) = rez(&soubor, vaha) {
            let mut d = egui::FontData::from_owned(soubor.clone());
            d.index = i;
            // Segoe UI má písmena v řádku níž než Helvetica, ikona vedle by nelícovala.
            #[cfg(windows)]
            {
                d.tweak.y_offset_factor = -0.08;
            }
            f.font_data.insert(jmeno.into(), Arc::new(d));
            poradi.insert(0, jmeno.into());
        }
        f.families.insert(rodina, poradi);
    }
    f
}

pub fn nastav(ctx: &egui::Context) {
    ctx.set_fonts(pisma());
    ctx.set_theme(egui::Theme::Dark);
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Body, pismo(13.)),
            (TextStyle::Button, pismo(13.)),
            (TextStyle::Small, pismo(12.)),
            (TextStyle::Heading, tucne(18.)),
            (TextStyle::Monospace, FontId::monospace(12.)),
        ]
        .into();
        let m = &mut s.spacing;
        m.item_spacing = vec2(8., 8.);
        m.button_padding = vec2(10., 4.);
        m.interact_size = vec2(28., RADEK);
        m.menu_margin = 6.into();
        m.scroll.floating = true;
        m.scroll.bar_width = 8.;
        m.scroll.floating_allocated_width = 0.;
        s.interaction.selectable_labels = false;
        s.interaction.tooltip_delay = 0.45;
        let v = &mut s.visuals;
        v.override_text_color = Some(TEXT);
        v.weak_text_color = Some(TEXT2);
        v.panel_fill = POZADI;
        v.window_fill = Color32::from_rgb(40, 40, 37);
        v.window_stroke = Stroke::new(1., Color32::from_rgb(66, 66, 61));
        v.window_corner_radius = CornerRadius::same(12);
        v.menu_corner_radius = CornerRadius::same(9);
        v.window_shadow = egui::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(110),
        };
        v.popup_shadow = egui::Shadow {
            offset: [0, 4],
            blur: 12,
            spread: 0,
            color: Color32::from_black_alpha(90),
        };
        v.extreme_bg_color = POLE;
        v.text_edit_bg_color = Some(POLE);
        v.selection.bg_fill = Color32::from_rgb(36, 76, 130);
        v.selection.stroke = Stroke::new(1., MODRA);
        v.hyperlink_color = MODRA_SVETLA;
        v.warn_fg_color = VAROVANI;
        v.error_fg_color = CHYBA;
        for (w, b) in [
            (&mut v.widgets.noninteractive, POZADI),
            (&mut v.widgets.inactive, PRVEK),
            (&mut v.widgets.hovered, PRVEK_NAD),
            (&mut v.widgets.active, PRVEK_VYBRANY),
            (&mut v.widgets.open, PRVEK_NAD),
        ] {
            w.bg_fill = b;
            w.weak_bg_fill = b;
            w.bg_stroke = Stroke::NONE;
            w.fg_stroke = Stroke::new(1., TEXT);
            w.corner_radius = CornerRadius::same(RADIUS);
            w.expansion = 0.;
        }
        v.widgets.noninteractive.bg_stroke = Stroke::new(1., LINKA);
    });
}

/// Číslo podle jazyka: česky `12 345,6`, anglicky `12,345.6`. Minus je vždy typografické.
pub fn cislo(v: f64, desetin: usize) -> String {
    let (carka, tisice) = t!((',', '\u{a0}'), ('.', ','));
    let s = format!("{:.*}", desetin, v.abs());
    let (cele, zbytek) = s.split_once('.').unwrap_or((&s, ""));
    let mut o = String::new();
    if v < 0. && s.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        o.push('−');
    }
    for (i, c) in cele.chars().enumerate() {
        if i > 0 && (cele.len() - i).is_multiple_of(3) && cele.len() > 4 {
            o.push(tisice);
        }
        o.push(c);
    }
    if desetin > 0 {
        o.push(carka);
        o += zbytek;
    }
    o
}
/// Totéž se znaménkem plus u kladných hodnot.
pub fn se_znamenkem(v: f64, desetin: usize) -> String {
    let s = cislo(v, desetin);
    if v > 0. && s.bytes().any(|b| (b'1'..=b'9').contains(&b)) {
        format!("+{s}")
    } else {
        s
    }
}
pub fn precti_cislo(s: &str) -> Option<f64> {
    let s: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '+')
        .map(|c| if matches!(c, '−' | '–') { '-' } else { c })
        .take_while(|c| c.is_ascii_digit() || matches!(c, '.' | ',' | '-'))
        .collect();
    // Anglické 12,000 jsou tisíce, 1,5 ale znamená jeden a půl v obou jazycích.
    let mut casti = s.split('.').next().unwrap_or_default().split(',');
    let prvni = casti.next().unwrap_or_default().trim_start_matches('-');
    let tisice = jadro::anglicky()
        && (1..=3).contains(&prvni.len())
        && s.contains(',')
        && casti.all(|c| c.len() == 3);
    s.replace(',', if tisice { "" } else { "." })
        .parse()
        .ok()
        .filter(|v: &f64| v.is_finite())
}
/// Tvar podstatného jména podle počtu: 1 snímek, 2 snímky, 5 snímků; 1 frame, 2 frames.
pub fn tvar<'a>(n: usize, cs: [&'a str; 3], en: [&'a str; 2]) -> &'a str {
    match n {
        1 => t!(cs[0], en[0]),
        2..=4 => t!(cs[1], en[1]),
        _ => t!(cs[2], en[1]),
    }
}
pub fn pocet(n: usize, cs: [&str; 3], en: [&str; 2]) -> String {
    format!("{}\u{a0}{}", cislo(n as f64, 0), tvar(n, cs, en))
}
pub fn velikost(b: u64) -> String {
    let b = b as f64;
    if b >= 1e9 {
        format!("{}\u{a0}GB", cislo(b / 1e9, 1))
    } else if b >= 1e6 {
        format!("{}\u{a0}MB", cislo(b / 1e6, 0))
    } else {
        format!("{}\u{a0}kB", cislo(b / 1e3, 0))
    }
}
pub fn trvani(s: f64) -> String {
    let c = s.round() as u64;
    if s < 60. {
        format!("{}\u{a0}s", cislo(s, 1))
    } else if c < 3600 {
        format!("{}:{:02}\u{a0}min", c / 60, c % 60)
    } else {
        format!("{}:{:02}:{:02}\u{a0}h", c / 3600, c / 60 % 60, c % 60)
    }
}
pub fn zaverka(t: f64) -> String {
    if t < 0.3 && t > 0. {
        format!("1/{}\u{a0}s", cislo((1. / t).round(), 0))
    } else {
        format!(
            "{}\u{a0}s",
            cislo(t, if t < 10. && t.fract() > 0.05 { 1 } else { 0 })
        )
    }
}
/// Místní čas fotoaparátu ze sekund od roku 1970.
pub fn datum(cas: f64) -> (String, String) {
    let s = cas.floor() as i64;
    let (dny, t) = (s.div_euclid(86400), s.rem_euclid(86400));
    // Převod dne na datum podle Howarda Hinnanta.
    let z = dny + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let r = yoe + era * 400 + i64::from(m <= 2);
    (
        if jadro::anglicky() {
            const M: [&str; 12] = [
                "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
            ];
            format!("{}\u{a0}{d},\u{a0}{r}", M[(m - 1) as usize])
        } else {
            format!("{d}.\u{a0}{m}.\u{a0}{r}")
        },
        format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ceska_cisla() {
        assert_eq!(cislo(-0.25, 2), "−0,25");
        assert_eq!(cislo(-0.001, 2), "0,00");
        assert_eq!(cislo(5500., 0), "5500");
        assert_eq!(cislo(12345., 0), "12\u{a0}345");
        assert_eq!(se_znamenkem(15., 0), "+15");
        assert_eq!(se_znamenkem(0., 0), "0");
        assert_eq!(precti_cislo("−1,5 EV"), Some(-1.5));
        assert_eq!(precti_cislo("+0,3"), Some(0.3));
        assert_eq!(precti_cislo("nic"), None);
    }
    #[test]
    fn ceske_tvary_a_cas() {
        assert_eq!(
            pocet(3, ["snímek", "snímky", "snímků"], ["frame", "frames"]),
            "3\u{a0}snímky"
        );
        assert_eq!(trvani(75.), "1:15\u{a0}min");
        assert_eq!(zaverka(1. / 250.), "1/250\u{a0}s");
        assert_eq!(datum(0.).0, "1.\u{a0}1.\u{a0}1970");
        assert_eq!(datum(1_798_111_845.).0, "24.\u{a0}12.\u{a0}2026");
    }
}
