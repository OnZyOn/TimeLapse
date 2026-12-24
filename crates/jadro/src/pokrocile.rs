//! Pokročilé úpravy: tónování, detail, místní masky a skvrny.
//! Souřadnice jsou podíly původní orientované fotografie před otočením, narovnáním a ořezem.
//! Délky a poloměry jsou podíly její delší strany.
use serde::{Deserialize, Serialize};

pub const MASEK: usize = 6;
pub const SKVRN: usize = 64;

/// Výchozí hodnoty se do souboru nezapisují, aby projekt bez novinek otevřely i starší verze.
pub fn je_vychozi<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// Křivky kanálů R, G a B ve stejném tvaru jako hlavní křivka.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct KrivkyRgb(pub [[f32; 5]; 3]);
impl Default for KrivkyRgb {
    fn default() -> Self {
        Self([[0., 0.25, 0.5, 0.75, 1.]; 3])
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Kolo {
    /// 0 až 360 stupňů.
    pub odstin: f32,
    /// 0 až 100.
    pub sytost: f32,
    /// −100 až 100.
    pub jas: f32,
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tonovani {
    /// Stíny, střední tóny, světla, celek.
    pub kola: [Kolo; 4],
    /// −100 až 100, kladné rozšíří světla.
    pub vyvazeni: f32,
    /// 0 až 100, měkkost přechodu mezi tóny.
    pub prolnuti: f32,
}
impl Default for Tonovani {
    fn default() -> Self {
        Self {
            kola: Default::default(),
            vyvazeni: 0.,
            prolnuti: 50.,
        }
    }
}

/// Výchozí hodnoty odpovídají vzhledu verze 1.1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Detail {
    /// −100 až 100.
    pub textura: f32,
    /// Násobek základního poloměru doostření, 0,5 až 3.
    pub polomer: f32,
    /// 0 až 100, vyšší doostří jen hrany.
    pub maskovani: f32,
    /// 0 až 100.
    pub barevny_sum: f32,
    /// 0 až 100.
    pub zrno: f32,
    /// 0 až 100.
    pub velikost_zrna: f32,
    /// 0 až 100.
    pub vinetace_stred: f32,
    /// −100 až 100.
    pub vinetace_kulatost: f32,
    /// 0 až 100.
    pub vinetace_mekkost: f32,
}
impl Default for Detail {
    fn default() -> Self {
        Self {
            textura: 0.,
            polomer: 1.,
            maskovani: 0.,
            barevny_sum: 0.,
            zrno: 0.,
            velikost_zrna: 25.,
            vinetace_stred: 50.,
            vinetace_kulatost: 0.,
            vinetace_mekkost: 50.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Tvar {
    /// Plný účinek je na straně, kam míří úhel (0 vpravo, 90 dolů), kolmo na přechod široký `sirka`.
    Prechod {
        stred: [f32; 2],
        uhel: f32,
        sirka: f32,
    },
    /// Plný účinek uvnitř.
    Elipsa {
        stred: [f32; 2],
        polomery: [f32; 2],
        uhel: f32,
    },
}

/// Účinek jen v zadaném rozsahu jasu 0 až 1.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RozsahJasu {
    pub od: f32,
    pub do_: f32,
    /// 0,02 až 1.
    pub mekkost: f32,
}

/// Rozsahy jako u hlavních úprav, teplota je relativní −100 až 100.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Mistni {
    pub expozice: f32,
    pub kontrast: f32,
    pub svetla: f32,
    pub stiny: f32,
    pub teplota: f32,
    pub odstin: f32,
    pub sytost: f32,
    pub zretelnost: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Maska {
    /// Stejné číslo na více klíčích znamená tutéž masku, která se mezi nimi plynule pohybuje.
    pub id: u32,
    pub tvar: Tvar,
    /// 0 až 100, u elipsy podíl poloměru, na kterém účinek slábne.
    pub mekkost: f32,
    /// 0 až 100.
    pub sila: f32,
    pub obratit: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jas: Option<RozsahJasu>,
    pub upravy: Mistni,
}

/// Maska vyhodnocená pro jeden snímek. Mezi dvěma klíči jich může být až dvojnásobek.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaskaSnimku {
    pub id: u32,
    pub tvar: Tvar,
    pub mekkost: f32,
    /// 0 až 1.
    pub vaha: f32,
    /// 0 až 1, plynulý přechod obrácení.
    pub obratit: f32,
    pub jas: RozsahJasu,
    /// 0 až 1, nakolik rozsah jasu platí.
    pub jas_vaha: f32,
    pub upravy: Mistni,
}

/// Skvrna na snímači, na všech snímcích na stejném místě.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skvrna {
    pub cil: [f32; 2],
    pub zdroj: [f32; 2],
    pub polomer: f32,
}
