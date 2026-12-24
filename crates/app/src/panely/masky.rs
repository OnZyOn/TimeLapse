//! Místní masky a retuš skvrn: panel a úchyty v náhledu.
use crate::aplikace::Aplikace;
use eframe::egui::Ui;
use jadro::Upravy;

/// Co se právě kreslí nebo tahá v náhledu.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Nastroj {
    #[default]
    Zadny,
    Maska(u32),
    Skvrny,
}

impl Aplikace {
    /// Sekce „Masky“ v panelu úprav. Mění `u`, zápis do projektu dělá volající.
    pub(super) fn sekce_masek(&mut self, _ui: &mut Ui, _u: &mut Upravy) {}
    /// Sekce „Skvrny“, platí pro celou sekvenci.
    pub(super) fn sekce_skvrn(&mut self, _ui: &mut Ui) {}
}
