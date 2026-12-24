//! Jazyk aplikace. Česká a anglická věta stojí v kódu vedle sebe, takže překlad nemůže chybět.
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Jazyk {
    #[default]
    Cestina,
    Anglictina,
}

static JAZYK: AtomicU8 = AtomicU8::new(0);

pub fn nastav_jazyk(j: Jazyk) {
    JAZYK.store(j as u8, Ordering::Relaxed);
}
pub fn jazyk() -> Jazyk {
    if anglicky() {
        Jazyk::Anglictina
    } else {
        Jazyk::Cestina
    }
}
pub fn anglicky() -> bool {
    JAZYK.load(Ordering::Relaxed) == Jazyk::Anglictina as u8
}

/// Hodnota podle jazyka: `t!("Uložit", "Save")`. Obě musí mít stejný typ.
#[macro_export]
macro_rules! t {
    ($cs:expr, $en:expr $(,)?) => {
        if $crate::anglicky() { $en } else { $cs }
    };
}
/// Formátovaný text podle jazyka: `tf!("Chybí {n}", "{n} missing")`.
/// Společné argumenty musí použít obě věty, jinak překlad neprojde.
#[macro_export]
macro_rules! tf {
    ($cs:literal, $en:literal $(, $($a:tt)*)?) => {
        if $crate::anglicky() {
            format!($en $(, $($a)*)?)
        } else {
            format!($cs $(, $($a)*)?)
        }
    };
}
